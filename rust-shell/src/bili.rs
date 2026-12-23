//! 2026-12-22 Phase 3 · Batch 5b-5：B 站取歌客户端（学歌编排所需：video info / 最高码率音频 URL / 音频下载）。
//!
//! 对照 TS 正本 bili.ts：guest buvid3/buvid4 + nav wbi 密钥（MIXIN_TABLE 重排前 32 位）、WBI 签名 signWbi（MD5）、
//! parseVideoRef、info(view)、audio(playurl fnval=16 取 dash.audio bandwidth 最高)、download（Referer + UA）。
//! HTTP 用系统 curl.exe（-sS -L --fail --max-time 10，下载 120s）；MD5 纯 Rust 实现（无新 crate）。
//! 搜索/guessTitle 留给 Node 的 /search 路由；本模块只服务学歌。

#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const TIMEOUT_MS: u64 = 10_000;
const SESSION_TTL_MS: u128 = 30 * 60_000;
const MIXIN_TABLE: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29, 28, 14, 39, 12, 38, 41, 13,
    37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25, 54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1, 0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    for chunk in msg.chunks(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = String::new();
    for w in [a0, b0, c0, d0] {
        for byte in w.to_le_bytes() {
            out.push_str(&format!("{:02x}", byte));
        }
    }
    out
}

