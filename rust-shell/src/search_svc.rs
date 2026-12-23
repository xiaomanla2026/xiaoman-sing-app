//! 2026-12-22 Phase 3 · Batch 10f：`POST /api/dsh-xiaoman-cover/search` 直答（B 站搜索 / B 站视频链接 / YouTube 搜索）。
//!
//! 对照 index.ts search（1446–1471）+ youtube.ts searchYoutube：
//!   - q = String(body.q ?? '').trim().slice(0, 80)；空 → 400「要搜什么？」；
//!   - body.source === "youtube" → 学歌环境 python（<dataDir>/engine/venv/Scripts/python.exe 或 bin/python）`-m yt_dlp --flat-playlist --dump-single-json --no-warnings ytsearch<n>:<q>`
//!     （n=6，隐藏窗口，stdout/stderr piped）；退出码非 0：stderr 末 400 → 含 `No module named '?yt_dlp'?` →「学歌环境里没有 yt-dlp（YouTube 搜索组件）。打开设置 → 一键准备，它会补装；或先改用「B 站找」。」；
//!     含 `URL open error|timed out|getaddrinfo|Name or service not known|Connection refused|Unable to download|proxy` →「连不上 YouTube。国内网络访问 YouTube 需要代理：请先开代理再搜，或改用「B 站找」。」；
//!     否则「YouTube 搜索失败：<stderr 末 200>」；成功但非 JSON →「YouTube 搜索结果解析失败（返回不是 JSON）」；成功解析 entries → {id,title,duration?,thumbs[]}（去 id 空、thumbs 去空）；
//!     路由 200 `{ok:true,hits:[{ytId,title,up:"YouTube",durationSec:duration??0,views:0,cover:thumbs[0]??"",guess:guessTitle(title,q)}]}`；
//!     搜索出错 → 502 `{ok:false,error:"YouTube 搜不到"+hint+"："+raw 末 160}`（raw 含 yt-dlp|not found|not recognized|ENOENT（忽略大小写）→ hint「（这台机器没装 yt-dlp，装了才能搜 YouTube）」，否则「（网络或 yt-dlp 的问题）」）；
//!   - 非 YouTube：`parse_video_ref(q)` 命中 → `bili::info(bvid)`；None → 404「找不到这个视频」；成功 → hits 一条 {bvid, page（parts 里 page==ref.page 否则第一项；缺省 1）, title, up, durationSec（该分P时长否则视频时长）, views:0, cover, guess:guessTitle(title)}；
//!   - 否则 `bili::search(q, 1, true)`：None → 502「B 站搜索暂时用不了，过一会儿再试」；Some → 200 hits（每项加 page:1 与 guess:guessTitle(title,q)）。

use std::process::{Command, Stdio};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::bili;
use crate::studio;

fn re(slot: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    slot.get_or_init(|| Regex::new(pat).unwrap())
}

fn tail_chars(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    c[c.len().saturating_sub(n)..].iter().collect()
}

fn js_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Null) | None => String::new(),
        Some(_) => "[object Object]".to_string(),
    }
}

#[derive(Debug)]
pub struct YtHit {
    pub id: String,
    pub title: String,
    pub duration: Option<f64>,
    pub thumbs: Vec<String>,
}

/// 同 searchYoutube 的 stderr 分类：返回抛出的 Error.message。
pub fn map_yt_error(stderr: &str) -> String {
    static MISSING: OnceLock<Regex> = OnceLock::new();
    static NET: OnceLock<Regex> = OnceLock::new();
    let err = tail_chars(stderr, 400);
    if re(&MISSING, r"(?i)No module named '?yt_dlp'?").is_match(&err) {
        return "学歌环境里没有 yt-dlp（YouTube 搜索组件）。打开设置 → 一键准备，它会补装；或先改用「B 站找」。".to_string();
    }
    if re(&NET, r"(?i)URL open error|timed out|getaddrinfo|Name or service not known|Connection refused|Unable to download|proxy").is_match(&err) {
        return "连不上 YouTube。国内网络访问 YouTube 需要代理：请先开代理再搜，或改用「B 站找」。".to_string();
    }
    format!("YouTube 搜索失败：{}", tail_chars(&err, 200))
}

/// 解析 yt-dlp `--dump-single-json` 输出（entries → YtHit）。
pub fn parse_yt_dump(out: &str) -> Result<Vec<YtHit>, String> {
    let j: Value = serde_json::from_str(out).map_err(|_| "YouTube 搜索结果解析失败（返回不是 JSON）".to_string())?;
    let mut hits: Vec<YtHit> = Vec::new();
    if let Some(entries) = j.get("entries").and_then(|v| v.as_array()) {
        for e in entries {
            let id = js_str(e.get("id"));
            if id.is_empty() {
                continue;
            }
            let title = js_str(e.get("title"));
            let duration = e.get("duration").and_then(|v| v.as_f64()).filter(|n| n.is_finite());
            let thumbs: Vec<String> = e
                .get("thumbnails")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().map(|t| js_str(t.get("url"))).filter(|s| !s.is_empty()).collect())
                .unwrap_or_default();
            hits.push(YtHit { id, title, duration, thumbs });
        }
    }
    Ok(hits)
}

