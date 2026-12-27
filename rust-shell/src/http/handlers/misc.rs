//! 2026-12-27 · 06 壳模块拆分（Step 3）：`shell_http.rs` 的 handler 按域拆到这里。
//!
//! 从 `shell_http.rs` 原样搬出（纯移动 + 可见性）；URL / 状态码 / 响应体 / 逻辑一律不变。
//! 由 `crate::http::handlers::*` 重导出（routes.rs 用）；门面仍在 `shell_http.rs`。

#![allow(unused_imports)]
//! 杂项：剪贴板/access/打开目录与说明书/open-*/reveal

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

pub(crate) fn handle_clipboard(stream: &mut TcpStream, method: &str, body: &[u8], head_only: bool) -> std::io::Result<()> {
    match method {
        "GET" => {
            let text = clip_get().unwrap_or_default();
            write_json(stream, 200, "OK", &json!({"ok": true, "text": text}), head_only)
        }
        "POST" => {
            let v: serde_json::Value = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(_) => return write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad json"}), false),
            };
            let Some(text) = v.get("text").and_then(|x| x.as_str()) else {
                return write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "text required"}), false);
            };
            if clip_set(text) {
                write_json(stream, 200, "OK", &json!({"ok": true}), false)
            } else {
                write_json(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "clipboard failed"}), false)
            }
        }
        _ => write_json(stream, 405, "Method Not Allowed", &json!({"ok": false, "error": "method not allowed"}), false),
    }
}

pub(crate) fn clip_get() -> Option<String> {
    #[cfg(windows)]
    {
        clip::get_text()
    }
    #[cfg(not(windows))]
    {
        use std::process::{Command, Stdio};
        // 非 Windows 无内置剪贴板 API：依次尝试 Wayland（wl-clipboard）与 X11（xclip/xsel）；都没有或失败返回 None
        let tools: [(&str, &[&str]); 3] = [
            ("wl-paste", &["--no-newline"]),
            ("xclip", &["-selection", "clipboard", "-o"]),
            ("xsel", &["--clipboard", "--output"]),
        ];
        for (prog, args) in tools {
            let Ok(out) = Command::new(prog).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output() else { continue };
            if out.status.success() {
                return Some(String::from_utf8_lossy(&out.stdout).to_string());
            }
        }
        None
    }
}

pub(crate) fn clip_set(text: &str) -> bool {
    #[cfg(windows)]
    {
        clip::set_text(text)
    }
    #[cfg(not(windows))]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let tools: [(&str, &[&str]); 3] = [
            ("wl-copy", &[]),
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ];
        for (prog, args) in tools {
            let Ok(mut child) = Command::new(prog).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { continue };
            let wrote = match child.stdin.take() {
                Some(mut si) => si.write_all(text.as_bytes()).is_ok(),
                None => false,
            };
            if !wrote {
                let _ = child.kill();
                let _ = child.wait();
                continue;
            }
            // 写端已随 si drop 关闭（子进程读到 EOF）；等工具退出，成功即视为已写入
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                return true;
            }
        }
        false
    }
}

