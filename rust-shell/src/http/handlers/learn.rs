//! 2026-12-27 · 06 壳模块拆分（Step 3）：`shell_http.rs` 的 handler 按域拆到这里。
//!
//! 从 `shell_http.rs` 原样搬出（纯移动 + 可见性）；URL / 状态码 / 响应体 / 逻辑一律不变。
//! 由 `crate::http::handlers::*` 重导出（routes.rs 用）；门面仍在 `shell_http.rs`。

#![allow(unused_imports)]
//! 学歌编排与播放：learn/rerun/cancel/job/player/cache-*/events/health/two-track/file/sing

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use serde_json::json;
use crate::http::protocol::{json_body, write_json, write_json_ns, write_raw};
use crate::shell_http::{bound_port, edit_worker, is_headless, Ctx};
use super::*;


// ====================== 2026-12-22 Phase 3 · Batch 5b-7：学歌编排路由（Rust Learner 单例 + SSE） ======================
// 迁入：POST learn / rerun / cancel / job-remove / player / cache-clear / cache-tidy；GET jobs；GET /api/events（SSE）。
// 对照 index.ts 对应 route 与 shell.mjs serveEvents；错误状态/文案按 TS。

pub(crate) fn handle_jobs(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
    let after = match query_param(target, "after") {
        Some(s) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
        None => 0.0,
    };
    // 2026-12-23 Batch 34：播放器实例传 claim=1&origin=<id> → play 只给一个实例、自己发的命令不回流
    let claim = query_param(target, "claim").map(|v| v == "1").unwrap_or(false);
    let origin = query_param(target, "origin").unwrap_or_default();
    let (jobs, commands) = match crate::learner_svc::global() {
        Some(s) => s.jobs_snapshot_claimed(after, claim, &origin),
        None => (Vec::new(), Vec::new()),
    };
    let dd = data_dir(ctx);
    let missing = crate::studio::settings_body(&ctx.runtime_dir, &dd).and_then(|v| v.get("missing").cloned()).unwrap_or(serde_json::Value::Null);
    // boot：本服务进程启动时间戳。命令队列/编号只在本进程内存里——引擎发现 boot 变了就重置游标（否则服务重启后新命令 id 从 1 起、旧游标会漏命令/错乱）
    static BOOT: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    let boot = *BOOT.get_or_init(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0));
    write_json_ns(stream, 200, "OK", &json!({"ok": true, "jobs": jobs, "missing": missing, "commands": commands, "boot": boot}), head_only)
}

