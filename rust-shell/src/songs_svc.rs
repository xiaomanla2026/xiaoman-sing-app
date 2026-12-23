//! 2026-12-22 Phase 3 · Batch 10a：曲库文件操作与本地浏览（POST song-delete / song-slim；GET local-audio / browse / img）。
//!
//! 对照 index.ts：
//!   - song-delete（686–702）：valid_id；只在 settings.songsDir（默认 <dataDir>/songs）下；没有 song.json → 404「不是歌库里的成品」；递归删除 → {ok:true}；
//!   - song-slim（703–722）：同校验；保留 song.json / mix.* / original.* / cover.* / status.json，其余条目递归删，返回 {ok:true, removed}；
//!   - local-audio（878–912）：绝对路径 + 存在 + 是文件，否则 404「找不到音频文件」；扩展名 mp3/flac/wav/m4a/aac/ogg 否则 400「不支持的音频格式」；
//!     Range 支持 206/416（非法 Range 或 0 字节 → 416，带 Content-Range: bytes */size 与 Accept-Ranges），Cache-Control: no-store；按扩展名给 content-type；
//!   - browse（982–1075）：path（`F`/`F:` → 盘根）、`@corpus`（<dataDir>/voices/train 下 corpus-* 取最新，否则 @drives）、`@drives`（Windows 枚举 A–Z 存在的盘，
//!     每盘数音频文件与可见目录，按 audios 降序、dirs 降序；返回 dir/parent 空 + places + dirs:盘符路径）；ext=逗号扩展名（默认 wav/mp3/flac/m4a/aac/ogg）；
//!     空 path → ~/Music（存在）或主目录；列目录：隐藏项跳过、目录 ≤300（按字符串排序）、文件 ≤500（不排序），文件带 size；根目录 parent="@drives"；读不了 → 400「读不了这个目录：<系统错误>」；
//!   - img（1438–1445）：u 必须是 `https://i<数字>.hdslb.com/bfs/[\w/.-]+\.(jpe?g|png|webp)`（忽略大小写）否则 400「bad url」；curl 取 `<u>@480w_300h_1c.jpg`
//!     （Referer https://www.bilibili.com/，10s 超时），成功 → image/jpeg、Cache-Control: private, max-age=86400；失败 → 404 空。
//! 简化：非 Windows 的 browse `@drives` 只列 ~/Music(主目录)/主目录（不枚举 /mnt、/media）；列目录的读错误文案用系统错误原文（Node 是 ENOTDIR/ENOENT 英文）。

use std::fs;
use std::net::TcpStream;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::shell_http::{library_dirs, parse_range_header, query_param, serve_file_range, valid_id, write_json, write_raw};
use crate::studio;

fn now_nanos() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

fn songs_root(data_dir: &Path, runtime_dir: &Path) -> PathBuf {
    let settings = studio::load_settings(data_dir, runtime_dir);
    library_dirs(data_dir, &settings).into_iter().next().unwrap_or_else(|| data_dir.join("songs"))
}

fn id_and_dir(data_dir: &Path, runtime_dir: &Path, body: &Value) -> Result<(String, PathBuf), (u16, Value)> {
    let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !valid_id(&id) {
        return Err((400, json!({"ok": false, "error": "bad id"})));
    }
    let root = songs_root(data_dir, runtime_dir);
    let dir = root.join(&id);
    let sep = if cfg!(windows) { "\\" } else { "/" };
    let root_s = studio::norm_path(&root);
    let dir_s = studio::norm_path(&dir);
    if !dir_s.starts_with(&format!("{}{}", root_s, sep)) {
        return Err((400, json!({"ok": false, "error": "bad id"})));
    }
    Ok((id, dir))
}

/// 同 POST song-delete：只删自己歌库目录（settings.songsDir / 默认 <dataDir>/songs）里的成品；只读歌库（libraries）不碰。
pub fn handle_song_delete(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let (_id, dir) = match id_and_dir(data_dir, runtime_dir, body) {
        Ok(x) => x,
        Err(e) => return e,
    };
    if !dir.join("song.json").exists() {
        return (404, json!({"ok": false, "error": "不是歌库里的成品"}));
    }
    match fs::remove_dir_all(&dir) {
        Ok(()) => (200, json!({"ok": true})),
        Err(e) => (500, json!({"ok": false, "error": e.to_string()})),
    }
}

