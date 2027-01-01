//! 2026-12-22 Phase 3 · Batch 5b-1：学歌编排的纯逻辑基础件（尚无路由切到这里）。
//!
//! 对照 TS 正本 plugin/dsh-sing-xiaoman/src/learner.ts（2026-12-22 版）：
//!   - 中间产物策略（哥哥 12-22 定；2027-01-02 改为默认留最近 3 首、上限 5GB）：WORK_CACHE_KEEP=3、EDIT_KEEP_WHEN_SLIMMED=[inst.mp3, dry.flac]、
//!     learnedAtMs 按成品 mix.* mtime 排序（补歌词改 song.json 不算新歌）、
//!     workCacheStats / clearWorkCache / pruneWorkCache（半成品 work 直接清、不占保留名额）/ slimOldSongs（旧歌只留成品/歌词/封面/recipe/inst.mp3/dry.flac）；
//!   - prepare.py 行事件：stepProgress（权重进度表）与 applyJobEvent（chain start / start·done·cached·skipped·failed / error 归因）。
//!
//! 为什么先落这一层：Batch 5b 本体（Learner 单例状态机 + jobs 持久化 + /learn /jobs /cancel /rerun /job-remove /player /command + SSE +
//! 起 python 解析事件 + bili/youtube 下载 + studio.plan 生成配置 + 换声桥联动）仍全部在 Node；等状态机整体迁 Rust 时，
//! 学完/重跑收尾直接调用这里的 prune_work_cache / slim_old_songs，并复用 step_progress / apply_job_event。

#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_json::{json, Value};

pub const WORK_CACHE_KEEP: u32 = 3;
pub const WORK_CACHE_MAX_BYTES: u64 = 5 * 1024 * 1024 * 1024;
pub const EDIT_KEEP_WHEN_SLIMMED: [&str; 2] = ["inst.mp3", "dry.flac"];
pub const KEEP_FINISHED: usize = 30;
pub const LEARN_TIMEOUT_MS: u64 = 25 * 60_000;

const MIX_NAMES: [&str; 4] = ["mix.flac", "mix.mp3", "mix.wav", "mix.m4a"];

fn mtime_ms(p: &Path) -> Option<f64> {
    let m = fs::metadata(p).ok()?;
    let t = m.modified().ok()?;
    t.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs_f64() * 1000.0)
}

/// 同 learner.ts dirBytes：递归累加普通文件大小，读不到算 0。
pub fn dir_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            total += dir_bytes(&p);
        } else if let Ok(m) = fs::metadata(&p) {
            total += m.len();
        }
    }
    total
}

/// 同 learner.ts pathBytes：单个文件或目录的字节数（读不到算 0）。
pub fn path_bytes(p: &Path) -> u64 {
    match fs::metadata(p) {
        Ok(m) => {
            if m.is_file() {
                m.len()
            } else {
                dir_bytes(p)
            }
        }
        Err(_) => 0,
    }
}

/// 同 learner.ts learnedAtMs：优先 mix.flac/mp3/wav/m4a 的 mtime；否则 song.json；再否则 workDir；都没有 0。
pub fn learned_at_ms(songs_dir: &Path, id: &str, work_dir: &Path) -> f64 {
    for name in MIX_NAMES {
        let p = songs_dir.join(id).join(name);
        if let Ok(m) = fs::metadata(&p) {
            if m.is_file() {
                if let Ok(t) = m.modified() {
                    if let Ok(d) = t.duration_since(UNIX_EPOCH) {
                        return d.as_secs_f64() * 1000.0;
                    }
                }
            }
        }
    }
    if let Some(t) = mtime_ms(&songs_dir.join(id).join("song.json")) {
        return t;
    }
    if let Some(t) = mtime_ms(work_dir) {
        return t;
    }
    0.0
}

fn song_dir_names(songs_dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if let Ok(rd) = fs::read_dir(songs_dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                names.push(name);
            }
        }
    }
    names
}

fn has_mix(dir: &Path) -> bool {
    MIX_NAMES.iter().any(|n| dir.join(n).exists())
}

