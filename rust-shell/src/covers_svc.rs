//! 2026-12-22 Phase 3 · Batch 10e：封面路由 `GET /api/dsh-xiaoman-cover/cover?id=<歌id>` 直答（移植 covers.ts + index.ts cover 路由 1279–1355）。
//!
//! 流程（同 Node）：
//!   1. valid_id 否则 400 `bad id`；song = library.detail(id)（在 libraryDirs 里找 `<id>/song.json`；summarize：title=d.title??id、artist、durationSec=Number()||0、bvid=bvidOf(id,source)）；
//!   2. bvid = song?.bvid ?? /^(BV[0-9A-Za-z]{10})-p\d+$/.exec(id)?.[1]；有 bvid → covers.get(bvid)：读 `<dataDir>/covers/<BV>.jpg` 缓存；没有则查
//!      `https://api.bilibili.com/x/web-interface/view?bvid=<BV>`（code===0 取 data.pic，http:→https:，加 `@960w_600h_1c.jpg`）下载（15s），写缓存；失败记 1 小时内不重试；
//!      拿到 → 200 image/jpeg、Cache-Control private, max-age=86400；
//!   3. 否则：ownCoverDir=`<songsDir>/<id>`；readOnlyLib=有 song 且 ownCoverDir 不存在；coverDir=readOnlyLib ? `<dataDir>/cover-cache/<id>` : ownCoverDir；
//!      有 `cover.online.jpg` → 200（max-age=60）；
//!   4. 有 song 且（coverDir 存在或 readOnlyLib）：parseArtistTitle(song.title) → cArtist=artist||parsed.artist；cTitle=cleanForSearch(parsed.title||title)；
//!      covers.search(cTitle,cArtist,dur)（QQ 音乐优先 `client_search_cp?...n=5&cr=1&p=1&new_json=1`：albummid||albumMid||album.mid、name||title、singer[].name、interval 秒 →
//!      isSameSong + sameDuration(±max(5s,2%)) → `https://y.gtimg.cn/music/photo_new/T002R500x500M000<mid>.jpg`；网易云兜底 `api/search/get?s=...&type=1&limit=5`：
//!      al.picUrl、跳过 公众号/QQ群/群号/微信号/加群 广告、al.name+name、artists[].name、duration/1000 秒 → 下载）→ 有 → 写 cover.online.jpg 返回（max-age=60）；
//!      没有 → 读 `cover.gen.jpg` → 有就返回；否则若 `<dataDir>/engine/venv/.../python(.exe)` 存在 → 跑 `assets/sing/cover_gen.py --title <title> --artist <artist> --out <cover.gen.jpg>`
//!      （cwd=plugin/assets，隐藏窗口，30 秒超时 kill）→ 产出就返回；
//!   5. 兜底：`plugin/assets/default-cover.jpg` → 200（max-age=60）；都没有 → 404 空 + no-store。
//! 简化：未做 Node 的 3 并发槽/同 BV inflight 去重（每请求直接做，失败记 1 小时）；HTTP 走 curl.exe（UA 用 covers.ts 的 Chrome UA）；未用 --compressed。

use std::collections::HashMap;
use std::fs;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde_json::{json, Value};

use crate::shell_http::{library_dirs, query_param, valid_id, write_json, write_raw};
use crate::studio;
use crate::titles;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

fn nanos() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

fn bvid_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^BV[0-9A-Za-z]{10}").unwrap())
}

fn bvid_part_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(BV[0-9A-Za-z]{10})-p\d+$").unwrap())
}

fn re(slot: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    slot.get_or_init(|| Regex::new(pat).unwrap())
}