/// 同 POST song-slim：只留 song.json / mix.* / original.* / cover.* / status.json；返回删掉的顶层条目数。
pub fn handle_song_slim(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let (_id, dir) = match id_and_dir(data_dir, runtime_dir, body) {
        Ok(x) => x,
        Err(e) => return e,
    };
    if !dir.join("song.json").exists() {
        return (404, json!({"ok": false, "error": "不是歌库里的成品"}));
    }
    let keep = |name: &str| name == "song.json" || name.starts_with("mix.") || name.starts_with("original.") || name.starts_with("cover.") || name == "status.json";
    let mut removed = 0u64;
    if let Ok(rd) = fs::read_dir(&dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if keep(&name) {
                continue;
            }
            let p = e.path();
            let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
            removed += 1;
        }
    }
    (200, json!({"ok": true, "removed": removed}))
}

// ---------- GET local-audio ----------

fn is_absolute_like(raw: &str) -> bool {
    if raw.is_empty() {
        return false;
    }
    if !cfg!(windows) {
        return raw.starts_with('/');
    }
    let b = raw.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        return true;
    }
    raw.starts_with('\\') || raw.starts_with('/')
}

/// local-audio 的前置校验（纯逻辑，可单测）：返回 (文件, content-type, 大小) 或 (状态码, 错误文案)。
pub fn local_audio_info(raw: &str) -> Result<(PathBuf, &'static str, u64), (u16, String)> {
    if !is_absolute_like(raw) {
        return Err((404, "找不到音频文件".to_string()));
    }
    let p = PathBuf::from(raw);
    let md = match fs::metadata(&p) {
        Ok(m) if m.is_file() => m,
        _ => return Err((404, "找不到音频文件".to_string())),
    };
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let ctype = match ext.as_str() {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" => "audio/ogg",
        _ => return Err((400, "不支持的音频格式".to_string())),
    };
    Ok((p, ctype, md.len()))
}

fn write_bad_range(stream: &mut TcpStream, size: u64) -> std::io::Result<()> {
    use std::io::Write;
    let head = format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n", size);
    stream.write_all(head.as_bytes())?;
    stream.flush()
}

/// 同 GET local-audio：本地音频流式播放（不进歌库），支持单段 Range。
pub fn handle_local_audio(stream: &mut TcpStream, target: &str, headers: &[(String, String)]) -> std::io::Result<()> {
    let raw = query_param(target, "path").unwrap_or_default();
    let raw = raw.trim();
    let (file, ctype, size) = match local_audio_info(raw) {
        Ok(v) => v,
        Err((st, msg)) => {
            let reason = match st { 400 => "Bad Request", 404 => "Not Found", _ => "OK" };
            return write_json(stream, st, reason, &json!({"ok": false, "error": msg}), false);
        }
    };
    if size == 0 {
        // 0 字节文件不能建流（同 TS 返回 416）
        return write_bad_range(stream, 0);
    }
    let range = headers.iter().find(|(k, _)| k == "range").map(|(_, v)| v.clone());
    if let Some(r) = &range {
        let ok = parse_range_header(r).map(|(a, b)| !(a.is_none() && b.is_none())).unwrap_or(false);
        if !ok {
            return write_bad_range(stream, size);
        }
    }
    serve_file_range(stream, &file, range.as_deref(), ctype, "no-store")
}

// ---------- GET browse ----------

fn home_dir() -> PathBuf {
    if cfg!(windows) {
        if let Ok(p) = std::env::var("USERPROFILE") {
            if !p.trim().is_empty() {
                return PathBuf::from(p);
            }
        }
    }
    if let Ok(p) = std::env::var("HOME") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    PathBuf::from(".")
}

