//! 2026-12-22 Phase 3 · Batch 9a：货架写路径（POST /model、POST /import）与货架内存态（队列 / busy 进度 / errors）。
//!
//! 对照 `shelf.ts`：`Shelf.download`（单线程队列，一次一个）+ `downloadNow` + `fetchFile`/`curlToPart`（curl `.part` 续传、大小校验、sha256 校验失败删 part 换源）
//! + `importFrom`（在给定目录最多三层里按「文件名|大小」找、sha256 匹配后硬链接/复制到目标位置；共享模型 ensureShared）。
//! 2026-12-25：补齐 `fetchFileParallel` 2–6 路 Range 并行分片（≥64 MiB 的件先并发下，失败/服务器不支持 Range 回退单连接 curl）；小文件走单连接 curl（带 `-C -` 续传、`--retry 3`、低速超时 60s）；进度轮询 200ms。
//! GET studio 的 `models[].downloading` / `models[].error` 由 `busy_progress` / `error_of` 提供（studio::shelf_status 读取）。

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};

use crate::setup_base;
use crate::studio;

pub struct Job {
    pub id: String,
    pub runtime_dir: PathBuf,
    pub home: PathBuf,
    pub settings: Value,
}

struct State {
    queue: VecDeque<Job>,
    busy: HashMap<String, Value>,
    errors: HashMap<String, String>,
    worker: bool,
}

fn state() -> &'static Mutex<State> {
    static ST: OnceLock<Mutex<State>> = OnceLock::new();
    ST.get_or_init(|| {
        Mutex::new(State { queue: VecDeque::new(), busy: HashMap::new(), errors: HashMap::new(), worker: false })
    })
}

/// 正在下载的进度 `{done,total,file}`（同 Shelf.busy 的值）。
pub fn busy_progress(id: &str) -> Option<Value> {
    state().lock().unwrap_or_else(|e| e.into_inner()).busy.get(id).cloned()
}

/// 该模型最近一次下载错误（同 Shelf.errors）。
pub fn error_of(id: &str) -> Option<String> {
    state().lock().unwrap_or_else(|e| e.into_inner()).errors.get(id).cloned()
}

/// 通用任务收尾：清掉 busy 进度；Err 时记下错误（官方音色按需下载也走这张表，键 = voice:<vid>）。
pub(crate) fn finish_task(id: &str, err: Option<String>) {
    let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
    s.busy.remove(id);
    match err {
        Some(e) => { s.errors.insert(id.to_string(), e); }
        None => { s.errors.remove(id); }
    }
}

fn is_yaml(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".yaml") || l.ends_with(".yml")
}

fn url_host(u: &str) -> String {
    let rest = u.split("://").nth(1).unwrap_or(u);
    rest.split('/').next().unwrap_or(rest).to_string()
}

fn size_of(p: &Path) -> Option<u64> {
    fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len())
}

fn mirror_of(settings: &Value, catalog: &Value) -> String {
    let a = settings.get("mirror").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let m = if !a.is_empty() { a } else { catalog.get("mirror").and_then(|v| v.as_str()).unwrap_or("").trim().to_string() };
    m.trim_end_matches('/').to_string()
}

// ---------- POST /model ----------

/// 同 index.ts POST /model：body.id 缺失或不在 catalog → 404 `{ok:false,error:"货架上没有这个模型"}`；
/// 否则入队后台下载（串行 FIFO），立即 `{ok:true,started:true}`。（同 TS：已装的模型也照常返回 started，worker 里直接短路。）
pub fn handle_model(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let known = studio::load_catalog(runtime_dir)
        .map(|c| c.get("models").and_then(|v| v.as_array()).map(|a| a.iter().any(|m| m.get("id").and_then(|x| x.as_str()) == Some(id))).unwrap_or(false))
        .unwrap_or(false);
    if id.is_empty() || !known {
        return (404, json!({"ok": false, "error": "货架上没有这个模型"}));
    }
    let settings = studio::load_settings(data_dir, runtime_dir);
    enqueue(Job { id: id.to_string(), runtime_dir: runtime_dir.to_path_buf(), home: data_dir.to_path_buf(), settings });
    (200, json!({"ok": true, "started": true}))
}

pub fn enqueue(job: Job) {
    let start = {
        let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
        s.queue.push_back(job);
        if s.worker {
            false
        } else {
            s.worker = true;
            true
        }
    };
    if start {
        std::thread::spawn(worker_loop);
    }
}