/// 同 library.ts bvidOf：id 前缀 `^BV[0-9A-Za-z]{10}`，否则 source 里第一个 BV 号（+10 位字母数字）。
pub fn bvid_of(id: &str, source: &str) -> Option<String> {
    if let Some(m) = bvid_re().find(id) {
        if m.start() == 0 {
            return Some(m.as_str().to_string());
        }
    }
    let b = source.as_bytes();
    if b.len() >= 12 {
        for i in 0..=(b.len() - 12) {
            if b[i] == b'B' && b[i + 1] == b'V' && b[i + 2..i + 12].iter().all(|c| c.is_ascii_alphanumeric()) {
                return Some(String::from_utf8_lossy(&b[i..i + 12]).to_string());
            }
        }
    }
    None
}

/// 同 covers.ts `norm`：去空白与 `-_·.,，。!！?？'"“”‘’()（）[]【】`，小写。
pub fn norm_cover(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_whitespace() || "-_·.,，。!！?？'\"“”‘’()（）[]【】".contains(ch) {
            continue;
        }
        out.push(ch);
    }
    out.to_lowercase()
}

/// 同 Covers.sameDuration(online, local)：线上/本地任一时长缺失或 ≤0 → 视为一致；否则 |online−local| ≤ max(5s, local×2%)。
pub fn same_duration(online: f64, local: Option<f64>) -> bool {
    let Some(l) = local else { return true };
    if !(l > 0.0) || !(online > 0.0) {
        return true;
    }
    (online - l).abs() <= (l * 0.02).max(5.0)
}

/// 同 Covers.isSameSong：歌名归一化后相等/互相包含（长的一方至少 3/4 字符）；跳过伴奏/纯音乐/instrumental/karaoke/off vocal；有歌手时要求归一化后互相包含（候选歌手空 → 不通过）。
pub fn is_same_song(name: &str, singer: &str, title: &str, artist: &str) -> bool {
    static BAD: OnceLock<Regex> = OnceLock::new();
    let bad = re(&BAD, r"(?i)伴奏|纯音乐|instrumental|karaoke|off\s*vocal");
    if bad.is_match(name) {
        return false;
    }
    let n = norm_cover(name);
    let t = norm_cover(title);
    if n.is_empty() || t.is_empty() {
        return false;
    }
    let nl = n.chars().count();
    let tl = t.chars().count();
    if !(n == t || (n.contains(&t) && tl >= 3) || (t.contains(&n) && nl >= 4)) {
        return false;
    }
    if artist.is_empty() {
        return true;
    }
    let sg = norm_cover(singer);
    let a = norm_cover(artist);
    sg.is_empty() || sg.contains(&a) || a.contains(&sg)
}

/// 同 cover 路由的 `cleanForSearch`：括号换空格 → 去「- 《…》…」→ 去「- 主题曲/OST…」→ 去「《…》…」→ 压空白；清完为空回退原 trim。
/// 2026-12-24：本地无损源学来的歌 song.json 里 artist 常是空的（点歌只给了文件名）→ 封面只按歌名在线搜，
/// 同名歌一多就撞车（F.I.R. 的《光芒》被配成《凤囚凰》）。从「歌手-歌名.flac」或所在目录名
/// 「137 F.I.R. - F.I.R. 2004」猜歌手；猜不出返回 None（照旧按歌名搜）。
pub fn artist_from_local_source(src: &str) -> Option<String> {
    let p = Path::new(src.trim());
    let ok_name = |s: &str| {
        let t = s.trim();
        let n = t.chars().count();
        n >= 1 && n <= 24 && !t.chars().all(|c| c.is_ascii_digit()) && !t.contains('[') && !t.contains('(') && !t.contains('（')
            && !t.contains("群") && !t.contains("公众号") && !t.to_lowercase().contains("various")
    };
    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
        for sep in ["-", "–", "—", "_"] {
            if let Some((a, b)) = stem.split_once(sep) {
                let a = a.trim().trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ' || c == '.');
                if ok_name(a) && !b.trim().is_empty() {
                    return Some(a.to_string());
                }
                break;
            }
        }
    }
    if let Some(dir) = p.parent().and_then(|d| d.file_name()).and_then(|s| s.to_str()) {
        let d = dir.trim().trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ' || c == '.' || c == '_');
        let head = d.split(" - ").next().unwrap_or(d).trim();
        if ok_name(head) && !d.is_empty() {
            return Some(head.to_string());
        }
    }
    None
}

