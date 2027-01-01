// 小满的歌 · Rust 壳（Tauri 2）—— Phase 2.3 迷你播放条版
//
// 已完成：M1 最小壳 / M3 复测 / 2.1 NSIS 打包 / 2.2 原生件（托盘、关闭到托盘、单实例、开机自启）
//         / 2.3 迷你播放条（含窗内歌词卡片、歌单页、本地歌曲选择）。
//
// 2.3 说明：
//   - 现有前端（web/src/MiniPlayerWindow.tsx）在 ?mini=1 时渲染迷你播放条（72 逻辑像素高；展开歌词卡片 444；歌单页 420），
//     通过 WebView2 的 window.chrome.webview.postMessage / addEventListener 与 C# 壳通信。
//   - Tauri 的 wry 也占用 window.chrome.webview.postMessage 走 Tauri IPC，所以我们在页面加载前注入 SHIM：
//       * 对象消息且 type 以 "xm-" 开头 → window.__TAURI_INTERNALS__.invoke('xm_host_msg', ...) 到 Rust
//       * 其它（含 Tauri 自己的字符串 IPC）→ 调用原 postMessage，不影响 Tauri 内部
//       * addEventListener('message') 收到 Rust 通过 window.__xmHostDispatch(...) 派发的消息（xm-picked）
//     capabilities/default.json 里对 http://127.0.0.1:17890/* 的 remote 放行 IPC。
//   - 迷你窗：Tauri 第二窗口 "mini"，无边框、置顶、不进任务栏、660×72 逻辑像素、屏幕工作区右下角、Win32 圆角 Region 裁剪
//     （半径 28 逻辑像素，同 C# ApplyMiniRegion），背景色随 xm-theme 在 day(244,247,252)/night(11,18,38) 间切换。
//   - 弹出时机同 C# HideToTray：主窗隐藏到托盘且 xm-state 报告 playing=true → 弹迷你窗；主窗重新显示（托盘/单实例唤回）→ 关迷你窗。
//   - 歌词：新版迷你窗把歌词卡片做在同一个窗口里（展开时 xm-mini-h 444），不再用旧的独立 LyricsForm（前端已无 ?lyrics=1 入口）。
//   - 媒体键：前端 engine.ts 已用 navigator.mediaSession 注册 play/pause/stop/prev/next/seek；WebView2 承载，壳这侧无需额外代码
//     （未用物理媒体键做自动化验证）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod access;
mod http;
mod shell_http;
mod studio;
mod learner;
mod version;
mod self_update;
mod plan;
mod learner_run;
mod learner_state;
mod bili;
mod bridge;
mod editor;
mod svc_bridge;
mod trainer;
mod setup_base;
mod setup_svc;
mod setup_run;
mod shelf_svc;
mod recipe_svc;
mod settings_svc;
mod songs_svc;
mod titles;
mod library_svc;
mod lyrics_svc;
mod lyrics_fill;
mod covers_svc;
mod search_svc;
mod uvr6;
mod dataset_svc;
mod training_svc;
mod voices_svc;
mod learner_svc;
mod mcp;
mod export_svc;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::time::Duration;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::Color;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
#[cfg(windows)]
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_dialog::DialogExt as _;

const PORT: u16 = 17890;
/// 2026-12-23 Batch 45：备用端口池。17890 被「另一个数据目录的服务」占着时，桌面端改用这里的空端口，
/// 窗口/迷你窗/守护线程都跟着实际端口走——不再静默复用别的数据目录的服务（之前 fresh-2 桌面连到真实库）。
const ALT_PORTS_START: u16 = 17900;
const ALT_PORTS_END: u16 = 17920;
static SERVICE_PORT: AtomicU16 = AtomicU16::new(PORT);
fn service_port() -> u16 {
    SERVICE_PORT.load(Ordering::SeqCst)
}
fn main_url() -> String {
    format!("http://127.0.0.1:{}/ui/app/", service_port())
}
fn mini_url() -> String {
    format!("http://127.0.0.1:{}/ui/app/?mini=1", service_port())
}
const TRAY_ID: &str = "xiaoman-main-tray";

static ALLOW_EXIT: AtomicBool = AtomicBool::new(false);
static PLAYING: AtomicBool = AtomicBool::new(false);

struct TrayState {
    autostart_item: CheckMenuItem<tauri::Wry>,
}

