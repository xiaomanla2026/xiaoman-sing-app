//! 2026-12-22 Phase 3 · Batch 5b-4：Rust Learner 状态机核心（jobs 列表 / jobs.json 持久化语义 / 入队 learn / 取消 / 删除 / 重跑任务生成 / 播放器命令），暂未接路由。
//!
//! 对照 learner.ts：
//!   - 构造时读 stateFile：state==='running' → failed + label「上次没跑完」+ reason「上次学歌被中断（重启或崩溃），没有自动续跑；点「重学」再来一次」；不自动续跑 running；
//!   - learn()：page=max(1,floor(page??1))；本地 file 去首尾引号、id=local-<slug>（basename 去扩展名，[^\w\u4e00-\u9fa5-]+ → '-'，前 48 字符，空则「本地歌曲」），同名不同来源加 -<sha1(abs.toLowerCase()) 前 8 位>；
//!     active(queued/running) 已存在同 id → 只更新 autoplay/session 并返回它；否则移除同 id 旧记录、生成 Job（cleanTitle 标题截 60 / 空回退 slug 或 bvid、artist 截 40、autoplay 缺省 true、session/relearn 可选、queuedAt），
//!     已完成/失败超过 KEEP_FINISHED=30 丢弃最早的；返回 job（save/next 由调用方）；
//!   - rerun()：校验 id/step、song.json、work/、recipe.json、（edit/orig.mp3 或 work/mix.wav）存在、同 id 不在排队/运行；沿用 prev 的 bvid/page/ytId/file 与 song.json 的 title/artist；job {rerun:{songId,step}} label=排队重跑「step」autoplay=false；
//!   - cancel()：queued 直接删；running → patch reason「取消了」并让调用方 stopRunning；其余（done/failed）删除；返回是否找到；
//!   - remove()：running/queued 不能删返回 false；其余删除；
//!   - patch()：progress 数字时只增不减（Math.max）；Object.assign 合并；
//!   - player 命令：允许动作 play/pause/resume/stop/next/prev/seek/volume；{id 从 1 递增,type,...(song?songId),...(number value?value)}；最多留最近 20 条；GET jobs?after=N 只回 id>N。

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::learner::KEEP_FINISHED;

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// 同 constructor 读 jobs.json：坏文件/不存在 → 空；running 改成 failed 并带「上次没跑完」文案。
pub fn load_jobs(state_file: &Path) -> Vec<Value> {
    let Ok(s) = fs::read_to_string(state_file) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')) else { return Vec::new() };
    let Some(arr) = v.as_array() else { return Vec::new() };
    arr.iter()
        .filter(|j| j.is_object())
        .map(|j| {
            if j.get("state").and_then(|x| x.as_str()) == Some("running") {
                let mut m = j.as_object().cloned().unwrap_or_default();
                m.insert("state".into(), json!("failed"));
                m.insert("label".into(), json!("上次没跑完"));
                m.insert("reason".into(), json!("上次学歌被中断（重启或崩溃），没有自动续跑；点「重学」再来一次"));
                Value::Object(m)
            } else {
                j.clone()
            }
        })
        .collect()
}

/// 写 jobs.json（原子：先写 .tmp 再 rename，避免写一半）；失败吞掉（同 TS save）。
pub fn save_jobs(state_file: &Path, jobs: &[Value]) -> bool {
    let Ok(text) = serde_json::to_string_pretty(&Value::Array(jobs.to_vec())) else { return false };
    if let Some(parent) = state_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = state_file.with_extension("json.tmp");
    if fs::write(&tmp, text).is_err() {
        return false;
    }
    fs::rename(&tmp, state_file).is_ok()
}

/// 同 Learner.patch：progress 只增不减；其余键直接覆盖。
pub fn patch_job(job: &mut Value, p: &Map<String, Value>) -> Value {
    let old_progress = job.get("progress").and_then(|x| x.as_f64());
    let mut next = p.clone();
    if let (Some(old), Some(new)) = (old_progress, p.get("progress").and_then(|x| x.as_f64())) {
        next.insert("progress".into(), json!(old.max(new)));
    }
    if let (Some(o), Some(n)) = (job.as_object_mut(), Some(next)) {
        for (k, v) in n {
            o.insert(k, v);
        }
    }
    job.clone()
}