pub fn clean_for_search(v: &str) -> String {
    static OPEN: OnceLock<Regex> = OnceLock::new();
    static CLOSE: OnceLock<Regex> = OnceLock::new();
    static TAIL_BOOK: OnceLock<Regex> = OnceLock::new();
    static TAIL_DESC: OnceLock<Regex> = OnceLock::new();
    static BOOK: OnceLock<Regex> = OnceLock::new();
    static WS: OnceLock<Regex> = OnceLock::new();
    let mut s = re(&OPEN, r"[（(【\[]").replace_all(v, " ").to_string();
    s = re(&CLOSE, r"[）)】\]]").replace_all(&s, " ").to_string();
    s = re(&TAIL_BOOK, r"\s*[-–—_]\s*《[^》]*》.*$").replace_all(&s, "").to_string();
    s = re(&TAIL_DESC, r"(?i)\s*[-–—_]\s*[^-–—_]{0,40}(主题曲|插曲|片尾曲|片头曲|推广曲|宣传曲|概念曲|人物曲|情感曲|定情曲|电视剧|电影|OST|原声).*$").replace_all(&s, "").to_string();
    s = re(&BOOK, r"《[^》]*》.*$").replace_all(&s, "").to_string();
    let out = re(&WS, r"\s+").replace_all(&s, " ").trim().to_string();
    if out.is_empty() { v.trim().to_string() } else { out }
}

fn http_json(url: &str, referer: &str, max_time: u32) -> Option<Value> {
    let args: Vec<String> = vec!["-s".into(), "-L".into(), "--fail".into(), "--max-time".into(), max_time.to_string(), "-A".into(), UA.into(), "-e".into(), referer.into(), url.to_string()];
    let out = crate::setup_svc::run_command(crate::setup_svc::curl_bin(), &args, &[], None).ok()?;
    serde_json::from_str::<Value>(out.trim()).ok()
}

fn http_bytes(url: &str, referer: Option<&str>, max_time: u32) -> Option<Vec<u8>> {
    let tmp = std::env::temp_dir().join(format!("xm-cover-{}-{}.bin", std::process::id(), nanos()));
    let mut args: Vec<String> = vec!["-s".into(), "-L".into(), "--fail".into(), "--max-time".into(), max_time.to_string(), "-A".into(), UA.into()];
    if let Some(r) = referer {
        args.push("-e".into());
        args.push(r.to_string());
    }
    args.push("-o".into());
    args.push(studio::norm_path(&tmp));
    args.push(url.to_string());
    let ok = crate::setup_svc::run_command(crate::setup_svc::curl_bin(), &args, &[], None).is_ok();
    let data = if ok { fs::read(&tmp).ok().filter(|b| !b.is_empty()) } else { None };
    let _ = fs::remove_file(&tmp);
    data
}

fn bili_failed() -> &'static Mutex<HashMap<String, Instant>> {
    static F: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    F.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 同 Covers.get(bvid)：`<dataDir>/covers/<BV>.jpg` 缓存 → B 站 view API → 下载 pic@960w_600h_1c.jpg → 写缓存；失败记 1 小时。
pub fn covers_get(data_dir: &Path, bvid: &str) -> Option<Vec<u8>> {
    let dir = data_dir.join("covers");
    let file = dir.join(format!("{}.jpg", bvid));
    if let Ok(b) = fs::read(&file) {
        if !b.is_empty() {
            return Some(b);
        }
    }
    {
        let g = bili_failed().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = g.get(bvid) {
            if t.elapsed() < Duration::from_secs(3600) {
                return None;
            }
        }
    }
    let res = (|| -> Option<Vec<u8>> {
        let info = http_json(&format!("https://api.bilibili.com/x/web-interface/view?bvid={}", bvid), "https://www.bilibili.com/", 10)?;
        let code = info.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
        if code != 0 {
            return None;
        }
        let pic = info.pointer("/data/pic").and_then(|v| v.as_str())?;
        let fixed = if let Some(rest) = pic.strip_prefix("http:") { format!("https:{}", rest) } else { pic.to_string() };
        let url = format!("{}@960w_600h_1c.jpg", fixed);
        let bytes = http_bytes(&url, Some("https://www.bilibili.com/"), 15)?;
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(&file, &bytes);
        Some(bytes)
    })();
    if res.is_none() {
        let mut g = bili_failed().lock().unwrap_or_else(|e| e.into_inner());
        g.insert(bvid.to_string(), Instant::now());
    }
    res
}

