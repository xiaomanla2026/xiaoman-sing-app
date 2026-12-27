//! 2026-12-22 Phase 3：Rust 外壳 HTTP 服务（监听 127.0.0.1:17890）——Batch 8（3.3）起**全部路由由 Rust 直答，不再有 Node 宿主/反代**。
//!
//! - 静态 UI：`/`、`/ui/*`（读 <runtime>/ui 目录）
//! - 外壳层：`/api/alive`（Rust 自己答，恒 200）、`/api/quit`（Windows 语义 400「Windows 请在托盘里退出」）、`/api/xm-clipboard`（直接 Win32 剪贴板）
//! - 同源防护：对 /api/* 与 /files/* 做 `localApiAllowed` 检查（Host 必须 127.0.0.1|localhost:17890；Origin 有则必须等于 http://<host>；
//!   Sec-Fetch-Site ∈ same-origin/none；非 GET/HEAD/OPTIONS 的 JSON 接口要求 content-type 含 application/json，/api/quit 除外）
//! - 插件路由（/api/dsh-xiaoman-cover/*、/api/events SSE、/api/health、/api/songs、/api/sing、/files/* 等）：各 `*_svc.rs` / `learner_svc.rs` 直答
//!   （Batch 1–10g 逐批迁入：studio/settings/library/songs/lyrics/cover/search/learner/editor/trainer/bridge/voices/shelf/recipe/…）。
//! - 未匹配的 `/api/*` 路径返回 404 JSON `{"ok":false,"error":"not found"}`（旧 Node 壳的 `/api/version*` 等旧桌面壳专用接口已随 shell.mjs 删除，不再提供）。

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

// 2026-12-27 · 06 Step 1：HTTP 基础件已搬到 crate::http::{protocol, guard, static_files}；
// write_raw / write_json / write_json_ns / json_body 在这里 pub(crate) 重导出，其它 *_svc.rs 的 crate::shell_http::write_* 继续可用。
use crate::http::guard::local_api_allowed;
use crate::http::protocol::{find_head_end, MAX_BODY};
pub(crate) use crate::http::protocol::{json_body, write_json, write_json_ns, write_raw};
use crate::http::handlers::common::data_dir;

/// 2026-12-22 Batch 6b：修音常驻 worker（edit_worker.py），按需启动/串行/5 分钟空闲回收。
static EDIT_WORKER: std::sync::OnceLock<Arc<crate::editor::EditWorker>> = std::sync::OnceLock::new();

pub(crate) fn edit_worker() -> Option<Arc<crate::editor::EditWorker>> {
    EDIT_WORKER.get().cloned()
}

const SHELL_PORT: u16 = 17890;
/// 2026-12-23 Batch 45：本进程实际绑定的端口（headless 可用备用端口与另一个数据目录的实例共存）。同源校验认实际端口。
static BOUND_PORT: AtomicU16 = AtomicU16::new(SHELL_PORT);
pub(crate) fn bound_port() -> u16 {
    BOUND_PORT.load(Ordering::SeqCst)
}

/// 2026-12-23 Batch 32：本进程是不是无窗口 API 模式（`--headless` / `--api-only`）。
/// 只有这个模式下 `/api/quit` 才真的允许停服务（桌面 GUI 模式的退出仍归托盘窗口逻辑）。
pub(crate) fn is_headless() -> bool {
    static H: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *H.get_or_init(|| std::env::args().skip(1).any(|a| a == "--headless" || a == "--api-only"))
}

pub(crate) struct Ctx {
    /// 运行目录（bundle-runtime）：里面有 ui/、plugin/、home.txt
    pub(crate) runtime_dir: PathBuf,
}

/// 尝试在 127.0.0.1:17890 启动 Rust 外壳 HTTP 服务。绑定失败（端口已被别的进程占用）返回 false，由调用方沿用旧逻辑复用外部服务。
pub fn start(runtime_dir: PathBuf) -> bool {
    start_on(runtime_dir, SHELL_PORT)
}

