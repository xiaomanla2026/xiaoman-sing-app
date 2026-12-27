//! 2026-12-27 · 06 壳模块拆分（Step 3）：`shell_http.rs` 的 handler 按域拆到这里。
//!
//! 从 `shell_http.rs` 原样搬出（纯移动 + 可见性）；URL / 状态码 / 响应体 / 逻辑一律不变。
//! 由 `crate::http::handlers::*` 重导出（routes.rs 用）；门面仍在 `shell_http.rs`。

#![allow(unused_imports)]
//! 共享小工具：数据目录/路径/参数/JSON 取值（原 shell_http.rs 的 pick_home..query_param）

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


/// 2026-12-23 Batch 35：数据根目录解析（放在 `%USERPROFILE%\.dsh\dsh-xiaoman-cover`，与 DSH 插件共用同一份歌库/设置/模型）
/// 顺序：XIAOMAN_HOME 环境变量（测试/迁移用）→ <runtime>/home.txt（若有，兼容旧配置）→ `%USERPROFILE%\.dsh`（默认；新用户首次打开会在这里新建干净库，不再落到安装目录里的 runtime/data，也不再硬编码本机路径）→ <runtime>/data（无 USERPROFILE 的极端环境）
pub(crate) fn pick_home(runtime_dir: &Path) -> PathBuf {
    // 2026-12-23 Batch 45：XIAOMAN_DATA_DIR 优先级最高（薄插件传精确 dataDir；XIAOMAN_SING_HOME/DSH_SING_HOME 也指 dataDir 本身）。
    if let Ok(v) = std::env::var("XIAOMAN_DATA_DIR") {
        let v = v.trim();
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(v) = std::env::var("XIAOMAN_SING_HOME").or_else(|_| std::env::var("DSH_SING_HOME")) {
        let v = v.trim();
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(v) = std::env::var("XIAOMAN_HOME") {
        let v = v.trim();
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(f) = fs::read_to_string(runtime_dir.join("home.txt")) {
        let p = f.trim();
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    #[cfg(windows)]
    if let Ok(up) = std::env::var("USERPROFILE") {
        let up = up.trim();
        if !up.is_empty() {
            return PathBuf::from(up).join(".dsh");
        }
    }
    #[cfg(not(windows))]
    if let Ok(home) = std::env::var("HOME") {
        let home = home.trim();
        if !home.is_empty() {
            return PathBuf::from(home).join(".dsh");
        }
    }
    runtime_dir.join("data")
}

pub(crate) fn data_dir(ctx: &Ctx) -> PathBuf {
    let h = pick_home(&ctx.runtime_dir);
    // XIAOMAN_DATA_DIR / XIAOMAN_SING_HOME / DSH_SING_HOME 给的是 dataDir 本身（不再拼 dsh-xiaoman-cover）
    let exact = ["XIAOMAN_DATA_DIR", "XIAOMAN_SING_HOME", "DSH_SING_HOME"]
        .iter()
        .any(|k| std::env::var(k).map(|v| !v.trim().is_empty()).unwrap_or(false));
    if exact { h } else { h.join("dsh-xiaoman-cover") }
}

/// 2026-12-23 Batch 45：给 main.rs 用——按当前环境/运行时目录算出期望的数据目录（与 data_dir(ctx) 同口径）。
pub fn data_dir_for_runtime(runtime_dir: &Path) -> PathBuf {
    let ctx = Ctx { runtime_dir: runtime_dir.to_path_buf() };
    data_dir(&ctx)
}

pub(crate) fn read_settings(data_dir: &Path) -> serde_json::Value {
    fs::read_to_string(data_dir.join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(serde_json::Value::Null)
}

/// 同 index.ts libraryDirs()：[songsDirOf(settings), ...settings.libraries]
pub(crate) fn library_dirs(data_dir: &Path, settings: &serde_json::Value) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let songs_dir = settings.get("songsDir").and_then(|v| v.as_str()).map(|s| s.trim()).unwrap_or("");
    dirs.push(if songs_dir.is_empty() { data_dir.join("songs") } else { PathBuf::from(songs_dir) });
    if let Some(arr) = settings.get("libraries").and_then(|v| v.as_array()) {
        for v in arr {
            if let Some(s) = v.as_str() {
                let s = s.trim();
                if !s.is_empty() {
                    dirs.push(PathBuf::from(s));
                }
            }
        }
    }
    dirs
}

/// 同 library.ts validId：^[\w\u4e00-\u9fa5-][\w.\u4e00-\u9fa5-]{0,79}$ 且不是 . / ..
pub(crate) fn valid_id(id: &str) -> bool {
    if id == "." || id == ".." {
        return false;
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else { return false };
    let is_cjk = |c: char| ('\u{4e00}'..='\u{9fa5}').contains(&c);
    let ok_first = first.is_ascii_alphanumeric() || first == '_' || first == '-' || is_cjk(first);
    if !ok_first {
        return false;
    }
    let rest: Vec<char> = chars.collect();
    if rest.len() > 79 {
        return false;
    }
    rest.iter().all(|&c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' || is_cjk(c))
}

pub(crate) fn is_bv12(b: &[u8]) -> bool {
    b.len() >= 12 && &b[..2] == b"BV" && b[2..12].iter().all(|c| c.is_ascii_alphanumeric())
}

/// 同 library.ts bvidOf：id 前缀 ^BV[0-9A-Za-z]{10} 或 source 里第一个 BV 号；没有 → null
pub(crate) fn bvid_of(id: &str, source: &str) -> serde_json::Value {
    if is_bv12(id.as_bytes()) {
        return serde_json::Value::String(id[..12].to_string());
    }
    let sb = source.as_bytes();
    if sb.len() >= 12 {
        for i in 0..=(sb.len() - 12) {
            if is_bv12(&sb[i..]) {
                return serde_json::Value::String(String::from_utf8_lossy(&sb[i..i + 12]).to_string());
            }
        }
    }
    serde_json::Value::Null
}

/// JS 风格 String(x)：字符串原样；数字/布尔转文本；null/undefined → fallback；对象 → "[object Object]"
pub(crate) fn js_string(v: Option<&serde_json::Value>, fallback: &str) -> String {
    match v {
        None | Some(serde_json::Value::Null) => fallback.to_string(),
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Array(a)) => a.iter().map(|x| match x {
            serde_json::Value::Null => String::new(),
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            serde_json::Value::Bool(b) => b.to_string(),
            _ => "[object Object]".to_string(),
        }).collect::<Vec<_>>().join(","),
        Some(serde_json::Value::Object(_)) => "[object Object]".to_string(),
    }
}

/// JS 风格 Number(x)：数字原值；字符串 trim 后 parse（空串=0，解析失败=NaN）；布尔 1/0；其它 0/NaN
pub(crate) fn js_number(v: Option<&serde_json::Value>) -> f64 {
    match v {
        Some(serde_json::Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(serde_json::Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(serde_json::Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        _ => 0.0,
    }
}

pub(crate) fn num_or_zero(v: Option<&serde_json::Value>) -> f64 {
    let n = js_number(v);
    if n.is_finite() && n != 0.0 { n } else { 0.0 }
}

/// JS number → JSON 数字：整数输出为整数（"270" 而非 "270.0"），小数保原样
pub(crate) fn num_value(n: f64) -> serde_json::Value {
    if n.fract() == 0.0 && n.abs() < 9.0e15 {
        serde_json::Value::from(n as i64)
    } else {
        serde_json::Number::from_f64(n).map(serde_json::Value::Number).unwrap_or(serde_json::Value::from(0))
    }
}

/// 同 library.ts summarize()：song.json → SongDetail（含大字段）+ brief 摘要
pub(crate) fn summarize(id: &str, d: &serde_json::Value, learned_at_ms: f64) -> (serde_json::Value, serde_json::Value) {
    use serde_json::Value;
    let source = d.get("source").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let lyrics: Vec<Value> = d.get("lyrics").and_then(|v| v.as_array()).map(|arr| arr.iter()
        .filter(|l| l.get("start").map(|s| s.is_number()).unwrap_or(false) && l.get("text").map(|t| t.is_string()).unwrap_or(false))
        .cloned().collect()).unwrap_or_default();
    let has_lyrics = !lyrics.is_empty();
    let arr_or_empty = |k: &str| -> Value { match d.get(k) { Some(Value::Array(a)) => Value::Array(a.clone()), _ => Value::Array(Vec::new()) } };
    let bpm = match d.get("bpm") { Some(Value::Number(n)) => Value::Number(n.clone()), _ => Value::Null };
    let kind = if d.get("kind").and_then(|v| v.as_str()) == Some("original") { "original" } else { "cover" };
    let learned = num_value(learned_at_ms);
    let title = js_string(d.get("title"), id);
    let artist = js_string(d.get("artist"), "");
    let who = js_string(d.get("who"), "");
    let duration = num_value(num_or_zero(d.get("durationSec")));
    let bvid = bvid_of(id, &source);
    let key_shift = num_value(num_or_zero(d.get("keyShift")));

    let mut bmap = serde_json::Map::new();
    bmap.insert("id".into(), Value::String(id.to_string()));
    bmap.insert("title".into(), Value::String(title.clone()));
    bmap.insert("artist".into(), Value::String(artist.clone()));
    bmap.insert("who".into(), Value::String(who.clone()));
    bmap.insert("source".into(), Value::String(source.clone()));
    bmap.insert("durationSec".into(), duration.clone());
    bmap.insert("bvid".into(), bvid.clone());
    bmap.insert("hasLyrics".into(), Value::Bool(has_lyrics));
    bmap.insert("keyShift".into(), key_shift.clone());
    bmap.insert("learnedAt".into(), learned.clone());
    bmap.insert("kind".into(), Value::String(kind.to_string()));
    let brief = Value::Object(bmap);

    let mut dmap = serde_json::Map::new();
    dmap.insert("id".into(), Value::String(id.to_string()));
    dmap.insert("title".into(), Value::String(title));
    dmap.insert("artist".into(), Value::String(artist));
    dmap.insert("who".into(), Value::String(who));
    dmap.insert("durationSec".into(), duration);
    dmap.insert("bvid".into(), bvid);
    dmap.insert("hasLyrics".into(), Value::Bool(has_lyrics));
    dmap.insert("keyShift".into(), key_shift);
    dmap.insert("kind".into(), Value::String(kind.to_string()));
    dmap.insert("learnedAt".into(), learned);
    dmap.insert("bpm".into(), bpm);
    dmap.insert("beats".into(), arr_or_empty("beats"));
    dmap.insert("downbeats".into(), arr_or_empty("downbeats"));
    dmap.insert("sections".into(), arr_or_empty("sections"));
    dmap.insert("lyrics".into(), Value::Array(lyrics));
    dmap.insert("source".into(), Value::String(source));
    // 2026-12-23 Batch 52：多人/双人合唱/叠唱太多警告（拆主唱没分干净）随歌曲详情带给播放页显示。
    if let Some(w) = d.get("multiSingerWarning") {
        if w.get("detected").and_then(|x| x.as_bool()) == Some(true) {
            dmap.insert("multiSingerWarning".into(), w.clone());
        }
    }
    let detail = Value::Object(dmap);
    (detail, brief)
}

/// 读 <song_dir>/song.json → (detail, brief)；mtime 毫秒同 Node stat.mtimeMs
pub(crate) fn load_detail(song_dir: &Path, id: &str) -> Option<(serde_json::Value, serde_json::Value)> {
    let file = song_dir.join("song.json");
    let meta = fs::metadata(&file).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime_ms = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64() * 1000.0;
    let raw = fs::read_to_string(&file).ok()?;
    let d: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    if d.is_null() {
        return None;
    }
    Some(summarize(id, &d, mtime_ms))
}

/// 同 library.locate()：按 libraryDirs 顺序找第一个含 song.json 的 <root>/<id>
pub(crate) fn locate_dir(dirs: &[PathBuf], id: &str) -> Option<PathBuf> {
    for root in dirs {
        let dir = root.join(id);
        if dir.join("song.json").is_file() {
            return Some(dir);
        }
    }
    None
}

pub(crate) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                if let Some(v) = hex {
                    out.push(v);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// query 参数（同 URLSearchParams.get：x-www-form-urlencoded 解码 + 解码）
pub(crate) fn query_param(target: &str, key: &str) -> Option<String> {
    let q = target.split_once('?')?.1;
    for pair in q.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}