fn fetch_qq_cover(q: &str, title: &str, artist: &str, dur: Option<f64>) -> Option<Vec<u8>> {
    let url = format!("https://c.y.qq.com/soso/fcgi-bin/client_search_cp?w={}&format=json&n=5&cr=1&p=1&new_json=1", crate::lyrics_svc::url_encode(q));
    let j = http_json(&url, "https://y.qq.com/", 8)?;
    let list = j.pointer("/data/song/list").and_then(|v| v.as_array())?;
    for s in list {
        let mid = s.get("albummid").and_then(|v| v.as_str()).filter(|x| !x.is_empty())
            .or_else(|| s.get("albumMid").and_then(|v| v.as_str()).filter(|x| !x.is_empty()))
            .or_else(|| s.pointer("/album/mid").and_then(|v| v.as_str()).filter(|x| !x.is_empty()));
        let Some(mid) = mid else { continue };
        // 同 TS：name ?? title ?? ''
        let name = match s.get("name") {
            Some(v) if !v.is_null() => v.as_str().map(|x| x.to_string()).unwrap_or_default(),
            _ => s.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        };
        let singer = s.get("singer").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.get("name").and_then(|n| n.as_str())).collect::<Vec<_>>().join("/")).unwrap_or_default();
        if !is_same_song(&name, &singer, title, artist) {
            continue;
        }
        let online = s.get("interval").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if !same_duration(online, dur) {
            continue;
        }
        if let Some(b) = http_bytes(&format!("https://y.gtimg.cn/music/photo_new/T002R500x500M000{}.jpg", mid), Some("https://y.qq.com/"), 15) {
            return Some(b);
        }
    }
    None
}

fn fetch_netease_cover(q: &str, title: &str, artist: &str, dur: Option<f64>) -> Option<Vec<u8>> {
    static AD: OnceLock<Regex> = OnceLock::new();
    let ad = re(&AD, r"公众号|QQ群|群号|微信号|加群");
    let url = format!("https://music.163.com/api/search/get?s={}&type=1&limit=5", crate::lyrics_svc::url_encode(q));
    let j = http_json(&url, "https://music.163.com/", 8)?;
    let songs = j.pointer("/result/songs").and_then(|v| v.as_array())?;
    for s in songs {
        let Some(pic) = s.pointer("/al/picUrl").and_then(|v| v.as_str()).filter(|x| !x.is_empty()) else { continue };
        let al_name = s.pointer("/al/name").and_then(|v| v.as_str()).unwrap_or("");
        let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let label = format!("{}{}", al_name, name);
        if ad.is_match(&label) {
            continue;
        }
        let artists = s.get("artists").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.get("name").and_then(|n| n.as_str())).collect::<Vec<_>>().join("/")).unwrap_or_default();
        if !is_same_song(name, &artists, title, artist) {
            continue;
        }
        let online = s.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0) / 1000.0;
        if !same_duration(online, dur) {
            continue;
        }
        if let Some(b) = http_bytes(pic, None, 15) {
            return Some(b);
        }
    }
    None
}