/// 2026-12-23 Batch 45：在指定端口启动。桌面版与 DSH headless 各自的数据目录不同时，
/// 后来者用备用端口（17900–17920）独立起服务，不再静默复用/串用另一个数据目录的服务。
pub fn start_on(runtime_dir: PathBuf, port: u16) -> bool {
    let addr = format!("127.0.0.1:{}", port);
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(_) => return false,
    };
    BOUND_PORT.store(port, Ordering::SeqCst);
    let ctx = Arc::new(Ctx { runtime_dir });
    {
        let dd = data_dir(&ctx);
        crate::dataset_svc::init(ctx.runtime_dir.clone(), dd.clone());
        crate::training_svc::init(ctx.runtime_dir.clone(), dd.clone());
        let _ = crate::learner_svc::init(ctx.runtime_dir.clone(), dd);
        let script = crate::studio::norm_path(&ctx.runtime_dir.join("plugin").join("assets").join("sing").join("edit_worker.py"));
        let w = Arc::new(crate::editor::EditWorker::new(&script));
        w.spawn_idle_reaper();
        let _ = EDIT_WORKER.set(w);
    }
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = handle_conn(stream, &ctx);
            });
        }
    });
    true
}

pub(crate) fn handle_conn(mut stream: TcpStream, ctx: &Ctx) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_nodelay(true);
    let mut buf: Vec<u8> = Vec::with_capacity(8192);
    let mut tmp = [0u8; 8192];
    let head_end = loop {
        if let Some(pos) = find_head_end(&buf) {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return write_json(&mut stream, 431, "Request Header Fields Too Large", &json!({"ok": false, "error": "请求头太大"}), false);
        }
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
    };

    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let reqline = lines.next().unwrap_or("");
    let mut parts = reqline.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    if !target.starts_with('/') {
        return write_json(&mut stream, 400, "Bad Request", &json!({"ok": false, "error": "bad target"}), false);
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    let hget = |name: &str| -> Option<String> {
        headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    };
    let head_only = method == "HEAD";

    // 请求体（只支持带 Content-Length 的；chunked 请求体 501）
    let mut body: Vec<u8> = buf[head_end + 4..].to_vec();
    if hget("transfer-encoding").map(|v| v.to_ascii_lowercase().contains("chunked")).unwrap_or(false) {
        return write_json(&mut stream, 501, "Not Implemented", &json!({"ok": false, "error": "chunked 请求体暂不支持（请带 Content-Length）"}), head_only);
    }
    let cl: usize = hget("content-length").and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
    if cl > MAX_BODY {
        return write_json(&mut stream, 413, "Payload Too Large", &json!({"ok": false, "error": "请求太大了（超过上限 4MB）"}), false);
    }
    while body.len() < cl {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(cl);

    let path = target.split('?').next().unwrap_or("/").to_string();

    // 同源防护（同 shell.mjs localApiAllowed）
    if path.starts_with("/api/") || path.starts_with("/files/") {
        if !local_api_allowed(&method, &path, &headers, bound_port()) {
            return write_json(&mut stream, 403, "Forbidden", &json!({"ok": false, "error": "仅允许本机同源页面访问"}), head_only);
        }
    }

    crate::http::routes::route(&mut stream, ctx, &method, &target, &path, &headers, &body, head_only)
}

// 2026-12-27 · 06 Step 3：handler 全部搬到 crate::http::handlers::{common,library,edit,learn,settings,misc}；
// 这里留门面：启动/连接循环/Ctx/端口 + 其它 *_svc.rs 仍在用的符号（crate::shell_http::xxx）重导出。
pub(crate) use crate::http::handlers::common::{data_dir_for_runtime, library_dirs, query_param, valid_id};
pub(crate) use crate::http::handlers::library::{parse_range_header, serve_file_range};