/// 注入到主窗与迷你窗页面的桥（在页面脚本运行前执行）。
const SHELL_SHIM_JS: &str = r#"(function () {
  var info = 'init';
  try {
    var wv = window.chrome && window.chrome.webview;
    if (!wv) {
      // Linux（WebKitGTK）没有 WebView2 的 chrome.webview：补一个同名对象，页面 postMessage({type:'xm-*'}) 就能走 Tauri invoke 报到宿主
      try { window.chrome = window.chrome || {}; window.chrome.webview = {}; wv = window.chrome.webview; } catch (e) {}
    }
    info = 'wv=' + (!!wv) + ' ipc=' + !!(window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke);
    if (wv) {
      var origPost = (typeof wv.postMessage === 'function') ? wv.postMessage.bind(wv) : null;
      var listeners = [];
      var lastXmState = '';
      var post = function (msg) {
        try {
          if (msg && typeof msg === 'object' && msg.type === 'xm-state') {
            var sj = (msg.playing ? '1' : '0') + '|' + (msg.hasSong ? '1' : '0');
            if (sj === lastXmState) return;
            lastXmState = sj;
          }
          if (msg && typeof msg === 'object' && typeof msg.type === 'string' && msg.type.indexOf('xm-') === 0) {
            if (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke) {
              var p = window.__TAURI_INTERNALS__.invoke('xm_host_msg', { msg: JSON.stringify(msg) });
              if (p && p.catch) p.catch(function () {});
              return;
            }
          }
          if (origPost) origPost(msg);
        } catch (e) { /* ignore */ }
      };
      try { wv.postMessage = post; } catch (e1) {
        try { Object.defineProperty(wv, 'postMessage', { value: post, configurable: true, writable: true }); } catch (e2) { info += ' postFail'; }
      }
      try {
        wv.addEventListener = function (t, fn) { if (t === 'message' && typeof fn === 'function') listeners.push(fn); };
        wv.removeEventListener = function (t, fn) { var i = listeners.indexOf(fn); if (i >= 0) listeners.splice(i, 1); };
      } catch (e) {}
      window.__xmHostDispatch = function (data) {
        for (var i = 0; i < listeners.length; i++) { try { listeners[i]({ data: data }); } catch (e) {} }
      };
    } else {
      window.__xmHostDispatch = function () {};
    }
    var sendBoot = function (tag) {
      try {
        if (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke) {
          var pb = window.__TAURI_INTERNALS__.invoke('xm_host_msg', { msg: JSON.stringify({ type: 'xm-boot', tag: tag, info: info }) });
          if (pb && pb.catch) pb.catch(function (e) { try { document.title = 'XMBOOT-REJECT ' + String(e).slice(0, 90); } catch (x) {} });
        } else {
          try { document.title = 'XMBOOT-NOIPC ' + info; } catch (x) {}
        }
      } catch (e) { try { document.title = 'XMBOOT-THROW ' + String(e).slice(0, 70); } catch (x) {} }
    };
    sendBoot('now');
    setTimeout(function () { sendBoot('later'); }, 1500);
  } catch (e) {
    try { document.title = 'XMBOOT-OUTER ' + String(e).slice(0, 70); } catch (x) {}
  }
})();"#;

// ---------------------------------------------------------------- Windows FFI
#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, utype: u32) -> i32;
    fn GetForegroundWindow() -> isize;
    fn ReleaseCapture() -> i32;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn SetWindowRgn(hwnd: isize, hrgn: isize, redraw: i32) -> i32;
    fn GetClientRect(hwnd: isize, rect: *mut RECT) -> i32;
    fn GetWindowRect(hwnd: isize, rect: *mut RECT) -> i32;
    fn ClientToScreen(hwnd: isize, pt: *mut POINT) -> i32;
}

#[repr(C)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}
#[cfg(windows)]
#[link(name = "gdi32")]
extern "system" {
    fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> isize;
}

/// 给 GUI 版（无控制台）用的日志：写 %LOCALAPPDATA%\\XiaomanSing\\rust-shell.log；debug 构建同时打印到控制台。
/// windows_subsystem="windows" 下 stdout 没有控制台，不能再用 println!（写失败会 panic）。
pub(crate) fn local_appdata() -> String {
    #[cfg(not(windows))]
    {
        if let Ok(v) = std::env::var("XDG_STATE_HOME") {
            if !v.trim().is_empty() { return PathBuf::from(v).to_string_lossy().to_string(); }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() { return PathBuf::from(home).join(".local").join("state").to_string_lossy().to_string(); }
        }
    }
    if let Ok(v) = std::env::var("LOCALAPPDATA") {
        if !v.trim().is_empty() { return v; }
    }
    if let Ok(up) = std::env::var("USERPROFILE") {
        if !up.trim().is_empty() { return PathBuf::from(up).join("AppData").join("Local").to_string_lossy().to_string(); }
    }
    std::env::temp_dir().to_string_lossy().to_string()
}

