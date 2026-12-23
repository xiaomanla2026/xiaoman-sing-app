//! 2026-12-22 Phase 3 · Batch 10b：`POST /song-import`（本地音频导入成品库）与 `POST /local-scan`（扫描本地音频文件/目录，上限 300）。
//!
//! 对照 index.ts song-import（941–981）与 local-scan（844–877）；歌名/歌手解析用 `titles`（移植 lyricsMatch.ts + cleanTitle）。
//! song-import：扩展名 wav/mp3/flac/m4a/aac/ogg（忽略大小写）；id = `orig-<safe>`（safe = base 把非 [\w\u4e00-\u9fa5.-] 的连续字符换 '-'，取前 50 字符，空→song）；
//!   若已有 `songs/<id>/song.json` 且来源不是同一个文件 → `orig-<safe>-<sha1(resolve(file).toLowerCase() + "|" + size + "|" + mtimeMs) 前 8 位>`；
//!   拷贝到 `<dir>/original<ext>`；song.json 合并旧内容（保留 lyrics/lyricsFrom/bpm/beats/downbeats/sections/durationSec/keyShift，再按 TS 规则设置 title/artist/who/kind/source/durationSec/learnedAt）；
//! local-scan：path 必须绝对且存在；文件须为音频否则 400「不是支持的音频文件」；目录最多下钻两层（walk(root,2)，跳过 . 开头目录与 node_modules），
//!   目录项按名字排序（TS localeCompare，这里用码点序近似），上限 300 条并 truncated=out.len()>=300；每条 {path,title,artist}（parseArtistTitle，title 空回退 base）。
//! 差异：写回的 song.json 键序按 serde_json 排序（TS 保留 prev 插入顺序）；resolve 用词法规范化 + Windows 小写（同 TS）；mtimeMs 为 f64 毫秒。

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::shell_http::library_dirs;
use crate::studio;
use crate::titles;

const MAX_SCAN: usize = 300;
const AUDIO_EXTS: [&str; 6] = ["wav", "mp3", "flac", "m4a", "aac", "ogg"];

fn tail_chars(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    c[c.len().saturating_sub(n)..].iter().collect()
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

fn is_abs_like(raw: &str) -> bool {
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

/// 同 TS resolve(v)（Windows 下再接 toLowerCase）：绝对化 + 词法规范化 + norm_path + 小写。
fn resolve_lower(v: &str) -> String {
    let pb = PathBuf::from(v);
    let abs = if pb.is_absolute() { pb } else { std::env::current_dir().unwrap_or_default().join(pb) };
    let s = studio::norm_path(&normalize_lexical(&abs));
    if cfg!(windows) { s.to_lowercase() } else { s }
}

/// 同 `base.replace(/[^\w\u4e00-\u9fa5.-]+/g, '-').slice(0, 50) || 'song'`（\w = [A-Za-z0-9_]）。
pub fn safe_name(base: &str) -> String {
    let mut out = String::new();
    let mut in_bad = false;
    for ch in base.chars() {
        let ok = ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || ch == '-' || ('\u{4e00}'..='\u{9fa5}').contains(&ch);
        if ok {
            if in_bad {
                out.push('-');
                in_bad = false;
            }
            out.push(ch);
        } else {
            in_bad = true;
        }
    }
    if in_bad {
        out.push('-');
    }
    let cut: String = out.chars().take(50).collect();
    if cut.is_empty() { "song".to_string() } else { cut }
}

fn file_name_of(f: &str) -> String {
    f.rsplit(['/', '\\']).next().unwrap_or(f).to_string()
}

/// 音频扩展名（含点、小写），不在 wav/mp3/flac/m4a/aac/ogg → None。
fn audio_ext_dot(file: &str) -> Option<String> {
    let name = file_name_of(file);
    let idx = name.rfind('.')?;
    let ext = name[idx..].to_ascii_lowercase();
    if AUDIO_EXTS.contains(&ext.trim_start_matches('.')) && ext.len() >= 2 {
        Some(ext)
    } else {
        None
    }
}

fn is_audio_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    AUDIO_EXTS.iter().any(|e| low.ends_with(&format!(".{}", e)))
}

/// 标准 SHA-1（FIPS 180-4）：给 song-import 的 id 冲突后缀用。
pub fn sha1_hex(data: &[u8]) -> String {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let ml = (data.len() as u64).wrapping_mul(8);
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

/// JS `String(number)` 近似（整数不带小数点）。
fn js_num_str(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9.0e15 {
        format!("{}", v as i64)
    } else {
        format!("{}", v)
    }
}

fn js_number(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                Some(0.0)
            } else {
                t.parse::<f64>().ok()
            }
        }
        Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
        Some(Value::Null) | None => Some(0.0),
        _ => None,
    }
}