fn normalize_lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn pick_browse_path(raw: &str) -> String {
    let t0 = raw.trim();
    let t = t0.trim_matches(|c| c == '"' || c == '\'' || c == '“' || c == '”').to_string();
    if cfg!(windows) {
        let b = t.as_bytes();
        if b.len() == 1 && b[0].is_ascii_alphabetic() {
            return format!("{}:\\", (b[0] as char).to_ascii_uppercase());
        }
        if b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
            return format!("{}:\\", (b[0] as char).to_ascii_uppercase());
        }
    }
    t
}

fn is_audio_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    [".wav", ".mp3", ".flac", ".m4a", ".aac", ".ogg"].iter().any(|e| low.ends_with(e))
}

fn count_audio(dir: &Path) -> u64 {
    let mut n = 0;
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_type().map(|t| t.is_file()).unwrap_or(false) && is_audio_name(&e.file_name().to_string_lossy()) {
                n += 1;
            }
        }
    }
    n
}

fn count_dirs(dir: &Path) -> u64 {
    let mut n = 0;
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) && !e.file_name().to_string_lossy().starts_with('.') {
                n += 1;
            }
        }
    }
    n
}

fn drive_places() -> Vec<Value> {
    let mut places: Vec<(String, String, u64, u64)> = Vec::new();
    if cfg!(windows) {
        for c in b'A'..=b'Z' {
            let root = format!("{}:\\", c as char);
            if Path::new(&root).exists() {
                let audios = count_audio(Path::new(&root));
                let dirs = count_dirs(Path::new(&root));
                places.push((format!("{} 盘", c as char), root, audios, dirs));
            }
        }
    } else {
        let home = home_dir();
        for name in ["Music", "音乐"] {
            let m = home.join(name);
            if m.exists() {
                places.push(("音乐".to_string(), studio::norm_path(&m), count_audio(&m), count_dirs(&m)));
                break;
            }
        }
        places.push(("主目录".to_string(), studio::norm_path(&home), count_audio(&home), count_dirs(&home)));
    }
    places.sort_by(|a, b| b.2.cmp(&a.2).then(b.3.cmp(&a.3)));
    places
        .into_iter()
        .map(|(name, path, audios, dirs)| json!({"name": name, "path": path, "audios": audios, "dirs": dirs}))
        .collect()
}

/// browse 核心（不碰 TcpStream，可单测）：返回 (状态码, JSON)。
pub fn browse_core(runtime_dir: &Path, data_dir: &Path, target: &str) -> (u16, Value) {
    let _ = runtime_dir; // 同 TS：浏览只看 path/ext/dataDir（@corpus），不依赖 runtime
    let raw = query_param(target, "path").unwrap_or_default();
    let mut pick = pick_browse_path(&raw);
    if pick == "@corpus" {
        let tr = data_dir.join("voices").join("train");
        let mut dirs: Vec<String> = fs::read_dir(&tr)
            .map(|rd| rd.flatten().filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("corpus-")).collect())
            .unwrap_or_default();
        dirs.sort();
        pick = match dirs.last() {
            Some(d) => studio::norm_path(&tr.join(d)),
            None => "@drives".to_string(),
        };
    }
    if pick == "@drives" {
        let places = drive_places();
        let dirs: Vec<String> = places.iter().filter_map(|p| p.get("path").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
        return (200, json!({"ok": true, "dir": "", "parent": "", "dirs": dirs, "places": places, "files": []}));
    }
    let ext_raw = query_param(target, "ext").unwrap_or_default();
    let exts: Vec<String> = if ext_raw.trim().is_empty() {
        ["wav", "mp3", "flac", "m4a", "aac", "ogg"].iter().map(|s| s.to_string()).collect()
    } else {
        ext_raw
            .split(',')
            .map(|x| x.trim().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect()
    };
    let home = home_dir();
    let music = home.join("Music");
    let p = if pick.is_empty() {
        if music.exists() { music } else { home }
    } else {
        let rawp = PathBuf::from(&pick);
        if rawp.is_absolute() {
            rawp
        } else {
            std::env::current_dir().unwrap_or_default().join(rawp)
        }
    };
    let target_dir = normalize_lexical(&p);
    let rd = match fs::read_dir(&target_dir) {
        Ok(r) => r,
        Err(e) => return (400, json!({"ok": false, "error": format!("读不了这个目录：{}", e)})),
    };
    let mut dirs: Vec<String> = Vec::new();
    let mut files: Vec<Value> = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = e.path();
        match e.file_type() {
            Ok(ft) if ft.is_dir() => {
                dirs.push(studio::norm_path(&path));
            }
            Ok(ft) if ft.is_file() => {
                let low = name.to_ascii_lowercase();
                let hit = exts.iter().any(|x| low.ends_with(&format!(".{}", x)));
                if hit {
                    if let Ok(md) = fs::metadata(&path) {
                        files.push(json!({"name": name, "path": studio::norm_path(&path), "size": md.len()}));
                    }
                }
            }
            _ => {}
        }
    }
    dirs.sort();
    dirs.truncate(300);
    files.truncate(500);
    let ts = studio::norm_path(&target_dir);
    let at_root = if cfg!(windows) {
        let b = ts.as_bytes();
        (b.len() == 3 && b[0].is_ascii_uppercase() && b[1] == b':' && b[2] == b'\\') || (b.len() == 2 && b[0].is_ascii_uppercase() && b[1] == b':')
    } else {
        ts == "/"
    };
    let parent = if at_root {
        "@drives".to_string()
    } else {
        match target_dir.parent() {
            Some(par) => studio::norm_path(par),
            None => "@drives".to_string(),
        }
    };
    (200, json!({"ok": true, "dir": ts, "parent": parent, "dirs": dirs, "files": files}))
}

