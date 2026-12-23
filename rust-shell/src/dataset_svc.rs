//! 2026-12-22 Phase 3 · Batch 7d：DatasetPrep 常驻管理（dataset / dataset-start / dataset-stop 切到 Rust）。
//!
//! 对照 dataset.ts + index.ts：启动时读 `<dataDir>/voices/train/.dataset-job.json`，running → 恢复成 failed（中断提示）；
//! start 校验（上一批还在处理 / 至少一个 src / 路径存在 / 切段秒数 / 输出目录合法性）、datasetPlan（复用 plan::build_plan 生成 config 写到 out/dataset.json）、
//! 起 `python -u dataset.py --config … --mode … --out … --min-sec … --max-sec … [--src …]* [--no-dereverb]`（cwd=config 所在目录，env=进程环境+plan.env+PYTHONUTF8/IOENCODING，隐藏窗口），
//! stdout/stderr 按行喂 trainer::dataset_apply_line（done 事件落盘），退出收尾；stop 用 taskkill /T /F 并记 failed「已停止」；
//! GET dataset 内存无任务时扫最新 corpus-* 目录（seg-N.wav 个数）。

#![allow(dead_code)]

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::trainer;

struct DsState {
    job: Option<Value>,
    child_pid: Option<u32>,
}

pub struct DatasetSvc {
    data_dir: PathBuf,
    runtime_dir: PathBuf,
    state_file: PathBuf,
    state: Mutex<DsState>,
}

static SVC: OnceLock<Arc<DatasetSvc>> = OnceLock::new();

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn init(runtime_dir: PathBuf, data_dir: PathBuf) {
    let tr = data_dir.join("voices").join("train");
    let state_file = tr.join(".dataset-job.json");
    let job = fs::read_to_string(&state_file).ok().and_then(|raw| serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')).ok()).map(|v| trainer::dataset_restore(v, now_ms()));
    let svc = Arc::new(DatasetSvc { data_dir, runtime_dir, state_file, state: Mutex::new(DsState { job, child_pid: None }) });
    let _ = SVC.set(svc);
}

fn svc() -> Option<Arc<DatasetSvc>> {
    SVC.get().cloned()
}

/// 词法解析成绝对路径（不访问磁盘；处理 . 与 ..）。
fn resolve_abs(p: &str) -> PathBuf {
    let raw = Path::new(p);
    let joined = if raw.is_absolute() { raw.to_path_buf() } else { std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(raw) };
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => { out.pop(); }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn is_root(p: &Path) -> bool {
    let mut has_normal = false;
    for c in p.components() {
        match c {
            Component::RootDir | Component::Prefix(_) => {}
            Component::Normal(_) => has_normal = true,
            _ => {}
        }
    }
    !has_normal
}

fn js_num_opt(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        Some(Value::Null) | None => 0.0,
        _ => f64::NAN,
    }
}

fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 9.0e15 { format!("{}", n as i64) } else { format!("{}", n) }
}

fn utc_mmdd(ms: i64) -> String {
    let days = ms.div_euclid(1000).div_euclid(86400);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let _ = y;
    format!("{:02}{:02}", m, d)
}