/// 同 `Number(x) || 0`：NaN/非有限/0 → 0。
fn num_or_zero(v: Option<&Value>) -> f64 {
    js_number(v).map(|n| if n.is_finite() { n } else { 0.0 }).filter(|n| *n != 0.0).unwrap_or(0.0)
}

fn f64_value(v: f64) -> Value {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9.0e15 {
        json!(v as i64)
    } else if v.is_finite() {
        json!(v)
    } else {
        Value::Null
    }
}

fn mtime_ms(md: &fs::Metadata) -> f64 {
    md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// 同 POST /song-import：把本地音频复制进成品库（原始翻唱目录 `orig-*`）并写 song.json；同一文件重复导入保留旧歌词/音频分析字段。
pub fn handle_song_import(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let file = body.get("file").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let Some(ext) = audio_ext_dot(&file) else {
        return (400, json!({"ok": false, "error": "没找到这个音频文件"}));
    };
    let src_path = PathBuf::from(&file);
    if !src_path.exists() {
        return (400, json!({"ok": false, "error": "没找到这个音频文件"}));
    }
    let settings = studio::load_settings(data_dir, runtime_dir);
    let root = library_dirs(data_dir, &settings).into_iter().next().unwrap_or_else(|| data_dir.join("songs"));
    let fname = file_name_of(&file);
    // ext 是从 fname 尾部取的「点+扩展名」（小写，ASCII 字节数与原扩展名相同），直接按字节长度去掉后缀
    let base = fname[..fname.len() - ext.len()].to_string();
    let safe = safe_name(&base);
    let mut id = format!("orig-{}", safe);
    let first_target = root.join(&id).join(format!("original{}", ext));
    let same_file = first_target.exists() && resolve_lower(&file) == resolve_lower(&studio::norm_path(&first_target));
    if root.join(&id).join("song.json").exists() && !same_file {
        let md = match fs::metadata(&src_path) {
            Ok(m) => m,
            Err(_) => return (400, json!({"ok": false, "error": "没找到这个音频文件"})),
        };
        let stamp = format!("{}|{}|{}", resolve_lower(&file), md.len(), js_num_str(mtime_ms(&md)));
        let h = sha1_hex(stamp.as_bytes());
        id = format!("orig-{}-{}", safe, &h[..8]);
    }
    let dir = root.join(&id);
    let target = dir.join(format!("original{}", ext));
    if let Err(e) = fs::create_dir_all(&dir) {
        return (500, json!({"ok": false, "error": tail_chars(&e.to_string(), 160)}));
    }
    if resolve_lower(&file) != resolve_lower(&studio::norm_path(&target)) {
        if let Err(e) = fs::copy(&src_path, &target) {
            return (500, json!({"ok": false, "error": tail_chars(&e.to_string(), 160)}));
        }
    }
    let body_title = body.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let parsed = titles::parse_artist_title(if body_title.is_empty() { &base } else { &body_title });
    let title = titles::clean_title(if parsed.1.is_empty() { &base } else { &parsed.1 });
    let artist = parsed.0;
    let prev: Map<String, Value> = fs::read_to_string(dir.join("song.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut merged = prev.clone();
    for k in ["lyrics", "lyricsFrom", "bpm", "beats", "downbeats", "sections", "durationSec", "keyShift"] {
        if let Some(v) = prev.get(k) {
            if !v.is_null() {
                merged.insert(k.to_string(), v.clone());
            }
        }
    }
    let prev_artist = prev.get("artist").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let out_artist = if artist.is_empty() { prev_artist } else { artist };
    let prev_source = match prev.get("source") {
        Some(v) if !v.is_null() => v.clone(),
        _ => json!("local"),
    };
    merged.insert("title".to_string(), json!(title));
    merged.insert("artist".to_string(), json!(out_artist));
    merged.insert("who".to_string(), json!("本地"));
    merged.insert("kind".to_string(), json!("original"));
    merged.insert("source".to_string(), prev_source);
    merged.insert("durationSec".to_string(), f64_value(num_or_zero(prev.get("durationSec"))));
    let la = js_number(prev.get("learnedAt")).filter(|n| n.is_finite() && *n != 0.0);
    merged.insert("learnedAt".to_string(), match la { Some(x) => f64_value(x), None => json!(now_ms()) });
    let text = match serde_json::to_string_pretty(&Value::Object(merged)) {
        Ok(t) => t,
        Err(e) => return (500, json!({"ok": false, "error": e.to_string()})),
    };
    if let Err(e) = fs::write(dir.join("song.json"), text) {
        return (500, json!({"ok": false, "error": tail_chars(&e.to_string(), 160)}));
    }
    // 注意：artist 字段返回值用合并后的 artist（同 TS merged.artist）
    (200, json!({"ok": true, "id": id, "title": title, "artist": out_artist}))
}

// ---------- POST /local-scan ----------

fn push_scan_file(out: &mut Vec<Value>, f: &str) {
    if out.len() >= MAX_SCAN {
        return;
    }
    let name = file_name_of(f);
    let base = match name.rfind('.') {
        Some(i) if i > 0 => name[..i].to_string(),
        _ => name.clone(),
    };
    let (artist, title0) = titles::parse_artist_title(&base);
    let title = if title0.is_empty() { base } else { title0 };
    out.push(json!({"path": f, "title": title, "artist": artist}));
}

fn walk_scan(dir: &Path, depth: i32, out: &mut Vec<Value>) {
    if out.len() >= MAX_SCAN {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut es: Vec<(String, PathBuf, bool, bool)> = Vec::new();
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        es.push((e.file_name().to_string_lossy().to_string(), e.path(), ft.is_file(), ft.is_dir()));
    }
    es.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, fp, is_file, is_dir) in es {
        if out.len() >= MAX_SCAN {
            return;
        }
        if is_file && is_audio_name(&name) {
            push_scan_file(out, &studio::norm_path(&fp));
        } else if is_dir && depth > 0 && !name.starts_with('.') && name != "node_modules" {
            walk_scan(&fp, depth - 1, out);
        }
    }
}

/// 同 POST /local-scan：扫描本地音频文件或目录（目录两层），返回 `{ok:true, files:[{path,title,artist}], truncated}`。
pub fn handle_local_scan(_runtime_dir: &Path, _data_dir: &Path, body: &Value) -> (u16, Value) {
    let raw = body.get("path").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if raw.is_empty() || !is_abs_like(&raw) || !Path::new(&raw).exists() {
        return (400, json!({"ok": false, "error": "找不到这个文件或文件夹"}));
    }
    let md = match fs::metadata(&raw) {
        Ok(m) => m,
        Err(e) => return (500, json!({"ok": false, "error": tail_chars(&e.to_string(), 160)})),
    };
    let mut out: Vec<Value> = Vec::new();
    if md.is_file() {
        if !is_audio_name(&file_name_of(&raw)) {
            return (400, json!({"ok": false, "error": "不是支持的音频文件"}));
        }
        push_scan_file(&mut out, &raw);
    } else if md.is_dir() {
        walk_scan(Path::new(&raw), 2, &mut out);
    } else {
        return (400, json!({"ok": false, "error": "找不到这个文件或文件夹"}));
    }
    let truncated = out.len() >= MAX_SCAN;
    (200, json!({"ok": true, "files": out, "truncated": truncated}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-lib-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(d.join("runtime").join("plugin").join("assets")).unwrap();
        fs::create_dir_all(d.join("home")).unwrap();
        d
    }

    #[test]
    fn sha1_and_safe_name() {
        assert_eq!(sha1_hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(sha1_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
        assert_eq!(safe_name("张靓颖 - 玲珑"), "张靓颖---玲珑");
        assert_eq!(safe_name("A_B.c-d  e"), "A_B.c-d-e"); // 连续坏字符合成一个 '-'
        assert_eq!(safe_name("///"), "-");
        assert_eq!(safe_name(""), "song");
        assert_eq!(safe_name("   "), "-");
        let long = "歌".repeat(60);
        assert_eq!(safe_name(&long).chars().count(), 50);
        assert_eq!(audio_ext_dot("F:/a/b.MP3").as_deref(), Some(".mp3"));
        assert_eq!(audio_ext_dot("F:/a/b.txt"), None);
        assert_eq!(audio_ext_dot("F:/a/b"), None);
        assert!(is_audio_name("x.FLAC"));
        assert!(!is_audio_name("x.txt"));
    }

    #[test]
    fn song_import_new_again_and_conflict() {
        let d = tmp("import");
        let rt = d.join("runtime");
        let home = d.join("home");
        let src = d.join("src");
        fs::create_dir_all(&src).unwrap();
        let file = src.join("张靓颖 - 玲珑.mp3");
        fs::write(&file, b"abc").unwrap();
        let f = studio::norm_path(&file);
        let (st, j) = handle_song_import(&rt, &home, &json!({"file": f}));
        assert_eq!(st, 200, "{}", j);
        let id = j["id"].as_str().unwrap().to_string();
        assert_eq!(id, "orig-张靓颖---玲珑");
        assert_eq!(j["title"], "玲珑");
        assert_eq!(j["artist"], "张靓颖");
        let dir = home.join("songs").join(&id);
        let song: Value = serde_json::from_str(&fs::read_to_string(dir.join("song.json")).unwrap()).unwrap();
        assert_eq!(song["title"], "玲珑");
        assert_eq!(song["artist"], "张靓颖");
        assert_eq!(song["who"], "本地");
        assert_eq!(song["kind"], "original");
        assert_eq!(song["source"], "local");
        assert_eq!(song["durationSec"], 0);
        assert!(song["learnedAt"].as_u64().unwrap() > 1_700_000_000_000);
        assert_eq!(fs::read(dir.join("original.mp3")).unwrap(), b"abc");
        // 同 TS：用外部来源的同一文件再导 → firstTarget 是库里的 original.mp3，来源 != 它 → sameFile=false → id 变成带 8 位 hash 的另一个目录
        let old_text = fs::read_to_string(dir.join("song.json")).unwrap();
        let (st, jh) = handle_song_import(&rt, &home, &json!({"file": f}));
        assert_eq!(st, 200, "{}", jh);
        let idh = jh["id"].as_str().unwrap().to_string();
        assert!(idh.starts_with("orig-张靓颖---玲珑-"), "{}", idh);
        assert_eq!(idh.len(), "orig-张靓颖---玲珑-".len() + 8);
        assert!(idh.rsplit('-').next().unwrap().chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(idh, id);
        assert_eq!(fs::read_to_string(dir.join("song.json")).unwrap(), old_text); // 原目录不动
        // 往 hash 目录写旧歌词/分析字段，再导同一来源（稳定同 id）：prev 合并保留歌词等，title 更新，artist 空时保留旧值
        let hdir = home.join("songs").join(&idh);
        let mut hs: Value = serde_json::from_str(&fs::read_to_string(hdir.join("song.json")).unwrap()).unwrap();
        hs["lyrics"] = json!([{"start": 2.0, "text": "y"}]);
        hs["lyricsFrom"] = json!({"found": true, "source": "qq"});
        hs["bpm"] = json!(120);
        hs["durationSec"] = json!(123.4);
        hs["learnedAt"] = json!(111);
        hs["source"] = json!("bilibili");
        fs::write(hdir.join("song.json"), serde_json::to_string_pretty(&hs).unwrap()).unwrap();
        let (st, jh2) = handle_song_import(&rt, &home, &json!({"file": f, "title": "又改名"}));
        assert_eq!(st, 200, "{}", jh2);
        assert_eq!(jh2["id"], idh.as_str());
        assert_eq!(jh2["title"], "又改名");
        assert_eq!(jh2["artist"], "张靓颖");
        let hs2: Value = serde_json::from_str(&fs::read_to_string(hdir.join("song.json")).unwrap()).unwrap();
        assert_eq!(hs2["lyrics"][0]["text"], "y");
        assert_eq!(hs2["lyricsFrom"]["source"], "qq");
        assert_eq!(hs2["bpm"], 120);
        assert_eq!(hs2["durationSec"], 123.4);
        assert_eq!(hs2["learnedAt"], 111);
        assert_eq!(hs2["source"], "bilibili");
        assert_eq!(hs2["artist"], "张靓颖");
        // 同名但不同文件（另一目录、不同大小）→ 另一个 hash 后缀 id，不覆盖已有目录
        let src2 = d.join("src2");
        fs::create_dir_all(&src2).unwrap();
        let file2 = src2.join("张靓颖 - 玲珑.mp3");
        fs::write(&file2, b"abcdef").unwrap();
        let (st, j2) = handle_song_import(&rt, &home, &json!({"file": studio::norm_path(&file2)}));
        assert_eq!(st, 200, "{}", j2);
        let id2 = j2["id"].as_str().unwrap().to_string();
        assert!(id2.starts_with("orig-张靓颖---玲珑-"), "{}", id2);
        assert_eq!(id2.len(), "orig-张靓颖---玲珑-".len() + 8);
        assert_ne!(id2, id);
        assert_ne!(id2, idh);
        assert_eq!(fs::read(home.join("songs").join(&id2).join("original.mp3")).unwrap(), b"abcdef");
        assert_eq!(fs::read(dir.join("original.mp3")).unwrap(), b"abc");
        // 不合法：不存在 / 非音频扩展名 / 无扩展名 / 空
        assert_eq!(handle_song_import(&rt, &home, &json!({"file": studio::norm_path(&src.join("nope.mp3"))})), (400, json!({"ok": false, "error": "没找到这个音频文件"})));
        let txt = src.join("a.txt");
        fs::write(&txt, b"x").unwrap();
        assert_eq!(handle_song_import(&rt, &home, &json!({"file": studio::norm_path(&txt)})).0, 400);
        assert_eq!(handle_song_import(&rt, &home, &json!({})).0, 400);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn local_scan_files_recursion_and_truncation() {
        let d = tmp("scan");
        let rt = d.join("runtime");
        let home = d.join("home");
        let root = d.join("music");
        fs::create_dir_all(root.join("sub").join("deep").join("deeper")).unwrap();
        fs::create_dir_all(root.join(".hidden")).unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::create_dir_all(root.join("plain")).unwrap();
        fs::write(root.join("张靓颖 - 玲珑.mp3"), b"1").unwrap();
        fs::write(root.join("01. 歌名.wav"), b"1").unwrap();
        fs::write(root.join("notes.txt"), b"1").unwrap();
        fs::write(root.join("sub").join("x.flac"), b"1").unwrap();
        fs::write(root.join("sub").join("deep").join("y.mp3"), b"1").unwrap();
        fs::write(root.join("sub").join("deep").join("deeper").join("z.mp3"), b"1").unwrap(); // 第三层不收
        fs::write(root.join(".hidden").join("h.mp3"), b"1").unwrap();
        fs::write(root.join("node_modules").join("n.mp3"), b"1").unwrap();
        fs::write(root.join("plain").join("a.mp3"), b"1").unwrap();
        let (st, j) = handle_local_scan(&rt, &home, &json!({"path": studio::norm_path(&root)}));
        assert_eq!(st, 200, "{}", j);
        assert_eq!(j["ok"], true);
        assert_eq!(j["truncated"], false);
        let files = j["files"].as_array().unwrap();
        let names: Vec<String> = files.iter().map(|f| file_name_of(f["path"].as_str().unwrap())).collect();
        let mut sn = names.clone();
        sn.sort();
        assert_eq!(sn, vec!["01. 歌名.wav", "a.mp3", "x.flac", "y.mp3", "张靓颖 - 玲珑.mp3"]);
        let get = |name: &str| files.iter().find(|f| file_name_of(f["path"].as_str().unwrap()) == name).unwrap();
        assert_eq!(get("张靓颖 - 玲珑.mp3")["title"], "玲珑");
        assert_eq!(get("张靓颖 - 玲珑.mp3")["artist"], "张靓颖");
        assert_eq!(get("01. 歌名.wav")["title"], "01. 歌名"); // local-scan 不去曲目编号
        assert_eq!(get("01. 歌名.wav")["artist"], "");
        assert_eq!(get("x.flac")["title"], "x");
        // 单文件 / 非音频 / 不存在 / 相对路径
        let f1 = root.join("张靓颖 - 玲珑.mp3");
        let (st, j) = handle_local_scan(&rt, &home, &json!({"path": studio::norm_path(&f1)}));
        assert_eq!(st, 200);
        assert_eq!(j["files"].as_array().unwrap().len(), 1);
        assert_eq!(j["files"][0]["path"], studio::norm_path(&f1));
        assert_eq!(handle_local_scan(&rt, &home, &json!({"path": studio::norm_path(&root.join("notes.txt"))})), (400, json!({"ok": false, "error": "不是支持的音频文件"})));
        assert_eq!(handle_local_scan(&rt, &home, &json!({"path": studio::norm_path(&d.join("nope"))})), (400, json!({"ok": false, "error": "找不到这个文件或文件夹"})));
        assert_eq!(handle_local_scan(&rt, &home, &json!({"path": "relative.mp3"})).0, 400);
        assert_eq!(handle_local_scan(&rt, &home, &json!({})).0, 400);
        // 305 个文件 → 300 条 + truncated true
        let many = d.join("many");
        fs::create_dir_all(&many).unwrap();
        for i in 0..305 {
            fs::write(many.join(format!("f{:03}.mp3", i)), b"").unwrap();
        }
        let (st, j) = handle_local_scan(&rt, &home, &json!({"path": studio::norm_path(&many)}));
        assert_eq!(st, 200);
        assert_eq!(j["files"].as_array().unwrap().len(), 300);
        assert_eq!(j["truncated"], true);
        let _ = fs::remove_dir_all(&d);
    }
}