pub(crate) fn log(msg: &str) {
    let dir = PathBuf::from(local_appdata()).join("XiaomanSingData"); // 2026-12-23：日志不再写进安装目录（%LOCALAPPDATA%\XiaomanSing 现在是程序目录）
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("rust-shell.log")) {
        let _ = writeln!(f, "{}", msg);
    }
    #[cfg(debug_assertions)]
    {
        eprintln!("{}", msg);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn message_box(text: &str, caption: &str, flags: u32) -> i32 {
    let t = wide(text);
    let c = wide(caption);
    #[cfg(windows)]
    {
        let hwnd = unsafe { GetForegroundWindow() };
        unsafe { MessageBoxW(hwnd, t.as_ptr(), c.as_ptr(), flags) }
    }
    #[cfg(not(windows))]
    {
        let _ = (t, c, flags);
        0
    }
}

fn hwnd_of(w: &WebviewWindow) -> Option<isize> {
    #[cfg(windows)]
    {
        w.hwnd().ok().map(|h| h.0 as isize)
    }
    #[cfg(not(windows))]
    {
        let _ = w;
        None
    }
}

/// 当前是否走 Wayland 的 GTK 后端（main 不再强制 x11；外部可传 GDK_BACKEND=x11 回退）
#[cfg(target_os = "linux")]
fn is_wayland_backend() -> bool {
    match std::env::var("GDK_BACKEND") {
        Ok(v) => v.to_ascii_lowercase().split(',').next().unwrap_or("").trim().starts_with("wayland"),
        Err(_) => std::env::var_os("WAYLAND_DISPLAY").is_some(),
    }
}

/// Win11 无边框小窗的圆角裁剪：半径 28 逻辑像素。
/// SetWindowRgn 用窗口坐标（窗口外框左上为 0），而内容是画在客户区里；客户区在外框内有偏移
/// （实测 DWM 不可见边框：左 12 上 2 物理像素），必须按客户区矩形设 Region，
/// 否则左边/底部露出窗口底色、右边被裁掉（2026-12-22 哥哥截图发现「浮动条左边露出来」）。
fn apply_round_region(w: &WebviewWindow, _wphys: u32, _hphys: u32, scale: f64) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd_of(w) {
        unsafe {
            let mut cr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let mut pt = POINT { x: 0, y: 0 };
            if GetClientRect(hwnd, &mut cr) == 0 || GetWindowRect(hwnd, &mut wr) == 0 {
                return;
            }
            ClientToScreen(hwnd, &mut pt);
            let dx = pt.x - wr.left;
            let dy = pt.y - wr.top;
            let cw = cr.right - cr.left;
            let ch = cr.bottom - cr.top;
            let r = (28.0 * scale).round() as i32;
            if cw > r * 2 && ch > r * 2 {
                let hrgn = CreateRoundRectRgn(dx, dy, dx + cw + 1, dy + ch + 1, r * 2, r * 2);
                if hrgn != 0 {
                    SetWindowRgn(hwnd, hrgn, 1);
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        // Wayland：没有 XShape；GDK 的 shape 在 Wayland 上按逻辑坐标（窗口 660x72）生效，而这里 region 是按物理像素（scale=2 → 1320x144、r=56）算的 → 只有左上角被裁成一个 ~98px 的巨弧、其余三角靠 CSS 圆角。Wayland 上透明窗可用，直接跳过 shape，交给页面 CSS 圆角（.xm-dock border-radius:28px）。
        if is_wayland_backend() { return; }
        // Linux：透明不生效，仍靠 GDK shape 把窗口裁成圆角。
        // 坐标注意：X11 上 region 单位 = 窗口像素（GDK scale=1 → 像素）；Wayland 上 GDK shape 用逻辑坐标（buffer/scale）。
        // 若把物理像素 region（1320x144）套在逻辑坐标窗口（660x72）上，左上会被裁成 ~98px 大弧、其余角不圆（2026-12-24 哥哥截图发现）。
        use gtk::prelude::*;
        let is_wayland = w.gtk_window().ok().map(|win| win.display().name().starts_with("wayland")).unwrap_or(false);
        let (ww, hh) = if is_wayland {
            ((_wphys as f64 / scale).round() as i32, (_hphys as f64 / scale).round() as i32)
        } else {
            (_wphys as i32, _hphys as i32)
        };
        if ww > 2 && hh > 2 {
            if let Ok(win) = w.gtk_window() {
                if let Some(gw) = win.window() {
                    let r = (if is_wayland { 28 } else { (28.0 * scale).round() as i32 }).min(ww / 2).min(hh / 2);
                    let mut rects: Vec<gtk::cairo::RectangleInt> = Vec::with_capacity(hh as usize);
                    for y in 0..hh {
                        let dy = if y < r { r - 1 - y } else if y >= hh - r { y - (hh - r) } else { -1 };
                        let inset = if dy >= 0 {
                            let rr = r as f64;
                            (rr - (rr * rr - (dy as f64) * (dy as f64)).max(0.0).sqrt()).round() as i32
                        } else { 0 };
                        if ww - 2 * inset > 0 { rects.push(gtk::cairo::RectangleInt::new(inset, y, ww - 2 * inset, 1)); }
                    }
                    let region = gtk::cairo::Region::create_rectangles(&rects);
                    gw.shape_combine_region(Some(&region), 0, 0);
                }
            }
        }
    }
}

/// 迷你条按住空白处拖动：交给系统当标题栏拖（同 C# ReleaseCapture + WM_NCLBUTTONDOWN/HTCAPTION）。
fn start_drag(w: &WebviewWindow) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd_of(w) {
        unsafe {
            ReleaseCapture();
            SendMessageW(hwnd, 0x00A1, 2, 0);
        }
    }
    #[cfg(not(windows))]
    {
        // Linux GTK：让窗口管理器接管这次拖动（同点标题栏拖）。
        use gtk::prelude::*;
        if let Ok(win) = w.gtk_window() {
            let (x, y) = gtk::gdk::Display::default()
                .and_then(|d| d.default_seat())
                .and_then(|s| s.pointer())
                .map(|p| { let (_, x, y) = p.position(); (x, y) })
                .unwrap_or((0, 0));
            win.begin_move_drag(1, x, y, 0);
        }
    }
}

// ---------------------------------------------------------------- app_dir / sidecar / 探活（同 M1）
fn app_dir() -> PathBuf {
    if let Ok(v) = std::env::var("XIAOMAN_SING_APP_DIR") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for cand in [dir.to_path_buf(), dir.join("bundle-runtime")] {
                // 2026-12-22 Batch 8：不再有 node.exe / shell.mjs，按 Rust 期运行时必备的 plugin/assets 与 ui 目录定位 bundle-runtime
                if cand.join("plugin").join("assets").is_dir() && cand.join("ui").is_dir() {
                    return cand;
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let mut cands: Vec<PathBuf> = Vec::new();
        if let Ok(ap) = std::env::var("APPDIR") {
            if !ap.is_empty() {
                cands.push(PathBuf::from(&ap).join("usr").join("lib").join("XiaomanSing").join("bundle-runtime"));
                cands.push(PathBuf::from(&ap).join("bundle-runtime"));
            }
        }
        for p in ["/usr/lib/XiaomanSing/bundle-runtime", "/usr/lib/XiaomanSing", "/usr/lib/xiaoman-rust-shell/bundle-runtime", "/usr/lib/xiaoman-sing/bundle-runtime", "/opt/XiaomanSing/bundle-runtime"] {
            cands.push(PathBuf::from(p));
        }
        for cand in cands {
            if cand.join("plugin").join("assets").is_dir() && cand.join("ui").is_dir() { return cand; }
        }
    }
    PathBuf::from(local_appdata()).join("Programs").join("XiaomanSing")
}

/// 2026-12-23 Batch 45：读取 /api/alive 的完整响应并解析。返回 (service, dataDir)。
struct SvcInfo {
    service: String,
    data_dir: Option<String>,
}

fn http_get_body(port: u16, path: &str) -> Option<String> {
    let addr = format!("127.0.0.1:{}", port);
    let mut s = TcpStream::connect_timeout(&addr.parse().ok()?, Duration::from_millis(300)).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_millis(900)));
    let _ = s.set_write_timeout(Some(Duration::from_millis(600)));
    let req = format!("GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n", path, port);
    s.write_all(req.as_bytes()).ok()?;
    let mut raw = Vec::new();
    let mut tmp = [0u8; 2048];
    loop {
        match s.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&tmp[..n]);
                if raw.len() > 65536 { break; }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n")?;
    if !(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")) {
        return None;
    }
    Some(body.to_string())
}

fn service_info(port: u16) -> Option<SvcInfo> {
    let body = http_get_body(port, "/api/alive")?;
    let v: serde_json::Value = serde_json::from_str(body.trim()).ok()?;
    if v.get("ok").and_then(|x| x.as_bool()) != Some(true) {
        return None;
    }
    Some(SvcInfo {
        service: v.get("service").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        data_dir: v.get("dataDir").and_then(|x| x.as_str()).map(|s| s.to_string()),
    })
}

fn service_alive_on(port: u16) -> bool {
    service_info(port).is_some()
}

/// 规范化真实路径（解析 junction/短路径/大小写）：用于判断两个 dataDir 是不是同一个物理目录。
/// 目录还不存在时，取「最近的已存在祖先的真实路径 + 剩余段」。
fn real_norm(p: &std::path::Path) -> String {
    let abs = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) };
    let mut cur = abs.as_path();
    let mut tail: Vec<OsString> = Vec::new();
    loop {
        if let Ok(c) = std::fs::canonicalize(cur) {
            let mut r = c;
            for t in tail.iter().rev() { r.push(t); }
            return real_norm_str(r.to_string_lossy().as_ref());
        }
        match cur.file_name() {
            Some(n) => {
                tail.push(n.to_os_string());
                match cur.parent() { Some(par) => cur = par, None => break }
            }
            None => break,
        }
    }
    real_norm_str(abs.to_string_lossy().as_ref())
}