// ---------- SHA-1（用于本地同名不同路径的 id 短哈希，同 Node createHash('sha1')） ----------

pub fn sha1_hex(data: &[u8]) -> String {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let ml = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&ml.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    h.iter().map(|x| format!("{:08x}", x)).collect()
}

/// 同 library.ts cleanTitle：去掉开头曲目编号（1–3 位数字 + ./-_/、/:：/空白 + 非空标题）。
pub fn clean_title(raw: &str) -> String {
    let t = raw.trim();
    let chars: Vec<char> = t.chars().collect();
    let mut nd = 0usize;
    while nd < chars.len() && nd < 3 && chars[nd].is_ascii_digit() {
        nd += 1;
    }
    if nd > 0 && nd < chars.len() {
        let mut i = nd;
        let mut sep = false;
        if "._-、:：".contains(chars[i]) {
            sep = true;
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
        } else if chars[i].is_whitespace() {
            sep = true;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
        }
        if sep && i < chars.len() && !chars[i].is_whitespace() {
            return chars[i..].iter().collect::<String>().trim().to_string();
        }
    }
    t.to_string()
}

fn trim_quotes(s: &str) -> String {
    const Q: [char; 7] = ['"', '\'', '“', '”', '‘', '’', '"'];
    s.trim_matches(|c| Q.contains(&c)).trim().to_string()
}

/// 同 learn() 的 slug：basename 去扩展名 → 非 [\w\u4e00-\u9fa5-] 连续段换成 '-' → 前 48 字符（空则「本地歌曲」）。
pub fn slug_of_file(file: &str) -> String {
    let base = file.rsplit(|c| c == '/' || c == '\\').next().unwrap_or(file);
    let stem = match base.rfind('.') {
        Some(i) if i > 0 => &base[..i],
        _ => base,
    };
    let mut out = String::new();
    let mut in_sep = false;
    for c in stem.chars() {
        let keep = c.is_ascii_alphanumeric() || c == '_' || c == '-' || ('\u{4e00}'..='\u{9fa5}').contains(&c);
        if keep {
            out.push(c);
            in_sep = false;
        } else if !in_sep {
            out.push('-');
            in_sep = true;
        }
    }
    let out: String = out.chars().take(48).collect();
    if out.is_empty() { "本地歌曲".to_string() } else { out }
}

fn resolve_abs(p: &str) -> PathBuf {
    let pb = PathBuf::from(p);
    if pb.is_absolute() {
        pb
    } else {
        std::env::current_dir().unwrap_or_default().join(pb)
    }
}