/// 同 Covers.search：按「歌名 歌手」线上搜封面，QQ 音乐优先、网易云兜底。
pub fn search_cover(title: &str, artist: &str, dur: Option<f64>) -> Option<Vec<u8>> {
    let q = [title.trim(), artist.trim()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ");
    if q.is_empty() {
        return None;
    }
    fetch_qq_cover(&q, title, artist, dur).or_else(|| fetch_netease_cover(&q, title, artist, dur))
}

fn locate_song(data_dir: &Path, settings: &Value, id: &str) -> Option<(Value, PathBuf)> {
    for d in library_dirs(data_dir, settings) {
        let dir = d.join(id);
        let sj = dir.join("song.json");
        if sj.is_file() {
            if let Ok(txt) = fs::read_to_string(&sj) {
                if let Ok(v) = serde_json::from_str::<Value>(txt.trim_start_matches('\u{feff}')) {
                    if v.is_object() {
                        return Some((v, dir));
                    }
                }
            }
        }
    }
    None
}

fn write_jpg(stream: &mut TcpStream, bytes: &[u8], max_age: u64, head_only: bool) -> std::io::Result<()> {
    write_raw(
        stream,
        200,
        "OK",
        &[("Content-Type".to_string(), "image/jpeg".to_string()), ("Cache-Control".to_string(), format!("private, max-age={}", max_age))],
        bytes,
        head_only,
    )
}

fn run_cover_gen(py: &Path, args: &[String], cwd: &Path, timeout_secs: u64) {
    let mut c = Command::new(py);
    c.args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // 2026-12-23 Batch 47：中文 --title/--artist 在非 UTF-8 默认编码下会乱码/失败；显式 UTF-8。
    c.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = c.spawn() else { return };
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if t0.elapsed() > Duration::from_secs(timeout_secs) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => break,
        }
    }
}