/// Windows：统一 \ 分隔符、去尾 \、转小写（原行为）；非 Windows：保留原分隔符与大小写，仅去尾 /。
fn real_norm_str(s: &str) -> String {
    if cfg!(windows) {
        s.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase()
    } else {
        s.trim_end_matches('/').to_string()
    }
}

fn same_dir(a: &str, b: &std::path::Path) -> bool {
    real_norm(std::path::Path::new(a)) == real_norm(b)
}

/// 2026-12-23 Batch 45：桌面启动时选服务端口。
///  - 17890 上是「同一个数据目录」的 xiaoman-sing → 复用（如 DSH 为自己的 home 先拉起的服务）；
///  - 17890 上是别的数据目录的服务 / 别的程序 → 不复用、不抢端口，自己在 17900–17920 找空端口起独立服务；
///  - 17890 空着 → 直接绑定。
fn ensure_desktop_service(rt: &PathBuf) -> (u16, &'static str) {
    let want = shell_http::data_dir_for_runtime(rt);
    if let Some(info) = service_info(PORT) {
        if info.service == "xiaoman-sing" && info.data_dir.as_deref().map(|d| same_dir(d, &want)).unwrap_or(false) {
            return (PORT, "reuse-same-home");
        }
        log(&format!("[rust-shell] 17890 occupied by other service/dataDir ({:?}) -> use alt port (want {})", info.data_dir, want.display()));
    } else if shell_http::start_on(rt.clone(), PORT) {
        return (PORT, "started");
    } else if let Some(info) = service_info(PORT) {
        if info.service == "xiaoman-sing" && info.data_dir.as_deref().map(|d| same_dir(d, &want)).unwrap_or(false) {
            return (PORT, "reuse-same-home-race");
        }
    }
    for p in ALT_PORTS_START..=ALT_PORTS_END {
        if service_info(p).is_some() { continue; }
        if shell_http::start_on(rt.clone(), p) {
            return (p, "started-alt");
        }
    }
    (PORT, "failed")
}


// ---------------------------------------------------------------- 关闭偏好（与 C# 壳同一份 close-pref.txt）
fn close_pref_file() -> PathBuf {
    PathBuf::from(local_appdata()).join("XiaomanSingData").join("close-pref.txt")
}

fn read_close_pref() -> String {
    std::fs::read_to_string(close_pref_file()).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn save_close_pref(v: &str) {
    let f = close_pref_file();
    if let Some(p) = f.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let _ = std::fs::write(f, v);
}

/// Desktop Entry 的 Exec 值里 % 是字段码前缀（%f/%u 等），路径中的 % 必须写成 %%。
#[cfg(not(windows))]
fn desktop_exec_escape(path: &str) -> String {
    path.replace('%', "%%")
}

#[cfg(not(windows))]
fn linux_desktop_integrate() {
    // AppImage / 裸二进制运行时：把「小满的歌」注册到用户级 ~/.local/share（desktop + 图标），
    // GNOME 才能按 app_id（= tauri identifier）显示应用名和图标，而不是齿轮。
    let Some(home) = std::env::var("HOME").ok().filter(|s| !s.is_empty()) else { return };
    let data = std::env::var("XDG_DATA_HOME").ok().filter(|s| !s.trim().is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(&home).join(".local").join("share"));
    let appimage = std::env::var("APPIMAGE").ok().filter(|s| !s.trim().is_empty());
    let sys_desktop = PathBuf::from("/usr/share/applications/com.xiaoman.sing.rustshell.desktop");
    if appimage.is_none() && sys_desktop.exists() { return; }
    let exe = appimage.unwrap_or_else(|| std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default());
    let apps = data.join("applications");
    if std::fs::create_dir_all(&apps).is_ok() {
        let content = format!("[Desktop Entry]\nType=Application\nName=小满的歌\nComment=小满的歌：本地 AI 翻唱/学歌\nExec=\"{}\"\nIcon=xiaoman-rust-shell\nTerminal=false\nCategories=AudioVideo;Audio;Player;\nStartupWMClass=xiaoman-rust-shell\n", desktop_exec_escape(&exe));
        let _ = std::fs::write(apps.join("com.xiaoman.sing.rustshell.desktop"), content);
    }
    let icons = data.join("icons").join("hicolor").join("512x512").join("apps");
    if std::fs::create_dir_all(&icons).is_ok() {
        let _ = std::fs::write(icons.join("xiaoman-rust-shell.png"), include_bytes!("../icons/icon.png"));
    }
}

#[cfg(not(windows))]
fn linux_autostart_file() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok().filter(|s| !s.is_empty())?;
    let cfg = std::env::var("XDG_CONFIG_HOME").ok().filter(|s| !s.trim().is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(home).join(".config"));
    Some(cfg.join("autostart").join("com.xiaoman.sing.rustshell.desktop"))
}