/// 2026-12-24：点歌来源（QQ 群/私聊等）。只收白名单里的短字符串，原样写进 job.origin，
/// 桌面主页据此提示「哪个群递交的、要翻唱哪首歌」；普通学歌没有这个字段。
fn origin_of(req: &Value) -> Option<Value> {
    let o = req.get("origin")?.as_object()?;
    let mut out = Map::new();
    for (key, max_chars) in [("via", 16usize), ("groupId", 24), ("groupName", 80), ("userId", 24), ("nick", 80)] {
        if let Some(s) = o.get(key).and_then(|v| v.as_str()) {
            let t: String = s.trim().chars().take(max_chars).collect();
            if !t.is_empty() {
                out.insert(key.to_string(), json!(t));
            }
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}

/// 同 learn()：入队一个任务（不 save/不触发 next，由调用方做）。返回 (job, reused_active)。
pub fn enqueue_learn(jobs: &mut Vec<Value>, req: &Value, songs_dir: &Path, now: i64) -> Value {
    let page_raw = req.get("page").and_then(|v| v.as_f64()).unwrap_or(1.0);
    let page = page_raw.floor().max(1.0) as i64;
    let file = req.get("file").and_then(|v| v.as_str()).map(|s| trim_quotes(&s.trim().to_string())).unwrap_or_default();
    let bvid = req.get("bvid").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let yt_id = req.get("ytId").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let slug = if file.is_empty() { String::new() } else { slug_of_file(&file) };
    let mut id = if !file.is_empty() { format!("local-{}", slug) } else { format!("{}-p{}", bvid, page) };
    if !file.is_empty() {
        let abs = resolve_abs(&file);
        let existing_src = fs::read_to_string(songs_dir.join(&id).join("song.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
            .and_then(|v| v.get("source").and_then(|x| x.as_str()).map(|s| s.to_string()))
            .unwrap_or_default();
        let clash = jobs.iter().any(|j| {
            j.get("id").and_then(|v| v.as_str()) == Some(id.as_str())
                && j.get("file").and_then(|v| v.as_str()).map(|f| resolve_abs(f) != abs).unwrap_or(false)
        }) || (!existing_src.is_empty() && resolve_abs(&existing_src) != abs);
        if clash {
            let low = crate::studio::norm_path(&abs).to_lowercase();
            let h = sha1_hex(low.as_bytes());
            id = format!("local-{}-{}", slug, &h[..8]);
        }
    }
    let active_pos = jobs.iter().position(|j| {
        j.get("id").and_then(|v| v.as_str()) == Some(id.as_str())
            && matches!(j.get("state").and_then(|v| v.as_str()), Some("queued") | Some("running"))
    });
    if let Some(pos) = active_pos {
        let autoplay = req.get("autoplay").and_then(|v| v.as_bool()).unwrap_or(true);
        let session = req.get("session").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
        if let Some(o) = jobs[pos].as_object_mut() {
            if req.get("autoplay").and_then(|v| v.as_bool()) == Some(true) || autoplay {
                if req.get("autoplay").and_then(|v| v.as_bool()).is_some() {
                    o.insert("autoplay".into(), json!(true));
                }
            }
            if let Some(sess) = session {
                o.insert("session".into(), json!(sess));
            }
            if let Some(origin) = origin_of(req) {
                o.insert("origin".into(), origin);
            }
        }
        return jobs[pos].clone();
    }
    jobs.retain(|j| j.get("id").and_then(|v| v.as_str()) != Some(id.as_str()));
    let raw_title = req.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let cleaned = clean_title(raw_title.trim());
    let title: String = if cleaned.is_empty() {
        if !file.is_empty() { slug.clone() } else { bvid.clone() }
    } else {
        cleaned.chars().take(60).collect()
    };
    let artist: String = req.get("artist").and_then(|v| v.as_str()).unwrap_or("").trim().chars().take(40).collect();
    let autoplay = req.get("autoplay").and_then(|v| v.as_bool()).unwrap_or(true);
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    m.insert("bvid".into(), json!(bvid));
    m.insert("page".into(), json!(page));
    if !file.is_empty() {
        m.insert("file".into(), json!(file));
    }
    if let Some(y) = &yt_id {
        m.insert("ytId".into(), json!(y));
    }
    m.insert("title".into(), json!(title));
    m.insert("artist".into(), json!(artist));
    m.insert("who".into(), json!(""));
    m.insert("cover".into(), json!(""));
    if let Some(origin) = origin_of(req) {
        m.insert("origin".into(), origin);
    }
    m.insert("state".into(), json!("queued"));
    m.insert("label".into(), json!("排队中"));
    m.insert("progress".into(), json!(0));
    m.insert("autoplay".into(), json!(autoplay));
    if let Some(s) = req.get("session").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        m.insert("session".into(), json!(s));
    }
    if req.get("relearn").map(|v| v == &Value::Bool(true)).unwrap_or(false) {
        m.insert("relearn".into(), json!(true));
    }
    m.insert("queuedAt".into(), json!(now));
    let job = Value::Object(m);
    jobs.push(job.clone());
    let finished_count = jobs.iter().filter(|j| matches!(j.get("state").and_then(|v| v.as_str()), Some("done") | Some("failed"))).count();
    if finished_count > KEEP_FINISHED {
        let drop_n = finished_count - KEEP_FINISHED;
        let mut dropped = 0usize;
        let mut kept = Vec::with_capacity(jobs.len());
        for j in jobs.drain(..) {
            let is_fin = matches!(j.get("state").and_then(|v| v.as_str()), Some("done") | Some("failed"));
            if is_fin && dropped < drop_n {
                dropped += 1;
                continue;
            }
            kept.push(j);
        }
        *jobs = kept;
    }
    job
}

/// 同 rerun(songId, step)：校验并生成重跑任务（入队、移除旧同 id 记录；不 save/不 next）。
pub fn enqueue_rerun(jobs: &mut Vec<Value>, songs_dir: &Path, song_id: &str, step: &str, now: i64) -> Result<Value, String> {
    let id = song_id.trim();
    let sid = step.trim();
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("歌曲 id 不合法".to_string());
    }
    if sid.is_empty() {
        return Err("要指定重跑哪个节点".to_string());
    }
    let dir = songs_dir.join(id);
    if !dir.join("song.json").exists() {
        return Err("这首歌不存在或还没学完，不能重跑节点".to_string());
    }
    if !dir.join("work").exists() {
        return Err("这首歌没有保留分步缓存（以前学的歌、或缓存已清理），不能单独重跑节点；整首重学一次就会保留缓存".to_string());
    }
    if !dir.join("recipe.json").exists() {
        return Err("这首歌缺少当时的配方文件，不能重跑节点".to_string());
    }
    if !dir.join("edit").join("orig.mp3").exists() && !dir.join("work").join("mix.wav").exists() {
        return Err("这首歌缺少可用的原始音频，不能重跑节点".to_string());
    }
    let busy = jobs.iter().any(|j| {
        j.get("id").and_then(|v| v.as_str()) == Some(id) && matches!(j.get("state").and_then(|v| v.as_str()), Some("queued") | Some("running"))
    });
    if busy {
        return Err("这首歌已经在学歌/重跑队列里了，等它跑完再试".to_string());
    }
    let song: Value = fs::read_to_string(dir.join("song.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(json!({}));
    let prev = jobs.iter().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)).cloned();
    jobs.retain(|j| j.get("id").and_then(|v| v.as_str()) != Some(id));
    let str_or = |v: Option<&Value>, d: &str| v.map(|x| match x {
        Value::String(s) => s.clone(),
        Value::Null => d.to_string(),
        other => other.to_string(),
    }).unwrap_or_else(|| d.to_string());
    let bvid = prev.as_ref().and_then(|p| p.get("bvid")).and_then(|v| v.as_str()).map(|s| s.to_string())
        .unwrap_or_else(|| song.get("bvid").and_then(|v| v.as_str()).unwrap_or("").to_string());
    let page = prev.as_ref().and_then(|p| p.get("page")).cloned().unwrap_or(json!(1));
    let title = str_or(song.get("title"), id);
    let artist = str_or(song.get("artist"), "");
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    m.insert("bvid".into(), json!(bvid));
    m.insert("page".into(), page);
    if let Some(y) = prev.as_ref().and_then(|p| p.get("ytId")).and_then(|v| v.as_str()) {
        m.insert("ytId".into(), json!(y));
    }
    if let Some(f) = prev.as_ref().and_then(|p| p.get("file")).and_then(|v| v.as_str()) {
        m.insert("file".into(), json!(f));
    }
    m.insert("title".into(), json!(title));
    m.insert("artist".into(), json!(artist));
    m.insert("who".into(), json!(""));
    m.insert("cover".into(), json!(""));
    m.insert("state".into(), json!("queued"));
    m.insert("label".into(), json!(format!("排队重跑「{}」", sid)));
    m.insert("progress".into(), json!(0));
    m.insert("autoplay".into(), json!(false));
    m.insert("queuedAt".into(), json!(now));
    m.insert("rerun".into(), json!({"songId": id, "step": sid}));
    let job = Value::Object(m);
    jobs.push(job.clone());
    Ok(job)
}

#[derive(Debug, PartialEq, Eq)]
pub enum CancelOutcome {
    NotFound,
    Removed,
    StopRunning,
}

/// 同 cancel(id)：queued/完成/失败直接删；running 只 patch reason「取消了」并返回 StopRunning（调用方杀当前子进程）。
pub fn cancel_job(jobs: &mut Vec<Value>, id: &str) -> CancelOutcome {
    let Some(pos) = jobs.iter().position(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)) else { return CancelOutcome::NotFound };
    match jobs[pos].get("state").and_then(|v| v.as_str()) {
        Some("queued") => {
            jobs.remove(pos);
            CancelOutcome::Removed
        }
        Some("running") => {
            let mut p = Map::new();
            p.insert("reason".into(), json!("取消了"));
            patch_job(&mut jobs[pos], &p);
            CancelOutcome::StopRunning
        }
        _ => {
            jobs.remove(pos);
            CancelOutcome::Removed
        }
    }
}

/// 同 remove(id)：running/queued 不能删；其余删掉返回 true。
pub fn remove_job(jobs: &mut Vec<Value>, id: &str) -> bool {
    let Some(pos) = jobs.iter().position(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)) else { return false };
    if matches!(jobs[pos].get("state").and_then(|v| v.as_str()), Some("running") | Some("queued")) {
        return false;
    }
    jobs.remove(pos);
    true
}