/// 同 workCacheStats：各歌 work/ 占用（按字节降序），给设置页/GET cache 用。
pub fn work_cache_stats(songs_dir: &Path) -> Value {
    let mut songs: Vec<(String, u64)> = Vec::new();
    for id in song_dir_names(songs_dir) {
        let work = songs_dir.join(&id).join("work");
        if !work.exists() {
            continue;
        }
        songs.push((id, dir_bytes(&work)));
    }
    songs.sort_by(|a, b| b.1.cmp(&a.1));
    let total: u64 = songs.iter().map(|s| s.1).sum();
    let arr: Vec<Value> = songs.iter().map(|(id, b)| json!({"id": id, "bytes": b})).collect();
    json!({"bytes": total, "count": arr.len(), "limitBytes": WORK_CACHE_MAX_BYTES, "keep": WORK_CACHE_KEEP, "songs": arr})
}

/// 同 clearWorkCache：删各歌目录下 work/（不动成品），protect 里的歌不动。返回 {freedBytes, removed}。
pub fn clear_work_cache(songs_dir: &Path, protect: &[String]) -> Value {
    let guarded: std::collections::HashSet<&str> = protect.iter().map(|s| s.as_str()).collect();
    let mut removed: Vec<String> = Vec::new();
    let mut freed: u64 = 0;
    for id in song_dir_names(songs_dir) {
        if guarded.contains(id.as_str()) {
            continue;
        }
        let work = songs_dir.join(&id).join("work");
        if !work.exists() {
            continue;
        }
        let bytes = dir_bytes(&work);
        if fs::remove_dir_all(&work).is_ok() {
            removed.push(id);
            freed += bytes;
        }
    }
    json!({"freedBytes": freed, "removed": removed})
}

/// 同 pruneWorkCache：最近 keep 首成品歌的 work 保留（最新一首即使超 maxBytes 也留）；其余按数量+总容量；
/// 半成品（没有 song.json 也没有 mix.*）的 work 直接清掉、不占名额；排队/正在重跑的歌（protect）不动且占保留名额。
pub fn prune_work_cache(songs_dir: &Path, keep: u32, protect: &[String], max_bytes: u64) -> Vec<String> {
    let mut removed: Vec<String> = Vec::new();
    let guarded: std::collections::HashSet<&str> = protect.iter().map(|s| s.as_str()).collect();
    struct Item {
        id: String,
        mtime: f64,
        bytes: u64,
    }
    let mut with_work: Vec<Item> = Vec::new();
    for id in song_dir_names(songs_dir) {
        let work = songs_dir.join(&id).join("work");
        if !work.exists() {
            continue;
        }
        let dir = songs_dir.join(&id);
        let is_song = dir.join("song.json").exists() || has_mix(&dir);
        if !is_song {
            if !guarded.contains(id.as_str()) && fs::remove_dir_all(&work).is_ok() {
                removed.push(id);
            }
            continue;
        }
        let mtime = learned_at_ms(songs_dir, &id, &work);
        let bytes = dir_bytes(&work);
        with_work.push(Item { id, mtime, bytes });
    }
    with_work.sort_by(|a, b| b.mtime.partial_cmp(&a.mtime).unwrap_or(std::cmp::Ordering::Equal));
    let mut kept_count: u32 = 0;
    let mut kept_bytes: u64 = 0;
    for item in with_work {
        if guarded.contains(item.id.as_str()) {
            kept_count += 1;
            kept_bytes = kept_bytes.saturating_add(item.bytes);
            continue;
        }
        let fits = kept_count < keep && (kept_count == 0 || kept_bytes.saturating_add(item.bytes) <= max_bytes);
        if fits {
            kept_count += 1;
            kept_bytes = kept_bytes.saturating_add(item.bytes);
            continue;
        }
        if fs::remove_dir_all(songs_dir.join(&item.id).join("work")).is_ok() {
            removed.push(item.id);
        }
    }
    removed
}