#[cfg(not(windows))]
fn linux_autostart_enabled() -> bool {
    linux_autostart_file().map(|f| std::fs::read_to_string(&f).map(|c| linux_autostart_desktop_enabled(&c)).unwrap_or(false)).unwrap_or(false)
}

/// 自启 .desktop 是否启用：文件存在还不够，Hidden=true 或 X-GNOME-Autostart-enabled=false 视为未启用。
#[cfg(not(windows))]
fn linux_autostart_desktop_enabled(content: &str) -> bool {
    !content.lines().any(|line| {
        let Some((k, v)) = line.split_once('=') else { return false };
        let (k, v) = (k.trim(), v.trim());
        (k == "Hidden" && v.eq_ignore_ascii_case("true")) || (k == "X-GNOME-Autostart-enabled" && v.eq_ignore_ascii_case("false"))
    })
}

#[cfg(not(windows))]
fn linux_autostart_set(on: bool) -> Result<(), String> {
    let f = linux_autostart_file().ok_or("找不到用户配置目录".to_string())?;
    if on {
        let exe = std::env::var("APPIMAGE").ok().filter(|s| !s.trim().is_empty())
            .or_else(|| std::env::current_exe().ok().map(|p| p.display().to_string()))
            .ok_or("找不到程序路径".to_string())?;
        if let Some(d) = f.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
        let content = format!("[Desktop Entry]\nType=Application\nName=小满的歌\nComment=小满的歌自动启动\nExec=\"{}\" --minimized\nIcon=xiaoman-rust-shell\nX-GNOME-Autostart-enabled=true\nTerminal=false\n", desktop_exec_escape(&exe));
        std::fs::write(&f, content).map_err(|e| e.to_string())?;
    } else {
        let _ = std::fs::remove_file(&f);
    }
    Ok(())
}

fn autostart_is_on(app: &tauri::AppHandle) -> bool {
    #[cfg(windows)]
    { app.autolaunch().is_enabled().unwrap_or(false) }
    #[cfg(not(windows))]
    { let _ = app; linux_autostart_enabled() }
}

fn autostart_set(app: &tauri::AppHandle, on: bool) -> Result<(), String> {
    #[cfg(windows)]
    { let mgr = app.autolaunch(); if on { mgr.enable().map_err(|e| e.to_string()) } else { mgr.disable().map_err(|e| e.to_string()) } }
    #[cfg(not(windows))]
    { let _ = app; linux_autostart_set(on) }
}


// ---------------------------------------------------------------- 迷你播放条
fn ensure_mini_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(w);
    }
    let mon = app.primary_monitor().ok().flatten();
    let scale = mon.as_ref().map(|m| m.scale_factor()).unwrap_or(1.0);
    let wl = 660.0_f64;
    let hl = 72.0_f64;
    let wphys = (wl * scale).round() as i32;
    let hphys = (hl * scale).round() as i32;
    let (x, y) = match mon.as_ref() {
        Some(m) => {
            let wa = m.work_area();
            (
                wa.position.x + wa.size.width as i32 - wphys - (18.0 * scale).round() as i32,
                wa.position.y + wa.size.height as i32 - hphys - (12.0 * scale).round() as i32,
            )
        }
        None => (100, 100),
    };
    let w = WebviewWindowBuilder::new(app, "mini", WebviewUrl::External(mini_url().parse().unwrap()))
        .title("小满的歌 · 迷你播放器")
        .inner_size(wl, hl)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(!cfg!(windows))
        .maximizable(false)
        .minimizable(false)
        .transparent(!cfg!(windows))
        .background_color(if cfg!(windows) { Color(244, 247, 252, 255) } else { Color(0, 0, 0, 0) })
        .initialization_script(SHELL_SHIM_JS)
        .build()?;
    let _ = w.set_position(PhysicalPosition::new(x, y));
    apply_round_region(&w, wphys as u32, hphys as u32, scale);
    log(&format!("[rust-shell] mini created inner={:?} outer={:?} scale={}", w.inner_size().ok(), w.outer_size().ok(), scale));
    Ok(w)
}

/// 迷你窗改高度（xm-mini-h）：逻辑像素 60..640，只改高度、宽度保持内尺寸不变，保持底边与左边位置，重设圆角 Region。
/// 注意：不能用 outer_size().width 再传给 set_size——set_size 设的是内尺寸，会把不可见边框/阴影的宽度算进去，
/// 窗口会变宽（实测 1203→1227 物理像素��，卡片左边露出一条窗口底色（2026-12-22 哥哥截图发现）。
fn resize_mini(w: &WebviewWindow, logical_h: f64) {
    let h = logical_h.clamp(60.0, 640.0);
    let scale = w.scale_factor().unwrap_or(1.0);
    let new_h = (h * scale).round() as u32;
    let inner_w = if cfg!(windows) {
        match w.inner_size() { Ok(s) if s.width > 0 => s.width, _ => (660.0 * scale).round() as u32 }
    } else {
        (660.0 * scale).round() as u32
    };
    // Linux GTK：resizable(false) 的窗口程序化 set_size 可能无效/被自然尺寸顶住，先放开再锁回（Wayland 上 outer_position 可能拿不到，不能早退）。
    #[cfg(not(windows))]
    { let _ = w.set_resizable(true); }
    let _ = w.set_size(PhysicalSize::new(inner_w, new_h));
    if let (Ok(outer), Ok(inner), Ok(pos)) = (w.outer_size(), w.inner_size(), w.outer_position()) {
        // 外框比内尺寸多出的固定装饰高度（阴影/不可见边框）：保持它不变，底边对齐。
        let extra_h = outer.height as i32 - inner.height as i32;
        let new_outer_h = new_h as i32 + extra_h;
        let new_y = pos.y + outer.height as i32 - new_outer_h;
        let _ = w.set_position(PhysicalPosition::new(pos.x, new_y));
    }
    // 不要在非 Windows 上 set_resizable(false)：GTK 会按内容自然尺寸收缩窗口（72 变 109、444 变 200）
    apply_round_region(w, inner_w, new_h, scale);
    log(&format!("[rust-shell] resize_mini h={} scale={} w={} -> inner={:?}", h, scale, inner_w, w.inner_size().ok()));
}