/// 同 GET browse：只读列目录（给「浏览…」/选音频文件/选干声目录用）。
pub fn handle_browse(stream: &mut TcpStream, runtime_dir: &Path, data_dir: &Path, target: &str, head_only: bool) -> std::io::Result<()> {
    let (st, v) = browse_core(runtime_dir, data_dir, target);
    let reason = if st == 400 { "Bad Request" } else { "OK" };
    write_json(stream, st, reason, &v, head_only)
}

// ---------- GET img ----------

/// 同 img 路由的 URL 白名单：`^https://i\d+\.hdslb\.com/bfs/[\w/.-]+\.(jpe?g|png|webp)$`（忽略大小写；无 u 标志）。
pub fn img_url_ok(u: &str) -> bool {
    let low = u.to_ascii_lowercase();
    if !low.starts_with("https://") {
        return false;
    }
    let rest = &u[8..];
    let Some(slash) = rest.find('/') else { return false };
    let host = &rest[..slash];
    let path = &rest[slash..];
    let Some(h) = host.strip_suffix(".hdslb.com") else { return false };
    if !h.starts_with('i') || h.len() < 2 || !h[1..].bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if path.contains('?') || path.contains('#') || path.contains(' ') {
        return false;
    }
    let lowp = path.to_ascii_lowercase();
    if !lowp.starts_with("/bfs/") {
        return false;
    }
    let exts = [".jpg", ".jpeg", ".png", ".webp"];
    let Some(ext) = exts.iter().find(|e| lowp.ends_with(*e)) else { return false };
    let stem = &path[5..path.len() - ext.len()];
    if stem.is_empty() {
        return false;
    }
    stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'/' || b == b'-')
}