pub(crate) fn handle_learn(stream: &mut TcpStream, ctx: &Ctx, headers: &[(String, String)], body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let dd = data_dir(ctx);
    // 2026-12-24：接入审核——只有登记在 access.json、带对密钥、且被批准（approved）的接入才能让软件学歌；被拒的也留痕
    let client = match crate::access::authorize_learn(&dd, headers, &b) {
        Ok(c) => c,
        Err(resp) => return write_json_ns(stream, 403, "Forbidden", &resp, head_only),
    };
    let local = b.get("file").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let yt = b.get("ytId").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let video_ref = if local.is_empty() && yt.is_empty() { b.get("bvid").and_then(|v| v.as_str()).and_then(crate::bili::parse_video_ref) } else { None };
    let learner = crate::learner_svc::global();
    if (local.is_empty() && yt.is_empty() && video_ref.is_none()) || learner.is_none() {
        let err = if !local.is_empty() { "找不到这个文件" } else if !yt.is_empty() { "没有视频 id" } else { "没有 BV 号" };
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": err}), head_only);
    }
    let learner = learner.unwrap();
    let studio_settings = crate::studio::settings_body(&ctx.runtime_dir, &dd);
    if let Some(lack) = studio_settings.as_ref().and_then(|v| v.get("missing")).and_then(|v| v.as_str()) {
        if !lack.is_empty() {
            let needs = crate::studio::studio_body(&ctx.runtime_dir, &dd).and_then(|v| v.get("needs").cloned()).unwrap_or(json!([]));
            return write_json_ns(stream, 409, "Conflict", &json!({"ok": false, "error": lack, "needs": needs}), head_only);
        }
    }
    let page = if let Some(p) = b.get("page").filter(|v| !v.is_null()) {
        p.clone()
    } else if let Some((_, Some(p))) = &video_ref {
        json!(p)
    } else {
        json!(1)
    };
    let mut req = serde_json::Map::new();
    req.insert("bvid".into(), json!(video_ref.as_ref().map(|(b, _)| b.clone()).unwrap_or_default()));
    if !local.is_empty() {
        req.insert("file".into(), json!(local));
    }
    if !yt.is_empty() {
        req.insert("ytId".into(), json!(yt));
    }
    req.insert("page".into(), page);
    req.insert("title".into(), json!(b.get("title").and_then(|v| v.as_str()).unwrap_or("")));
    if let Some(a) = b.get("artist") {
        req.insert("artist".into(), a.clone());
    }
    req.insert("autoplay".into(), json!(b.get("autoplay").map(|v| v != &serde_json::Value::Bool(false)).unwrap_or(true)));
    req.insert("relearn".into(), json!(b.get("relearn") == Some(&serde_json::Value::Bool(true))));
    // 2026-12-23 Batch 32：把发起会话透传给 Learner（job.session；DSH 薄插件与旧 TS learner 都靠它认会话）
    if let Some(sess) = b.get("session").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        req.insert("session".into(), json!(sess));
    }
    // 2026-12-24：把点歌来源（QQ 群/私聊等）透传给 Learner → job.origin → 桌面版主页提示；via 以登记的接入为准（不能自称）
    let origin_final = crate::access::finalize_origin(&client, &b);
    if let Some(o) = &origin_final {
        req.insert("origin".into(), o.clone());
    }
    let job = learner.learn(&serde_json::Value::Object(req));
    let jid = job.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let jtitle = job.get("title").and_then(|v| v.as_str()).unwrap_or("");
    crate::access::record_allowed(&dd, &client, origin_final.as_ref(), jid, jtitle, if !local.is_empty() { "local" } else if !yt.is_empty() { "youtube" } else { "bilibili" });
    write_json_ns(stream, 200, "OK", &json!({"ok": true, "job": job}), head_only)
}

pub(crate) fn handle_rerun(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let _ = ctx;
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let step = b.get("step").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let Some(learner) = crate::learner_svc::global() else {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "要指定歌曲和节点"}), head_only);
    };
    if id.is_empty() || step.is_empty() {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "要指定歌曲和节点"}), head_only);
    }
    match learner.rerun(&id, &step) {
        Ok(job) => write_json_ns(stream, 200, "OK", &json!({"ok": true, "job": job}), head_only),
        Err(e) => write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
    }
}

pub(crate) fn handle_cancel(stream: &mut TcpStream, _ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let ok = crate::learner_svc::global().map(|s| s.cancel(id)).unwrap_or(false);
    write_json_ns(stream, 200, "OK", &json!({"ok": ok}), head_only)
}

pub(crate) fn handle_job_remove(stream: &mut TcpStream, _ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let ok = crate::learner_svc::global().map(|s| s.remove(id)).unwrap_or(false);
    write_json_ns(stream, 200, "OK", &json!({"ok": ok}), head_only)
}

pub(crate) fn handle_player(stream: &mut TcpStream, _ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    match crate::learner_svc::global().map(|s| s.player(&b)) {
        Some(Ok(())) => write_json_ns(stream, 200, "OK", &json!({"ok": true}), head_only),
        Some(Err(e)) => write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
        None => write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "不认识这个动作"}), head_only),
    }
}

pub(crate) fn handle_cache_clear(stream: &mut TcpStream, _ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let res = crate::learner_svc::global().map(|s| s.cache_clear()).unwrap_or_else(|| json!({"ok": true}));
    write_json_ns(stream, 200, "OK", &res, head_only)
}

pub(crate) fn handle_cache_tidy(stream: &mut TcpStream, _ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let res = crate::learner_svc::global().map(|s| s.cache_tidy()).unwrap_or_else(|| json!({"ok": true}));
    write_json_ns(stream, 200, "OK", &res, head_only)
}