impl DatasetSvc {
    fn save(&self) {
        let job = { self.state.lock().ok().and_then(|g| g.job.clone()) };
        if let Some(j) = job {
            if let Some(parent) = self.state_file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&self.state_file, j.to_string());
        }
    }

    fn default_out(&self) -> PathBuf {
        self.data_dir.join("voices").join("train").join(format!("corpus-{}", utc_mmdd(now_ms())))
    }

    pub fn snapshot(&self) -> Value {
        let job = self.state.lock().ok().and_then(|g| g.job.clone());
        match job {
            Some(j) => json!({"ok": true, "job": j}),
            None => {
                // DSH 重启过、内存里没有任务：拿磁盘上最新的 corpus-* 当上次结果
                let base = self.data_dir.join("voices").join("train");
                let mut best: Option<(PathBuf, i64)> = None;
                if let Ok(rd) = fs::read_dir(&base) {
                    for e in rd.flatten() {
                        let name = e.file_name().to_string_lossy().to_string();
                        if !name.starts_with("corpus-") || !e.path().is_dir() {
                            continue;
                        }
                        let Ok(md) = e.metadata() else { continue };
                        let mtime = md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
                        if best.as_ref().map(|(_, m)| mtime > *m).unwrap_or(true) {
                            best = Some((e.path(), mtime));
                        }
                    }
                }
                let Some((dir, mtime)) = best else { return json!({"ok": true, "job": null}) };
                let mut segs = 0u32;
                if let Ok(rd) = fs::read_dir(&dir) {
                    for e in rd.flatten() {
                        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                        if let Some(mid) = n.strip_prefix("seg-").and_then(|x| x.strip_suffix(".wav")) {
                            if !mid.is_empty() && mid.bytes().all(|b| b.is_ascii_digit()) {
                                segs += 1;
                            }
                        }
                    }
                }
                let done = segs > 0;
                json!({"ok": true, "job": {
                    "id": "disk", "state": if done { "done" } else { "failed" }, "mode": "song",
                    "step": if done { "完成" } else { "上次拆干声被打断了，重新点一次就行" },
                    "segs": segs, "out": crate::studio::norm_path(&dir), "startedAt": mtime, "tail": []
                }})
            }
        }
    }

    fn apply_line(&self, line: &str) {
        let mut save_now = false;
        if let Ok(mut g) = self.state.lock() {
            if let Some(mut job) = g.job.clone() {
                if job.get("state").and_then(|v| v.as_str()) != Some("running") {
                    return;
                }
                save_now = trainer::dataset_apply_line(&mut job, line, now_ms());
                g.job = Some(job);
            }
        }
        if save_now {
            self.save();
        }
    }

    pub fn start(&self, body: &Value) -> Result<Value, String> {
        {
            let g = self.state.lock().map_err(|_| "数据集锁坏了".to_string())?;
            if g.job.as_ref().and_then(|j| j.get("state")).and_then(|s| s.as_str()) == Some("running") {
                return Err("上一批还在处理，等它跑完再来".to_string());
            }
        }
        let mode = match body.get("mode").and_then(|v| v.as_str()) {
            Some("clean") => "clean",
            Some("slice") => "slice",
            _ => "song",
        };
        // src 归一成非空 trim 字符串数组（字符串或数组）
        let mut srcs: Vec<String> = Vec::new();
        match body.get("src") {
            Some(Value::Array(a)) => {
                for v in a {
                    let s = match v {
                        Value::String(s) => s.clone(),
                        Value::Null => String::new(),
                        other => other.to_string(),
                    };
                    let t = s.trim().to_string();
                    if !t.is_empty() {
                        srcs.push(t);
                    }
                }
            }
            Some(Value::String(s)) => {
                let t = s.trim().to_string();
                if !t.is_empty() {
                    srcs.push(t);
                }
            }
            _ => {}
        }
        if srcs.is_empty() {
            return Err("先选至少一个音频文件或文件夹".to_string());
        }
        for one in &srcs {
            if !Path::new(one).exists() {
                return Err(format!("找不到这个路径：{}", one));
            }
        }
        let min_sec = js_num_opt(body.get("minSec").filter(|v| !v.is_null()));
        let min_sec = if body.get("minSec").map(|v| v.is_null()).unwrap_or(true) { 2.0 } else { min_sec };
        let max_sec = if body.get("maxSec").map(|v| v.is_null()).unwrap_or(true) { 12.0 } else { js_num_opt(body.get("maxSec")) };
        if !min_sec.is_finite() || !max_sec.is_finite() || min_sec < 0.2 || max_sec <= min_sec || max_sec > 600.0 {
            return Err("切段秒数不对（最小至少 0.2 秒，最大要大于最小、不超过 600 秒）".to_string());
        }
        let default_out = self.default_out();
        let out_raw = body.get("out").and_then(|v| match v {
            Value::String(s) => Some(s.trim().to_string()),
            _ => None,
        }).unwrap_or_default();
        let out_s = if out_raw.is_empty() { default_out.to_string_lossy().to_string() } else { out_raw.clone() };
        let out = resolve_abs(&out_s);
        let default_parent = resolve_abs(&format!("{}{}", default_out.to_string_lossy(), std::path::MAIN_SEPARATOR));
        let parent_of_default = default_parent.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| default_out.clone());
        if is_root(&out) || out == parent_of_default {
            return Err("输出目录不合法".to_string());
        }
        // datasetPlan：手动模式 / uvr6 拒绝；其余复用 plan::build_plan 生成配方配置（写到 out/dataset.json）
        let settings = crate::studio::load_settings(&self.data_dir, &self.runtime_dir);
        let py_s = settings.get("python").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let cfg_s = settings.get("config").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if !py_s.is_empty() && !cfg_s.is_empty() {
            return Err("现在是手动配置模式；干声语料要用「推荐」那套分离模型，先把配方切回推荐".to_string());
        }
        if settings.get("separatorEngine").and_then(|v| v.as_str()).unwrap_or("msst") == "uvr6" {
            return Err("切干声语料目前只支持 MSST 引擎；请先到学歌设置把分离引擎切回 MSST 再用".to_string());
        }
        let plan = crate::plan::build_plan(&self.runtime_dir, &self.data_dir, &out)?;
        let cfg_text = fs::read_to_string(&plan.config).map_err(|e| format!("读配置失败：{}", e))?;
        fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(out.join("recipe.json"));
        let dataset_json = out.join("dataset.json");
        fs::write(&dataset_json, &cfg_text).map_err(|e| format!("写 dataset.json 失败：{}", e))?;
        let ts = now_ms();
        let job = json!({
            "id": format!("ds-{:x}-{:x}", ts, std::process::id()),
            "state": "running", "mode": mode, "step": "准备", "segs": 0,
            "out": crate::studio::norm_path(&out), "startedAt": ts, "tail": []
        });
        {
            let mut g = self.state.lock().map_err(|_| "数据集锁坏了".to_string())?;
            g.job = Some(job.clone());
            g.child_pid = None;
        }
        self.save();
        let script = crate::studio::norm_path(&self.runtime_dir.join("plugin").join("assets").join("sing").join("dataset.py"));
        let mut args: Vec<String> = vec![
            "-u".into(), script, "--config".into(), crate::studio::norm_path(&dataset_json), "--mode".into(), mode.to_string(),
            "--out".into(), crate::studio::norm_path(&out), "--min-sec".into(), fmt_num(min_sec), "--max-sec".into(), fmt_num(max_sec),
        ];
        for one in &srcs {
            args.push("--src".into());
            args.push(one.clone());
        }
        if body.get("dereverb").map(|v| v == &Value::Bool(false)).unwrap_or(false) {
            args.push("--no-dereverb".into());
        }
        let cwd = Path::new(&plan.config).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| self.data_dir.clone());
        let mut c = Command::new(&plan.python);
        c.args(&args).current_dir(&cwd);
        let mut env: std::collections::HashMap<String, String> = std::env::vars().collect();
        for (k, v) in &plan.env {
            env.insert(k.clone(), v.clone());
        }
        env.insert("PYTHONUTF8".into(), "1".into());
        env.insert("PYTHONIOENCODING".into(), "utf-8".into());
        c.envs(&env).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        match c.spawn() {
            Ok(mut child) => {
                let pid = child.id();
                if let Ok(mut g) = self.state.lock() {
                    g.child_pid = Some(pid);
                }
                let me = svc();
                let Some(me) = me else { return Ok(job) };
                // stdout 读取线程
                if let Some(o) = child.stdout.take() {
                    let me_o = me.clone();
                    std::thread::spawn(move || {
                        let r = BufReader::new(o);
                        for line in r.lines().map_while(Result::ok) {
                            me_o.apply_line(&line);
                        }
                    });
                }
                // 本线程读 stderr（边读边喂），然后等退出收尾
                let me_e = me.clone();
                std::thread::spawn(move || {
                    if let Some(e) = child.stderr.take() {
                        let r = BufReader::new(e);
                        for line in r.lines().map_while(Result::ok) {
                            me_e.apply_line(&line);
                        }
                    }
                    let code = child.wait().ok().and_then(|s| s.code());
                    // 稍等 stdout 线程把最后几行喂完
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    let mut save_now = false;
                    if let Ok(mut g) = me_e.state.lock() {
                        g.child_pid = None;
                        if let Some(j) = g.job.as_mut() {
                            if j.get("state").and_then(|v| v.as_str()) == Some("running") {
                                let ok = code == Some(0);
                                if let Some(o) = j.as_object_mut() {
                                    o.insert("state".into(), json!(if ok { "done" } else { "failed" }));
                                    o.insert("endedAt".into(), json!(now_ms()));
                                    if ok {
                                        o.insert("step".into(), json!("完成"));
                                        o.remove("error");
                                    } else {
                                        let tail_last = o.get("tail").and_then(|v| v.as_array()).and_then(|a| a.last()).and_then(|v| v.as_str()).map(|s| s.to_string());
                                        let err = tail_last.unwrap_or_else(|| format!("退出码 {}", code.map(|c| c.to_string()).unwrap_or_else(|| "null".to_string())));
                                        o.insert("step".into(), json!("失败"));
                                        o.insert("error".into(), json!(err));
                                    }
                                }
                                save_now = true;
                            }
                        }
                    }
                    if save_now {
                        me_e.save();
                    }
                });
                Ok(job)
            }
            Err(e) => {
                let mut failed = job;
                if let Some(o) = failed.as_object_mut() {
                    o.insert("state".into(), json!("failed"));
                    o.insert("error".into(), json!(e.to_string()));
                    o.insert("endedAt".into(), json!(now_ms()));
                }
                if let Ok(mut g) = self.state.lock() {
                    g.job = Some(failed.clone());
                }
                self.save();
                Ok(failed)
            }
        }
    }

    pub fn stop(&self) -> bool {
        let pid = {
            let mut g = match self.state.lock() {
                Ok(g) => g,
                Err(_) => return false,
            };
            let pid = g.child_pid.take();
            if let Some(j) = g.job.as_mut() {
                if j.get("state").and_then(|v| v.as_str()) == Some("running") {
                    if let Some(o) = j.as_object_mut() {
                        o.insert("state".into(), json!("failed"));
                        o.insert("error".into(), json!("已停止"));
                        o.insert("endedAt".into(), json!(now_ms()));
                    }
                }
            }
            pid
        };
        if let Some(pid) = pid {
            #[cfg(windows)]
            {
                let mut c = Command::new("taskkill");
                c.args(["/pid", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                use std::os::windows::process::CommandExt;
                c.creation_flags(0x0800_0000);
                let _ = c.spawn();
            }
            #[cfg(not(windows))]
            {
                let mut c = Command::new("kill");
                c.args(["-9", &pid.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                let _ = c.spawn();
            }
        }
        self.save();
        true
    }
}

/// GET /dataset
pub fn handle_get() -> Value {
    match svc() {
        Some(s) => s.snapshot(),
        None => json!({"ok": true, "job": null}),
    }
}

/// POST /dataset-start
pub fn handle_start(body: &Value) -> Result<Value, String> {
    let Some(s) = svc() else { return Err("插件还在准备，等一下再试".to_string()) };
    let job = s.start(body)?;
    Ok(json!({"ok": true, "job": job}))
}

/// POST /dataset-stop
pub fn handle_stop() -> Value {
    if let Some(s) = svc() {
        s.stop();
    }
    json!({"ok": true})
}