/// 同 slimOldSongs：最新 keep 首完整保留；更旧的成品歌删 work/，edit/ 只留 inst.mp3 + dry.flac（文件原样不转码）；
/// 顶层成品/歌词/封面/recipe 不动；protect 不动；半成品目录不参与。返回 {freedBytes, slimmed:[{id,freedBytes,removed}]}。
pub fn slim_old_songs(songs_dir: &Path, keep: u32, protect: &[String]) -> Value {
    let guarded: std::collections::HashSet<&str> = protect.iter().map(|s| s.as_str()).collect();
    let mut songs: Vec<(String, f64)> = Vec::new();
    for id in song_dir_names(songs_dir) {
        let dir = songs_dir.join(&id);
        let has_song = dir.join("song.json").exists();
        let has_mix = has_mix(&dir);
        if !has_song && !has_mix {
            continue;
        }
        let work = dir.join("work");
        songs.push((id.clone(), learned_at_ms(songs_dir, &id, &work)));
    }
    songs.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut freed_total: u64 = 0;
    let mut slimmed: Vec<Value> = Vec::new();
    let mut kept: u32 = 0;
    for (id, _) in songs {
        if guarded.contains(id.as_str()) {
            continue;
        }
        if kept < keep {
            kept += 1;
            continue;
        }
        let dir = songs_dir.join(&id);
        let mut removed: Vec<String> = Vec::new();
        let mut freed: u64 = 0;
        let edit = dir.join("edit");
        if edit.exists() {
            if let Ok(rd) = fs::read_dir(&edit) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    let is_file = e.file_type().map(|t| t.is_file()).unwrap_or(false);
                    if is_file && EDIT_KEEP_WHEN_SLIMMED.contains(&name.as_str()) {
                        continue;
                    }
                    let target = edit.join(&name);
                    let bytes = path_bytes(&target);
                    let ok = if target.is_dir() { fs::remove_dir_all(&target).is_ok() } else { fs::remove_file(&target).is_ok() };
                    if ok {
                        removed.push(format!("edit/{}", name));
                        freed += bytes;
                    }
                }
            }
        }
        let work = dir.join("work");
        if work.exists() {
            let bytes = dir_bytes(&work);
            if fs::remove_dir_all(&work).is_ok() {
                removed.push("work/".to_string());
                freed += bytes;
            }
        }
        if !removed.is_empty() {
            slimmed.push(json!({"id": id, "freedBytes": freed, "removed": removed}));
            freed_total += freed;
        }
    }
    json!({"freedBytes": freed_total, "slimmed": slimmed})
}

// ---------- prepare.py 行事件：进度与节点归因（同 learner.ts STEPS / stepProgress / applyJobEvent） ----------

pub const STEPS: [(&str, &str, f64); 14] = [
    ("download", "去 B 站取这首歌", 3.0),
    ("separate", "把人声和伴奏分开", 11.0),
    ("karaoke", "找出主唱", 21.0),
    ("duet", "按男女声拆开", 18.0),
    ("dereverb", "擦干净人声", 9.0),
    ("gate", "确认是一首歌", 1.0),
    ("pitch", "听准每个音", 20.0),
    ("key", "找适合她的调", 1.0),
    ("quality", "检查学得好不好", 1.0),
    ("convert", "换成她的声音", 9.0),
    ("duet2", "第二声部换声", 9.0),
    ("analyze", "找节拍", 1.0),
    ("mix", "混音", 4.0),
    ("lyrics", "对歌词（成品已出来）", 4.0),
];

fn total_weight() -> f64 {
    STEPS.iter().map(|s| s.2).sum()
}

/// 同 stepProgress(line)：把 prepare.py 的 {step,state} 行换成整体进度与下一步显示名；未知行 → None。
pub fn step_progress(step: &str, state: &str) -> Option<(f64, String)> {
    let total = total_weight();
    let at = STEPS.iter().position(|s| s.0 == step)?;
    if state.is_empty() {
        return None;
    }
    let passed: f64 = STEPS[..at].iter().map(|s| s.2).sum();
    let finished = matches!(state, "done" | "cached" | "skipped" | "report");
    let progress = (passed + if finished { STEPS[at].2 } else { STEPS[at].2 * 0.15 }) / total;
    let label = if finished {
        STEPS.get(at + 1).map(|s| s.1.to_string()).unwrap_or_else(|| "收尾".to_string())
    } else {
        STEPS[at].1.to_string()
    };
    Some((progress, label))
}

/// 取歌这一步按任务来源给文案：本地文件 / YouTube / B 站（默认）。
pub fn source_fetch_label(job: &Value) -> &'static str {
    let file = job.get("file").and_then(|v| v.as_str()).unwrap_or("");
    let yt = job.get("ytId").and_then(|v| v.as_str()).unwrap_or("");
    if !file.is_empty() {
        "读取本地音源"
    } else if !yt.is_empty() {
        "去 YouTube 取这首歌"
    } else {
        "去 B 站取这首歌"
    }
}