/// 同 searchYoutube(python, query, n)：跑 `python -m yt_dlp --flat-playlist --dump-single-json --no-warnings ytsearch<n>:<query>`；
/// 失败按 stderr 分类成中文 Error 消息；成功但非 JSON → 解析失败消息。
pub fn search_youtube(python: &str, query: &str, n: u32) -> Result<Vec<YtHit>, String> {
    let mut c = Command::new(python);
    c.args(["-m", "yt_dlp", "--flat-playlist", "--dump-single-json", "--no-warnings", &format!("ytsearch{}:{}", n, query)])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = match c.output() {
        Ok(o) => o,
        Err(e) => return Err(format!("YouTube 搜索失败：{}", tail_chars(&e.to_string(), 200))),
    };
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        return Err(map_yt_error(&err));
    }
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    parse_yt_dump(&stdout)
}

/// 同 index.ts 搜索路由的 catch：`'YouTube 搜不到' + hint + '：' + raw.slice(-160)`。
pub fn youtube_error_body(raw: &str) -> Value {
    static HINT: OnceLock<Regex> = OnceLock::new();
    let hint = if re(&HINT, r"(?i)yt-dlp|not found|not recognized|ENOENT").is_match(raw) {
        "（这台机器没装 yt-dlp，装了才能搜 YouTube）"
    } else {
        "（网络或 yt-dlp 的问题）"
    };
    json!({"ok": false, "error": format!("YouTube 搜不到{}：{}", hint, tail_chars(raw, 160))})
}

fn dur_value(v: f64) -> Value {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9.0e15 {
        json!(v as i64)
    } else if v.is_finite() {
        json!(v)
    } else {
        json!(0)
    }
}