fn hide_main_to_tray(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    // 同 C# HideToTray：正在放歌才弹迷你播放器
    let playing = PLAYING.load(Ordering::SeqCst);
    log(&format!("[rust-shell] hide_main_to_tray playing={playing}"));
    if playing {
        match ensure_mini_window(app) {
            Ok(_) => log(&format!("[rust-shell] mini window ready")),
            Err(e) => log(&format!("[rust-shell] 迷你窗创建失败：{e}")),
        }
    }
}

fn dispatch_picked(wv: &WebviewWindow, files: Vec<String>) {
    let payload = serde_json::json!({ "type": "xm-picked", "files": files });
    let js = format!("window.__xmHostDispatch && window.__xmHostDispatch({})", payload);
    let _ = wv.eval(&js);
}

/// 页面（主窗/迷你窗）发来的 xm-* 消息。
#[tauri::command]
fn xm_host_msg(app: AppHandle, window: WebviewWindow, msg: String) -> Result<(), String> {
    let v: serde_json::Value = serde_json::from_str(&msg).map_err(|e| e.to_string())?;
    let t = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
    log(&format!("[rust-shell] xm msg from {}: {}", window.label(), t));
    match t {
        "xm-state" => {
            let playing = v.get("playing").and_then(|x| x.as_bool()).unwrap_or(false);
            if playing != PLAYING.load(Ordering::SeqCst) {
                log(&format!("[rust-shell] xm-state playing={playing}"));
            }
            PLAYING.store(playing, Ordering::SeqCst);
        }
        "xm-close-mini" => {
            if window.label() == "mini" {
                let _ = window.close();
            }
        }
        "xm-drag" => start_drag(&window),
        "xm-theme" => {
            let night = v.get("theme").and_then(|x| x.as_str()) == Some("night");
            let c = if night { Color(11, 18, 38, 255) } else { Color(244, 247, 252, 255) };
            let _ = window.set_background_color(Some(c));
        }
        "xm-mini-h" => {
            if window.label() == "mini" {
                if let Some(h) = v.get("h").and_then(|x| x.as_f64()) {
                    resize_mini(&window, h);
                }
            }
        }
        "xm-pick-audio" => {
            let mode = v.get("mode").and_then(|x| x.as_str()).unwrap_or("files").to_string();
            let wv = window.clone();
            if mode == "folder" {
                app.dialog()
                    .file()
                    .set_title("选择放音频的文件夹（子文件夹里也找）")
                    .pick_folder(move |folder| {
                        let files: Vec<String> = folder
                            .into_iter()
                            .filter_map(|f| f.into_path().ok().map(|p| p.display().to_string()))
                            .collect();
                        dispatch_picked(&wv, files);
                    });
            } else {
                app.dialog()
                    .file()
                    .set_title("添加本地歌曲")
                    .add_filter("音频文件", &["mp3", "flac", "wav", "m4a", "aac", "ogg"])
                    .add_filter("所有文件", &["*"])
                    .pick_files(move |paths| {
                        let files: Vec<String> = paths
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|f| f.into_path().ok().map(|p| p.display().to_string()))
                            .collect();
                        dispatch_picked(&wv, files);
                    });
            }
        }
        _ => {}
    }
    Ok(())
}