/// 同 GET img：只代理 i*.hdslb.com/bfs 的封面图（缩略到 480w_300h_1c.jpg），带 bilibili Referer；失败 404 空响应。
pub fn handle_img(stream: &mut TcpStream, target: &str, head_only: bool) -> std::io::Result<()> {
    let u = query_param(target, "u").unwrap_or_default();
    if !img_url_ok(&u) {
        return write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad url"}), head_only);
    }
    let url = format!("{}@480w_300h_1c.jpg", u);
    let tmp = std::env::temp_dir().join(format!("xm-bili-img-{}-{}.jpg", std::process::id(), now_nanos()));
    let args: Vec<String> = vec![
        "-s".into(), "-L".into(), "--fail".into(), "--max-time".into(), "10".into(),
        "-A".into(), "Mozilla/5.0".into(), "-e".into(), "https://www.bilibili.com/".into(),
        "-o".into(), studio::norm_path(&tmp), url,
    ];
    let ok = crate::setup_svc::run_command(crate::setup_svc::curl_bin(), &args, &[], None).is_ok();
    let data = if ok { fs::read(&tmp).ok() } else { None };
    let _ = fs::remove_file(&tmp);
    match data {
        Some(b) if !b.is_empty() => write_raw(
            stream,
            200,
            "OK",
            &[("Content-Type".to_string(), "image/jpeg".to_string()), ("Cache-Control".to_string(), "private, max-age=86400".to_string())],
            &b,
            head_only,
        ),
        _ => write_raw(stream, 404, "Not Found", &[("Cache-Control".to_string(), "no-store".to_string())], b"", head_only),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn enc(v: &str) -> String {
        let mut out = String::new();
        for b in v.as_bytes() {
            let c = *b as char;
            if c.is_ascii_alphanumeric() || "-_.~/".contains(c) {
                out.push(c);
            } else {
                out.push_str(&format!("%{:02X}", b));
            }
        }
        out
    }

    fn tmp(tag: &str) -> PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-songs-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn prep(tag: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        let d = tmp(tag);
        let rt = d.join("runtime");
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        // 用默认 songsDir（空）→ <home>/songs；另外建一个「只读库」目录确认不会被删
        fs::create_dir_all(home.join("songs").join("del1")).unwrap();
        fs::write(home.join("songs").join("del1").join("song.json"), r#"{"title":"t"}"#).unwrap();
        fs::write(home.join("songs").join("del1").join("mix.wav"), b"x").unwrap();
        fs::create_dir_all(home.join("lib").join("ro1")).unwrap();
        fs::write(home.join("lib").join("ro1").join("song.json"), r#"{"title":"ro"}"#).unwrap();
        let lib = home.join("lib");
        (d, rt, home, lib)
    }

    #[test]
    fn song_delete_rules() {
        let (d, rt, home, _lib) = prep("del");
        // bad id
        for bad in [json!({}), json!({"id": "../x"}), json!({"id": "a/b"}), json!({"id": ".."}), json!({"id": 5})] {
            assert_eq!(handle_song_delete(&rt, &home, &bad), (400, json!({"ok": false, "error": "bad id"})), "{}", bad);
        }
        // 不存在 / 只读库里的歌 → 404（不会碰只读库）
        assert_eq!(handle_song_delete(&rt, &home, &json!({"id": "nope"})), (404, json!({"ok": false, "error": "不是歌库里的成品"})));
        assert_eq!(handle_song_delete(&rt, &home, &json!({"id": "ro1"})).0, 404);
        assert!(home.join("lib").join("ro1").join("song.json").exists());
        // 目录存在但没有 song.json → 404 不删
        fs::create_dir_all(home.join("songs").join("empty1")).unwrap();
        fs::write(home.join("songs").join("empty1").join("x.txt"), b"y").unwrap();
        assert_eq!(handle_song_delete(&rt, &home, &json!({"id": "empty1"})).0, 404);
        assert!(home.join("songs").join("empty1").join("x.txt").exists());
        // 正常删
        assert_eq!(handle_song_delete(&rt, &home, &json!({"id": "del1"})), (200, json!({"ok": true})));
        assert!(!home.join("songs").join("del1").exists());
        // 再用一次 → 404
        assert_eq!(handle_song_delete(&rt, &home, &json!({"id": "del1"})).0, 404);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn song_slim_keeps_only_finished_files() {
        let (d, rt, home, _lib) = prep("slim");
        let s = home.join("songs").join("del1");
        for sub in ["edit", "stems"] {
            fs::create_dir_all(s.join(sub)).unwrap();
            fs::write(s.join(sub).join("a.bin"), b"1").unwrap();
        }
        fs::write(s.join("mix.mp3"), b"m").unwrap();
        fs::write(s.join("original.flac"), b"o").unwrap();
        fs::write(s.join("cover.jpg"), b"c").unwrap();
        fs::write(s.join("status.json"), b"{}").unwrap();
        fs::write(s.join("recipe.json"), b"{}").unwrap();
        fs::write(s.join("dry.flac"), b"d").unwrap();
        assert_eq!(handle_song_slim(&rt, &home, &json!({"id": "../x"})).0, 400);
        assert_eq!(handle_song_slim(&rt, &home, &json!({"id": "nope"})).0, 404);
        let (st, j) = handle_song_slim(&rt, &home, &json!({"id": "del1"}));
        assert_eq!(st, 200);
        assert_eq!(j, json!({"ok": true, "removed": 4})); // edit, stems, recipe.json, dry.flac
        for k in ["song.json", "mix.wav", "mix.mp3", "original.flac", "cover.jpg", "status.json"] {
            assert!(s.join(k).exists(), "keep {}", k);
        }
        for k in ["edit", "stems", "recipe.json", "dry.flac"] {
            assert!(!s.join(k).exists(), "removed {}", k);
        }
        // 只读库不碰
        assert_eq!(handle_song_slim(&rt, &home, &json!({"id": "ro1"})).0, 404);
        assert!(home.join("lib").join("ro1").join("song.json").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn local_audio_info_rules() {
        let d = tmp("audio");
        let wav = d.join("a.WAV");
        fs::write(&wav, b"RIFF0000").unwrap();
        let raw = studio::norm_path(&wav);
        let (_, ct, sz) = local_audio_info(&raw).unwrap();
        assert_eq!(ct, "audio/wav");
        assert_eq!(sz, 8);
        for (name, ct) in [("b.mp3", "audio/mpeg"), ("c.flac", "audio/flac"), ("d.m4a", "audio/mp4"), ("e.aac", "audio/aac"), ("f.ogg", "audio/ogg")] {
            let p = d.join(name);
            fs::write(&p, b"x").unwrap();
            assert_eq!(local_audio_info(&studio::norm_path(&p)).unwrap().1, ct);
        }
        // 不支持的扩展名 / 无扩展名
        let txt = d.join("t.txt");
        fs::write(&txt, b"x").unwrap();
        assert_eq!(local_audio_info(&studio::norm_path(&txt)).unwrap_err(), (400, "不支持的音频格式".to_string()));
        // 不存在 / 非绝对 / 目录 → 404
        assert_eq!(local_audio_info(&studio::norm_path(&d.join("nope.wav"))).unwrap_err().0, 404);
        assert_eq!(local_audio_info("a.mp3").unwrap_err(), (404, "找不到音频文件".to_string()));
        assert_eq!(local_audio_info(&studio::norm_path(&d)).unwrap_err().0, 404);
        // 0 字节的合法扩展名 → info 正常，handler 会回 416
        let z = d.join("zero.mp3");
        fs::write(&z, b"").unwrap();
        assert_eq!(local_audio_info(&studio::norm_path(&z)).unwrap().2, 0);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn browse_lists_dirs_sorted_and_files_filtered() {
        let d = tmp("browse");
        let rt = d.join("runtime");
        let home = d.join("home");
        let base = d.join("lib");
        fs::create_dir_all(base.join("Bdir")).unwrap();
        fs::create_dir_all(base.join("Adir")).unwrap();
        fs::create_dir_all(base.join(".hidden")).unwrap();
        fs::write(base.join("song1.mp3"), b"12345").unwrap();
        fs::write(base.join("Song2.FLAC"), b"123").unwrap();
        fs::write(base.join("notes.txt"), b"txt").unwrap();
        fs::write(base.join(".hidden.mp3"), b"h").unwrap();
        fs::write(base.join("x.wav"), b"12").unwrap();
        // 对路径做 URL 编码（空格/中文）
        let q = format!("/api/dsh-xiaoman-cover/browse?path={}&ext=mp3,flac", enc(&studio::norm_path(&base)));
        let (st, j) = browse_core(&rt, &home, &q);
        assert_eq!(st, 200, "{}", j);
        assert_eq!(j["ok"], true);
        assert_eq!(j["dir"].as_str().unwrap().to_lowercase(), studio::norm_path(&base).to_lowercase());
        assert_eq!(j["parent"].as_str().unwrap().to_lowercase(), studio::norm_path(&d).to_lowercase());
        let dirs: Vec<String> = j["dirs"].as_array().unwrap().iter().map(|v| std::path::Path::new(v.as_str().unwrap()).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()).collect();
        assert_eq!(dirs, vec!["Adir".to_string(), "Bdir".to_string()]);
        let names: Vec<String> = j["files"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap().to_string()).collect();
        assert!(names.contains(&"song1.mp3".to_string()) && names.contains(&"Song2.FLAC".to_string()));
        assert!(!names.iter().any(|n| n == "notes.txt" || n == "x.wav" || n.starts_with(".hidden")));
        let f1 = j["files"].as_array().unwrap().iter().find(|v| v["name"] == "song1.mp3").unwrap();
        assert_eq!(f1["size"], 5);
        // 默认扩展名（不带 ext）：x.wav 也在，mp3/flac 也在，txt 不在
        let q2 = format!("/api/dsh-xiaoman-cover/browse?path={}", enc(&studio::norm_path(&base)));
        let (st2, j2) = browse_core(&rt, &home, &q2);
        assert_eq!(st2, 200);
        let names2: Vec<String> = j2["files"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap().to_string()).collect();
        assert!(names2.contains(&"x.wav".to_string()) && !names2.contains(&"notes.txt".to_string()));
        // 不存在的目录 → 400「读不了这个目录：」
        let q3 = format!("/api/dsh-xiaoman-cover/browse?path={}", enc(&studio::norm_path(&d.join("nope"))));
        let (st3, j3) = browse_core(&rt, &home, &q3);
        assert_eq!(st3, 400);
        assert!(j3["error"].as_str().unwrap().starts_with("读不了这个目录："), "{}", j3);
        // @corpus：没有 corpus-* → @drives 形态；建 corpus-1/corpus-2 → 取最新 corpus-2
        let (_, j4) = browse_core(&rt, &home, "/browse?path=@corpus");
        assert!(j4.get("places").is_some());
        let tr = home.join("voices").join("train");
        fs::create_dir_all(tr.join("corpus-1")).unwrap();
        fs::create_dir_all(tr.join("corpus-2")).unwrap();
        let (_, j5) = browse_core(&rt, &home, "/browse?path=@corpus");
        assert_eq!(j5["dir"].as_str().unwrap().to_lowercase(), studio::norm_path(&tr.join("corpus-2")).to_lowercase());
        // 单字母盘符参数：F → F:\ 形式（不实际列盘内容，只验证 pick 规则）
        assert_eq!(pick_browse_path(" f "), if cfg!(windows) { "F:\\".to_string() } else { "f".to_string() });
        assert_eq!(pick_browse_path("F:"), if cfg!(windows) { "F:\\".to_string() } else { "F:".to_string() });
        assert_eq!(pick_browse_path(" \"F:/x y\" "), "F:/x y");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn img_url_whitelist() {
        assert!(img_url_ok("https://i0.hdslb.com/bfs/archive/abc123.jpg"));
        assert!(img_url_ok("https://i2.hdslb.com/bfs/archive/a_b-c.d/e.png"));
        assert!(img_url_ok("https://i1.hdslb.com/bfs/x.JPEG"));
        assert!(img_url_ok("https://i0.hdslb.com/bfs/x.webp"));
        assert!(!img_url_ok("http://i0.hdslb.com/bfs/abc.jpg"));
        assert!(!img_url_ok("https://i0.hdslb.com/bfs/abc.gif"));
        assert!(!img_url_ok("https://i.hdslb.com/bfs/abc.jpg"));
        assert!(!img_url_ok("https://i0.evil.com/bfs/abc.jpg"));
        assert!(!img_url_ok("https://i0.hdslb.com/evil/abc.jpg"));
        assert!(!img_url_ok("https://i0.hdslb.com/bfs/abc.jpg?x=1"));
        assert!(!img_url_ok("https://i0.hdslb.com/bfs/abc def.jpg"));
        assert!(!img_url_ok("https://i0.hdslb.com/bfs/.jpg"));
        assert!(!img_url_ok("https://i0.hdslb.com/bfs/a\\b.jpg"));
        assert!(!img_url_ok(""));
    }
}