/// JS encodeURIComponent（保留 A-Z a-z 0-9 - _ . ! ~ * ' ( )），随后去掉 !'()*（同 signWbi 的 replace）。
fn enc_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        let c = *b as char;
        if c.is_ascii_alphanumeric() || "-_.!~*'()".contains(c) {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn wbi_value(v: &str) -> String {
    let cleaned: String = enc_uri_component(v).chars().filter(|c| !"!'()*".contains(*c)).collect();
    cleaned
}

/// 同 bili.ts signWbi：params + wts=nowSec，按键排序，enq(encodeURIComponent 去 !'()*)，md5(query + mixinKey) → &w_rid=。
pub fn sign_wbi(params: &[(&str, String)], mixin_key: &str, now_sec: u64) -> String {
    let mut all: Vec<(String, String)> = params.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    all.push(("wts".to_string(), now_sec.to_string()));
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let query = all.iter().map(|(k, v)| format!("{}={}", enc_uri_component(k), wbi_value(v))).collect::<Vec<_>>().join("&");
    let rid = md5_hex(format!("{}{}", query, mixin_key).as_bytes());
    format!("{}&w_rid={}", query, rid)
}

/// 同 parseVideoRef：文本里第一个 BV[0-9A-Za-z]{10} + 可选 `[?&]p=N`（0/缺失不写 page）。
pub fn parse_video_ref(text: &str) -> Option<(String, Option<u32>)> {
    let b = text.as_bytes();
    let mut found: Option<String> = None;
    if b.len() >= 12 {
        for i in 0..=(b.len() - 12) {
            if &b[i..i + 2] == b"BV" && b[i + 2..i + 12].iter().all(|c| c.is_ascii_alphanumeric()) {
                found = Some(String::from_utf8_lossy(&b[i..i + 12]).to_string());
                break;
            }
        }
    }
    let bvid = found?;
    let mut page: Option<u32> = None;
    let mut i = 0usize;
    while i + 3 <= b.len() {
        if (b[i] == b'?' || b[i] == b'&') && &b[i + 1..i + 3] == b"p=" {
            let start = i + 3;
            let mut j = start;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if j > start {
                let n: u32 = text[start..j].parse().unwrap_or(0);
                if n != 0 {
                    page = Some(n);
                }
                break;
            }
        }
        i += 1;
    }
    Some((bvid, page))
}

fn curl_get_json(url: &str, headers: &[(&str, String)]) -> Option<Value> {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    c.args(["-sS", "-L", "--fail", "--max-time", &(TIMEOUT_MS / 1000).to_string()]);
    for (k, v) in headers {
        c.args(["-H", &format!("{}: {}", k, v)]);
    }
    c.arg(url).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

fn now_sec() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

#[derive(Clone)]
struct Session {
    cookie: String,
    mixin_key: String,
    at: u128,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn auth() -> Option<Session> {
    if let Ok(g) = SESSION.lock() {
        if let Some(s) = g.as_ref() {
            if now_ms().saturating_sub(s.at) <= SESSION_TTL_MS {
                return Some(s.clone());
            }
        }
    }
    let spi = curl_get_json("https://api.bilibili.com/x/frontend/finger/spi", &[("User-Agent", UA.to_string())])?;
    let b3 = spi.pointer("/data/b_3").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let b4 = spi.pointer("/data/b_4").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let cookie = format!("buvid3={}; buvid4={}", b3, enc_uri_component(&b4));
    let nav = curl_get_json("https://api.bilibili.com/x/web-interface/nav", &[("User-Agent", UA.to_string()), ("Cookie", cookie.clone()), ("Referer", "https://www.bilibili.com/".to_string())])?;
    let img_url = nav.pointer("/data/wbi_img/img_url").and_then(|v| v.as_str())?;
    let sub_url = nav.pointer("/data/wbi_img/sub_url").and_then(|v| v.as_str())?;
    let key = |url: &str| -> String {
        let file = url.rsplit('/').next().unwrap_or(url);
        file.split('.').next().unwrap_or(file).to_string()
    };
    let raw = format!("{}{}", key(img_url), key(sub_url));
    let mixin_key: String = MIXIN_TABLE.iter().filter_map(|&i| raw.as_bytes().get(i)).map(|&b| b as char).take(32).collect();
    if mixin_key.is_empty() {
        return None;
    }
    let s = Session { cookie, mixin_key, at: now_ms() };
    if let Ok(mut g) = SESSION.lock() {
        *g = Some(s.clone());
    }
    Some(s)
}

fn bili_get(url: &str, with_cookie: bool) -> Option<Value> {
    let s = auth()?;
    let mut h = vec![("User-Agent", UA.to_string()), ("Referer", "https://www.bilibili.com/".to_string())];
    if with_cookie {
        h.push(("Cookie", s.cookie.clone()));
    }
    curl_get_json(url, &h)
}

fn clean(value: &str, max: usize) -> String {
    let mut t = String::new();
    let mut in_tag = false;
    for c in value.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => t.push(c),
            _ => {}
        }
    }
    for (a, b) in [("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&nbsp;", " ")] {
        t = t.replace(a, b);
    }
    let t: String = t.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > max {
        let mut s: String = t.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    } else {
        t
    }
}

fn https_url(u: &str) -> String {
    let s = u.trim();
    if let Some(rest) = s.strip_prefix("http://") {
        format!("https://{}", rest)
    } else if let Some(rest) = s.strip_prefix("//") {
        format!("https://{}", rest)
    } else {
        s.to_string()
    }
}

fn js_num_str(v: Option<&Value>) -> usize {
    v.and_then(|x| x.as_f64()).map(|n| if n.is_finite() { n as usize } else { 0 }).unwrap_or(0)
}

/// 同 bili.info：GET view?bvid → {bvid,title,up,durationSec,cover,parts:[{cid,page,title,durationSec}]}。
pub fn info(bvid: &str) -> Option<Value> {
    let body = bili_get(&format!("https://api.bilibili.com/x/web-interface/view?bvid={}", bvid), true)?;
    if body.get("code").and_then(|v| v.as_i64()) != Some(0) {
        return None;
    }
    let d = body.get("data")?;
    let bv = d.get("bvid").and_then(|v| v.as_str())?;
    if bv.is_empty() {
        return None;
    }
    let parts: Vec<Value> = d
        .get("pages")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .map(|p| {
                    json!({
                        "cid": p.get("cid").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64,
                        "page": p.get("page").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64,
                        "title": clean(p.get("part").and_then(|v| v.as_str()).unwrap_or(""), 60),
                        "durationSec": p.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(json!({
        "bvid": bv,
        "title": clean(d.get("title").and_then(|v| v.as_str()).unwrap_or(""), 100),
        "up": clean(d.pointer("/owner/name").and_then(|v| v.as_str()).unwrap_or(""), 30),
        "durationSec": d.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0),
        "cover": https_url(d.get("pic").and_then(|v| v.as_str()).unwrap_or("")),
        "parts": parts,
    }))
}

/// 同 bili.audio：wbi 签名 playurl fnval=16，dash.audio 按 bandwidth 降序取第一个 → {url, headers{Referer,User-Agent}}。
pub fn audio(bvid: &str, cid: i64) -> Option<Value> {
    let s = auth()?;
    let q = sign_wbi(&[("bvid", bvid.to_string()), ("cid", cid.to_string()), ("fnval", "16".to_string()), ("fourk", "0".to_string())], &s.mixin_key, now_sec());
    let body = bili_get(&format!("https://api.bilibili.com/x/player/wbi/playurl?{}", q), true)?;
    if body.get("code").and_then(|v| v.as_i64()) != Some(0) {
        return None;
    }
    let mut list: Vec<(f64, String)> = body
        .pointer("/data/dash/audio")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let url = x.get("baseUrl").or_else(|| x.get("base_url")).and_then(|v| v.as_str()).filter(|s| !s.is_empty())?;
                    Some((x.get("bandwidth").and_then(|v| v.as_f64()).unwrap_or(0.0), url.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let url = list.first()?.1.clone();
    Some(json!({"url": url, "headers": {"Referer": "https://www.bilibili.com/", "User-Agent": UA}}))
}

/// 下载音频到 dest（先写 dest.part 再 rename；Referer + UA；120s 超时）。成功返回 Ok。
pub fn download(url: &str, headers: &Value, dest: &Path) -> Result<(), String> {
    let part = format!("{}.part", dest.to_string_lossy());
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    c.args(["-sS", "-L", "--fail", "--max-time", "120", "-o", &part]);
    if let Some(o) = headers.as_object() {
        for (k, v) in o {
            if let Some(s) = v.as_str() {
                c.args(["-H", &format!("{}: {}", k, s)]);
            }
        }
    }
    c.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().map_err(|e| format!("音频下载失败（{}）", e))?;
    if !out.status.success() {
        let _ = fs::remove_file(&part);
        let code = out.status.code().unwrap_or(0);
        return Err(format!("音频下载失败（HTTP {}）", code));
    }
    fs::rename(&part, dest).map_err(|e| format!("音频下载失败（{}）", e))
}

// ---------- 搜索 / guessTitle（Batch 5b-9：去掉 /api/sing 对 Node /search 的依赖） ----------

fn clock_sec(v: Option<&Value>) -> f64 {
    // String(v.duration ?? '').split(':').reduce((sum, n) => sum * 60 + (Number(n) || 0), 0)
    let s = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    let mut sum = 0.0f64;
    for seg in s.split(':') {
        sum = sum * 60.0 + seg.trim().parse::<f64>().unwrap_or(0.0);
    }
    sum
}

fn clear_session() {
    if let Ok(mut g) = SESSION.lock() {
        *g = None;
    }
}

/// 同 bili.ts search：wbi 签名 search/type?search_type=video&keyword&page；失败/空结果时换 guest 身份等 1.2s 重试一次；
/// 返回 [{bvid,title,up,durationSec,views,cover}]（最多 20 条）或 None（接口不可用）。
pub fn search(query: &str, page: i64, retry: bool) -> Option<Vec<Value>> {
    let s = auth()?;
    let q = sign_wbi(&[("search_type", "video".to_string()), ("keyword", query.to_string()), ("page", page.to_string())], &s.mixin_key, now_sec());
    let body = bili_get(&format!("https://api.bilibili.com/x/web-interface/wbi/search/type?{}", q), true);
    let result: Vec<Value> = body
        .as_ref()
        .filter(|b| b.get("code").and_then(|v| v.as_i64()) == Some(0))
        .and_then(|b| b.pointer("/data/result"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if retry && result.is_empty() {
        clear_session();
        std::thread::sleep(Duration::from_millis(1200));
        return search(query, page, false);
    }
    if body.as_ref().and_then(|b| b.get("code")).and_then(|v| v.as_i64()) != Some(0) {
        return None;
    }
    let hits: Vec<Value> = result
        .iter()
        .filter(|v| v.get("bvid").and_then(|x| x.as_str()).map(|s| !s.is_empty()).unwrap_or(false))
        .take(20)
        .map(|v| {
            let views = v.get("play").and_then(|x| x.as_f64()).filter(|n| n.is_finite()).unwrap_or(0.0);
            json!({
                "bvid": v.get("bvid").and_then(|x| x.as_str()).unwrap_or(""),
                "title": clean(v.get("title").and_then(|x| x.as_str()).unwrap_or(""), 90),
                "up": clean(v.get("author").and_then(|x| x.as_str()).unwrap_or(""), 30),
                "durationSec": clock_sec(v.get("duration")),
                "views": if views.fract() == 0.0 { json!(views as i64) } else { json!(views) },
                "cover": https_url(v.get("pic").and_then(|x| x.as_str()).unwrap_or("")),
            })
        })
        .collect();
    Some(hits)
}

/// 同 bili.ts guessTitle：搜索词出现在标题里且 ≤20 字就直接用搜索词；否则括号内容删掉、去 MV/官方/高音质等词；
/// 有《》或「」优先取其中文字；截 40 字符；空则回退原标题前 40 字符。
pub fn guess_title(video_title: &str, query: &str) -> String {
    let q = query.trim();
    if !q.is_empty() && q.chars().count() <= 20 && video_title.to_lowercase().contains(&q.to_lowercase()) {
        return q.to_string();
    }
    // 去括号及其内容：【】 [] （） ()
    let mut t = String::new();
    let chars: Vec<char> = video_title.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        let close = match c { '【' => Some('】'), '[' => Some(']'), '（' => Some('）'), '(' => Some(')'), _ => None };
        if let Some(cl) = close {
            if let Some(j) = chars[i + 1..].iter().position(|&x| x == cl) {
                t.push(' ');
                i = i + 1 + j + 1;
                continue;
            }
        }
        t.push(c);
        i += 1;
    }
    // 英文关键词（整词，大小写不敏感）：MV PV Official Lyrics? Video Audio HD 4K Hi-Res
    let words: Vec<String> = t.split_whitespace().map(|s| s.to_string()).collect();
    let kept: Vec<String> = words.iter().filter(|w| {
        let low = w.to_lowercase();
        let core = low.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        !matches!(core, "mv" | "pv" | "official" | "lyrics" | "lyric" | "video" | "audio" | "hd" | "4k" | "hi-res" | "hires")
    }).cloned().collect();
    let mut t = kept.join(" ");
    for kw in ["官方", "高音质", "无损", "完整版", "动态歌词", "歌词版", "中文字幕", "中字", "修复版", "重制版", "音质"] {
        t = t.replace(kw, " ");
    }
    // \d{3,4}[Pp] 与 \d+FPS
    let w2: Vec<&str> = t.split_whitespace().collect();
    let cleaned: Vec<String> = w2.iter().filter(|w| {
        let l = w.to_lowercase();
        let digits_then_p = (l.ends_with('p') || l.ends_with('p')) && {
            let d: String = l.chars().take_while(|c| c.is_ascii_digit()).collect();
            (3..=4).contains(&d.len()) && d.len() + 1 == l.chars().count()
        };
        let fps = l.strip_suffix("fps").map(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())).unwrap_or(false);
        !(digits_then_p || fps)
    }).map(|s| s.to_string()).collect();
    let t = cleaned.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    let pick_quoted = |open: char, close: char| -> Option<String> {
        let a = video_title.find(open)?;
        let rest = &video_title[a + open.len_utf8()..];
        let b = rest.find(close)?;
        let inner: String = rest[..b].chars().collect();
        if inner.is_empty() { None } else { Some(inner) }
    };
    let base = pick_quoted('《', '》').or_else(|| pick_quoted('「', '」')).unwrap_or(t);
    let cut: String = base.trim().chars().take(40).collect();
    if cut.is_empty() { video_title.trim().chars().take(40).collect() } else { cut }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(md5_hex(b"message digest"), "f96b697d7cb7938d525a2f31aaf161d0");
        assert_eq!(md5_hex("中文".as_bytes()).len(), 32);
    }

    #[test]
    fn parse_ref_and_wbi_signing_shape() {
        assert_eq!(parse_video_ref("BV11HVhz1ErQ"), Some(("BV11HVhz1ErQ".to_string(), None)));
        assert_eq!(parse_video_ref("https://www.bilibili.com/video/BV11HVhz1ErQ?p=3&x=1"), Some(("BV11HVhz1ErQ".to_string(), Some(3))));
        assert_eq!(parse_video_ref("no bv here"), None);
        let q = sign_wbi(&[("search_type", "video".into()), ("keyword", "a b!".into())], "0123456789abcdef0123456789abcdef", 1700000000);
        assert!(q.starts_with("keyword=a%20b&search_type=video&wts=1700000000&w_rid="), "{}", q);
        let rid = q.rsplit("w_rid=").next().unwrap();
        assert_eq!(rid.len(), 32);
        assert_eq!(rid, md5_hex(format!("keyword=a%20b&search_type=video&wts=1700000000{}", "0123456789abcdef0123456789abcdef").as_bytes()));
    }

    #[test]
    fn clean_title_and_https() {
        assert_eq!(clean("  <b>Hello</b>   &amp;  world  ", 90), "Hello & world");
        assert_eq!(clean("abcdefgh", 5), "abcd…");
        assert_eq!(https_url("//i0.hdslb.com/x.jpg"), "https://i0.hdslb.com/x.jpg");
        assert_eq!(https_url("http://i0.hdslb.com/x.jpg"), "https://i0.hdslb.com/x.jpg");
    }

    #[test]
    #[ignore]
    fn live_info_and_audio_for_known_bv() {
        let info = info("BV11HVhz1ErQ").expect("bili info reachable");
        println!("info={}", info);
        assert_eq!(info["bvid"], "BV11HVhz1ErQ");
        let parts = info["parts"].as_array().unwrap();
        assert!(!parts.is_empty());
        let cid = parts[0]["cid"].as_i64().unwrap();
        let a = audio("BV11HVhz1ErQ", cid).expect("bili audio reachable");
        assert!(a["url"].as_str().unwrap().starts_with("http"));
    }

    #[test]
    #[ignore]
    fn live_search_returns_hits() {
        let hits = search("我们说好的 张靓颖", 1, true).expect("search reachable");
        println!("hits[0]={}", hits.first().cloned().unwrap_or(Value::Null));
        assert!(!hits.is_empty(), "search returned no hits");
        assert!(hits[0]["bvid"].as_str().unwrap().starts_with("BV"));
        assert!(!hits[0]["title"].as_str().unwrap().is_empty());
    }

    #[test]
    fn guess_title_rules() {
        assert_eq!(guess_title("张靓颖《我们说好的》官方MV", "我们说好的"), "我们说好的");
        assert_eq!(guess_title("《终于等到你》-张靓颖 百万录音棚4K完整版", ""), "终于等到你");
        assert_eq!(guess_title("【4K】可惜没如果 林俊杰 Official Video", ""), "可惜没如果 林俊杰");
        assert_eq!(guess_title("「小幸运」田馥甄", ""), "小幸运");
        assert_eq!(guess_title("测试短歌30秒", ""), "测试短歌30秒");
    }
}