/// 同 step_progress；但取歌那一步（download）还没完成时按任务来源显示（本地 / YouTube / B 站），不再一律「去 B 站取这首歌」。
pub fn step_progress_for(job: &Value, step: &str, state: &str) -> Option<(f64, String)> {
    let (p, mut label) = step_progress(step, state)?;
    if step == "download" && label == STEPS[0].1 {
        label = source_fetch_label(job).to_string();
    }
    Some((p, label))
}

fn js_string(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| match x {
                Value::Null => String::new(),
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => "[object Object]".to_string(),
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(_) => "[object Object]".to_string(),
    }
}

fn slice300(s: &str) -> String {
    s.chars().take(300).collect()
}

/// 同 applyJobEvent(nodes, line)：返回 Some(新节点表) 表示有变化；None 表示原样（调用方不用 patch）。
pub fn apply_job_event(nodes: Option<&Vec<Value>>, line: &Value) -> Option<Vec<Value>> {
    let step = line.get("step").and_then(|v| v.as_str()).unwrap_or("");
    let state = line.get("state").and_then(|v| v.as_str()).unwrap_or("");
    if step == "chain" && state == "start" {
        if let Some(steps) = line.get("steps").and_then(|v| v.as_array()) {
            let ids: Vec<String> = steps.iter().filter_map(|x| x.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string()).collect();
            if !ids.is_empty() {
                return Some(ids.iter().map(|id| json!({"id": id, "state": "waiting"})).collect());
            }
        }
    }
    let Some(nodes) = nodes else { return None };
    if step.is_empty() || state.is_empty() {
        return None;
    }
    if matches!(state, "start" | "done" | "cached" | "skipped" | "failed") && nodes.iter().any(|n| n.get("id").and_then(|v| v.as_str()) == Some(step)) {
        let mut out: Vec<Value> = Vec::with_capacity(nodes.len());
        for n in nodes {
            if n.get("id").and_then(|v| v.as_str()) != Some(step) {
                out.push(n.clone());
                continue;
            }
            let Some(obj) = n.as_object() else {
                out.push(n.clone());
                continue;
            };
            let mut m = obj.clone();
            match state {
                "start" => {
                    m.remove("sec");
                    m.remove("reason");
                    m.insert("state".into(), json!("running"));
                }
                "failed" => {
                    m.insert("state".into(), json!("failed"));
                    m.insert("reason".into(), json!(slice300(&js_string(line.get("reason")))));
                }
                other => {
                    m.insert("state".into(), json!(other));
                    if let Some(sec) = line.get("sec").filter(|v| v.is_number()) {
                        m.insert("sec".into(), sec.clone());
                    }
                }
            }
            out.push(Value::Object(m));
        }
        return Some(out);
    }
    if step == "error" && state == "failed" {
        let reason = slice300(&js_string(line.get("reason")));
        // /stage\s+(\w+)\s+失败/
        let stage = regex_stage(&reason);
        let target: Option<String> = match stage {
            Some(ref s) if nodes.iter().any(|n| n.get("id").and_then(|v| v.as_str()) == Some(s.as_str())) => Some(s.clone()),
            _ => nodes.iter().find(|n| n.get("state").and_then(|v| v.as_str()) == Some("running")).and_then(|n| n.get("id").and_then(|v| v.as_str()).map(|s| s.to_string())),
        };
        let Some(target) = target else { return None };
        let mut out: Vec<Value> = Vec::with_capacity(nodes.len());
        for n in nodes {
            if n.get("id").and_then(|v| v.as_str()) != Some(target.as_str()) {
                out.push(n.clone());
                continue;
            }
            let mut m = n.as_object().cloned().unwrap_or_default();
            m.insert("state".into(), json!("failed"));
            let existing = m.get("reason").and_then(|v| v.as_str()).unwrap_or("");
            if existing.is_empty() {
                m.insert("reason".into(), json!(reason));
            }
            out.push(Value::Object(m));
        }
        return Some(out);
    }
    None
}

/// 2026-12-31：对唱检测结果（stream 事件 step=duet,state=report）。返回去掉 step/state 的负载，
/// 写进 job.duet 供主页灵动岛气泡提示「识别到双人合唱」；没有 report 事件返回 None。
pub fn duet_report(line: &Value) -> Option<Value> {
    let step = line.get("step").and_then(|v| v.as_str()).unwrap_or("");
    let state = line.get("state").and_then(|v| v.as_str()).unwrap_or("");
    if step != "duet" || state != "report" {
        return None;
    }
    let obj = line.as_object()?;
    let mut m = serde_json::Map::new();
    for (k, v) in obj {
        if k != "step" && k != "state" {
            m.insert(k.clone(), v.clone());
        }
    }
    Some(Value::Object(m))
}