/// 同 shell.mjs serveEvents：先 `: connected`；每 1.5s 比较 jobs 的 [id,state,round(progress*100)] 签名，变了推 `data: {jobs}`，没变推 `: ping`；客户端断开即结束。
pub(crate) fn handle_events(stream: &mut TcpStream, _ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream; charset=utf-8\r\ncache-control: no-cache\r\nconnection: keep-alive\r\n\r\n";
    stream.write_all(head.as_bytes())?;
    stream.write_all(b": connected\n\n")?;
    stream.flush()?;
    if head_only {
        return Ok(());
    }
    let mut last = String::new();
    loop {
        let jobs = crate::learner_svc::global().map(|s| s.jobs_snapshot(0.0).0).unwrap_or_default();
        let sig_vec: Vec<serde_json::Value> = jobs
            .iter()
            .map(|j| {
                json!([
                    j.get("id").cloned().unwrap_or(serde_json::Value::Null),
                    j.get("state").cloned().unwrap_or(serde_json::Value::Null),
                    (j.get("progress").and_then(|v| v.as_f64()).unwrap_or(0.0) * 100.0).round() as i64
                ])
            })
            .collect();
        let sig = serde_json::Value::Array(sig_vec).to_string();
        let msg = if sig != last {
            last = sig;
            format!("data: {}\n\n", json!({"jobs": jobs}))
        } else {
            ": ping\n\n".to_string()
        };
        if stream.write_all(msg.as_bytes()).is_err() {
            break;
        }
        if stream.flush().is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
    Ok(())
}


// ====================== 2026-12-22 Phase 3 · Batch 7a：两轨翻唱（two-track / two-track-status）======================

pub(crate) fn json_str_field(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        _ => "[object Object]".to_string(),
    }
}

/// 同 index.ts two-track 的 slug：title.replace(/[^\w\u4e00-\u9fa5.-]+/g, '-').slice(0,50) || 'song'
pub(crate) fn two_track_slug(title: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for c in title.chars() {
        let ok = c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' || ('\u{4e00}'..='\u{9fa5}').contains(&c);
        if ok {
            out.push(c);
            prev_dash = c == '-';
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let s: String = out.chars().take(50).collect();
    if s.is_empty() { "song".to_string() } else { s }
}

/// POST two-track：{vocals,inst,title,key} → ensureBridge → 后台起 cover_two.py（cwd=歌目录，env=managed + 桥地址/token），
/// 返回 {ok:true,id:"two-<slug>"}；脚本跑完（成功或失败）线程里 stop_bridge 收桥。
pub(crate) fn handle_two_track(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let vocals = json_str_field(b.get("vocals"));
    let inst = json_str_field(b.get("inst"));
    let title = json_str_field(b.get("title")).trim().to_string();
    if vocals.is_empty() || inst.is_empty() || !Path::new(&vocals).exists() || !Path::new(&inst).exists() {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "没找到这两个音频文件"}), head_only);
    }
    if title.is_empty() {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "先给这首歌起个名"}), head_only);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    ensure_bridge_for_edit(ctx, &dd, &settings);
    let id = format!("two-{}", two_track_slug(&title));
    let root = library_dirs(&dd, &settings)[0].clone();
    let dir = root.join(&id);
    if let Err(e) = fs::create_dir_all(&dir) {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": format!("建不了歌目录：{}", e)}), head_only);
    }
    let key = js_number(b.get("key"));
    let key = if key.is_finite() { key } else { 0.0 };
    let key_s = if key.fract() == 0.0 { format!("{}", key as i64) } else { format!("{}", key) };
    let py = crate::studio::norm_path(&dd.join("engine").join("venv").join(if cfg!(windows) { "Scripts" } else { "bin" }).join(if cfg!(windows) { "python.exe" } else { "python" }));
    let script = crate::studio::norm_path(&ctx.runtime_dir.join("plugin").join("assets").join("sing").join("cover_two.py"));
    let dd_str = crate::studio::norm_path(&dd);
    let env = crate::plan::process_env(&settings, &dd_str, true);
    let dir_s = crate::studio::norm_path(&dir);
    let mut c = std::process::Command::new(&py);
    c.arg("-u").arg(&script).args(["--vocals", &vocals, "--inst", &inst, "--title", &title, "--outdir", &dir_s, "--key", &key_s]);
    c.current_dir(&dir).envs(&env).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match c.spawn() {
        Ok(mut child) => {
            let settings2 = settings.clone();
            let dd2 = dd.clone();
            std::thread::spawn(move || {
                let _ = child.wait();
                let _ = crate::bridge::stop_bridge(&settings2, &dd2);
            });
            write_json_ns(stream, 200, "OK", &json!({"ok": true, "id": id}), head_only)
        }
        Err(e) => write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": format!("两轨唱不起来：{}", e)}), head_only),
    }
}