// ---------------------------------------------------------------- 窗口 / 托盘
fn show_main(app: &AppHandle) {
    // 主窗重新出现时收起迷你播放器，避免两个窗重复（同 C# ShowMainFromTray / OnVisibleChanged）
    if let Some(m) = app.get_webview_window("mini") {
        let _ = m.close();
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn quit_app(app: &AppHandle) {
    ALLOW_EXIT.store(true, Ordering::SeqCst);
    app.exit(0);
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let autostart_on = autostart_is_on(app.handle());
    let open_i = MenuItem::with_id(app, "open", "打开小满的歌", true, None::<&str>)?;
    // 非 Windows 没有 MessageBoxW（点 × 固定藏托盘），不创建这个重置项
    let reset_i = if cfg!(windows) {
        Some(MenuItem::with_id(app, "reset_close", "关闭窗口时重新询问", true, None::<&str>)?)
    } else {
        None
    };
    let auto_i = CheckMenuItem::with_id(app, "autostart", "开机自启", true, autostart_on, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_i = MenuItem::with_id(app, "quit", "退出（关掉服务）", true, None::<&str>)?;
    let menu = match reset_i.as_ref() {
        Some(r) => Menu::with_items(app, &[&open_i, r, &auto_i, &sep, &quit_i])?,
        None => Menu::with_items(app, &[&open_i, &auto_i, &sep, &quit_i])?,
    };
    app.manage(TrayState { autostart_item: auto_i });

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("小满的歌")
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "reset_close" => {
                let _ = std::fs::remove_file(close_pref_file());
                std::thread::spawn(|| {
                    message_box(
                        "下次点窗口右上角 × 时会重新问：全部退出，还是最小化到托盘。",
                        "小满的歌",
                        0x40,
                    );
                });
            }
            "autostart" => {
                let cur = autostart_is_on(app);
                let res = autostart_set(app, !cur);
                match res {
                    Ok(()) => {
                        let now = autostart_is_on(app);
                        if let Some(st) = app.try_state::<TrayState>() {
                            let _ = st.autostart_item.set_checked(now);
                        }
                        log(&format!("[rust-shell] autostart -> {now}"));
                    }
                    Err(e) => log(&format!("[rust-shell] 切换开机自启失败：{e}")),
                }
            }
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => show_main(tray.app_handle()),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// 2026-12-23 Batch 32：无窗口 API 模式（给 DSH 薄插件当核心用）——
/// 不初始化 Tauri、不建窗口、不挂托盘，只起本地 HTTP 服务（17890）然后常驻。
/// 端口被已有实例占用时：若 17890 探活正常（已有同款服务）直接退出，由调用方复用。
fn run_headless() {
    let rt = app_dir();
    log(&format!(
        "[rust-shell] headless start exe={:?} runtime={}",
        std::env::current_exe().ok(),
        rt.display()
    ));
    if !rt.join("plugin").join("assets").is_dir() {
        log(&format!("[rust-shell] headless runtime 目录不对（缺 plugin/assets）：{}", rt.display()));
        std::process::exit(3);
    }
    // 2026-12-23 Batch 45：DSH 插件可用 XIAOMAN_PORT 指定端口（默认 17890）；17890 被别的数据目录占用时插件会选备用端口。
    let port: u16 = std::env::var("XIAOMAN_PORT").ok().and_then(|s| s.trim().parse::<u16>().ok()).filter(|p| *p >= 1024).unwrap_or(PORT);
    let ok = shell_http::start_on(rt, port);
    if !ok {
        if service_alive_on(port) {
            log(&format!("[rust-shell] headless: {port} 已有服务在跑，直接退出让调用方复用"));
            std::process::exit(0);
        }
        log(&format!("[rust-shell] headless: 绑定 {port} 失败"));
        std::process::exit(2);
    }
    log(&format!("[rust-shell] headless ready on 127.0.0.1:{port} dataDir={}", shell_http::data_dir_for_runtime(&app_dir()).display()));
    // 2026-12-23 Batch 33：宿主（DSH 薄插件）通过 XIAOMAN_HEADLESS_PARENT_PID 传来自己的 pid；
    // 宿主进程退出后 headless 自动退出，避免残留占用 17890、被下次启动的桌面版误当成可用服务复用。
    if let Ok(pp) = std::env::var("XIAOMAN_HEADLESS_PARENT_PID") {
        if let Ok(pp) = pp.trim().parse::<i32>() {
            if pp > 0 {
                std::thread::spawn(move || loop {
                    std::thread::sleep(Duration::from_secs(2));
                    if !crate::svc_bridge::pid_alive(pp) {
                        log(&format!("[rust-shell] headless: parent pid {pp} gone -> exit"));
                        // 2026-12-23 Batch 47：退出前把进行中的任务落为 failed（不再留在 running）。
                        if let Some(s) = crate::learner_svc::global() { s.fail_running_on_exit("宿主进程已退出，服务停止，任务中断，请重新发起"); }
                        std::process::exit(0);
                    }
                });
            }
        }
    }
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

fn main() {
    #[cfg(not(windows))]
    {
        // 2026-12-24：不再强制 GDK_BACKEND=x11。强制 X11 时 GTK3 在 175% 分数缩放下只给 scale=1，WebKit 按 1x 渲染再被合成器放大 1.75 倍 → 界面发虚；Wayland 原生下 GTK3 给 scale=2（2x 渲染再缩小）→ 清晰。外部要退回 X11 传 GDK_BACKEND=x11 即可（这里不覆盖已设的值）。
    }
    #[cfg(not(windows))]
    {
        // 音频：有 PipeWire 时让 GStreamer 的 autoaudiosink 优先用原生 pipewiresink（AppImage 下 pulsesink 走 pipewire-pulse 偶发轻微卡顿）；没有 PipeWire 保持默认
        if std::env::var_os("GST_PLUGIN_FEATURE_RANK").is_none() {
            if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") {
                if std::path::Path::new(&rt).join("pipewire-0").exists() {
                    std::env::set_var("GST_PLUGIN_FEATURE_RANK", "pipewiresink:MAX,pulsesink:64,alsasink:0");
                }
            }
        }
    }
    // AppImage 的 AppRun 会把 PYTHONHOME/PYTHONPATH 导到 AppImage 的 usr/，venv python 子进程继承后会 ImportError: No module named 'encodings'；起任何子进程前清掉
    #[cfg(not(windows))]
    {
        let in_appimage = std::env::var("APPDIR").map(|v| !v.is_empty()).unwrap_or(false);
        if in_appimage {
            for k in ["PYTHONHOME", "PYTHONPATH", "PYTHONDONTWRITEBYTECODE"] { std::env::remove_var(k); }
        }
    }
    // 2026-12-22 Batch 6c-2：同一 exe 兼当换声桥进程（`--svc-bridge <dataDir>/bridge`）；必须在 Tauri 初始化前拦截
    let cli_args: Vec<String> = std::env::args().collect();
    if cli_args.len() >= 3 && cli_args[1] == "--svc-bridge" {
        svc_bridge::run_bridge_cli(std::path::Path::new(&cli_args[2]));
        return;
    }
    // 2026-12-30 0.4.8：MCP 模式（`--mcp`，stdio JSON-RPC）——和软件/DSH 主插件共用这一份 exe，同样在 Tauri 初始化前拦截
    if cli_args.iter().skip(1).any(|a| a == "--mcp") {
        mcp::run_mcp_cli(app_dir());
        return;
    }
    // 2026-12-23 Batch 32：无窗口 API 模式（DSH 薄插件的 Rust 核心）——同样必须在 Tauri 初始化前拦截
    if cli_args.iter().skip(1).any(|a| a == "--headless" || a == "--api-only") {
        run_headless();
        return;
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args(["--minimized"])
                .app_name("XiaomanSing")
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![xm_host_msg])
        .setup(|app| {
            let args: Vec<String> = std::env::args().collect();
            let minimized = args.iter().any(|a| a == "--minimized");
            #[cfg(not(windows))]
            linux_desktop_integrate();
            if args.iter().any(|a| a == "--autostart-on" || a == "--autostart-off") {
                let want = args.iter().any(|a| a == "--autostart-on");
                let res = autostart_set(app.handle(), want);
                log(&format!(
                    "[rust-shell] autostart cli want={want} ok={} is_enabled={:?}",
                    res.is_ok(),
                    autostart_is_on(app.handle())
                ));
                std::process::exit(0);
            }

            // 2026-12-23 Batch 45：按数据目录选端口——同数据目录的已有服务才复用；17890 被别的数据目录/别的程序占着就自己在备用端口起，
            // 窗口加载实际端口（不再静默连到 DSH 的真实库服务）。
            let rt = app_dir();
            let (port, mode) = ensure_desktop_service(&rt);
            SERVICE_PORT.store(port, Ordering::SeqCst);
            log(&format!("[rust-shell] desktop service port={port} mode={mode} dataDir={}", shell_http::data_dir_for_runtime(&rt).display()));

            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(main_url().parse().unwrap()))
                .title("小满的歌")
                .inner_size(1120.0, 780.0)
                .min_inner_size(900.0, 640.0)
                .center()
                .visible(!minimized)
                .initialization_script(SHELL_SHIM_JS)
                .build()?;

            setup_tray(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // 迷你窗等非主窗：直接允许关闭（不拦截；之前这里 prevent_close 会让 mini 关不掉）
                if window.label() != "main" {
                    return;
                }
                if ALLOW_EXIT.load(Ordering::SeqCst) {
                    return;
                }
                let pref = read_close_pref();
                log(&format!("[rust-shell] close requested label={} pref={}", window.label(), pref));
                if pref == "exit" {
                    return;
                }
                api.prevent_close();
                if pref == "tray" || !cfg!(windows) {
                    // 非 Windows 没有 MessageBoxW：首次点 × 就藏到托盘并记住；托盘菜单可「关闭窗口时重新询问」
                    if pref != "tray" { save_close_pref("tray"); }
                    let app = window.app_handle().clone();
                    hide_main_to_tray(&app);
                    return;
                }
                // 没设置过偏好：同 C# 弹「是/否/取消」
                let handle = window.app_handle().clone();
                std::thread::spawn(move || {
                    let r = message_box(
                        "要全部退出，还是最小化到右下角托盘？\n\n是 = 全部退出（关掉窗口和服务）\n否 = 最小化到托盘（之后点托盘图标打开）",
                        "小满的歌",
                        0x23,
                    );
                    match r {
                        6 => {
                            save_close_pref("exit");
                            ALLOW_EXIT.store(true, Ordering::SeqCst);
                            if let Some(w) = handle.get_webview_window("main") {
                                let _ = w.close();
                            }
                        }
                        7 => {
                            save_close_pref("tray");
                            let h2 = handle.clone();
                            let _ = handle.run_on_main_thread(move || hide_main_to_tray(&h2));
                        }
                        _ => {}
                    }
                });
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    // 2026-12-23 Batch 33：服务守护——启动时若 17890 被别的实例（如 DSH 薄插件拉起的 headless）占着，我们只建了窗口；
    // 等那个服务退出后（DSH 退出会带走它的 headless），这里 3 秒内接管、自己把 HTTP 服务拉起来，窗口不会断。
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(3));
        let rt = app_dir();
        let sp = service_port();
        if !service_alive_on(sp) {
            // 复用着的同 home 服务（例如 DSH 的 headless）退出了：在该端口接管；若该端口被别人抢了，重新按数据目录选端口。
            let (port, mode) = ensure_desktop_service(&rt);
            SERVICE_PORT.store(port, Ordering::SeqCst);
            log(&format!("[rust-shell] service watchdog: {sp} not alive -> ensure port={port} mode={mode}"));
        }
    });
    // Batch 8：不再持有 Node 子进程，退出时无需清理 sidecar（换声桥子进程按既有 parentPid 机制自退）
    app.run(|_app_handle, _event| {});
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_norm_keeps_platform_style() {
        let d = std::env::temp_dir().join("xm-RealNorm-Case");
        let s = real_norm(&d);
        if cfg!(windows) {
            assert!(!s.contains('/'), "{}", s);
            assert_eq!(s, s.to_ascii_lowercase());
        } else {
            assert!(!s.contains('\\'), "{}", s);
            assert!(s.ends_with("/xm-RealNorm-Case") || s.ends_with("/xm-realnorm-case"), "{}", s);
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn desktop_exec_escapes_percent() {
        assert_eq!(desktop_exec_escape("/opt/小满的歌/app"), "/opt/小满的歌/app");
        assert_eq!(desktop_exec_escape("/tmp/100% done/app"), "/tmp/100%% done/app");
        assert_eq!(desktop_exec_escape("/a/%f%u"), "/a/%%f%%u");
    }

    #[cfg(not(windows))]
    #[test]
    fn autostart_desktop_hidden_or_disabled_is_off() {
        assert!(linux_autostart_desktop_enabled("[Desktop Entry]\nType=Application\nExec=\"x\"\n"));
        assert!(!linux_autostart_desktop_enabled("[Desktop Entry]\nHidden=true\n"));
        assert!(!linux_autostart_desktop_enabled("[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n"));
        assert!(linux_autostart_desktop_enabled("[Desktop Entry]\nHidden=false\nX-GNOME-Autostart-enabled=true\n"));
    }
}