fn regex_stage(reason: &str) -> Option<String> {
    let bytes = reason.as_bytes();
    let mut i = 0usize;
    while i + 5 <= bytes.len() {
        if &bytes[i..i + 5] == b"stage" {
            let mut j = i + 5;
            let ws_start = j;
            while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t' || bytes[j] == b'\n' || bytes[j] == b'\r' || bytes[j] == 0x0c) {
                j += 1;
            }
            if j > ws_start {
                let w_start = j;
                while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                    j += 1;
                }
                if j > w_start {
                    let word = reason[w_start..j].to_string();
                    let ws2 = j;
                    while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t' || bytes[j] == b'\n' || bytes[j] == b'\r' || bytes[j] == 0x0c) {
                        j += 1;
                    }
                    if j > ws2 && reason[j..].starts_with("失败") {
                        return Some(word);
                    }
                }
            }
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::FileTimes;
    use std::time::{Duration, SystemTime};

    fn tmp_root(tag: &str) -> std::path::PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("xm-rust-learner-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn set_mtime(p: &Path, secs: u64) {
        let f = fs::OpenOptions::new().write(true).open(p).unwrap();
        let t = UNIX_EPOCH + Duration::from_millis(secs * 1000);
        f.set_times(FileTimes::new().set_modified(t)).unwrap();
    }

    fn full_song(root: &Path, id: &str, mix_sec: u64) -> std::path::PathBuf {
        let dir = root.join(id);
        fs::create_dir_all(dir.join("work")).unwrap();
        fs::create_dir_all(dir.join("edit")).unwrap();
        fs::write(dir.join("song.json"), r#"{"title":"x"}"#).unwrap();
        fs::write(dir.join("recipe.json"), "{}").unwrap();
        fs::write(dir.join("workflow-run.json"), "{}").unwrap();
        fs::write(dir.join("cover.online.jpg"), "c").unwrap();
        fs::write(dir.join("mix.flac"), "m").unwrap();
        fs::write(dir.join("work").join("mix.wav"), "w").unwrap();
        for f in ["inst.mp3", "dry.flac", "orig.mp3", "vocals.mp3", "plan.npy", "edit.json", "spec-v3-vocals.png"] {
            fs::write(dir.join("edit").join(f), f).unwrap();
        }
        set_mtime(&dir.join("mix.flac"), mix_sec);
        // 补歌词会让 song.json 的 mtime 变新：排序必须按成品 mix.* 的学成时间，不能因此把旧歌当最新
        set_mtime(&dir.join("song.json"), mix_sec + 100000);
        dir
    }

    #[test]
    fn work_cache_keep_is_three() {
        assert_eq!(WORK_CACHE_KEEP, 3);
        assert_eq!(EDIT_KEEP_WHEN_SLIMMED, ["inst.mp3", "dry.flac"]);
    }

    #[test]
    fn slim_old_songs_keeps_newest_full_and_trims_old_keep_two_files() {
        let root = tmp_root("slim-main");
        full_song(&root, "oldest", 1000);
        full_song(&root, "older", 1500);
        full_song(&root, "mid", 2000);
        full_song(&root, "newest", 3000);
        let mut removed = prune_work_cache(&root, WORK_CACHE_KEEP, &[], WORK_CACHE_MAX_BYTES);
        removed.sort();
        // 默认留最近 3 首：4 首里只有最旧的被清 work（上限 5GB 对这几个小样本不触发）
        assert_eq!(removed, vec!["oldest".to_string()]);
        let res = slim_old_songs(&root, WORK_CACHE_KEEP, &[]);
        let mut ids: Vec<String> = res["slimmed"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_string()).collect();
        ids.sort();
        assert_eq!(ids, vec!["oldest".to_string()]);
        assert!(res["freedBytes"].as_u64().unwrap() > 0);
        for id in ["oldest"] {
            assert!(!root.join(id).join("work").exists());
            assert!(root.join(id).join("edit").join("inst.mp3").exists());
            assert!(root.join(id).join("edit").join("dry.flac").exists());
            for f in ["orig.mp3", "vocals.mp3", "plan.npy", "edit.json", "spec-v3-vocals.png"] {
                assert!(!root.join(id).join("edit").join(f).exists(), "{} {f} should be removed", id);
            }
            for f in ["mix.flac", "song.json", "recipe.json", "workflow-run.json", "cover.online.jpg"] {
                assert!(root.join(id).join(f).exists(), "{} {f} should stay", id);
            }
        }
        for id in ["older", "mid", "newest"] {
            assert!(root.join(id).join("work").join("mix.wav").exists(), "{id} should keep full work");
            assert!(root.join(id).join("edit").join("orig.mp3").exists(), "{id} should keep full edit");
            assert!(root.join(id).join("edit").join("edit.json").exists(), "{id} should keep edit.json");
        }
        // 第二次整理无事可做
        let again = slim_old_songs(&root, WORK_CACHE_KEEP, &[]);
        assert!(again["slimmed"].as_array().unwrap().is_empty());
        assert_eq!(again["freedBytes"].as_u64().unwrap(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn slim_old_songs_respects_protect_and_ignores_partial_dirs() {
        let root = tmp_root("slim-protect");
        full_song(&root, "a", 1000);
        full_song(&root, "b", 2000);
        full_song(&root, "c", 3000);
        fs::create_dir_all(root.join(".relearn-x").join("work")).unwrap();
        fs::create_dir_all(root.join("half").join("work")).unwrap();
        fs::write(root.join("half").join("work").join("x.wav"), "x").unwrap();
        let protect = vec!["a".to_string()];
        let res = slim_old_songs(&root, 1, &protect);
        let ids: Vec<&str> = res["slimmed"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
        assert_eq!(ids, vec!["b"]);
        assert!(root.join("a").join("work").exists());
        assert!(root.join("a").join("edit").join("orig.mp3").exists());
        assert!(root.join(".relearn-x").join("work").exists());
        assert!(root.join("half").join("work").join("x.wav").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prune_work_cache_partial_work_directly_cleared_without_taking_slot() {
        let root = tmp_root("prune-half");
        full_song(&root, "newest", 3000);
        fs::create_dir_all(root.join("half-cancel").join("work")).unwrap();
        fs::write(root.join("half-cancel").join("work").join("a.wav"), "a").unwrap();
        assert_eq!(prune_work_cache(&root, 1, &[], WORK_CACHE_MAX_BYTES), vec!["half-cancel".to_string()]);
        assert!(root.join("newest").join("work").join("mix.wav").exists());
        assert!(!root.join("half-cancel").join("work").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prune_work_cache_keeps_protected_and_respects_byte_cap_for_older() {
        let root = tmp_root("prune-cap");
        full_song(&root, "old", 1000);
        full_song(&root, "new", 2000);
        // 最新被保护：占一个名额；old 因 keep=2 但超 maxBytes=1 且 keptCount!=0 被删
        let protect = vec!["new".to_string()];
        let removed = prune_work_cache(&root, 2, &protect, 1);
        assert_eq!(removed, vec!["old".to_string()]);
        assert!(root.join("new").join("work").exists());
        // protect 生效时即使 keep=0 也不删
        let r2 = prune_work_cache(&root, 0, &protect, 1);
        assert!(r2.is_empty());
        assert!(root.join("new").join("work").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn fetch_step_label_follows_job_source() {
        let local = json!({"id":"t","file":"D:/music/a.flac"});
        let yt = json!({"id":"t","ytId":"dQw4w9WgXcQ"});
        let bili = json!({"id":"t","bvid":"BV1xx"});
        assert_eq!(source_fetch_label(&local), "读取本地音源");
        assert_eq!(source_fetch_label(&yt), "去 YouTube 取这首歌");
        assert_eq!(source_fetch_label(&bili), "去 B 站取这首歌");
        assert_eq!(step_progress_for(&local, "download", "running").unwrap().1, "读取本地音源");
        let (p, l) = step_progress_for(&local, "download", "running").unwrap();
        assert!((p - 0.45 / 112.0).abs() < 1e-12, "p={p}");
        assert_eq!(step_progress_for(&yt, "download", "running").unwrap().1, "去 YouTube 取这首歌");
        assert_eq!(step_progress_for(&bili, "download", "running").unwrap().1, "去 B 站取这首歌");
        // 取完歌进入分离：来源不同也回到同一个下一步文案
        assert_eq!(step_progress_for(&local, "download", "done").unwrap().1, "把人声和伴奏分开");
        assert_eq!(step_progress_for(&yt, "separate", "running").unwrap().1, "把人声和伴奏分开");
        assert!(step_progress_for(&local, "unknown", "done").is_none());
        let _ = l;
    }

    #[test]
    fn step_progress_weights_and_labels() {
        // 权重合计 112（加了 duet 18 + duet2 9）：download running = 3*0.15/112；label download
        let (p, l) = step_progress("download", "running").unwrap();
        assert!((p - 0.45 / 112.0).abs() < 1e-12, "p={p}");
        assert_eq!(l, "去 B 站取这首歌");
        // download done: 3/112 → label separate
        let (p, l) = step_progress("download", "done").unwrap();
        assert!((p - 3.0 / 112.0).abs() < 1e-12);
        assert_eq!(l, "把人声和伴奏分开");
        // mix done: passed=104 + weight 4 = 108 → 108/112，label lyrics（runPrepare 另有 mix done → 0.99 的专门 patch）
        let (p, l) = step_progress("mix", "done").unwrap();
        assert_eq!(l, "对歌词（成品已出来）");
        assert!((p - 108.0 / 112.0).abs() < 1e-12, "p={p}");
        // lyrics done → 收尾, progress 1
        let (p, l) = step_progress("lyrics", "report").unwrap();
        assert_eq!(p, 1.0);
        assert_eq!(l, "收尾");
        assert!(step_progress("unknown", "done").is_none());
        assert!(step_progress("mix", "").is_none());
    }

    #[test]
    fn apply_job_event_chain_nodes_and_failure_attribution() {
        let line = json!({"step":"chain","state":"start","steps":["load","separate","convert","mix"]});
        let nodes = apply_job_event(None, &line).unwrap();
        assert_eq!(nodes.len(), 4);
        assert!(nodes.iter().all(|n| n["state"] == "waiting"));
        // start → running
        let n = apply_job_event(Some(&nodes), &json!({"step":"load","state":"start"})).unwrap();
        assert_eq!(n[0]["state"], "running");
        // done with sec
        let n = apply_job_event(Some(&n), &json!({"step":"load","state":"done","sec":1.5})).unwrap();
        assert_eq!(n[0]["state"], "done");
        assert_eq!(n[0]["sec"], 1.5);
        // error failed without stage → attribute to running node
        let n = apply_job_event(Some(&n), &json!({"step":"separate","state":"start"})).unwrap();
        let n = apply_job_event(Some(&n), &json!({"step":"error","state":"failed","reason":"boom"})).unwrap();
        assert_eq!(n[1]["state"], "failed");
        assert_eq!(n[1]["reason"], "boom");
        // stage in text wins
        let n = apply_job_event(Some(&n), &json!({"step":"error","state":"failed","reason":"stage convert 失败: oom"})).unwrap();
        assert_eq!(n[2]["state"], "failed");
        assert_eq!(n[2]["reason"], "stage convert 失败: oom");
        // unknown line → no change
        assert!(apply_job_event(Some(&n), &json!({"step":"log","state":"info"})).is_none());
        // failed node event truncates reason to 300 chars
        let long = "x".repeat(400);
        let n2 = apply_job_event(Some(&n), &json!({"step":"mix","state":"failed","reason":long})).unwrap();
        assert_eq!(n2[3]["reason"].as_str().unwrap().len(), 300);
    }

    #[test]
    fn duet_report_payload_is_extracted_for_island_hint() {
        let ev = json!({"step":"duet","state":"report","mode":"auto","enabled":true,
            "target":"female","shareMale":0.3,"shareFemale":0.7,"reason":null});
        let d = duet_report(&ev).unwrap();
        assert_eq!(d["enabled"], true);
        assert_eq!(d["mode"], "auto");
        assert_eq!(d["target"], "female");
        assert!(d.get("step").is_none() && d.get("state").is_none());
        // 非对唱报告也能取出（气泡只在 enabled=true 时弹）
        let solo = json!({"step":"duet","state":"report","mode":"auto","enabled":false,"reason":"female-range-too-low"});
        assert_eq!(duet_report(&solo).unwrap()["enabled"], false);
        // 其它事件不产生 duet 字段
        assert!(duet_report(&json!({"step":"duet","state":"start"})).is_none());
        assert!(duet_report(&json!({"step":"mix","state":"done","sec":1.0})).is_none());
    }
}