/// GET two-track-status?id=：读 <songsDir>/<id>/status.json（不是 Python 写的？→ waiting/排队中；解析失败 → running/换声中；成功 → 原文 JSON）。
pub(crate) fn handle_two_track_status(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    if !valid_id(&id) {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad id"}), head_only);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let root = library_dirs(&dd, &settings)[0].clone();
    let raw = fs::read_to_string(root.join(&id).join("status.json")).unwrap_or_default();
    if raw.trim().is_empty() {
        return write_json_ns(stream, 200, "OK", &json!({"ok": true, "state": "waiting", "label": "排队中"}), head_only);
    }
    match serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}')) {
        Ok(v) => write_json_ns(stream, 200, "OK", &v, head_only),
        Err(_) => write_json_ns(stream, 200, "OK", &json!({"ok": true, "state": "running", "label": "换声中"}), head_only),
    }
}

pub(crate) fn handle_job_status(stream: &mut TcpStream, id: &str, head_only: bool) -> std::io::Result<()> {
    let jobs = crate::learner_svc::global().map(|s| s.jobs_snapshot(0.0).0).unwrap_or_default();
    match jobs.iter().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)) {
        Some(job) => write_json(stream, 200, "OK", &json!({"ok": true, "job": job}), head_only),
        None => write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没这个任务"}), head_only),
    }
}

pub(crate) static HEALTH_CACHE: std::sync::Mutex<Option<(i64, serde_json::Value)>> = std::sync::Mutex::new(None);
pub(crate) static HEALTH_WARMING: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn handle_health(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    {
        if let Ok(g) = HEALTH_CACHE.lock() {
            if let Some((at, cached)) = g.as_ref() {
                if now - *at <= 15_000 {
                    return write_json(stream, 200, "OK", cached, head_only);
                }
            }
        }
    }
    // 过期：串行重算一次（同 shell.mjs healthWarming 等这一次算完）
    let _warm = HEALTH_WARMING.lock().ok();
    {
        if let Ok(g) = HEALTH_CACHE.lock() {
            if let Some((at, cached)) = g.as_ref() {
                if now - *at <= 15_000 {
                    return write_json(stream, 200, "OK", cached, head_only);
                }
            }
        }
    }
    let dd = data_dir(ctx);
    let st = crate::studio::studio_body(&ctx.runtime_dir, &dd);
    let val = match st {
        Some(s) => {
            let ready = s.get("ready").and_then(|v| v.as_bool()).unwrap_or(false);
            let needs = s.get("needs").cloned().unwrap_or(json!([]));
            let songs = library_briefs(ctx).len();
            json!({"ok": true, "service": "xiaoman-sing", "ready": ready, "needs": needs, "songs": songs, "version": crate::version::current_version(&ctx.runtime_dir)})
        }
        None => json!({"ok": true, "service": "xiaoman-sing", "ready": false, "needs": ["体检失败（稍后重试）"], "songs": 0, "version": crate::version::current_version(&ctx.runtime_dir)}),
    };
    if val.get("ready").and_then(|v| v.as_bool()).is_some() && val.get("needs").and_then(|v| v.as_array()).map(|a| a.len() != 1 || a[0] != "体检失败（稍后重试）").unwrap_or(false) {
        if let Ok(mut g) = HEALTH_CACHE.lock() {
            *g = Some((now, val.clone()));
        }
    }
    write_json(stream, 200, "OK", &val, head_only)
}

pub(crate) fn ffmpeg_exe(data_dir: &Path) -> String {
    let cand = data_dir.join("engine").join("bin").join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    if cand.exists() { cand.to_string_lossy().to_string() } else { if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }.to_string() }
}