#[cfg(windows)]
pub(crate) mod clip {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(fmt: u32) -> isize;
        fn SetClipboardData(fmt: u32, mem: isize) -> isize;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(h: isize) -> *mut c_void;
        fn GlobalUnlock(h: isize) -> i32;
        fn GlobalSize(h: isize) -> usize;
        fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
        fn GlobalFree(h: isize) -> isize;
    }

    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;

    /// 读系统剪贴板的 Unicode 文本（对应 shell.mjs readClipboardText 的 Get-Clipboard；失败返回 None → 空串）。
    pub fn get_text() -> Option<String> {
        unsafe {
            if OpenClipboard(0) == 0 {
                return None;
            }
            let mut out = None;
            let h = GetClipboardData(CF_UNICODETEXT);
            if h != 0 {
                let p = GlobalLock(h) as *const u16;
                if !p.is_null() {
                    let n = GlobalSize(h) / 2;
                    let mut v: Vec<u16> = Vec::with_capacity(n.min(1_000_000));
                    for i in 0..n {
                        let c = *p.add(i);
                        if c == 0 {
                            break;
                        }
                        v.push(c);
                    }
                    GlobalUnlock(h);
                    out = Some(String::from_utf16_lossy(&v));
                }
            }
            CloseClipboard();
            out
        }
    }

    /// 写系统剪贴板（对应 shell.mjs writeClipboardText 的 Set-Clipboard）。
    pub fn set_text(text: &str) -> bool {
        unsafe {
            if OpenClipboard(0) == 0 {
                return false;
            }
            EmptyClipboard();
            let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = wide.len() * 2;
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
            let mut ok = false;
            if h != 0 {
                let p = GlobalLock(h) as *mut u16;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    GlobalUnlock(h);
                    if SetClipboardData(CF_UNICODETEXT, h) != 0 {
                        ok = true;
                    } else {
                        GlobalFree(h);
                    }
                } else {
                    GlobalFree(h);
                }
            }
            CloseClipboard();
            ok
        }
    }
}


// ====================== 2026-12-22 Phase 3 · Batch 2：只读数据路由（Rust 直读文件，复刻插件宿主语义） ======================
// 迁入：GET /api/dsh-xiaoman-cover/{status, library, song, audio(Range), cache}
// 语义对照：plugin/dsh-sing-xiaoman/src/{index.ts, library.ts}（2026-12-22 版）。
// 仍留在 Node 的：settings（含 studio.check missing）、cover（联网搜图/生成）、jobs、studio、货架、edit*、learn…（Batch 3+）

use std::collections::HashSet;
use std::io::{Seek, SeekFrom};

pub(crate) fn handle_access(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    write_json_ns(stream, 200, "OK", &crate::access::public_clients(&dd), head_only)
}

pub(crate) fn handle_access_ui(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    write_json_ns(stream, 200, "OK", &crate::access::ui_credential(&dd), head_only)
}

pub(crate) fn handle_access_log(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    let jobs = crate::learner_svc::global().map(|s| s.jobs_snapshot(0.0).0).unwrap_or_default();
    write_json_ns(stream, 200, "OK", &crate::access::log_with_jobs(&dd, &jobs), head_only)
}

pub(crate) fn handle_access_set(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let status = b.get("status").and_then(|v| v.as_str()).unwrap_or("");
    let dd = data_dir(ctx);
    let res = crate::access::set_status(&dd, id, status);
    if res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        write_json_ns(stream, 200, "OK", &res, head_only)
    } else {
        write_json_ns(stream, 400, "Bad Request", &res, head_only)
    }
}

/// 2026-12-24：直接播放已有成品（歌库已有）也过接入审核并留痕（action=serve；source=library）。
pub(crate) fn handle_access_serve(stream: &mut TcpStream, ctx: &Ctx, headers: &[(String, String)], body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let title: String = b.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().chars().take(80).collect();
    let dd = data_dir(ctx);
    match crate::access::authorize_action(&dd, headers, &title, "library", "serve") {
        Ok(c) => {
            crate::access::record_action(&dd, &c, &title, "library", "serve");
            write_json_ns(stream, 200, "OK", &json!({"ok": true}), head_only)
        }
        Err(resp) => write_json_ns(stream, 403, "Forbidden", &resp, head_only),
    }
}


// ====================== 2026-12-22 Phase 3 · Batch 8a：reveal / open-dir / open-song-dir（打开数据目录/歌目录）======================

