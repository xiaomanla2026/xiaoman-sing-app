//! 2026-12-22 Phase 3 · Batch 10c：在线歌词匹配（`POST /local-lyrics`、`POST /lyrics-match`）直答。
//!
//! 对照 index.ts 的 `lyrFind`（780–843 附近）与 local-lyrics / lyrics-match 两个路由：
//!   - parseArtistTitle(title0) → title；artist = artist0.trim() || parsed.artist；want = lyrBare(title)；want 为空直接返回空结果；
//!   - QQ 音乐优先（总时限 12 秒内）：curl GET `https://c.y.qq.com/soso/fcgi-bin/client_search_cp?w=<encodeURIComponent(want + " " + artist)>&format=json&n=8&cr=1&t=0`
//!     （UA Mozilla/5.0、Referer https://y.qq.com/、单请求超时 6 秒）→ `data.song.list` 前 5 个：songname/singer[].name 经 acceptLyricCandidate 过滤、songmid 非空 →
//!     GET `https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid=<enc>&format=json&nobase64=1&g_tk=5381` → lyric 把 `<br>` 换 `\n` → parseLrcLines；≥6 行即采用（source "qq"、matched "名 - 歌手1/歌手2"）；任何异常换网易云/结束；
//!   - 网易云兜底（仅当 QQ 没结果、artist 非空、未过 12 秒）：GET `https://music.163.com/api/search/get?s=<enc(want + " " + artist)>&type=1&limit=6`（UA、Referer https://music.163.com/）→
//!     `result.songs` 前 5 个（name/artists[].name，同样 acceptLyricCandidate）→ GET `https://music.163.com/api/song/lyric?id=<enc(id)>&lv=1&tv=-1` → `lrc.lyric` → parseLrcLines；≥6 行采用（source "net"）；
//!   - local-lyrics：`{title, artist}` → `{ok:true, found, lyrics, source, matched}`；
//!   - lyrics-match：`{id}`（valid_id + 在 settings.songsDir 下；读不到 song.json → 404「这首不在本机歌库」）；已有非空 lyrics → `{ok:true, found:true, cached:true, lyrics}`；
//!     否则用 song.title/song.artist 匹配：无结果 → `{ok:true, found:false, lyrics:[]}`；有结果 → 写回 song.lyrics、空 artist 时补 parsed.artist、song.lyricsFrom={found:true,source,method:"lrc-title",matched,reason:null} → 写 song.json → `{ok:true, found:true, source, matched, lyrics}`。
//! 差异：HTTP 用 curl 子进程（无 TLS 客户端依赖）；start 数值整秒输出整数（同 JSON.stringify）；写 song.json 键序按 serde_json 排序。

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::shell_http::{library_dirs, valid_id};
use crate::studio;
use crate::titles;