/// /api/file/<id> 与 /files/<id>[.mp3]：同 shell.mjs —— 找到成品音频；mp3 原样流式给 audio/mpeg，flac/wav 用 ffmpeg 转 320k mp3。
pub(crate) fn handle_file_delivery(stream: &mut TcpStream, ctx: &Ctx, raw_id: &str, head_only: bool) -> std::io::Result<()> {
    let id = raw_id.strip_suffix(".mp3").unwrap_or(raw_id);
    if !valid_public_id(id) || !valid_id(id) {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), head_only);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let Some(dir) = locate_dir(&dirs, id) else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), head_only);
    };
    let mut file: Option<PathBuf> = None;
    for n in ["mix.flac", "mix.mp3", "mix.wav"] {
        let p = dir.join(n);
        if p.is_file() {
            file = Some(p);
            break;
        }
    }
    let Some(file) = file else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), head_only);
    };
    let low = file.to_string_lossy().to_ascii_lowercase();
    if low.ends_with(".mp3") {
        return serve_audio_mp3_file(stream, &file, head_only);
    }
    if head_only {
        return write_raw(stream, 200, "OK", &[("Content-Type".to_string(), "audio/mpeg".to_string())], b"", true);
    }
    // flac/wav → ffmpeg 转 mp3 320k 管道输出，Connection: close 表示结束
    let mut c = std::process::Command::new(ffmpeg_exe(&dd));
    c.args(["-v", "error", "-i", &file.to_string_lossy(), "-f", "mp3", "-b:a", "320k", "pipe:1"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(_) => return write_json(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "没有 ffmpeg，转不了 mp3"}), false),
    };
    stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: audio/mpeg\r\nconnection: close\r\n\r\n")?;
    if let Some(mut out) = child.stdout.take() {
        let mut buf = [0u8; 65536];
        loop {
            match out.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if stream.write_all(&buf[..n]).is_err() {
                        let _ = child.kill();
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }
    let _ = child.wait();
    let _ = stream.flush();
    Ok(())
}

pub(crate) fn serve_audio_mp3_file(stream: &mut TcpStream, file: &Path, head_only: bool) -> std::io::Result<()> {
    let meta = match fs::metadata(file) {
        Ok(m) => m,
        Err(_) => return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), head_only),
    };
    let size = meta.len();
    stream.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: audio/mpeg\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", size).as_bytes())?;
    if head_only {
        return stream.flush();
    }
    let mut f = fs::File::open(file)?;
    let mut remaining = size;
    let mut buf = [0u8; 65536];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = f.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    stream.flush()
}

pub(crate) fn sing_norm(v: &str) -> String {
    let mut out = String::new();
    for c in v.chars() {
        if "《》【】[]()（）-_·!！?？,，.。:：'\"“”‘’".contains(c) || c.is_whitespace() {
            continue;
        }
        for lc in c.to_lowercase() {
            out.push(lc);
        }
    }
    out
}

pub(crate) fn score_hit(h: &serde_json::Value, q: &str) -> i64 {
    let t = h.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let d = h.get("durationSec").and_then(|v| v.as_f64()).or_else(|| h.get("duration").and_then(|v| v.as_f64())).unwrap_or(0.0);
    let book = if t.contains(&format!("《{}", q)) || t.contains(&format!("《 {}", q)) { 3 } else { 0 };
    // 同 /歌|原唱|无损|完整版|Hi-?Res|MV|伴奏|翻唱|现场|歌词/
    let lyric = t.contains("歌") || t.contains("原唱") || t.contains("无损") || t.contains("完整版") || t.contains("MV") || t.contains("伴奏") || t.contains("翻唱") || t.contains("现场") || t.contains("歌词") || {
        let low = t.to_lowercase();
        low.contains("hi-res") || low.contains("hires")
    };
    let lyric = if lyric { 1 } else { 0 };
    let duration = if (120.0..=420.0).contains(&d) { 2 } else if (45.0..=480.0).contains(&d) { 1 } else { 0 };
    book + lyric + duration
}