pub fn handle_search(runtime_dir: &std::path::Path, data_dir: &std::path::Path, body: &Value) -> (u16, Value) {
    let _ = runtime_dir;
    let q_raw = body.get("q").and_then(|v| v.as_str()).unwrap_or("").trim();
    let q: String = q_raw.chars().take(80).collect();
    if q.is_empty() {
        return (400, json!({"ok": false, "error": "要搜什么？"}));
    }
    let source = body.get("source").and_then(|v| v.as_str()).unwrap_or("");
    if source == "youtube" {
        let engine = data_dir.join("engine");
        let python = if cfg!(windows) {
            engine.join("venv").join("Scripts").join("python.exe")
        } else {
            engine.join("venv").join("bin").join("python")
        };
        return match search_youtube(&studio::norm_path(&python), &q, 6) {
            Ok(hits) => {
                let arr: Vec<Value> = hits
                    .iter()
                    .map(|h| {
                        json!({
                            "ytId": h.id,
                            "title": h.title,
                            "up": "YouTube",
                            "durationSec": h.duration.map(dur_value).unwrap_or(json!(0)),
                            "views": 0,
                            "cover": h.thumbs.first().cloned().unwrap_or_default(),
                            "guess": bili::guess_title(&h.title, &q),
                        })
                    })
                    .collect();
                (200, json!({"ok": true, "hits": arr}))
            }
            Err(raw) => (502, youtube_error_body(&raw)),
        };
    }
    if let Some((bvid, page_opt)) = bili::parse_video_ref(&q) {
        let Some(info) = bili::info(&bvid) else {
            return (404, json!({"ok": false, "error": "找不到这个视频"}));
        };
        let parts = info.get("parts").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let want_page = page_opt.unwrap_or(1) as u64;
        let part = parts.iter().find(|p| p.get("page").and_then(|v| v.as_u64()) == Some(want_page)).or_else(|| parts.first());
        let page = part.and_then(|p| p.get("page")).cloned().unwrap_or(json!(1));
        let dur = part.and_then(|p| p.get("durationSec")).cloned().or_else(|| info.get("durationSec").cloned()).unwrap_or(json!(0));
        let title_v = info.get("title").cloned().unwrap_or(json!(""));
        let title_s = title_v.as_str().unwrap_or("").to_string();
        // {bvid: info.bvid, page: part?.page ?? 1, title: info.title, up: info.up, durationSec: part?.durationSec ?? info.durationSec, views: 0, cover: info.cover, guess: guessTitle(info.title)}
        let mut hit = Map::new();
        hit.insert("bvid".into(), info.get("bvid").cloned().unwrap_or(json!(bvid)));
        hit.insert("page".into(), page);
        hit.insert("title".into(), title_v);
        hit.insert("up".into(), info.get("up").cloned().unwrap_or(json!("")));
        hit.insert("durationSec".into(), dur);
        hit.insert("views".into(), json!(0));
        hit.insert("cover".into(), info.get("cover").cloned().unwrap_or(json!("")));
        hit.insert("guess".into(), json!(bili::guess_title(&title_s, "")));
        return (200, json!({"ok": true, "hits": [Value::Object(hit)]}));
    }
    match bili::search(&q, 1, true) {
        None => (502, json!({"ok": false, "error": "B 站搜索暂时用不了，过一会儿再试"})),
        Some(hits) => {
            let arr: Vec<Value> = hits
                .iter()
                .map(|h| {
                    let mut o = h.as_object().cloned().unwrap_or_default();
                    o.insert("page".into(), json!(1));
                    let t = h.get("title").and_then(|v| v.as_str()).unwrap_or("");
                    o.insert("guess".into(), json!(bili::guess_title(t, &q)));
                    Value::Object(o)
                })
                .collect();
            (200, json!({"ok": true, "hits": arr}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_error_classification_and_route_body() {
        // 未装 yt-dlp
        let m = map_yt_error("Traceback...\nModuleNotFoundError: No module named 'yt_dlp'\n");
        assert!(m.starts_with("学歌环境里没有 yt-dlp（YouTube 搜索组件）"), "{}", m);
        // 网络问题
        let m2 = map_yt_error("ERROR: Unable to download webpage: <urlopen error [Errno 11001] getaddrinfo failed>");
        assert!(m2.starts_with("连不上 YouTube。国内网络访问 YouTube 需要代理"), "{}", m2);
        let m3 = map_yt_error("ERROR: something odd happened");
        assert_eq!(m3, "YouTube 搜索失败：ERROR: something odd happened");
        // 路由 catch：raw 含 yt-dlp → 第一种 hint；网络中文消息不含关键词 → 第二种 hint
        let b = youtube_error_body(&m);
        assert!(b["error"].as_str().unwrap().starts_with("YouTube 搜不到（这台机器没装 yt-dlp，装了才能搜 YouTube）：学歌环境里没有 yt-dlp"), "{}", b);
        let b2 = youtube_error_body(&m2);
        assert!(b2["error"].as_str().unwrap().starts_with("YouTube 搜不到（网络或 yt-dlp 的问题）：连不上 YouTube"), "{}", b2);
        let long = "x".repeat(300);
        let b3 = youtube_error_body(&format!("not found {}", long));
        let e = b3["error"].as_str().unwrap();
        assert!(e.starts_with("YouTube 搜不到（这台机器没装 yt-dlp，装了才能搜 YouTube）："));
        assert!(e.chars().count() <= "YouTube 搜不到（这台机器没装 yt-dlp，装了才能搜 YouTube）：".chars().count() + 160);
    }

    #[test]
    fn parse_yt_dump_maps_entries() {
        let j = r#"{"entries":[{"id":"abcDEF12345","title":"张靓颖《玲珑》官方MV","duration":245,"thumbnails":[{"url":"https://i.ytimg.com/1.jpg"},{"url":""},{"x":1}]},{"id":"","title":"skip"},{"id":12345,"title":null,"duration":"no"}]}"#;
        let hits = parse_yt_dump(j).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].id, "abcDEF12345");
        assert_eq!(hits[0].title, "张靓颖《玲珑》官方MV");
        assert_eq!(hits[0].duration, Some(245.0));
        assert_eq!(hits[0].thumbs, vec!["https://i.ytimg.com/1.jpg".to_string()]);
        assert_eq!(hits[1].id, "12345");
        assert_eq!(hits[1].title, "");
        assert_eq!(hits[1].duration, None);
        assert!(hits[1].thumbs.is_empty());
        let err = parse_yt_dump("not json").unwrap_err();
        assert_eq!(err, "YouTube 搜索结果解析失败（返回不是 JSON）");
        assert_eq!(parse_yt_dump("{}").unwrap().len(), 0);
    }

    #[test]
    fn search_route_validation_and_youtube_missing_python() {
        let d = std::env::temp_dir().join(format!("xm-search-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&d).unwrap();
        let rt = d.join("rt");
        let home = d.join("home");
        assert_eq!(handle_search(&rt, &home, &json!({})), (400, json!({"ok": false, "error": "要搜什么？"})));
        assert_eq!(handle_search(&rt, &home, &json!({"q": "   "})).0, 400);
        // 假 home 没有 engine/venv python → spawn 失败 → 502，hint 第二种（错误串不含 yt-dlp/not found/not recognized/ENOENT）
        let (st, j) = handle_search(&rt, &home, &json!({"q": "玲珑", "source": "youtube"}));
        assert_eq!(st, 502, "{}", j);
        let e = j["error"].as_str().unwrap();
        assert!(e.starts_with("YouTube 搜不到（网络或 yt-dlp 的问题）：YouTube 搜索失败："), "{}", e);
        let _ = std::fs::remove_dir_all(&d);
    }
}