fn worker_loop() {
    loop {
        let job = {
            let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
            match s.queue.pop_front() {
                Some(j) => j,
                None => {
                    s.worker = false;
                    break;
                }
            }
        };
        let id = job.id.clone();
        let res = download_core(&job);
        let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
        s.busy.remove(&id);
        if let Err(e) = res {
            s.errors.insert(id, e);
        }
    }
}

// ---------- 下载核心 ----------

struct FileSpec {
    name: String,
    size: u64,
    sha: String,
    sources: Vec<String>,
}

fn sources_of(f: &Value, mirror: &str) -> Vec<String> {
    f.get("sources")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str())
                .filter_map(|s| {
                    let s = s.replace("{mirror}", mirror);
                    if s.starts_with('{') || (s.starts_with('/') && mirror.is_empty()) {
                        return None;
                    }
                    if s.starts_with("http://") || s.starts_with("https://") {
                        Some(s)
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 同 downloadNow：读 catalog；已装（installed）直接 Ok（不重下、不清 error）；否则 errors.delete(id)，建目标目录；
/// 逐个文件：大小已对 → 跳过；共享模型 yaml 且 configs/ 里有 → 复制过去跳过；否则按源顺序 `fetch_file`（失败换源，全失败返回最后一个 host：错误）；
/// 全部完成后共享模型（msst+uvrDir）调 studio::shelf_installed 触发 ensureShared。进度写全局 busy；错误由调用方记录。
fn download_core(job: &Job) -> Result<(), String> {
    let catalog = studio::load_catalog(&job.runtime_dir).ok_or_else(|| "读不到插件模型清单".to_string())?;
    let m = catalog
        .get("models")
        .and_then(|v| v.as_array())
        .and_then(|a| a.iter().find(|m| m.get("id").and_then(|x| x.as_str()) == Some(job.id.as_str())))
        .cloned()
        .ok_or_else(|| format!("货架上没有 {}", job.id))?;
    let data_dir_str = studio::norm_path(&job.home);
    let shelf = studio::shelf_dir(&job.settings, &data_dir_str);
    let pre = studio::pretrain_dir(&job.settings, &data_dir_str);
    if studio::shelf_installed(&catalog, &shelf, &pre, &job.id) {
        return Ok(());
    }
    {
        let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
        s.errors.remove(&job.id);
    }
    let mirror = mirror_of(&job.settings, &catalog);
    let is_msst = m.get("msst").map(|v| v.is_object()).unwrap_or(false);
    let uvr_dir = m.get("uvrDir").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let files_v = m.get("files").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let total: u64 = files_v.iter().map(|f| f.get("size").and_then(|v| v.as_u64()).unwrap_or(0)).sum();
    let specs: Vec<FileSpec> = files_v
        .iter()
        .map(|f| FileSpec {
            name: f.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            size: f.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
            sha: f.get("sha256").and_then(|v| v.as_str()).unwrap_or("").trim().to_string(),
            sources: sources_of(f, &mirror),
        })
        .collect();
    let target_for = |name: &str| -> PathBuf {
        if is_msst && !pre.is_empty() {
            Path::new(&pre).join(name)
        } else if !uvr_dir.is_empty() {
            Path::new(&shelf).join("uvr6").join(&uvr_dir).join(name)
        } else {
            Path::new(&shelf).join(&job.id).join(name)
        }
    };
    let base_dir: PathBuf = if is_msst && !pre.is_empty() {
        PathBuf::from(&pre)
    } else if !uvr_dir.is_empty() {
        Path::new(&shelf).join("uvr6").join(&uvr_dir)
    } else {
        Path::new(&shelf).join(&job.id)
    };
    fs::create_dir_all(&base_dir).map_err(|e| e.to_string())?;
    {
        let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
        s.busy.insert(job.id.clone(), json!({"done": 0u64, "total": total, "file": specs.first().map(|x| x.name.clone()).unwrap_or_default()}));
    }
    let mut base: u64 = 0;
    for f in &specs {
        let target = target_for(&f.name);
        if size_of(&target) == Some(f.size) {
            base += f.size;
            continue;
        }
        if is_msst && is_yaml(&f.name) {
            if let Some(cfg) = Path::new(&pre).parent().map(|p| p.join("configs").join(&f.name)) {
                // 2027-01-01：随包自带的 msst config（assets/msst/configs，install_sep 复制到 <data>/msst/configs）就是推理用的那一份
                // （plan.rs 也指向这里）。旧逻辑只对 uvrDir 非空的共享模型走这个捷径；普通货架模型（如 sep-deux 的
                // config_deux_becruily.yaml）还要联网重下——上游改过 config 后大小与 catalog 记录不一致（1175 vs 1186）
                // → 换源到直连不通的 huggingface.co → 整步失败。现在本地同名文件存在、大小与清单一致就复制跳过下载；
                // uvrDir 非空的共享模型沿用旧逻辑（存在即复制）。
                if cfg.exists() && (size_of(&cfg) == Some(f.size) || !uvr_dir.is_empty()) {
                    if let Some(parent) = target.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let _ = fs::copy(&cfg, &target);
                    base += f.size;
                    continue;
                }
            }
        }
        let mut last_err = "没有能用的下载地址（国内镜像还没配置）".to_string();
        let mut ok = false;
        if f.sources.is_empty() {
            return Err(last_err);
        }
        for url in &f.sources {
            {
                let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
                s.busy.insert(job.id.clone(), json!({"done": base, "total": total, "file": f.name}));
            }
            match fetch_file(&job.id, url, &target, f.size, &f.sha, base, total, &f.name) {
                Ok(()) => {
                    ok = true;
                    break;
                }
                Err(e) => last_err = format!("{}：{}", url_host(url), e),
            }
        }
        if !ok {
            return Err(last_err);
        }
        base += f.size;
    }
    if is_msst && !uvr_dir.is_empty() {
        let _ = studio::shelf_installed(&catalog, &shelf, &pre, &job.id); // ensureShared
    }
    Ok(())
}

/// 2026-12-25：大文件多连接分片（同 Node shelf.ts `fetchFileParallel` 2–6 路 Range）。
/// 已有 `.part` 时把它当第 0 段（继续保留），把剩余字节切成 n 段并发 curl 到 `<part>.chunk.N`；全部成功且各段长度正确后拼成 `<part>.join`，
/// 校验大小 + sha256 通过才落到 target。任何一步不行（curl 失败 / 服务器不支持 Range 导致长度不对）都清理分片返回 Ok(false)，
/// 由 fetch_file 回退单连接 curl。校验不对返回 Err（与单连接同句，不再换源重试）。
#[allow(clippy::too_many_arguments)]
fn fetch_parallel(id: &str, url: &str, target: &Path, part: &Path, size: u64, sha: &str, have: u64, base: u64, total: u64, name: &str) -> Result<bool, String> {
    struct Chunk {
        file: PathBuf,
        a: u64,
        b: u64,
    }
    let remaining = size.saturating_sub(have);
    if remaining == 0 {
        return Ok(false);
    }
    let per = 128 * 1024 * 1024u64;
    let n = ((size + per - 1) / per).clamp(2, 6);
    let chunk = (remaining + n - 1) / n;
    let part_s = part.to_string_lossy().to_string();
    let mut chunks: Vec<Chunk> = Vec::new();
    for i in 0..n {
        let a = have + i * chunk;
        if a >= size {
            break;
        }
        let b = (size - 1).min(have + (i + 1) * chunk - 1);
        let file = PathBuf::from(format!("{}.chunk.{}", part_s, i));
        let _ = fs::remove_file(&file);
        chunks.push(Chunk { file, a, b });
    }
    if chunks.is_empty() {
        return Ok(false);
    }
    let cleanup = |chunks: &[Chunk]| {
        for c in chunks {
            let _ = fs::remove_file(&c.file);
        }
        let _ = fs::remove_file(format!("{}.join", part_s));
    };
    let mut children: Vec<std::process::Child> = Vec::new();
    for c in &chunks {
        let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        // 同 Node：60 秒没速度（<30KB/s）就失败回退单线程，镜像挂住不会永远等；404 等确定性错误不重试（去掉 --retry-all-errors）
        cmd.args(["-L", "--fail", "--retry", "2", "--retry-delay", "2", "--connect-timeout", "20", "--speed-limit", "30000", "--speed-time", "60"]);
        cmd.args(["-s", "-r"]).arg(format!("{}-{}", c.a, c.b)).arg("-o").arg(&c.file).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        match cmd.spawn() {
            Ok(ch) => children.push(ch),
            Err(_) => {
                for ch in children.iter_mut() {
                    let _ = ch.kill();
                    let _ = ch.wait();
                }
                cleanup(&chunks);
                return Ok(false);
            }
        }
    }
    let mut all_ok = true;
    loop {
        let mut all_done = true;
        for ch in children.iter_mut() {
            match ch.try_wait() {
                Ok(Some(st)) => {
                    if !st.success() {
                        all_ok = false;
                    }
                }
                Ok(None) => all_done = false,
                Err(_) => all_ok = false,
            }
        }
        let mut done = have;
        for c in &chunks {
            let want = c.b - c.a + 1;
            done += std::fs::metadata(&c.file).map(|m| m.len().min(want)).unwrap_or(0);
        }
        {
            let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
            s.busy.insert(id.to_string(), json!({"done": base + done.min(size), "total": total, "file": name}));
        }
        if all_done {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if !all_ok {
        cleanup(&chunks);
        return Ok(false);
    }
    for c in &chunks {
        let want = c.b - c.a + 1;
        if std::fs::metadata(&c.file).map(|m| m.len()).unwrap_or(0) != want {
            cleanup(&chunks);
            return Ok(false);
        }
    }
    let join = PathBuf::from(format!("{}.join", part_s));
    let join_res: std::io::Result<()> = (|| {
        let mut out = fs::File::create(&join)?;
        if have > 0 {
            let mut f = fs::File::open(part)?;
            std::io::copy(&mut f, &mut out)?;
        }
        for c in &chunks {
            let mut f = fs::File::open(&c.file)?;
            std::io::copy(&mut f, &mut out)?;
        }
        std::io::Write::flush(&mut out)?;
        Ok(())
    })();
    if join_res.is_err() {
        cleanup(&chunks);
        return Ok(false);
    }
    let got = std::fs::metadata(&join).map(|m| m.len()).unwrap_or(0);
    if got != size {
        cleanup(&chunks);
        return Ok(false);
    }
    if !sha.is_empty() && !setup_base::verify_file(&join, size, Some(sha)) {
        cleanup(&chunks);
        return Err("校验不对（文件内容和预期的不一样）".to_string());
    }
    let _ = fs::rename(&join, part);
    let _ = fs::remove_file(target);
    fs::rename(part, target).map_err(|e| format!("rename 失败：{}", e))?;
    for c in &chunks {
        let _ = fs::remove_file(&c.file);
    }
    {
        let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
        s.busy.insert(id.to_string(), json!({"done": base + size, "total": total, "file": name}));
    }
    Ok(true)
}

/// 同 fetchFile：大文件（≥64 MiB）先走多连接分片 `fetch_parallel`，不行回退 curl 单连接；下到 `<target>.part`
/// （已有 .part 时 `curl -C -` 续传；续传失败删掉从零重来一次），期间每 200ms 用 .part 大小更新 busy 进度；
/// 完成后大小必须等于 size，sha 非空则再校验哈希（不符删 part 报「校验不对（文件内容和预期的不一样）」）；通过后删旧 target 并 rename。
#[allow(clippy::too_many_arguments)]
pub(crate) fn fetch_file(id: &str, url: &str, target: &Path, size: u64, sha: &str, base: u64, total: u64, name: &str) -> Result<(), String> {
    let part = PathBuf::from(format!("{}.part", target.to_string_lossy()));
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut have = size_of(&part).unwrap_or(0);
    if have > size {
        let _ = fs::remove_file(&part);
        have = 0;
    }
    // 2027-01-01 审查修复：阈值保持 64MB——16–64MB 文件拆两片各需 30KB/s，慢水管反而先白跑几分钟再回退；
    // NSF(52.7MB) 已走自家魔搭国内源（单连接就快），真正的大文件（几百 MB 以上）才分片并发。
    if size >= 64 * 1024 * 1024 && have < size {
        match fetch_parallel(id, url, target, &part, size, sha, have, base, total, name) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(e) => return Err(e),
        }
    }
    let mut attempt = 0u32;
    loop {
        attempt += 1;
        let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        cmd.args(["-L", "--fail", "--retry", "2", "--retry-delay", "2", "--connect-timeout", "20", "--speed-limit", "30000", "--speed-time", "60"]);
        if have > 0 {
            cmd.arg("-C").arg("-");
        }
        cmd.args(["-s", "-o"]).arg(&part).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| format!("curl 起不来：{}", e))?;
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) => {
                    let sz = size_of(&part).unwrap_or(0);
                    let done = base + sz.min(size);
                    {
                        let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
                        s.busy.insert(id.to_string(), json!({"done": done, "total": total, "file": name}));
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(e) => {
                    let _ = child.kill();
                    return Err(e.to_string());
                }
            }
        };
        let got = size_of(&part).unwrap_or(0);
        if status.success() {
            if got != size {
                return Err(format!("大小不对（{} / {}）", got, size));
            }
            if !sha.is_empty() && !setup_base::verify_file(&part, size, Some(sha)) {
                let _ = fs::remove_file(&part);
                return Err("校验不对（文件内容和预期的不一样）".to_string());
            }
            let _ = fs::remove_file(target);
            fs::rename(&part, target).map_err(|e| format!("rename 失败：{}", e))?;
            return Ok(());
        }
        if have > 0 && attempt == 1 {
            // 这个源不支持续传（或旧 part 已坏）：删掉从头下一次
            let _ = fs::remove_file(&part);
            have = 0;
            continue;
        }
        return Err(format!("curl 退出码 {:?}", status.code()));
    }
}

/// 供 `setup_svc::shelf_download`（prepare 的货架补齐）复用的同步下载：与 worker 同一套 download_core，错误写 errors、进度写 busy。
pub fn download_sync(runtime_dir: &Path, home: &Path, settings: &Value, id: &str) -> Result<(), String> {
    let job = Job { id: id.to_string(), runtime_dir: runtime_dir.to_path_buf(), home: home.to_path_buf(), settings: settings.clone() };
    let res = download_core(&job);
    {
        let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
        s.busy.remove(id);
        match &res {
            Ok(()) => {}
            Err(e) => {
                s.errors.insert(id.to_string(), e.clone());
            }
        }
    }
    res
}

// ---------- POST /import ----------

/// 同 index.ts POST /import：dirs 只留非空字符串；空 → 400 `{ok:false,error:"要从哪个文件夹导入？"}`；否则同步 importFrom 返回 `{ok:true, imported:[...]}`。
pub fn handle_import(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let dirs: Vec<String> = body
        .get("dirs")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|d| d.as_str()).filter(|d| !d.trim().is_empty()).map(|s| s.to_string()).collect())
        .unwrap_or_default();
    if dirs.is_empty() {
        return (400, json!({"ok": false, "error": "要从哪个文件夹导入？"}));
    }
    let settings = studio::load_settings(data_dir, runtime_dir);
    let imported = import_from(runtime_dir, data_dir, &settings, &dirs);
    (200, json!({"ok": true, "imported": imported}))
}