/// encodeURIComponent 等价（UTF-8 字节；unreserved = A-Za-z0-9 - _ . ! ~ * ' ( )）。
pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for &b in s.as_bytes() {
        let c = b as char;
        if c.is_ascii_alphanumeric() || "-_.!~*'()".contains(c) {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn start_value(x: f64) -> Value {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 9.0e15 {
        json!(x as i64)
    } else if x.is_finite() {
        json!(x)
    } else {
        json!(0)
    }
}

pub fn lines_to_json(lines: &[(f64, String)]) -> Vec<Value> {
    lines.iter().map(|(t, s)| json!({"start": start_value(*t), "text": s})).collect()
}

/// 6 秒超时的 GET，把响应体当 JSON 解析；curl 失败/非 JSON → None（对应 TS fetch/json 抛错被 catch）。
fn http_get_json(url: &str, referer: &str) -> Option<Value> {
    let args: Vec<String> = vec![
        "-s".into(), "-L".into(), "--fail".into(), "--max-time".into(), "6".into(),
        "-A".into(), "Mozilla/5.0".into(), "-e".into(), referer.into(),
        // 不用 --compressed：Windows 自带 curl 不支持 brotli，QQ 会回 br 压缩块导致 JSON 解析失败；不发 Accept-Encoding 服务器直接回明文 JSON
        url.to_string(),
    ];
    let out = crate::setup_svc::run_command(crate::setup_svc::curl_bin(), &args, &[], None).ok()?;
    let t = out.trim();
    if t.is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(t).ok()
}

pub struct LyrFound {
    pub lyrics: Vec<(f64, String)>,
    pub source: String,
    pub matched: String,
}

fn names_of(arr: Option<&Value>, key: &str) -> Vec<String> {
    arr.and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.get(key).and_then(|n| n.as_str()).map(|s| s.to_string())).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

/// 同 `lyrFind`：QQ 音乐优先、网易云兜底，12 秒总时限，每个接口 ≥6 行才采用。
pub fn lyr_find(title0: &str, artist0: &str) -> LyrFound {
    // 注意 parse_artist_title 返回 (artist, title)
    let parsed = titles::parse_artist_title(title0);
    let partist = parsed.0;
    let title = parsed.1;
    let artist = if artist0.trim().is_empty() { partist } else { artist0.trim().to_string() };
    let want = titles::lyr_bare(&title);
    let mut out: Vec<(f64, String)> = Vec::new();
    let mut source = String::new();
    let mut matched = String::new();
    if want.is_empty() {
        return LyrFound { lyrics: out, source, matched };
    }
    let deadline = Instant::now() + Duration::from_millis(12000);
    // ---- QQ 音乐 ----
    let q = url_encode(&format!("{}{}", want, if artist.is_empty() { String::new() } else { format!(" {}", artist) }));
    let search_url = format!("https://c.y.qq.com/soso/fcgi-bin/client_search_cp?w={}&format=json&n=8&cr=1&t=0", q);
    if let Some(jr) = http_get_json(&search_url, "https://y.qq.com/") {
        if let Some(list) = jr.pointer("/data/song/list").and_then(|v| v.as_array()) {
            for c in list.iter().take(5) {
                if Instant::now() > deadline {
                    break;
                }
                let name = c.get("songname").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let names = names_of(c.get("singer"), "name");
                if !titles::accept_lyric_candidate(&name, &names, &want, &artist) {
                    continue;
                }
                let mid = c.get("songmid").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if mid.is_empty() {
                    continue;
                }
                let lurl = format!("https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid={}&format=json&nobase64=1&g_tk=5381", url_encode(&mid));
                if let Some(lr) = http_get_json(&lurl, "https://y.qq.com/") {
                    let text = lr.get("lyric").and_then(|v| v.as_str()).unwrap_or("").replace("<br>", "\n");
                    let ls = titles::parse_lrc_lines(&text, &want);
                    if ls.len() >= 6 {
                        out = ls;
                        source = "qq".to_string();
                        matched = format!("{} - {}", name, names.join("/"));
                        break;
                    }
                }
            }
        }
    }
    // ---- 网易云兜底 ----
    if out.is_empty() && !artist.is_empty() && Instant::now() < deadline {
        let s = url_encode(&format!("{} {}", want, artist));
        let search_url = format!("https://music.163.com/api/search/get?s={}&type=1&limit=6", s);
        if let Some(nr) = http_get_json(&search_url, "https://music.163.com/") {
            if let Some(list) = nr.pointer("/result/songs").and_then(|v| v.as_array()) {
                for c in list.iter().take(5) {
                    if Instant::now() > deadline {
                        break;
                    }
                    let name = c.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let names = names_of(c.get("artists"), "name");
                    if !titles::accept_lyric_candidate(&name, &names, &want, &artist) {
                        continue;
                    }
                    let idv = match c.get("id") {
                        Some(Value::Number(n)) => n.to_string(),
                        Some(Value::String(s)) => s.clone(),
                        _ => continue,
                    };
                    let lurl = format!("https://music.163.com/api/song/lyric?id={}&lv=1&tv=-1", url_encode(&idv));
                    if let Some(lr) = http_get_json(&lurl, "https://music.163.com/") {
                        let text = lr.pointer("/lrc/lyric").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let ls = titles::parse_lrc_lines(&text, &want);
                        if ls.len() >= 6 {
                            out = ls;
                            source = "net".to_string();
                            matched = format!("{} - {}", name, names.join("/"));
                            break;
                        }
                    }
                }
            }
        }
    }
    LyrFound { lyrics: out, source, matched }
}

/// 同 POST /local-lyrics：`{title, artist}` → `{ok:true, found, lyrics, source, matched}`。
pub fn handle_local_lyrics(body: &Value) -> (u16, Value) {
    let title = body.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let artist = body.get("artist").and_then(|v| v.as_str()).unwrap_or("");
    let r = lyr_find(title, artist);
    let found = !r.lyrics.is_empty();
    (200, json!({"ok": true, "found": found, "lyrics": lines_to_json(&r.lyrics), "source": r.source, "matched": r.matched}))
}

/// 同 POST /lyrics-match：给本地导入的原唱歌曲按歌名/歌手在线匹配带时间轴歌词并写回 song.json。
pub fn handle_lyrics_match(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !valid_id(&id) {
        return (400, json!({"ok": false, "error": "bad id"}));
    }
    let settings = studio::load_settings(data_dir, runtime_dir);
    let root = library_dirs(data_dir, &settings).into_iter().next().unwrap_or_else(|| data_dir.join("songs"));
    let dir = root.join(&id);
    let sep = if cfg!(windows) { "\\" } else { "/" };
    let dir_s = studio::norm_path(&dir);
    if !dir_s.starts_with(&format!("{}{}", studio::norm_path(&root), sep)) {
        return (400, json!({"ok": false, "error": "bad id"}));
    }
    let song_path = dir.join("song.json");
    let mut song: Value = match fs::read_to_string(&song_path).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()) {
        Some(v) if v.is_object() => v,
        _ => return (404, json!({"ok": false, "error": "这首不在本机歌库"})),
    };
    if let Some(arr) = song.get("lyrics").and_then(|v| v.as_array()) {
        if !arr.is_empty() {
            return (200, json!({"ok": true, "found": true, "cached": true, "lyrics": arr.clone()}));
        }
    }
    let title_raw = song.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let artist_raw = song.get("artist").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    // parse_artist_title 返回 (artist, title)
    let parsed = titles::parse_artist_title(&title_raw);
    let partist = parsed.0;
    let ptitle = parsed.1;
    let artist = if artist_raw.is_empty() { partist.clone() } else { artist_raw.clone() };
    let search_title = if ptitle.is_empty() { title_raw.clone() } else { ptitle.clone() };
    let r = lyr_find(&search_title, &artist);
    if r.lyrics.is_empty() {
        return (200, json!({"ok": true, "found": false, "lyrics": []}));
    }
    let lyrics_json = lines_to_json(&r.lyrics);
    if let Some(o) = song.as_object_mut() {
        o.insert("lyrics".to_string(), Value::Array(lyrics_json.clone()));
        if artist_raw.is_empty() && !partist.is_empty() {
            o.insert("artist".to_string(), json!(partist));
        }
        o.insert("lyricsFrom".to_string(), json!({"found": true, "source": r.source, "method": "lrc-title", "matched": r.matched, "reason": null}));
    }
    let text = match serde_json::to_string_pretty(&song) {
        Ok(t) => t,
        Err(_) => return (500, json!({"ok": false, "error": "歌词存不进去"})),
    };
    if fs::write(&song_path, text).is_err() {
        return (500, json!({"ok": false, "error": "歌词存不进去"}));
    }
    (200, json!({"ok": true, "found": true, "source": r.source, "matched": r.matched, "lyrics": lyrics_json}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_matches_encode_uri_component() {
        assert_eq!(url_encode("abcXYZ019-_.!~*'()"), "abcXYZ019-_.!~*'()");
        assert_eq!(url_encode("a b"), "a%20b");
        assert_eq!(url_encode("张靓颖"), "%E5%BC%A0%E9%9D%93%E9%A2%96");
        assert_eq!(url_encode("a&b=c/d?e"), "a%26b%3Dc%2Fd%3Fe");
        assert_eq!(url_encode("+"), "%2B");
    }

    #[test]
    fn start_values_and_empty_lookup() {
        assert_eq!(start_value(60.0), json!(60));
        assert_eq!(start_value(1.5), json!(1.5));
        assert_eq!(start_value(6.123), json!(6.123));
        let ls = vec![(2.0, "a".to_string()), (3.5, "b".to_string())];
        assert_eq!(lines_to_json(&ls), vec![json!({"start": 2, "text": "a"}), json!({"start": 3.5, "text": "b"})]);
        // 没歌名 → 不发请求直接空结果
        let r = lyr_find("", "");
        assert!(r.lyrics.is_empty() && r.source.is_empty() && r.matched.is_empty());
        let (st, j) = handle_local_lyrics(&json!({"title": "", "artist": ""}));
        assert_eq!(st, 200);
        assert_eq!(j, json!({"ok": true, "found": false, "lyrics": [], "source": "", "matched": ""}));
    }

    #[test]
    fn lyrics_match_bad_id_cached_and_missing() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-lrc-{}-{}", std::process::id(), n));
        let rt = d.join("runtime");
        let home = d.join("home");
        fs::create_dir_all(rt.join("plugin").join("assets")).unwrap();
        fs::create_dir_all(&home).unwrap();
        assert_eq!(handle_lyrics_match(&rt, &home, &json!({"id": "../x"})), (400, json!({"ok": false, "error": "bad id"})));
        assert_eq!(handle_lyrics_match(&rt, &home, &json!({"id": "nope"})), (404, json!({"ok": false, "error": "这首不在本机歌库"})));
        // 已有歌词 → cached 直接返回，不发网络请求
        let sd = home.join("songs").join("orig-1");
        fs::create_dir_all(&sd).unwrap();
        fs::write(sd.join("song.json"), serde_json::to_string_pretty(&json!({"title": "随便", "artist": "", "lyrics": [{"start": 1, "text": "x"}]})).unwrap()).unwrap();
        let (st, j) = handle_lyrics_match(&rt, &home, &json!({"id": "orig-1"}));
        assert_eq!(st, 200);
        assert_eq!(j, json!({"ok": true, "found": true, "cached": true, "lyrics": [{"start": 1, "text": "x"}]}));
        let _ = fs::remove_dir_all(&d);
    }
}