/// 同 runtime.pushCommand：校验动作；id 从 1 递增；只留最近 20 条。
pub fn push_command(commands: &mut Vec<Value>, next_id: &mut u64, body: &Value) -> Result<(), String> {
    let action = body.get("action").and_then(|v| v.as_str()).unwrap_or("").trim();
    if !["play", "pause", "resume", "stop", "next", "prev", "seek", "volume", "edited"].contains(&action) {
        return Err("不认识这个动作".to_string());
    }
    let mut m = Map::new();
    m.insert("id".into(), json!(*next_id));
    *next_id += 1;
    m.insert("type".into(), json!(action));
    if let Some(song) = body.get("song").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        m.insert("songId".into(), json!(song));
    }
    if let Some(val) = body.get("value").filter(|v| v.is_number()) {
        m.insert("value".into(), val.clone());
    }
    // 2026-12-23 Batch 34：引擎推送的本地操作（如某窗口点了停止/开始放歌时广播 stop）带 origin=窗口实例 id，
    // /jobs 用 origin= 参数过滤：自己发的 stop 不要再发回给自己；同一台机器上另一个 origin（桌面版窗口 / DSH 页面）会收到并停掉。
    if let Some(origin) = body.get("origin").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        m.insert("origin".into(), json!(origin));
    }
    commands.push(Value::Object(m));
    if commands.len() > 20 {
        let drop_n = commands.len() - 20;
        commands.drain(0..drop_n);
    }
    Ok(())
}

