//! 2027-01-01：作品卡「保存成品音频 / 保存封面图」改为后端直接写盘（不走浏览器下载）。
//!
//! 默认导出目录 = `<dataDir>/exports/`（软件自己的数据目录下），同名文件覆盖。
//! POST /api/dsh-xiaoman-cover/export {id, kind: "audio" | "cover"}
//! → {ok, path, dir, name, size, kind}
//! 保存后用已有的 POST /reveal {path: dir} 打开这个文件夹。

use crate::http::handlers::{library_dirs, locate_dir, read_settings, valid_id};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// 文件名里不能出现的字符（Windows 最严）：\ / : * ? " < > | 和控制字符 → 下划线；去掉首尾空白/点号。
pub fn safe_file_stem(title: &str) -> String {
    let raw = title.trim();
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            out.push('_');
        } else {
            out.push(c);
        }
    }
    let out = out.trim().trim_end_matches(|c| c == '.' || c == ' ').to_string();
    let out: String = out.chars().take(60).collect();
    if out.is_empty() { "小满的歌".to_string() } else { out }
}

/// 成品音频只认 mix.flac → mix.mp3 → mix.wav → mix.m4a；找不到就是还没学成（不拿 original.* 冒充成品）。
fn find_mix_file(dir: &Path) -> Option<PathBuf> {
    for n in ["mix.flac", "mix.mp3", "mix.wav", "mix.m4a"] {
        let p = dir.join(n);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn ext_of(p: &Path) -> String {
    p.extension().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// 封面字节 + 扩展名：先找这首歌所在目录（含只读第二歌库）、songs_root/id、cover-cache 里已经生成/缓存的封面文件，再找 BV 缓存，最后默认封面。
fn find_cover_bytes(dd: &Path, runtime_dir: &Path, song_dir: &Path, songs_root: &Path, id: &str, song: &Value) -> Option<(Vec<u8>, String)> {
    let dirs = [song_dir.to_path_buf(), songs_root.join(id), dd.join("cover-cache").join(id)];
    for cover_dir in dirs.iter() {
        for n in ["cover.online.jpg", "cover.gen.jpg", "cover.jpg", "cover.jpeg", "cover.png", "cover.webp"] {
            let p = cover_dir.join(n);
            if let Ok(b) = fs::read(&p) {
                if !b.is_empty() {
                    return Some((b, ext_of(&p)));
                }
            }
        }
    }
    let source = song.get("source").and_then(|v| v.as_str()).unwrap_or("");
    if let Some(bv) = crate::covers_svc::bvid_of(id, source) {
        if let Some(b) = crate::covers_svc::covers_get(dd, &bv) {
            if !b.is_empty() {
                return Some((b, "jpg".to_string()));
            }
        }
    }
    let def = runtime_dir.join("plugin").join("assets").join("default-cover.jpg");
    if let Ok(b) = fs::read(&def) {
        if !b.is_empty() {
            return Some((b, "jpg".to_string()));
        }
    }
    None
}

/// 先写同目录临时名，成功后再 rename 换上去：中途失败/磁盘满不会把上一次好的导出弄坏。返回写入字节数。
fn write_atomic(target: &Path, write: impl FnOnce(&Path) -> std::io::Result<()>) -> std::io::Result<u64> {
    let pid = std::process::id();
    let tmp = target.with_file_name(format!("{}.tmp-{}", target.file_name().and_then(|s| s.to_str()).unwrap_or("export"), pid));
    let _ = fs::remove_file(&tmp);
    let res = (|| -> std::io::Result<u64> {
        write(&tmp)?;
        let n = fs::metadata(&tmp)?.len();
        if fs::rename(&tmp, target).is_err() {
            let _ = fs::remove_file(target);
            fs::rename(&tmp, target)?;
        }
        Ok(n)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

pub fn handle_export(dd: &Path, runtime_dir: &Path, b: &Value) -> (u16, Value) {
    let id = b.get("id").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).unwrap_or_default();
    if !valid_id(&id) {
        return (400, json!({"ok": false, "error": "歌曲 id 不对"}));
    }
    let kind = b.get("kind").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if kind != "audio" && kind != "cover" {
        return (400, json!({"ok": false, "error": "kind 只能是 audio 或 cover"}));
    }
    let settings = read_settings(dd);
    let dirs = library_dirs(dd, &settings);
    let Some(dir) = locate_dir(&dirs, &id) else {
        return (404, json!({"ok": false, "error": "找不到这首歌"}));
    };
    let song: Value = fs::read_to_string(dir.join("song.json"))
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(Value::Null);
    let title = song.get("title").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| id.clone());
    let stem = safe_file_stem(&title);
    let songs_root = dirs[0].clone();

    let exports_dir = dd.join("exports");
    if let Err(e) = fs::create_dir_all(&exports_dir) {
        return (500, json!({"ok": false, "error": format!("建不了导出目录：{}", e)}));
    }
    let name: String;
    let size: u64;
    match kind.as_str() {
        "audio" => {
            let Some(file) = find_mix_file(&dir) else {
                return (404, json!({"ok": false, "error": "这首歌还没有成品音频（还没学成，或这是原曲）"}));
            };
            if fs::metadata(&file).map(|m| m.len()).unwrap_or(0) == 0 {
                return (500, json!({"ok": false, "error": "成品音频是空文件"}));
            }
            let ext = { let e = ext_of(&file); if e.is_empty() { "flac".to_string() } else { e } };
            name = format!("{} - 小满翻唱.{}", stem, ext);
            let target = exports_dir.join(&name);
            match write_atomic(&target, |tmp| fs::copy(&file, tmp).map(|_| ())) {
                Ok(n) => size = n,
                Err(e) => return (500, json!({"ok": false, "error": format!("写文件失败：{}", e)})),
            }
        }
        _ => {
            let Some((bytes, ext)) = find_cover_bytes(dd, runtime_dir, &dir, &songs_root, &id, &song) else {
                return (404, json!({"ok": false, "error": "这首歌还没有封面图"}));
            };
            name = format!("{} - 封面.{}", stem, ext);
            let target = exports_dir.join(&name);
            match write_atomic(&target, |tmp| fs::write(tmp, &bytes)) {
                Ok(n) => size = n,
                Err(e) => return (500, json!({"ok": false, "error": format!("写文件失败：{}", e)})),
            }
        }
    }
    let target = exports_dir.join(&name);
    (
        200,
        json!({
            "ok": true,
            "kind": kind,
            "name": name,
            "path": crate::studio::norm_path(&target),
            "dir": crate::studio::norm_path(&exports_dir),
            "size": size,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(tag: &str) -> PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-export-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_song(dd: &Path, id: &str, title: &str, files: &[(&str, &[u8])]) {
        let dir = dd.join("songs").join(id);
        fs::create_dir_all(&dir).unwrap();
        let meta = json!({"title": title, "artist": "测试", "audio": "mix.flac"});
        fs::write(dir.join("song.json"), meta.to_string()).unwrap();
        for (n, b) in files {
            fs::write(dir.join(n), b).unwrap();
        }
    }

    #[test]
    fn export_audio_and_cover_to_exports_dir() {
        let dd = tmp("ok");
        let rt = tmp("rt");
        make_song(&dd, "t1", "太阳", &[("mix.flac", b"AUDIO-BYTES"), ("cover.online.jpg", b"JPG-BYTES")]);
        let (st, j) = handle_export(&dd, &rt, &json!({"id": "t1", "kind": "audio"}));
        assert_eq!(st, 200, "{}", j);
        assert_eq!(j["name"], "太阳 - 小满翻唱.flac");
        assert_eq!(j["size"], 11);
        let p = dd.join("exports").join("太阳 - 小满翻唱.flac");
        assert_eq!(fs::read(&p).unwrap(), b"AUDIO-BYTES");

        let (st, j) = handle_export(&dd, &rt, &json!({"id": "t1", "kind": "cover"}));
        assert_eq!(st, 200, "{}", j);
        assert_eq!(j["name"], "太阳 - 封面.jpg");
        assert_eq!(fs::read(dd.join("exports").join("太阳 - 封面.jpg")).unwrap(), b"JPG-BYTES");
        let _ = fs::remove_dir_all(&dd);
        let _ = fs::remove_dir_all(&rt);
    }

    #[test]
    fn export_audio_sanitizes_name_and_rejects_no_mix() {
        let dd = tmp("fallback");
        let rt = tmp("rt2");
        make_song(&dd, "t2", "A/B:C*?\"<>|D", &[("mix.mp3", b"MP3")]);
        let (st, j) = handle_export(&dd, &rt, &json!({"id": "t2", "kind": "audio"}));
        assert_eq!(st, 200, "{}", j);
        assert_eq!(j["name"], "A_B_C______D - 小满翻唱.mp3");
        assert_eq!(fs::read(dd.join("exports").join("A_B_C______D - 小满翻唱.mp3")).unwrap(), b"MP3");
        // 只有 original.*（原曲 / 还没学成）不能拿原唱冒充成品
        make_song(&dd, "t3", "晴天", &[("original.mp3", b"ORIG")]);
        let (st, j) = handle_export(&dd, &rt, &json!({"id": "t3", "kind": "audio"}));
        assert_eq!(st, 404, "{}", j);
        assert!(!dd.join("exports").join("晴天 - 小满翻唱.mp3").exists());
        // 只读第二歌库：封面在歌自己的目录里也能找到（不是只看 songsDir/id）
        let dd2 = tmp("ro");
        let rt2 = tmp("rt2b");
        let ext = dd2.join("extlib");
        let sdir = ext.join("ro-1");
        fs::create_dir_all(&sdir).unwrap();
        fs::write(sdir.join("song.json"), json!({"title": "外部歌", "audio": "mix.flac"}).to_string()).unwrap();
        fs::write(sdir.join("mix.flac"), b"MIX2").unwrap();
        fs::write(sdir.join("cover.online.jpg"), b"EXTCOVER").unwrap();
        fs::write(dd2.join("settings.json"), json!({"libraries": [ext.to_string_lossy()]}).to_string()).unwrap();
        let (st, j) = handle_export(&dd2, &rt2, &json!({"id": "ro-1", "kind": "cover"}));
        assert_eq!(st, 200, "{}", j);
        assert_eq!(fs::read(dd2.join("exports").join("外部歌 - 封面.jpg")).unwrap(), b"EXTCOVER");
        let _ = fs::remove_dir_all(&dd);
        let _ = fs::remove_dir_all(&rt);
        let _ = fs::remove_dir_all(&dd2);
        let _ = fs::remove_dir_all(&rt2);
    }

    #[test]
    fn export_cover_falls_back_to_default() {
        let dd = tmp("defcover");
        let rt = tmp("rt3");
        make_song(&dd, "t3", "晴天", &[("mix.flac", b"A")]);
        fs::create_dir_all(rt.join("plugin").join("assets")).unwrap();
        fs::write(rt.join("plugin").join("assets").join("default-cover.jpg"), b"DEF").unwrap();
        let (st, j) = handle_export(&dd, &rt, &json!({"id": "t3", "kind": "cover"}));
        assert_eq!(st, 200, "{}", j);
        assert_eq!(fs::read(dd.join("exports").join("晴天 - 封面.jpg")).unwrap(), b"DEF");
        let _ = fs::remove_dir_all(&dd);
        let _ = fs::remove_dir_all(&rt);
    }

    #[test]
    fn export_rejects_bad_input() {
        let dd = tmp("bad");
        let rt = tmp("rt4");
        fs::create_dir_all(dd.join("songs")).unwrap();
        let (st, _) = handle_export(&dd, &rt, &json!({"id": "../x", "kind": "audio"}));
        assert_eq!(st, 400);
        let (st, _) = handle_export(&dd, &rt, &json!({"id": "nope", "kind": "audio"}));
        assert_eq!(st, 404);
        let (st, _) = handle_export(&dd, &rt, &json!({"id": "nope", "kind": "video"}));
        assert_eq!(st, 400);
        let _ = fs::remove_dir_all(&dd);
        let _ = fs::remove_dir_all(&rt);
    }
}
