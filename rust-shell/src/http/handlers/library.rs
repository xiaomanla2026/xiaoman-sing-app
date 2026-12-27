//! 2026-12-27 · 06 壳模块拆分（Step 3）：`shell_http.rs` 的 handler 按域拆到这里。
//!
//! 从 `shell_http.rs` 原样搬出（纯移动 + 可见性）；URL / 状态码 / 响应体 / 逻辑一律不变。
//! 由 `crate::http::handlers::*` 重导出（routes.rs 用）；门面仍在 `shell_http.rs`。

#![allow(unused_imports)]
//! 只读数据：status/library/song/audio(Range)/cache

use std::collections::HashSet;
use std::io::{Seek, SeekFrom};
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


// ---- 路由：GET status ----
pub(crate) fn handle_status(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let engine = fs::read_to_string(ctx.runtime_dir.join("plugin").join("assets").join("engine-version.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.get("engine").and_then(|x| x.as_str()).map(|s| s.to_string()))
        .unwrap_or_else(|| "unknown".to_string());
    let dd = data_dir(ctx);
    let mut dd_str = dd.display().to_string();
    if cfg!(windows) {
        dd_str = dd_str.replace('/', "\\");
    }
    write_json(stream, 200, "OK", &json!({"ok": true, "engineVersion": engine, "dataDir": dd_str}), head_only)
}

// ---- 路由：GET library ----
pub(crate) fn handle_library(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let songs = library_briefs(ctx);
    write_json(stream, 200, "OK", &json!({"ok": true, "songs": songs}), head_only)
}

pub(crate) fn library_briefs(ctx: &Ctx) -> Vec<serde_json::Value> {
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let mut seen: HashSet<String> = HashSet::new();
    let mut items: Vec<(f64, serde_json::Value)> = Vec::new();
    for root in &dirs {
        let Ok(rd) = fs::read_dir(root) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !valid_id(&name) || seen.contains(&name) {
                continue;
            }
            seen.insert(name.clone());
            if let Some((_, brief)) = load_detail(&root.join(&name), &name) {
                let learned = brief.get("learnedAt").and_then(|v| v.as_f64()).unwrap_or(0.0);
                items.push((learned, brief));
            }
        }
    }
    items.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    items.into_iter().map(|(_, b)| b).collect()
}

// ---- 路由：GET song?id= ----
pub(crate) fn handle_song(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    if !valid_id(&id) {
        return write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad id"}), head_only);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let Some(dir) = locate_dir(&dirs, &id) else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "歌库里没有这首"}), head_only);
    };
    let Some((detail, _)) = load_detail(&dir, &id) else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "歌库里没有这首"}), head_only);
    };
    let body = json!({"ok": true, "song": detail}).to_string();
    write_raw(stream, 200, "OK", &[("Content-Type".to_string(), "application/json".to_string()), ("Cache-Control".to_string(), "no-store".to_string())], body.as_bytes(), head_only)
}

// ---- 路由：GET audio?id=（流式 + Range，同 index.ts serveFile） ----
pub(crate) fn audio_content_type(path: &Path) -> &'static str {
    let low = path.to_string_lossy().to_ascii_lowercase();
    if low.ends_with(".flac") {
        "audio/flac"
    } else if low.ends_with(".wav") {
        "audio/wav"
    } else {
        "audio/mpeg"
    }
}

/// 只认单个 `bytes=a-b` / `bytes=a-` / `bytes=-n`；解析不了当全量（同 index.ts serveFile 的正则）
pub(crate) fn parse_range_header(v: &str) -> Option<(Option<u64>, Option<u64>)> {
    let v = v.trim();
    let rest = v.strip_prefix("bytes=")?;
    let (a, b) = rest.split_once('-')?;
    if !a.bytes().all(|c| c.is_ascii_digit()) || !b.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let sa = if a.is_empty() { None } else { Some(a.parse::<u64>().ok()?) };
    let sb = if b.is_empty() { None } else { Some(b.parse::<u64>().ok()?) };
    Some((sa, sb))
}

pub(crate) fn serve_file_range(stream: &mut TcpStream, file: &Path, range: Option<&str>, ctype: &str, cache: &str) -> std::io::Result<()> {
    let meta = fs::metadata(file)?;
    let size = meta.len();
    let mut status = 200u16;
    let mut reason = "OK";
    let mut start: u64 = 0;
    let mut end: u64 = size.saturating_sub(1);
    let mut partial = false;
    if let Some(r) = range {
        if let Some((sa, sb)) = parse_range_header(r) {
            if !(sa.is_none() && sb.is_none()) {
                let st = match sa { Some(v) => v, None => size.saturating_sub(sb.unwrap_or(0)) };
                let en = match (sa, sb) {
                    (Some(_), Some(v)) => v.min(size.saturating_sub(1)),
                    (Some(_), None) => size.saturating_sub(1),
                    (None, _) => size.saturating_sub(1),
                };
                if st > en || st >= size {
                    let head = format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nConnection: close\r\n\r\n", size);
                    stream.write_all(head.as_bytes())?;
                    return stream.flush();
                }
                start = st;
                end = en;
                status = 206;
                reason = "Partial Content";
                partial = true;
            }
        }
    }
    let len: u64 = if size == 0 { 0 } else { end - start + 1 };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nCache-Control: {}\r\nContent-Length: {}\r\n",
        status, reason, ctype, cache, len
    );
    if partial {
        head.push_str(&format!("Content-Range: bytes {}-{}/{}\r\n", start, end, size));
    }
    head.push_str("Connection: close\r\n\r\n");
    stream.write_all(head.as_bytes())?;
    if len == 0 {
        return stream.flush();
    }
    let mut f = fs::File::open(file)?;
    f.seek(SeekFrom::Start(start))?;
    let mut remaining = len;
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

pub(crate) fn handle_audio(stream: &mut TcpStream, ctx: &Ctx, target: &str, headers: &[(String, String)]) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    if !valid_id(&id) {
        return write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad id"}), false);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let Some(dir) = locate_dir(&dirs, &id) else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), false);
    };
    // 同 library.audioPath：mix.flac → mix.mp3 → mix.wav；再找 original.(wav|mp3|flac|m4a|aac|ogg)
    let mut file: Option<PathBuf> = None;
    for n in ["mix.flac", "mix.mp3", "mix.wav"] {
        let p = dir.join(n);
        if p.is_file() {
            file = Some(p);
            break;
        }
    }
    if file.is_none() {
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if let Some(ext) = name.strip_prefix("original.") {
                    if ["wav", "mp3", "flac", "m4a", "aac", "ogg"].contains(&ext) {
                        file = Some(e.path());
                        break;
                    }
                }
            }
        }
    }
    let Some(file) = file else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), false);
    };
    let range = headers.iter().find(|(k, _)| k == "range").map(|(_, v)| v.clone());
    serve_file_range(stream, &file, range.as_deref(), audio_content_type(&file), "no-cache")
}

// ---- 路由：GET cache（workCacheStats，同 learner.ts 2026-12-22：keep=1、上限 5GB） ----
pub(crate) fn handle_cache(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let songs_dir = &dirs[0];
    let mut v = crate::learner::work_cache_stats(songs_dir);
    if let Some(o) = v.as_object_mut() {
        o.insert("ok".into(), json!(true));
    }
    write_json(stream, 200, "OK", &v, head_only)
}