fn link_or_copy_force(from: &Path, to: &Path) {
    if from == to {
        return;
    }
    if let Some(parent) = to.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if to.exists() {
        let _ = fs::remove_file(to);
    }
    if fs::hard_link(from, to).is_err() {
        let _ = fs::copy(from, to);
    }
}

fn walk_collect(dir: &Path, depth: u32, found: &mut HashMap<String, PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_dir() {
            if depth < 3 {
                walk_collect(&p, depth + 1, found);
            }
        } else if ft.is_file() {
            if let Ok(md) = fs::metadata(&p) {
                let key = format!("{}|{}", e.file_name().to_string_lossy(), md.len());
                found.insert(key, p);
            }
        }
    }
}

/// 同 Shelf.importFrom：在 dirs 里（含根最多下钻 3 层）按「文件名|大小」收集；按 catalog 顺序，已装跳过；
/// 该模型所有文件都找到且带 sha256 的文件哈希一致才导入 → 逐个硬链接/复制到目标位置（msst → pretrain；uvr6 → models/uvr6/<uvrDir>；其他 → models/<id>）；
/// 共享模型 ensureShared；返回导入成功的模型 id 列表。
pub fn import_from(runtime_dir: &Path, home: &Path, settings: &Value, dirs: &[String]) -> Vec<String> {
    let Some(catalog) = studio::load_catalog(runtime_dir) else { return Vec::new() };
    let data_dir_str = studio::norm_path(home);
    let shelf = studio::shelf_dir(settings, &data_dir_str);
    let pre = studio::pretrain_dir(settings, &data_dir_str);
    let mut found: HashMap<String, PathBuf> = HashMap::new();
    for d in dirs {
        walk_collect(Path::new(d), 0, &mut found);
    }
    let mut done: Vec<String> = Vec::new();
    let Some(models) = catalog.get("models").and_then(|v| v.as_array()) else { return done };
    for m in models {
        let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if id.is_empty() {
            continue;
        }
        if studio::shelf_installed(&catalog, &shelf, &pre, id) {
            continue;
        }
        let files = m.get("files").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        if files.is_empty() {
            continue;
        }
        let mut hits: Vec<PathBuf> = Vec::new();
        let mut all = true;
        for f in &files {
            let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let size = f.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            match found.get(&format!("{}|{}", name, size)) {
                Some(p) => hits.push(p.clone()),
                None => {
                    all = false;
                    break;
                }
            }
        }
        if !all {
            continue;
        }
        let mut ok = true;
        for (i, f) in files.iter().enumerate() {
            let sha = f.get("sha256").and_then(|v| v.as_str()).unwrap_or("").trim();
            if !sha.is_empty() {
                match setup_base::sha256_file(&hits[i]) {
                    Some(got) if got.eq_ignore_ascii_case(sha) => {}
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
        }
        if !ok {
            continue;
        }
        let is_msst = m.get("msst").map(|v| v.is_object()).unwrap_or(false);
        let uvr_dir = m.get("uvrDir").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let base_dir: PathBuf = if is_msst && !pre.is_empty() {
            PathBuf::from(&pre)
        } else if !uvr_dir.is_empty() {
            Path::new(&shelf).join("uvr6").join(&uvr_dir)
        } else {
            Path::new(&shelf).join(id)
        };
        let _ = fs::create_dir_all(&base_dir);
        for (i, f) in files.iter().enumerate() {
            let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let target: PathBuf = if is_msst && !pre.is_empty() {
                Path::new(&pre).join(name)
            } else if !uvr_dir.is_empty() {
                Path::new(&shelf).join("uvr6").join(&uvr_dir).join(name)
            } else {
                Path::new(&shelf).join(id).join(name)
            };
            link_or_copy_force(&hits[i], &target);
        }
        if is_msst && !uvr_dir.is_empty() {
            let _ = studio::shelf_installed(&catalog, &shelf, &pre, id); // ensureShared
        }
        done.push(id.to_string());
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    fn tmp(tag: &str) -> PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-shelf-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// 极简本机 HTTP 服务：`/ok` → 200 "hello"（5 字节），`/junk` → 200 "abcd"（4 字节），其它 → 404；支持 Range（206）。
    /// 300,000 字节可预测数据（分片下载测试用）
    fn big_data() -> Vec<u8> {
        (0..300_000usize).map(|i| ((i * 7 + 3) % 251) as u8).collect()
    }

    fn spawn_http() -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for conn in l.incoming() {
                let Ok(mut c) = conn else { continue };
                let mut buf = [0u8; 2048];
                let n = c.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("/").to_string();
                let range = req.lines().find_map(|l| {
                    let low = l.to_ascii_lowercase();
                    low.strip_prefix("range:").and_then(|v| v.trim().strip_prefix("bytes=").map(|s| s.to_string()))
                });
                let (status, body): (&str, Vec<u8>) = match path.as_str() {
                    "/ok" => ("200 OK", b"hello".to_vec()),
                    "/junk" => ("200 OK", b"abcd".to_vec()),
                    "/ok2" => ("200 OK", b"world".to_vec()),
                    "/big" => ("200 OK", big_data()),
                    _ => ("404 Not Found", b"nope".to_vec()),
                };
                if let (Some(r), "200 OK") = (range, status) {
                    if let Some((a, b)) = r.split_once('-') {
                        if let Ok(start) = a.trim().parse::<usize>() {
                            // 2026-12-25：支持闭区间 `a-b`（分片下载）与 `a-`（开放尾）
                            let last = body.len().saturating_sub(1);
                            let end = if b.trim().is_empty() { last } else { b.trim().parse::<usize>().unwrap_or(last).min(last) };
                            let tail = if start <= end && start < body.len() { body[start..=end].to_vec() } else { Vec::new() };
                            let head = format!("HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n", tail.len(), start, end, body.len());
                            let _ = c.write_all(head.as_bytes());
                            let _ = c.write_all(&tail);
                            continue;
                        }
                    }
                }
                let head = format!("HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", status, body.len());
                let _ = c.write_all(head.as_bytes());
                let _ = c.write_all(&body);
            }
        });
        port
    }

    fn write_catalog(rt: &Path, models: Value) {
        fs::create_dir_all(rt.join("plugin").join("assets")).unwrap();
        fs::write(rt.join("plugin").join("assets").join("catalog.json"), json!({"mirror": "", "models": models, "steps": [], "recipes": []}).to_string()).unwrap();
    }

    fn wait_until<F: Fn() -> bool>(f: F, ms: u64) -> bool {
        let t0 = Instant::now();
        while t0.elapsed().as_millis() < ms as u128 {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        f()
    }

    #[test]
    fn handle_model_rejects_missing_or_unknown_and_enqueues_installed() {
        let d = tmp("model");
        let rt = d.join("runtime");
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        write_catalog(&rt, json!([
            {"id": "inst1", "msst": {"type": "t", "config": "c.yaml", "checkpoint": "w.bin"}, "files": [{"name": "w.bin", "size": 3, "sha256": "", "sources": ["{mirror}/w.bin"]}]}
        ]));
        assert_eq!(handle_model(&rt, &home, &json!({})), (404, json!({"ok": false, "error": "货架上没有这个模型"})));
        assert_eq!(handle_model(&rt, &home, &json!({"id": ""})).0, 404);
        assert_eq!(handle_model(&rt, &home, &json!({"id": "nope"})).0, 404);
        assert_eq!(handle_model(&rt, &home, &json!({"id": 123})).0, 404);
        // 已装 → 200 started；worker 直接短路（不触网、不留 error）
        fs::create_dir_all(home.join("msst").join("pretrain")).unwrap();
        fs::write(home.join("msst").join("pretrain").join("w.bin"), b"abc").unwrap();
        let (st, j) = handle_model(&rt, &home, &json!({"id": "inst1"}));
        assert_eq!(st, 200);
        assert_eq!(j, json!({"ok": true, "started": true}));
        // 已装短路的 worker 很快结束；给足时间后确认没留下 busy/error（不依赖全局 is_running，避免并行测试干扰）
        std::thread::sleep(Duration::from_millis(500));
        assert!(busy_progress("inst1").is_none());
        assert!(error_of("inst1").is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn model_download_http_success_then_sha_mismatch_then_retry() {
        let d = tmp("http");
        let rt = d.join("runtime");
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        let port = spawn_http();
        let base = format!("http://127.0.0.1:{}", port);
        let hello_sha = setup_base::sha256_hex(b"hello");
        // 模型 net1：第一个文件成功，第二个文件 sha 不符 → error 记录校验不对，第一个文件已就位
        write_catalog(&rt, json!([
            {"id": "net1", "files": [
                {"name": "a.bin", "size": 5, "sha256": hello_sha, "sources": [format!("{}/ok", base)]},
                {"name": "b.bin", "size": 4, "sha256": "00", "sources": [format!("{}/junk", base)]}
            ]}
        ]));
        let (st, j) = handle_model(&rt, &home, &json!({"id": "net1"}));
        assert_eq!(st, 200);
        assert_eq!(j, json!({"ok": true, "started": true}));
        assert!(wait_until(|| error_of("net1").is_some(), 15000), "net1 下载没收尾");
        assert_eq!(fs::read(home.join("models").join("net1").join("a.bin")).unwrap(), b"hello");
        assert!(!home.join("models").join("net1").join("b.bin").exists());
        assert!(!home.join("models").join("net1").join("b.bin.part").exists());
        let err = error_of("net1").expect("error recorded");
        assert!(err.contains("校验不对（文件内容和预期的不一样）"), "{}", err);
        assert!(err.starts_with(&format!("127.0.0.1:{}：", port)), "{}", err);
        // 模型 net2：一个好文件 + 一个 404 源（换源后第二个源 200 world）→ 成功、无 error
        let world_sha = setup_base::sha256_hex(b"world");
        write_catalog(&rt, json!([
            {"id": "net2", "files": [
                {"name": "ok2.bin", "size": 5, "sha256": world_sha, "sources": [format!("{}/missing", base), format!("{}/ok2", base)]}
            ]}
        ]));
        let (st, _) = handle_model(&rt, &home, &json!({"id": "net2"}));
        assert_eq!(st, 200);
        let ok2 = home.join("models").join("net2").join("ok2.bin");
        assert!(wait_until(|| ok2.exists() || error_of("net2").is_some(), 15000), "net2 下载没收尾");
        assert_eq!(fs::read(&ok2).unwrap(), b"world");
        assert!(error_of("net2").is_none(), "{:?}", error_of("net2"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn import_from_matches_name_size_sha_and_handles_shared() {
        let d = tmp("import");
        let rt = d.join("runtime");
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        let hello_sha = setup_base::sha256_hex(b"hello");
        write_catalog(&rt, json!([
            {"id": "imp1", "msst": {"type": "t", "config": "c.yaml", "checkpoint": "w.bin"}, "files": [
                {"name": "w.bin", "size": 5, "sha256": hello_sha, "sources": []}
            ]},
            {"id": "imp2", "files": [
                {"name": "x.bin", "size": 3, "sha256": "", "sources": []}
            ]},
            {"id": "imp3", "files": [
                {"name": "y.bin", "size": 4, "sha256": hello_sha, "sources": []}
            ]},
            {"id": "sh1", "msst": {"type": "t", "config": "c2.yaml", "checkpoint": "s.bin"}, "uvrDir": "U", "files": [
                {"name": "s.bin", "size": 5, "sha256": hello_sha, "sources": []}
            ]}
        ]));
        let src = d.join("src");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("w.bin"), b"hello").unwrap();
        fs::write(src.join("sub").join("x.bin"), b"abc").unwrap();
        fs::write(src.join("y.bin"), b"xyzw").unwrap(); // 文件名/大小对但内容不是 hello → imp3 不导入
        fs::write(src.join("s.bin"), b"hello").unwrap();
        // 空 dirs → 400
        assert_eq!(handle_import(&rt, &home, &json!({"dirs": []})), (400, json!({"ok": false, "error": "要从哪个文件夹导入？"})));
        assert_eq!(handle_import(&rt, &home, &json!({"dirs": ["", "  "]})).0, 400);
        let (st, j) = handle_import(&rt, &home, &json!({"dirs": [src.to_string_lossy().to_string(), String::new(), "  ".to_string()]}));
        assert_eq!(st, 200);
        let imported: Vec<String> = j["imported"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        assert_eq!(imported, vec!["imp1".to_string(), "imp2".to_string(), "sh1".to_string()]);
        assert_eq!(fs::read(home.join("msst").join("pretrain").join("w.bin")).unwrap(), b"hello");
        assert_eq!(fs::read(home.join("models").join("imp2").join("x.bin")).unwrap(), b"abc");
        // imp3：sha 不符 → 未导入、目标不存在
        assert!(!home.join("models").join("imp3").exists());
        // sh1：共享模型权重在 msst/pretrain 与 models/uvr6/U 两处都有
        assert_eq!(fs::read(home.join("msst").join("pretrain").join("s.bin")).unwrap(), b"hello");
        assert_eq!(fs::read(home.join("models").join("uvr6").join("U").join("s.bin")).unwrap(), b"hello");
        // 再导一次：都已装 → 空列表
        let (st2, j2) = handle_import(&rt, &home, &json!({"dirs": [src.to_string_lossy().to_string()]}));
        assert_eq!(st2, 200);
        assert_eq!(j2["imported"], json!([]));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn fetch_parallel_joins_ranges_and_verifies() {
        let port = spawn_http();
        let base = format!("http://127.0.0.1:{}", port);
        let data = big_data();
        let size = data.len() as u64;
        let sha = setup_base::sha256_hex(&data);
        let d = tmp("parallel");
        let chunk_path = |part: &Path| PathBuf::from(format!("{}.chunk.0", part.to_string_lossy()));
        let join_path = |part: &Path| PathBuf::from(format!("{}.join", part.to_string_lossy()));
        // 全新下载：2 段 Range → 拼接 → 校验通过 → 落到 target，分片/join 清理掉
        let target = d.join("big.bin");
        let part = PathBuf::from(format!("{}.part", target.to_string_lossy()));
        let r = fetch_parallel("pt1", &format!("{}/big", base), &target, &part, size, &sha, 0, 0, size, "big.bin");
        assert_eq!(r, Ok(true));
        assert_eq!(fs::read(&target).unwrap(), data);
        assert!(!part.exists() && !chunk_path(&part).exists() && !join_path(&part).exists());
        // 已有 .part 前 1000 字节：保留前面，只并发下剩余部分
        let target2 = d.join("big2.bin");
        let part2 = PathBuf::from(format!("{}.part", target2.to_string_lossy()));
        fs::write(&part2, &data[..1000]).unwrap();
        let r = fetch_parallel("pt2", &format!("{}/big", base), &target2, &part2, size, &sha, 1000, 0, size, "big.bin");
        assert_eq!(r, Ok(true));
        assert_eq!(fs::read(&target2).unwrap(), data);
        // 校验不对：报错、不落 target、不留分片（part 还在，可换源重下）
        let target3 = d.join("big3.bin");
        let part3 = PathBuf::from(format!("{}.part", target3.to_string_lossy()));
        let r = fetch_parallel("pt3", &format!("{}/big", base), &target3, &part3, size, &"00".repeat(32), 0, 0, size, "big.bin");
        assert!(r.is_err() && r.as_ref().unwrap_err().contains("校验不对"), "{:?}", r);
        assert!(!target3.exists());
        assert!(!chunk_path(&part3).exists() && !join_path(&part3).exists());
        let _ = fs::remove_dir_all(&d);
    }
}