/// GET jobs?after=N：只回 id > after 的命令。
pub fn commands_after(commands: &[Value], after: f64) -> Vec<Value> {
    commands.iter().filter(|c| c.get("id").and_then(|v| v.as_f64()).unwrap_or(0.0) > after).cloned().collect()
}

/// 正在学/排队的任务 id（cache-clear / cache-tidy 的 protect：jobs state running|queued 的 id）。
pub fn active_job_ids(jobs: &[Value]) -> Vec<String> {
    jobs.iter().filter(|j| matches!(j.get("state").and_then(|v| v.as_str()), Some("running") | Some("queued"))).filter_map(|j| j.get("id").and_then(|v| v.as_str()).map(|s| s.to_string())).collect()
}

/// 排队/正在重跑的歌 id（pruneWorkCache / slimOldSongs 的 protect：j.rerun && queued|running → songId）。
pub fn rerun_protected_ids(jobs: &[Value]) -> Vec<String> {
    jobs.iter()
        .filter(|j| j.get("rerun").map(|r| !r.is_null()).unwrap_or(false) && matches!(j.get("state").and_then(|v| v.as_str()), Some("running") | Some("queued")))
        .filter_map(|j| j.pointer("/rerun/songId").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(tag: &str) -> PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("xm-rust-state-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn sha1_and_slug_match_node_style() {
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(sha1_hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(sha1_hex(b"hello"), "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d");
        // 同 TS：允许字符里的 '-' 不会被替换，所以 " - "（空格-空格）三段分别是 '-' + '-' + '-' = '---'；不允许字符的连续段合成一个 '-'
        assert_eq!(slug_of_file("F:/a/b/张靓颖 - 我们说好的.flac"), "张靓颖---我们说好的");
        assert_eq!(slug_of_file("song (live)!!.mp3"), "song-live-");
        assert_eq!(slug_of_file("F:/x/....mp3"), "-");
        assert_eq!(clean_title("01. 爱就爱"), "爱就爱");
        assert_eq!(clean_title("12、测试"), "测试");
        assert_eq!(clean_title("2026 新年"), "2026 新年");
        assert_eq!(clean_title("测试短歌30秒"), "测试短歌30秒");
    }

    #[test]
    fn load_jobs_maps_running_to_failed_without_requeue() {
        let dir = tmp("load");
        let f = dir.join("jobs.json");
        fs::write(&f, r#"[{"id":"a","state":"running","label":"x"},{"id":"b","state":"queued"},{"id":"c","state":"done"}]"#).unwrap();
        let jobs = load_jobs(&f);
        assert_eq!(jobs[0]["state"], "failed");
        assert_eq!(jobs[0]["label"], "上次没跑完");
        assert_eq!(jobs[1]["state"], "queued");
        assert_eq!(jobs[2]["state"], "done");
        // 保存后重新读回一致
        assert!(save_jobs(&f, &jobs));
        assert_eq!(load_jobs(&f)[0]["label"], "上次没跑完");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn learn_job_keeps_sanitized_origin_and_updates_on_reuse() {
        let dir = tmp("origin");
        let songs = dir.join("songs");
        let mut jobs: Vec<Value> = Vec::new();
        // QQ 插件带 origin：只收白名单短字符串（trim、截长），非字符串/白名单外字段丢弃
        let req = json!({"file":"F:/x/a/歌手-歌名.flac","title":"歌名","autoplay":false,
            "origin":{"via":"qq","groupId":485576999,"groupName":" 满满的唱歌学习 ","userId":"81420226","nick":" 小明 ","junk":"x"}});
        let job = enqueue_learn(&mut jobs, &req, &songs, 1000);
        assert_eq!(job["origin"], json!({"via":"qq","groupName":"满满的唱歌学习","userId":"81420226","nick":"小明"}));
        assert!(job["origin"].get("groupId").is_none());
        assert!(job["origin"].get("junk").is_none());
        // 同一个任务还在排队/运行、又被 QQ 点歌复用 → 来源更新成带群号的这份
        let again = enqueue_learn(&mut jobs, &json!({"file":"F:/x/a/歌手-歌名.flac","title":"歌名","autoplay":false,
            "origin":{"via":"qq","groupId":"485576999","groupName":"满满的唱歌学习"}}), &songs, 2000);
        assert_eq!(jobs.len(), 1);
        assert_eq!(again["origin"]["groupId"], "485576999");
        assert_eq!(jobs[0]["origin"]["groupName"], "满满的唱歌学习");
        // 普通学歌不带 origin → job 里没有这个字段
        let plain = enqueue_learn(&mut jobs, &json!({"file":"F:/x/b/另一首.flac"}), &songs, 3000);
        assert!(plain.get("origin").is_none());
        // 只有 origin 不是对象/为空 → 当作没有来源
        let bad = enqueue_learn(&mut jobs, &json!({"file":"F:/x/c/第三首.flac","origin":"QQ群"}), &songs, 4000);
        assert!(bad.get("origin").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn learn_local_builds_job_dedupes_active_and_keeps_30_finished() {
        let dir = tmp("learn");
        let songs = dir.join("songs");
        let mut jobs: Vec<Value> = Vec::new();
        let req = json!({"file":"F:/x/a/01. 测试歌曲.flac","title":"01. 测试歌曲","artist":" 张靓颖 ","autoplay":false,"session":"s1","relearn":true,"page":0});
        let job = enqueue_learn(&mut jobs, &req, &songs, 1000);
        assert_eq!(job["id"], "local-01-测试歌曲");
        assert_eq!(job["title"], "测试歌曲");
        assert_eq!(job["artist"], "张靓颖");
        assert_eq!(job["state"], "queued");
        assert_eq!(job["label"], "排队中");
        assert_eq!(job["progress"], 0);
        assert_eq!(job["autoplay"], false);
        assert_eq!(job["session"], "s1");
        assert_eq!(job["relearn"], true);
        assert_eq!(job["page"], 1);
        assert_eq!(job["file"], "F:/x/a/01. 测试歌曲.flac");
        assert_eq!(job["queuedAt"], 1000);
        // active 再请求 → 复用同一个并更新 autoplay/session
        let again = enqueue_learn(&mut jobs, &json!({"file":"F:/x/a/01. 测试歌曲.flac","autoplay":true,"session":"s2"}), &songs, 2000);
        assert_eq!(jobs.len(), 1);
        assert_eq!(again["id"], job["id"]);
        assert_eq!(jobs[0]["autoplay"], true);
        assert_eq!(jobs[0]["session"], "s2");
        // 另一个目录同名不同文件 → 撞 id → 加 sha1 前 8 位
        let other = enqueue_learn(&mut jobs, &json!({"file":"F:/b/a/01. 测试歌曲.flac","title":"x"}), &songs, 3000);
        let other_id = other["id"].as_str().unwrap();
        assert!(other_id.starts_with("local-01-测试歌曲-") && other_id.len() == "local-01-测试歌曲-".len() + 8, "{}", other_id);
        // 超过 30 条 finished：最早的被丢
        let mut jobs2: Vec<Value> = Vec::new();
        for i in 0..31 {
            jobs2.push(json!({"id":format!("old{}",i),"state":"done"}));
        }
        let nj = enqueue_learn(&mut jobs2, &json!({"file":"F:/c/新歌.mp3"}), &songs, 4000);
        assert_eq!(nj["id"], "local-新歌");
        let done_ids: Vec<String> = jobs2.iter().filter(|j| j["state"] == "done").map(|j| j["id"].as_str().unwrap().to_string()).collect();
        assert_eq!(done_ids.len(), 30);
        assert!(!done_ids.contains(&"old0".to_string()));
        assert!(done_ids.contains(&"old30".to_string()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rerun_validations_and_job_fields() {
        let dir = tmp("rerun");
        let songs = dir.join("songs");
        let sd = songs.join("song-1");
        fs::create_dir_all(sd.join("work")).unwrap();
        fs::create_dir_all(sd.join("edit")).unwrap();
        fs::write(sd.join("song.json"), r#"{"title":"歌名","artist":"歌手","bvid":"BV1234567890"}"#).unwrap();
        fs::write(sd.join("recipe.json"), "{}").unwrap();
        fs::write(sd.join("edit").join("orig.mp3"), "x").unwrap();
        fs::write(sd.join("work").join("mix.wav"), "x").unwrap();
        let mut jobs = vec![json!({"id":"song-1","state":"done","bvid":"BVprev000000","page":2,"ytId":"yt1","file":"F:/x.flac"})];
        let job = enqueue_rerun(&mut jobs, &songs, "song-1", "convert", 500).unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(job["id"], "song-1");
        assert_eq!(job["bvid"], "BVprev000000");
        assert_eq!(job["page"], 2);
        assert_eq!(job["ytId"], "yt1");
        assert_eq!(job["file"], "F:/x.flac");
        assert_eq!(job["title"], "歌名");
        assert_eq!(job["artist"], "歌手");
        assert_eq!(job["label"], "排队重跑「convert」");
        assert_eq!(job["autoplay"], false);
        assert_eq!(job["rerun"], json!({"songId":"song-1","step":"convert"}));
        // 已在队列/运行 → 报错
        let err = enqueue_rerun(&mut jobs, &songs, "song-1", "mix", 600).unwrap_err();
        assert!(err.contains("已经在学歌/重跑队列里"));
        // 缺 work → 报错
        fs::remove_dir_all(sd.join("work")).unwrap();
        jobs.clear();
        let err = enqueue_rerun(&mut jobs, &songs, "song-1", "mix", 700).unwrap_err();
        assert!(err.contains("没有保留分步缓存"));
        let err = enqueue_rerun(&mut jobs, &songs, "../x", "mix", 700).unwrap_err();
        assert_eq!(err, "歌曲 id 不合法");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_remove_patch_progress_and_commands() {
        let mut jobs = vec![
            json!({"id":"q","state":"queued"}),
            json!({"id":"r","state":"running","progress":0.5}),
            json!({"id":"d","state":"done"}),
            json!({"id":"f","state":"failed"}),
        ];
        assert_eq!(cancel_job(&mut jobs, "q"), CancelOutcome::Removed);
        assert_eq!(cancel_job(&mut jobs, "r"), CancelOutcome::StopRunning);
        assert_eq!(jobs.iter().find(|j| j["id"] == "r").unwrap()["reason"], "取消了");
        assert_eq!(cancel_job(&mut jobs, "d"), CancelOutcome::Removed);
        assert_eq!(cancel_job(&mut jobs, "nope"), CancelOutcome::NotFound);
        assert!(!remove_job(&mut jobs, "r"));
        assert!(remove_job(&mut jobs, "f"));
        assert!(jobs.iter().all(|j| j["id"] != "f"));
        // patch progress 只增不减
        let mut job = json!({"progress":0.5,"label":"a"});
        let mut p = Map::new();
        p.insert("progress".into(), json!(0.3));
        p.insert("label".into(), json!("b"));
        patch_job(&mut job, &p);
        assert_eq!(job["progress"], 0.5);
        assert_eq!(job["label"], "b");
        p.insert("progress".into(), json!(0.9));
        patch_job(&mut job, &p);
        assert_eq!(job["progress"], 0.9);
        // commands
        let mut cmds: Vec<Value> = Vec::new();
        let mut nid = 1u64;
        assert_eq!(push_command(&mut cmds, &mut nid, &json!({"action":"dance"})).unwrap_err(), "不认识这个动作");
        push_command(&mut cmds, &mut nid, &json!({"action":"play","song":"s1","value":1.5})).unwrap();
        push_command(&mut cmds, &mut nid, &json!({"action":"seek","value":30})).unwrap();
        push_command(&mut cmds, &mut nid, &json!({"action":"pause","value":"30"})).unwrap();
        assert_eq!(cmds[0], json!({"id":1,"type":"play","songId":"s1","value":1.5}));
        assert_eq!(cmds[1], json!({"id":2,"type":"seek","value":30}));
        assert_eq!(cmds[2], json!({"id":3,"type":"pause"}));
        assert_eq!(commands_after(&cmds, 1.0).len(), 2);
        assert_eq!(commands_after(&cmds, 3.0).len(), 0);
        for i in 0..25 {
            push_command(&mut cmds, &mut nid, &json!({"action":"next"})).unwrap();
            let _ = i;
        }
        assert_eq!(cmds.len(), 20);
        assert_eq!(cmds[0]["id"], 9);
        // protect 列表
        let js = vec![
            json!({"id":"a","state":"running","rerun":{"songId":"song-x","step":"mix"}}),
            json!({"id":"b","state":"queued","rerun":{"songId":"song-y","step":"mix"}}),
            json!({"id":"c","state":"running"}),
            json!({"id":"d","state":"done","rerun":{"songId":"song-z","step":"mix"}}),
        ];
        assert_eq!(active_job_ids(&js), vec!["a", "b", "c"]);
        assert_eq!(rerun_protected_ids(&js), vec!["song-x", "song-y"]);
    }
}