pub(crate) fn handle_sing(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let input = json_body(body);
    let sval = |k: &str| input.get(k).map(|v| match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        _ => "[object Object]".to_string(),
    }).unwrap_or_default();
    let q = sval("query").trim().to_string();
    let file = sval("file").trim().to_string();
    if q.is_empty() && file.is_empty() {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "query 或 file 要有一个"}), head_only);
    }
    let mut bvid = String::new();
    let mut page: i64 = 1;
    let mut title = q.clone();
    if file.is_empty() {
        // 先查歌库：已有就直接给（同 shell.mjs 的 norm/包含匹配）
        let songs = library_briefs(ctx);
        let norm = |v: &str| sing_norm(v);
        let target = norm(&q);
        let hit = songs.iter().find(|s| {
            let t = norm(s.get("title").and_then(|v| v.as_str()).unwrap_or(""));
            !t.is_empty() && (t.contains(&target) || target.contains(&t))
        });
        if let Some(h) = hit {
            let id = h.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let t = h.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
            return write_json_ns(stream, 200, "OK", &json!({"ok": true, "jobId": format!("library-{}", id), "title": t, "state": "done", "file": id, "fromLibrary": true}), head_only);
        }
        let m = crate::bili::parse_video_ref(&q);
        if let Some((bv, _)) = m {
            bvid = bv;
        } else {
            let search = |term: &str| -> Vec<serde_json::Value> {
                // 2026-12-22 Batch 5b-9：搜索直接走 Rust bili::search（WBI 签名 + 空结果换 guest 重试一次），不再调 Node /search
                crate::bili::search(term, 1, true).unwrap_or_default()
            };
            let first = search(&q);
            let pick_best = |hits: &Vec<serde_json::Value>| -> Option<(serde_json::Value, i64)> {
                let mut best: Option<(serde_json::Value, i64)> = None;
                for h in hits {
                    let sc = score_hit(h, &q);
                    // JS sort 稳定：同分保留先出现者（sort 降序取第一个），只有严格大于才替换
                    if best.as_ref().map(|(_, b)| sc > *b).unwrap_or(true) {
                        best = Some((h.clone(), sc));
                    }
                }
                best
            };
            let mut best = pick_best(&first);
            let mut best_score = best.as_ref().map(|(_, s)| *s).unwrap_or(0);
            if best_score < 3 {
                let second = search(&format!("{} 原唱", q));
                if let Some(cand) = pick_best(&second) {
                    if cand.1 > best_score {
                        best_score = cand.1;
                        best = Some(cand);
                    }
                }
            }
            let Some((hit, _)) = best else {
                return write_json_ns(stream, 404, "Not Found", &json!({"ok": false, "error": format!("没搜到「{}」", q)}), head_only);
            };
            if best_score < 2 {
                let titles: Vec<String> = first.iter().take(3).filter_map(|h| h.get("title").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
                let err = format!("没搜到像「{}」这首歌的视频（搜到的是：{}）。给个 BV 号或说「歌手 歌名」更准。", q, titles.join(" / "));
                return write_json_ns(stream, 404, "Not Found", &json!({"ok": false, "error": err}), head_only);
            }
            bvid = hit.get("bvid").and_then(|v| v.as_str()).unwrap_or("").to_string();
            page = hit.get("page").and_then(|v| v.as_i64()).unwrap_or(1);
            title = hit.get("title").and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| q.clone());
        }
    }
    let dd = data_dir(ctx);
    let studio_settings = crate::studio::settings_body(&ctx.runtime_dir, &dd);
    if let Some(lack) = studio_settings.as_ref().and_then(|v| v.get("missing")).and_then(|v| v.as_str()) {
        if !lack.is_empty() {
            let needs = crate::studio::studio_body(&ctx.runtime_dir, &dd).and_then(|v| v.get("needs").cloned()).unwrap_or(json!([]));
            return write_json_ns(stream, 409, "Conflict", &json!({"ok": false, "error": lack, "needs": needs}), head_only);
        }
    }
    let Some(learner) = crate::learner_svc::global() else {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "学歌器还没起来"}), head_only);
    };
    let mut req = serde_json::Map::new();
    if !file.is_empty() {
        req.insert("file".into(), json!(file));
    } else {
        req.insert("bvid".into(), json!(bvid));
        req.insert("page".into(), json!(page));
    }
    req.insert("title".into(), json!(title));
    req.insert("artist".into(), json!(sval("artist")));
    req.insert("autoplay".into(), json!(false));
    let job = learner.learn(&serde_json::Value::Object(req));
    let job_id = job.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let job_title = job.get("title").and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty()).unwrap_or(title);
    let state = job.get("state").and_then(|v| v.as_str()).unwrap_or("queued").to_string();
    write_json_ns(stream, 200, "OK", &json!({"ok": true, "jobId": job_id, "title": job_title, "bvid": bvid, "state": state}), head_only)
}