pub(crate) fn lex_abs(p: &str) -> PathBuf {
    let raw = Path::new(p);
    let joined = if raw.is_absolute() { raw.to_path_buf() } else { std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(raw) };
    let mut out = PathBuf::new();
    for c in joined.components() {
        use std::path::Component::*;
        match c {
            CurDir => {}
            ParentDir => { out.pop(); }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub(crate) fn open_in_explorer(dir: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("explorer.exe");
        c.arg(dir).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).creation_flags(0x0800_0000);
        let _ = c.spawn();
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = std::process::Command::new(opener).arg(dir).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
    }
}

/// 2026-12-26：POST /open-manual——打开详细说明书：先 <runtime>/docs/manual.html、<runtime>/bundle-runtime/docs/manual.html，
/// 再 runtime 上一级的 bundle-runtime/docs、docs（DSH 插件模式 runtime=插件/runtime，上一级=插件仓库根，那里的 docs 放的是「说明书-0.4.5-详细版.html」）。找不到 → 404。
pub(crate) fn handle_open_manual(runtime_dir: &Path) -> (u16, serde_json::Value) {
    let mut cands: Vec<std::path::PathBuf> = Vec::new();
    cands.push(runtime_dir.join("docs").join("manual.html"));
    cands.push(runtime_dir.join("bundle-runtime").join("docs").join("manual.html"));
    if let Some(p) = runtime_dir.parent() {
        cands.push(p.join("bundle-runtime").join("docs").join("manual.html"));
        let d = p.join("docs");
        cands.push(d.join("manual.html"));
        if let Ok(rd) = std::fs::read_dir(&d) {
            let mut names: Vec<String> = rd.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with(".html")).collect();
            names.sort();
            if let Some(n) = names.iter().find(|n| n.contains("说明书")).cloned().or_else(|| names.first().cloned()) {
                cands.push(d.join(n));
            }
        }
    }
    for c in &cands {
        if c.is_file() {
            let s = crate::studio::norm_path(c);
            open_in_explorer(&s);
            return (200, json!({"ok": true, "path": s}));
        }
    }
    (404, json!({"ok": false, "error": "这台机器上没有说明书文件（桌面版/安装包才带）"}))
}

/// 2026-12-27：POST /api/open-url {url} 的域名放行规则——
/// 只允许 http/https、域名是更新/文档里用到的站点（github.com / modelscope.cn / modelscope.ai / huggingface.co 及其子域），
/// 不接受 localhost、带 userinfo 的地址或别的协议（file:// 之类）。
pub(crate) fn open_url_allowed(url: &str) -> bool {
    let u = url.trim();
    let rest = if let Some(r) = u.strip_prefix("https://") {
        r
    } else if let Some(r) = u.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let authority = rest.split(|c| c == '/' || c == '?' || c == '#').next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    let host = authority.split(':').next().unwrap_or("").to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    const DOMAINS: [&str; 4] = ["github.com", "modelscope.cn", "modelscope.ai", "huggingface.co"];
    DOMAINS.iter().any(|d| host == *d || host.ends_with(&format!(".{}", d)))
}

/// 2026-12-27：POST /api/open-url——用系统默认浏览器打开外链。
/// Linux 壳（WebKitGTK）不会自己处理 `<a target="_blank">` 的新窗口，页面里的外链统一走这里；
/// 用 `Command` 直接传 argv（不经过 shell），避免命令注入。
pub(crate) fn handle_open_url(b: &serde_json::Value) -> (u16, serde_json::Value) {
    let url = b.get("url").and_then(|v| v.as_str()).map(|s| s.trim()).unwrap_or("");
    if url.is_empty() {
        return (400, json!({"ok": false, "error": "缺少 url"}));
    }
    if !open_url_allowed(url) {
        return (400, json!({"ok": false, "error": "只支持打开更新/文档里用到的 http(s) 链接"}));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = std::process::Command::new(opener)
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    (200, json!({"ok": true, "url": url}))
}

/// POST /reveal {path?}：只允许打开 <dataDir> 本身或其子目录（词法解析后大小写不敏感比较，Windows 用分隔符边界）；目标不存在会 mkdir。
pub(crate) fn handle_reveal(dd: &Path, b: &serde_json::Value) -> (u16, serde_json::Value) {
    let want = b.get("path").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).unwrap_or_default();
    let root = lex_abs(&crate::studio::norm_path(dd));
    let target = if want.is_empty() { root.clone() } else { lex_abs(&want) };
    let root_low = root.to_string_lossy().to_lowercase();
    let target_low = target.to_string_lossy().to_lowercase();
    let sep = std::path::MAIN_SEPARATOR.to_string();
    let allowed = target_low == root_low || target_low.starts_with(&format!("{}{}", root_low.trim_end_matches(&sep), sep));
    if !allowed {
        return (403, json!({"ok": false, "error": "只能打开插件自己的数据目录"}));
    }
    let _ = fs::create_dir_all(&target);
    let path = crate::studio::norm_path(&target);
    open_in_explorer(&path);
    (200, json!({"ok": true, "path": path}))
}