/// 同 GET /cover（见文件头流程）。
/// 2026-12-23 Batch 47：封面在线搜索/生成并发上限 3（同旧 Node 的 3 并发槽）；首屏多张缺图不再同时打几十个 curl/python。
static COVER_ACTIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
struct CoverSlot;
impl CoverSlot {
    fn acquire() -> Self {
        use std::sync::atomic::Ordering;
        loop {
            let n = COVER_ACTIVE.load(Ordering::SeqCst);
            if n < 3 && COVER_ACTIVE.compare_exchange(n, n + 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                return CoverSlot;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
    }
}
impl Drop for CoverSlot {
    fn drop(&mut self) {
        COVER_ACTIVE.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// 2026-12-23 Batch 49：同一首歌的并发封面请求串行化（第一个去搜/生成并写缓存，后面的等它完直接读缓存，不再重复打接口/重复跑 cover_gen）。
fn cover_inflight(id: &str) -> std::sync::Arc<std::sync::Mutex<()>> {
    static MAP: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::Mutex<()>>>>> = std::sync::OnceLock::new();
    let m = MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
    g.entry(id.to_string()).or_insert_with(|| std::sync::Arc::new(std::sync::Mutex::new(()))).clone()
}

pub fn handle_cover(stream: &mut TcpStream, runtime_dir: &Path, data_dir: &Path, target: &str, head_only: bool) -> std::io::Result<()> {
    let _slot = CoverSlot::acquire();
    let key = query_param(target, "id").unwrap_or_default();
    let lock = cover_inflight(&key);
    let _same = lock.lock().unwrap_or_else(|e| e.into_inner());
    handle_cover_inner(stream, runtime_dir, data_dir, target, head_only)
}

fn handle_cover_inner(stream: &mut TcpStream, runtime_dir: &Path, data_dir: &Path, target: &str, head_only: bool) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    if !valid_id(&id) {
        return write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad id"}), head_only);
    }
    let settings = studio::load_settings(data_dir, runtime_dir);
    let found = locate_song(data_dir, &settings, &id);
    let song = found.as_ref().map(|(v, _)| v.clone());
    // summarize（同 library.ts）：title=d.title??id、artist、durationSec、source
    let title_owned: Option<String> = song.as_ref().map(|s| match s.get("title") {
        Some(Value::String(x)) if !x.is_empty() => x.clone(),
        _ => id.clone(),
    });
    let (song_title, song_artist, song_dur, song_source) = match &song {
        Some(s) => (
            title_owned.clone().unwrap_or_else(|| id.clone()),
            s.get("artist").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            s.get("durationSec").map(|v| v.as_f64().or_else(|| v.as_str().and_then(|x| x.trim().parse::<f64>().ok())).unwrap_or(0.0)).unwrap_or(0.0),
            s.get("source").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        ),
        None => (String::new(), String::new(), 0.0, String::new()),
    };
    let bvid = if song.is_some() {
        bvid_of(&id, &song_source).or_else(|| bvid_part_re().captures(&id).map(|c| c[1].to_string()))
    } else {
        bvid_part_re().captures(&id).map(|c| c[1].to_string())
    };
    if let Some(bv) = &bvid {
        if let Some(bytes) = covers_get(data_dir, bv) {
            return write_jpg(stream, &bytes, 86400, head_only);
        }
    }
    let songs_root = library_dirs(data_dir, &settings).into_iter().next().unwrap_or_else(|| data_dir.join("songs"));
    let own_cover_dir = songs_root.join(&id);
    let read_only_lib = song.is_some() && !own_cover_dir.exists();
    let cover_dir = if read_only_lib { data_dir.join("cover-cache").join(&id) } else { own_cover_dir };
    let online_cache = cover_dir.join("cover.online.jpg");
    if let Ok(b) = fs::read(&online_cache) {
        if !b.is_empty() {
            return write_jpg(stream, &b, 60, head_only);
        }
    }
    let assets_dir = runtime_dir.join("plugin").join("assets");
    if let Some(_s) = &song {
        if cover_dir.exists() || read_only_lib {
            let parsed = titles::parse_artist_title(&song_title);
            let mut c_artist = if !song_artist.trim().is_empty() { song_artist.trim().to_string() } else { parsed.0.clone() };
            // 2026-12-24：本地源学来的歌 artist 常是空的（点歌只给了文件名）→ 封面只按歌名在线搜，同名歌一多就配错
            //（F.I.R. 的《光芒》被配成《凤囚凰》）。这里从「歌手-歌名.flac」或所在目录名猜歌手；猜不出照旧按歌名搜。
            if c_artist.is_empty() && Path::new(&song_source).is_file() {
                if let Some(a) = artist_from_local_source(&song_source) {
                    c_artist = a;
                }
            }
            let c_title = clean_for_search(if parsed.1.is_empty() { &song_title } else { &parsed.1 });
            let dur_opt = if song_dur > 0.0 { Some(song_dur) } else { None };
            let online_hit = search_cover(&c_title, &c_artist, dur_opt)
                .or_else(|| if !c_artist.is_empty() { search_cover(&c_title, "", dur_opt) } else { None });
            if let Some(online) = online_hit {
                let _ = fs::create_dir_all(&cover_dir);
                let _ = fs::write(&online_cache, &online);
                return write_jpg(stream, &online, 60, head_only);
            }
            let _ = fs::create_dir_all(&cover_dir);
            let gen_file = cover_dir.join("cover.gen.jpg");
            if let Ok(g) = fs::read(&gen_file) {
                if !g.is_empty() {
                    return write_jpg(stream, &g, 60, head_only);
                }
            }
            let py = data_dir.join("engine").join("venv").join(if cfg!(windows) { "Scripts" } else { "bin" }).join(if cfg!(windows) { "python.exe" } else { "python" });
            if py.exists() {
                let script = assets_dir.join("sing").join("cover_gen.py");
                let args: Vec<String> = vec![
                    studio::norm_path(&script), "--title".into(), song_title.clone(), "--artist".into(), song_artist.clone(), "--out".into(), studio::norm_path(&gen_file),
                ];
                run_cover_gen(&py, &args, &assets_dir, 30);
                if let Ok(made) = fs::read(&gen_file) {
                    if !made.is_empty() {
                        return write_jpg(stream, &made, 60, head_only);
                    }
                }
            }
        }
    }
    if let Ok(b) = fs::read(assets_dir.join("default-cover.jpg")) {
        if !b.is_empty() {
            return write_jpg(stream, &b, 60, head_only);
        }
    }
    write_raw(stream, 404, "Not Found", &[("Cache-Control".to_string(), "no-store".to_string())], b"", head_only)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bvid_and_norm_rules() {
        assert_eq!(bvid_of("BV1dNU9zEEnX-p1", "").as_deref(), Some("BV1dNU9zEEnX"));
        assert_eq!(bvid_of("orig-1", "https://www.bilibili.com/video/BV1dNU9zEEnX/?p=1").as_deref(), Some("BV1dNU9zEEnX"));
        assert_eq!(bvid_of("orig-1", "no id here"), None);
        assert_eq!(bvid_of("xBV1dNU9zEEnX", "no"), None); // id 必须前缀
        assert_eq!(norm_cover(" 玲 珑 (电视剧版)! "), "玲珑电视剧版");
        assert_eq!(norm_cover("A-Lin"), "alin");
        assert!(is_same_song("玲珑", "张靓颖", "玲珑", "张靓颖"));
        assert!(!is_same_song("玲珑 (电视剧版)", "张靓颖", "玲珑", "张靓颖")); // 目标只有 2 字：n 含 t 但 t.length<3 → 不通过
        assert!(is_same_song("给我一个理由忘记 (Live)", "A-Lin", "给我一个理由忘记", "A-Lin")); // 候选名含目标且目标 ≥3 字
        assert!(is_same_song("给我一个理由忘记", "A-Lin", "给我一个理由忘记 (Live)", "A-Lin")); // 目标含候选名且候选名 ≥4 字
        assert!(!is_same_song("给我一个理由忘记 伴奏", "A-Lin", "给我一个理由忘记", "A-Lin"));
        assert!(!is_same_song("Instrumental", "A-Lin", "Instrumental", "A-Lin"));
        assert!(!is_same_song("给我一个理由忘记", "别人", "给我一个理由忘记", "A-Lin")); // 歌手不符
        assert!(is_same_song("给我一个理由忘记", "", "给我一个理由忘记", "A-Lin")); // 同 TS：候选歌手空 → !sg 放行（与歌词 acceptLyricCandidate 的严格规则不同）
        assert!(is_same_song("给我一个理由忘记", "", "给我一个理由忘记", "")); // 没歌手 → 歌名相同就通过
        assert!(is_same_song("给我一个理由忘记", "A-Lin", "给我一个理由忘记", "a-lin")); // 归一化小写去连字符
        assert!(!is_same_song("", "A-Lin", "x", "A-Lin"));
        assert!(same_duration(390.0, Some(395.0)));
        assert!(same_duration(400.0, Some(395.0))); // diff 5 ≤ max(5, 7.9)
        assert!(!same_duration(411.0, Some(395.0))); // diff 16 > 7.9
        assert!(!same_duration(410.0, Some(395.0))); // diff 15 > 7.9
        assert!(same_duration(100.0, None));
        assert!(same_duration(100.0, Some(0.0)));
        assert!(same_duration(0.0, Some(300.0)));
        assert!(same_duration(300.0, Some(300.0)));
        assert_eq!(clean_for_search("玲珑 - 《醉玲珑》电视剧主题曲"), "玲珑");
        assert_eq!(clean_for_search("给我一个理由忘记 - 电视剧《…》主题曲"), "给我一个理由忘记");
        assert_eq!(clean_for_search("后来 (Live)"), "后来 Live");
        assert_eq!(clean_for_search("（纯括号）"), "纯括号"); // 括号换空格后剩下名字
        assert_eq!(clean_for_search("（ ）"), "（ ）"); // 清空回退原文 trim
        assert_eq!(clean_for_search("  张靓颖《玲珑》  "), "张靓颖");
        assert!(bvid_part_re().is_match("BV1dNU9zEEnX-p12"));
        assert!(!bvid_part_re().is_match("BV1dNU9zEEnX"));
    }
}