/// POST /open-dir {which?}：只按枚举打开插件自己的目录（models / pretrain / configs / asr / 默认 msst）。
pub(crate) fn handle_open_dir(dd: &Path, b: &serde_json::Value) -> (u16, serde_json::Value) {
    let settings = read_settings(dd);
    let pstr = |k: &str| settings.pointer(&format!("/paths/{}", k)).and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let msst_home = pstr("msstHome").map(PathBuf::from).unwrap_or_else(|| dd.join("msst"));
    let models_dir = pstr("modelsDir").map(PathBuf::from).unwrap_or_else(|| dd.join("models"));
    let which = b.get("which").and_then(|v| v.as_str()).unwrap_or("");
    let dir = match which {
        "models" => models_dir,
        "pretrain" => msst_home.join("pretrain"),
        "configs" => msst_home.join("configs"),
        "asr" => dd.join("asr"),
        _ => msst_home,
    };
    if !dir.exists() {
        return (404, json!({"ok": false, "error": format!("目录不存在：{}", crate::studio::norm_path(&dir))}));
    }
    let dir_s = crate::studio::norm_path(&dir);
    open_in_explorer(&dir_s);
    (200, json!({"ok": true, "dir": dir_s}))
}

/// POST /open-song-dir {id}：打开 songsDir 下该歌的目录（id 不能含路径分隔符或为 . / ..）。
pub(crate) fn handle_open_song_dir(dd: &Path, b: &serde_json::Value) -> (u16, serde_json::Value) {
    let id = match b.get("id") { Some(serde_json::Value::String(s)) => s.trim().to_string(), _ => String::new() };
    if id.is_empty() || id.contains('/') || id.contains('\\') || id == "." || id == ".." {
        return (400, json!({"ok": false, "error": "歌曲 id 不对"}));
    }
    let settings = read_settings(dd);
    let root = library_dirs(dd, &settings)[0].clone();
    let dir = root.join(&id);
    if !dir.exists() {
        return (404, json!({"ok": false, "error": "这首歌的目录不存在"}));
    }
    let dir_s = crate::studio::norm_path(&dir);
    open_in_explorer(&dir_s);
    (200, json!({"ok": true, "dir": dir_s}))
}

// ====================== 2026-12-22 Phase 3 · Batch 5b-8：shell.mjs 对外 API（health / songs / sing / job / file） ======================

pub(crate) fn valid_public_id(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::open_url_allowed;

    #[test]
    fn open_url_allows_known_sites_only() {
        assert!(open_url_allowed("https://github.com/xiaomanla2026/xiaoman-sing-app/releases/latest"));
        assert!(open_url_allowed("https://www.modelscope.cn/models/xiaomanla2026/xiaoman-sing-app"));
        assert!(open_url_allowed("https://www.modelscope.ai/models/xiaomanla2026/xiaoman-sing-app"));
        assert!(open_url_allowed("https://huggingface.co/datasets/mmsljy/xiaoman-sing-app"));
        assert!(open_url_allowed("http://github.com/x"));
        assert!(!open_url_allowed("https://evil.example/x"));
        assert!(!open_url_allowed("https://github.com.evil.example/x"));
        assert!(!open_url_allowed("https://user@github.com/x"));
        assert!(!open_url_allowed("file:///etc/passwd"));
        assert!(!open_url_allowed("javascript:alert(1)"));
        assert!(!open_url_allowed("https://localhost/x"));
        assert!(!open_url_allowed(""));
        assert!(!open_url_allowed("ftp://github.com/x"));
    }
}
