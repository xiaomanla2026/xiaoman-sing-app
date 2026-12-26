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

/// 2026-12-22 Batch 6b：修音常驻 worker（edit_worker.py），按需启动/串行/5 分钟空闲回收。
static EDIT_WORKER: std::sync::OnceLock<Arc<crate::editor::EditWorker>> = std::sync::OnceLock::new();

fn edit_worker() -> Option<Arc<crate::editor::EditWorker>> {
    EDIT_WORKER.get().cloned()
}

const SHELL_PORT: u16 = 17890;
/// 2026-12-23 Batch 45：本进程实际绑定的端口（headless 可用备用端口与另一个数据目录的实例共存）。同源校验认实际端口。
static BOUND_PORT: AtomicU16 = AtomicU16::new(SHELL_PORT);
fn bound_port() -> u16 {
    BOUND_PORT.load(Ordering::SeqCst)
}
const MAX_BODY: usize = 4 * 1024 * 1024;

/// 2026-12-23 Batch 32：本进程是不是无窗口 API 模式（`--headless` / `--api-only`）。
/// 只有这个模式下 `/api/quit` 才真的允许停服务（桌面 GUI 模式的退出仍归托盘窗口逻辑）。
fn is_headless() -> bool {
    static H: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *H.get_or_init(|| std::env::args().skip(1).any(|a| a == "--headless" || a == "--api-only"))
}

struct Ctx {
    /// 运行目录（bundle-runtime）：里面有 ui/、plugin/、home.txt
    runtime_dir: PathBuf,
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

fn find_head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn handle_conn(mut stream: TcpStream, ctx: &Ctx) -> std::io::Result<()> {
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
        if !local_api_allowed(&method, &path, &headers) {
            return write_json(&mut stream, 403, "Forbidden", &json!({"ok": false, "error": "仅允许本机同源页面访问"}), head_only);
        }
    }

    if method == "POST" {
        match path.as_str() {
            "/api/dsh-xiaoman-cover/access/set" => return handle_access_set(&mut stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/access/serve" => return handle_access_serve(&mut stream, ctx, &headers, &body, head_only),
            "/api/dsh-xiaoman-cover/learn" => return handle_learn(&mut stream, ctx, &headers, &body, head_only),
            "/api/dsh-xiaoman-cover/rerun" => return handle_rerun(&mut stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/cancel" => return handle_cancel(&mut stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/job-remove" => return handle_job_remove(&mut stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/player" => return handle_player(&mut stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/cache-clear" => return handle_cache_clear(&mut stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/cache-tidy" => return handle_cache_tidy(&mut stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/edit-phrase" => return handle_edit_phrase(&mut stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/edit-save" => return handle_edit_save(&mut stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/edit-auto" => return handle_edit_auto(&mut stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/two-track" => return handle_two_track(&mut stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/dataset-start" => {
                let b = json_body(&body);
                return match crate::dataset_svc::handle_start(&b) {
                    Ok(j) => write_json_ns(&mut stream, 200, "OK", &j, head_only),
                    Err(e) => write_json_ns(&mut stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
                };
            }
            "/api/dsh-xiaoman-cover/dataset-stop" => return write_json_ns(&mut stream, 200, "OK", &crate::dataset_svc::handle_stop(), head_only),
            "/api/dsh-xiaoman-cover/train-start" => {
                let b = json_body(&body);
                return match crate::training_svc::handle_start(&b) {
                    Ok(j) => write_json_ns(&mut stream, 200, "OK", &j, head_only),
                    Err(e) => write_json_ns(&mut stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
                };
            }
            "/api/dsh-xiaoman-cover/train-stop" => return write_json_ns(&mut stream, 200, "OK", &crate::training_svc::handle_stop(), head_only),
            "/api/dsh-xiaoman-cover/voice-profile" => return handle_voice_profile(&mut stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/voice-range" => return handle_voice_range(&mut stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/voice-sync" => {
                let dd = data_dir(ctx);
                let (st, j) = crate::voices_svc::voice_sync(&ctx.runtime_dir, &dd);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-check" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::voice_check(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-import" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::voice_import(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-use" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::voice_use(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-remove" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::voice_remove(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-rename" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::voice_rename(&dd, &b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/svc-model" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::svc_model(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/pretrain-download" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::setup_svc::handle_pretrain_download(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            // 2026-12-22 Batch 9c：保存设置（含 recipe 校验 / 音高提取器准备）与首次引导标记 tour 由 Rust 直答；
            // separatorEngine 切到 uvr6 的分支仍整条代理 Node（Rust 未迁 UVR6 运行时）。
            "/api/dsh-xiaoman-cover/settings" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::settings_svc::handle_settings_post(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/tour" => {
                let dd = data_dir(ctx);
                let (st, j) = crate::settings_svc::handle_tour(&ctx.runtime_dir, &dd);
                let reason = if st == 500 { "Internal Server Error" } else { "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 9b：选配方（内置/自定义校验）由 Rust 直答并落盘 settings.json
            "/api/dsh-xiaoman-cover/recipe" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::recipe_svc::handle_recipe_post(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 10f：搜索（B 站搜索 / B 站视频链接解析 / YouTube yt-dlp 搜索）由 Rust 直答
            "/api/dsh-xiaoman-cover/search" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::search_svc::handle_search(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 502 => "Bad Gateway", _ => "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 10d：后台补歌词（plan → prepare.py --lyrics-only，pythonw 后台进程）
            "/api/dsh-xiaoman-cover/lyrics-fill" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::lyrics_fill::handle_lyrics_fill(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 10c：在线歌词匹配（QQ 音乐优先、网易云兜底；lyrics-match 写回 song.json）
            "/api/dsh-xiaoman-cover/local-lyrics" => {
                let b = json_body(&body);
                let (st, j) = crate::lyrics_svc::handle_local_lyrics(&b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/lyrics-match" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::lyrics_svc::handle_lyrics_match(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 10b：本地音频导入成品库（song-import）与扫描本地音频（local-scan）
            "/api/dsh-xiaoman-cover/song-import" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::library_svc::handle_song_import(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/local-scan" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::library_svc::handle_local_scan(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 10a：曲库成品目录删除 / 瘦身（只动 settings.songsDir 下的成品，只读歌库不碰）
            "/api/dsh-xiaoman-cover/song-delete" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::songs_svc::handle_song_delete(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/song-slim" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::songs_svc::handle_song_slim(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 9a：货架写路径（下载入队 / 从本地目录导入）
            "/api/dsh-xiaoman-cover/model" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::shelf_svc::handle_model(&ctx.runtime_dir, &dd, &b);
                let reason = if st == 404 { "Not Found" } else { "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/import" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::shelf_svc::handle_import(&ctx.runtime_dir, &dd, &b);
                let reason = if st == 400 { "Bad Request" } else { "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 8k：一键准备（Setup 主控）改由 Rust 直答；uvr6 配方仍回退代理 Node（Rust 未迁 UVR6）
            "/api/dsh-xiaoman-cover/prepare" => {
                let dd = data_dir(ctx);
                crate::setup_run::start_prepare(&ctx.runtime_dir, &dd);
                return write_json_ns(&mut stream, 200, "OK", &json!({"ok": true, "started": true}), head_only);
            }
            // 2026-12-26：打开详细说明书（桌面版带 bundle-runtime/docs/manual.html；DSH 插件模式回退到插件 docs 里的说明书 html）
            "/api/dsh-xiaoman-cover/open-manual" => {
                let (st, j) = handle_open_manual(&ctx.runtime_dir);
                let reason = match st { 404 => "Not Found", _ => "OK" };
                return write_json_ns(&mut stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/reveal" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = handle_reveal(&dd, &b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/open-dir" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = handle_open_dir(&dd, &b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/open-song-dir" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = handle_open_song_dir(&dd, &b);
                return write_json_ns(&mut stream, st, "OK", &j, head_only);
            }
            _ => {}
        }
    }

    // 2026-12-22 Phase 3 Batch 2：只读数据路由由 Rust 直接读文件（Node 对照语义）；
    // 其余 /api/dsh-xiaoman-cover/* 仍代理给 Node 插件宿主。
    if method == "POST" && path == "/api/dsh-xiaoman-cover/telemetry" {
        return handle_telemetry_post(&mut stream, ctx, &body, head_only);
    }
    if method == "GET" {
        match path.as_str() {
            "/api/dsh-xiaoman-cover/status" => return handle_status(&mut stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/library" => return handle_library(&mut stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/song" => return handle_song(&mut stream, ctx, &target, head_only),
            "/api/dsh-xiaoman-cover/audio" => return handle_audio(&mut stream, ctx, &target, &headers),
            "/api/dsh-xiaoman-cover/cache" => return handle_cache(&mut stream, ctx, head_only),
            // 2026-12-22 Batch 3（修音只读数据）：GET edit / edit-audio（stem/phrase 由 Rust 直答；accomp / raw 缺失时的 measuring / 其余写操作仍代理 Node worker）
            "/api/dsh-xiaoman-cover/edit" => return handle_edit(&mut stream, ctx, &target, &headers, head_only),
            "/api/dsh-xiaoman-cover/edit-audio" => return handle_edit_audio(&mut stream, ctx, &target, &headers, head_only),
            // 2026-12-22 Batch 6b：修音频谱（edit_worker.py spec）+ 写路径；warming/measuring 也在 Rust 起 worker
            "/api/dsh-xiaoman-cover/edit-spec" => return handle_edit_spec(&mut stream, ctx, &target, head_only),
            "/api/dsh-xiaoman-cover/two-track-status" => return handle_two_track_status(&mut stream, ctx, &target, head_only),
            "/api/dsh-xiaoman-cover/dataset" => return write_json_ns(&mut stream, 200, "OK", &crate::dataset_svc::handle_get(), head_only),
            "/api/dsh-xiaoman-cover/train" => return write_json_ns(&mut stream, 200, "OK", &crate::training_svc::handle_get(), head_only),
            // 2026-12-22 Batch 4a（只读小路由）：asset 静态资源 / telemetry 读取（POST 写+上报仍代理 Node）
            "/api/dsh-xiaoman-cover/asset" => return handle_asset(&mut stream, ctx, &target, head_only),
            "/api/dsh-xiaoman-cover/telemetry" => return handle_telemetry(&mut stream, ctx, head_only),
            // 2026-12-22 Batch 4b（只读状态）：训练底模准备状态（只查文件大小，同 setup/installers.ts pretrainStateFor）
            "/api/dsh-xiaoman-cover/pretrain" => return handle_pretrain(&mut stream, ctx, head_only),
            // 2026-12-22 Batch 5a（只读环境/货架/配方/声音状态）：GET settings / studio 由 Rust 直答；Batch 8 起无回退
            "/api/dsh-xiaoman-cover/settings" => return handle_studio_get(&mut stream, ctx, true, head_only),
            "/api/dsh-xiaoman-cover/studio" => return handle_studio_get(&mut stream, ctx, false, head_only),
            // 2026-12-22 Batch 4b-2：版本检查（npm 镜像/官方 + CHANGELOG 四源，curl 子进程，6h 缓存）由 Rust 直答
            "/api/dsh-xiaoman-cover/update" => return handle_update(&mut stream, ctx, &target, head_only),
            // 2026-12-22 Batch 10a：本地音频流式播放（单段 Range）/ 目录浏览 / B站封面图代理
            "/api/dsh-xiaoman-cover/local-audio" => return crate::songs_svc::handle_local_audio(&mut stream, &target, &headers),
            "/api/dsh-xiaoman-cover/browse" => {
                let dd = data_dir(ctx);
                return crate::songs_svc::handle_browse(&mut stream, &ctx.runtime_dir, &dd, &target, head_only);
            }
            "/api/dsh-xiaoman-cover/img" => return crate::songs_svc::handle_img(&mut stream, &target, head_only),
            // 2026-12-22 Batch 10e：封面（B站封面缓存/在线搜专辑封面/生成标题图/默认封面兜底）改由 Rust 直答
            "/api/dsh-xiaoman-cover/cover" => {
                let dd = data_dir(ctx);
                return crate::covers_svc::handle_cover(&mut stream, &ctx.runtime_dir, &dd, &target, head_only);
            }
            // 2026-12-22 Batch 5b-7：学歌进度（Rust Learner 单例）
            "/api/dsh-xiaoman-cover/jobs" => return handle_jobs(&mut stream, ctx, &target, head_only),
            // 2026-12-24：接入审核与调用记录（只读 + 桌面界面的凭据）
            "/api/dsh-xiaoman-cover/access" => return handle_access(&mut stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/access/ui" => return handle_access_ui(&mut stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/access/log" => return handle_access_log(&mut stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/voice-profile" => return handle_voice_profile(&mut stream, ctx, head_only),
            _ => {}
        }
    }
    if method == "GET" && path == "/api/events" {
        return handle_events(&mut stream, ctx, head_only);
    }

    // 2026-12-22 Batch 5b-8：shell.mjs 对外 API 收尾（health/songs/sing/job/file）由 Rust 直答；/api/sing 用 Rust Learner 入队。
    if method == "POST" && path == "/api/sing" {
        return handle_sing(&mut stream, ctx, &body, head_only);
    }
    if method == "GET" {
        if path == "/api/health" {
            return handle_health(&mut stream, ctx, head_only);
        }
        // 2026-12-25（0.4.5）：桌面版「检查更新」恢复——读本地版本 + 四路更新源查最新正式版（Rust version.rs，同旧 Node 壳 /api/version）
        if path == "/api/version" {
            let force = query_param(&target, "force").map(|v| v == "1").unwrap_or(false);
            let v = crate::version::app_update_response(&ctx.runtime_dir, force);
            return write_json(&mut stream, 200, "OK", &v, head_only);
        }
        if path == "/api/songs" {
            return write_json(&mut stream, 200, "OK", &json!({"ok": true, "songs": library_briefs(ctx)}), head_only);
        }
        if let Some(rest) = path.strip_prefix("/api/job/") {
            return handle_job_status(&mut stream, rest, head_only);
        }
        if let Some(rest) = path.strip_prefix("/api/file/") {
            return handle_file_delivery(&mut stream, ctx, rest, head_only);
        }
        if let Some(rest) = path.strip_prefix("/files/") {
            let id = rest.strip_suffix(".mp3").unwrap_or(rest);
            return handle_file_delivery(&mut stream, ctx, id, head_only);
        }
    }

    match path.as_str() {
        "/api/alive" => {
            // 2026-12-23 Batch 45：带 dataDir/port/pid —— 桌面端与 DSH 插件凭它区分「是不是同一个数据目录的服务」，
            // 不再只看 HTTP 200 就复用（之前 DSH 先开真实库服务 → fresh-2 桌面静默连到真实库）。
            let dd = data_dir(ctx);
            write_json(&mut stream, 200, "OK", &json!({"ok": true, "service": "xiaoman-sing", "alive": true,
                "dataDir": dd.to_string_lossy(), "port": bound_port(), "pid": std::process::id()}), head_only)
        }
        "/api/quit" => {
            if is_headless() {
                // 2026-12-23 Batch 49：headless 若由宿主传了 XIAOMAN_QUIT_TOKEN（DSH 薄插件会传），/api/quit 必须带 x-xiaoman-quit-token 头；
                // 防止任意本机网页/脚本随意停掉正在学歌/重唱的 DSH 核心服务。
                if let Ok(want) = std::env::var("XIAOMAN_QUIT_TOKEN") {
                    let want = want.trim().to_string();
                    if !want.is_empty() {
                        let got = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("x-xiaoman-quit-token")).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
                        if got != want {
                            return write_json(&mut stream, 403, "Forbidden", &json!({"ok": false, "error": "停止服务需要宿主令牌"}), head_only);
                        }
                    }
                }
                // 无窗口模式下没有托盘可点：允许 /api/quit 退出本进程。
                // 不在这里同步 close 常驻修音 worker（它的互斥锁可能正被一次 warm/试听持有，会卡住退出）；
                // 直接退出进程后，python 子进程的 stdin 管道断开即读到 EOF 自行退出，桥子进程有 parentPid 看门狗。
                let r = write_json(&mut stream, 200, "OK", &json!({"ok": true, "quitting": true}), head_only);
                crate::log("[rust-shell] headless quit via /api/quit");
                if let Some(s) = crate::learner_svc::global() { s.fail_running_on_exit("服务被停止（/api/quit），任务中断，请重新发起"); }
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(250));
                    std::process::exit(0);
                });
                return r;
            }
            write_json(&mut stream, 400, "Bad Request", &json!({"ok": false, "error": "Windows 请在托盘里退出"}), head_only)
        }
        "/api/xm-clipboard" => handle_clipboard(&mut stream, &method, &body, head_only),
        _ => {
            if path == "/" || path.starts_with("/ui/") {
                if let Some((data, mime)) = find_static(&ctx.runtime_dir.join("ui"), &path) {
                    return write_raw(&mut stream, 200, "OK", &[("Content-Type".to_string(), mime.to_string())], &data, head_only);
                }
                return write_raw(&mut stream, 404, "Not Found", &[("Content-Type".to_string(), "text/plain; charset=utf-8".to_string())], b"not found", head_only);
            }
            // Batch 8：无 Node 宿主可代理——未匹配的路径（旧桌面壳的 /api/version* 等）一律 404 JSON
            write_json(&mut stream, 404, "Not Found", &json!({"ok": false, "error": "not found"}), head_only)
        }
    }
}

fn local_api_allowed(method: &str, path: &str, headers: &[(String, String)]) -> bool {
    let g = |n: &str| headers.iter().find(|(k, _)| k == n).map(|(_, v)| v.to_ascii_lowercase());
    let Some(host) = g("host") else { return false };
    let bp = bound_port();
    if host != format!("127.0.0.1:{}", bp) && host != format!("localhost:{}", bp) {
        return false;
    }
    if let Some(origin) = g("origin") {
        if !origin.is_empty() && origin != format!("http://{}", host) {
            return false;
        }
    }
    if let Some(site) = g("sec-fetch-site") {
        if !site.is_empty() && site != "same-origin" && site != "none" {
            return false;
        }
    }
    let m = method.to_ascii_uppercase();
    if !["GET", "HEAD", "OPTIONS"].contains(&m.as_str()) && path != "/api/quit" {
        let ct = g("content-type").unwrap_or_default();
        if !ct.contains("application/json") {
            return false;
        }
    }
    true
}

fn find_static(ui_dir: &Path, path: &str) -> Option<(Vec<u8>, &'static str)> {
    let rel = if path == "/" { "index.html".to_string() } else { path.strip_prefix("/ui/").unwrap_or("").to_string() };
    let mut rel = rel.trim_start_matches('/').to_string();
    if rel.is_empty() {
        rel = "index.html".to_string();
    }
    if rel.ends_with('/') {
        rel.push_str("index.html");
    }
    if rel.contains("..") || rel.contains('\\') {
        return None;
    }
    for cand in [ui_dir.join(&rel), ui_dir.join("app").join(&rel)] {
        if cand.is_file() {
            if let Ok(data) = fs::read(&cand) {
                return Some((data, mime_for(&cand)));
            }
        }
    }
    None
}

fn mime_for(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "application/javascript",
        "css" => "text/css",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

pub(crate) fn write_raw(stream: &mut TcpStream, status: u16, reason: &str, extra: &[(String, String)], body: &[u8], head_only: bool) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {} {}\r\n", status, reason);
    for (k, v) in extra {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    head.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()));
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    stream.flush()
}

pub(crate) fn write_json(stream: &mut TcpStream, status: u16, reason: &str, v: &serde_json::Value, head_only: bool) -> std::io::Result<()> {
    let b = v.to_string();
    write_raw(stream, status, reason, &[("Content-Type".to_string(), "application/json; charset=utf-8".to_string())], b.as_bytes(), head_only)
}

fn handle_clipboard(stream: &mut TcpStream, method: &str, body: &[u8], head_only: bool) -> std::io::Result<()> {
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

fn clip_get() -> Option<String> {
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

fn clip_set(text: &str) -> bool {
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
mod clip {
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

/// 2026-12-23 Batch 35：数据根目录解析（放在 `%USERPROFILE%\.dsh\dsh-xiaoman-cover`，与 DSH 插件共用同一份歌库/设置/模型）
/// 顺序：XIAOMAN_HOME 环境变量（测试/迁移用）→ <runtime>/home.txt（若有，兼容旧配置）→ `%USERPROFILE%\.dsh`（默认；新用户首次打开会在这里新建干净库，不再落到安装目录里的 runtime/data，也不再硬编码本机路径）→ <runtime>/data（无 USERPROFILE 的极端环境）
fn pick_home(runtime_dir: &Path) -> PathBuf {
    // 2026-12-23 Batch 45：XIAOMAN_DATA_DIR 优先级最高（薄插件传精确 dataDir；XIAOMAN_SING_HOME/DSH_SING_HOME 也指 dataDir 本身）。
    if let Ok(v) = std::env::var("XIAOMAN_DATA_DIR") {
        let v = v.trim();
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(v) = std::env::var("XIAOMAN_SING_HOME").or_else(|_| std::env::var("DSH_SING_HOME")) {
        let v = v.trim();
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(v) = std::env::var("XIAOMAN_HOME") {
        let v = v.trim();
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(f) = fs::read_to_string(runtime_dir.join("home.txt")) {
        let p = f.trim();
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    #[cfg(windows)]
    if let Ok(up) = std::env::var("USERPROFILE") {
        let up = up.trim();
        if !up.is_empty() {
            return PathBuf::from(up).join(".dsh");
        }
    }
    #[cfg(not(windows))]
    if let Ok(home) = std::env::var("HOME") {
        let home = home.trim();
        if !home.is_empty() {
            return PathBuf::from(home).join(".dsh");
        }
    }
    runtime_dir.join("data")
}

fn data_dir(ctx: &Ctx) -> PathBuf {
    let h = pick_home(&ctx.runtime_dir);
    // XIAOMAN_DATA_DIR / XIAOMAN_SING_HOME / DSH_SING_HOME 给的是 dataDir 本身（不再拼 dsh-xiaoman-cover）
    let exact = ["XIAOMAN_DATA_DIR", "XIAOMAN_SING_HOME", "DSH_SING_HOME"]
        .iter()
        .any(|k| std::env::var(k).map(|v| !v.trim().is_empty()).unwrap_or(false));
    if exact { h } else { h.join("dsh-xiaoman-cover") }
}

/// 2026-12-23 Batch 45：给 main.rs 用——按当前环境/运行时目录算出期望的数据目录（与 data_dir(ctx) 同口径）。
pub fn data_dir_for_runtime(runtime_dir: &Path) -> PathBuf {
    let ctx = Ctx { runtime_dir: runtime_dir.to_path_buf() };
    data_dir(&ctx)
}

fn read_settings(data_dir: &Path) -> serde_json::Value {
    fs::read_to_string(data_dir.join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(serde_json::Value::Null)
}

/// 同 index.ts libraryDirs()：[songsDirOf(settings), ...settings.libraries]
pub(crate) fn library_dirs(data_dir: &Path, settings: &serde_json::Value) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let songs_dir = settings.get("songsDir").and_then(|v| v.as_str()).map(|s| s.trim()).unwrap_or("");
    dirs.push(if songs_dir.is_empty() { data_dir.join("songs") } else { PathBuf::from(songs_dir) });
    if let Some(arr) = settings.get("libraries").and_then(|v| v.as_array()) {
        for v in arr {
            if let Some(s) = v.as_str() {
                let s = s.trim();
                if !s.is_empty() {
                    dirs.push(PathBuf::from(s));
                }
            }
        }
    }
    dirs
}

/// 同 library.ts validId：^[\w\u4e00-\u9fa5-][\w.\u4e00-\u9fa5-]{0,79}$ 且不是 . / ..
pub(crate) fn valid_id(id: &str) -> bool {
    if id == "." || id == ".." {
        return false;
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else { return false };
    let is_cjk = |c: char| ('\u{4e00}'..='\u{9fa5}').contains(&c);
    let ok_first = first.is_ascii_alphanumeric() || first == '_' || first == '-' || is_cjk(first);
    if !ok_first {
        return false;
    }
    let rest: Vec<char> = chars.collect();
    if rest.len() > 79 {
        return false;
    }
    rest.iter().all(|&c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' || is_cjk(c))
}

fn is_bv12(b: &[u8]) -> bool {
    b.len() >= 12 && &b[..2] == b"BV" && b[2..12].iter().all(|c| c.is_ascii_alphanumeric())
}

/// 同 library.ts bvidOf：id 前缀 ^BV[0-9A-Za-z]{10} 或 source 里第一个 BV 号；没有 → null
fn bvid_of(id: &str, source: &str) -> serde_json::Value {
    if is_bv12(id.as_bytes()) {
        return serde_json::Value::String(id[..12].to_string());
    }
    let sb = source.as_bytes();
    if sb.len() >= 12 {
        for i in 0..=(sb.len() - 12) {
            if is_bv12(&sb[i..]) {
                return serde_json::Value::String(String::from_utf8_lossy(&sb[i..i + 12]).to_string());
            }
        }
    }
    serde_json::Value::Null
}

/// JS 风格 String(x)：字符串原样；数字/布尔转文本；null/undefined → fallback；对象 → "[object Object]"
fn js_string(v: Option<&serde_json::Value>, fallback: &str) -> String {
    match v {
        None | Some(serde_json::Value::Null) => fallback.to_string(),
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Array(a)) => a.iter().map(|x| match x {
            serde_json::Value::Null => String::new(),
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            serde_json::Value::Bool(b) => b.to_string(),
            _ => "[object Object]".to_string(),
        }).collect::<Vec<_>>().join(","),
        Some(serde_json::Value::Object(_)) => "[object Object]".to_string(),
    }
}

/// JS 风格 Number(x)：数字原值；字符串 trim 后 parse（空串=0，解析失败=NaN）；布尔 1/0；其它 0/NaN
fn js_number(v: Option<&serde_json::Value>) -> f64 {
    match v {
        Some(serde_json::Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(serde_json::Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(serde_json::Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        _ => 0.0,
    }
}

fn num_or_zero(v: Option<&serde_json::Value>) -> f64 {
    let n = js_number(v);
    if n.is_finite() && n != 0.0 { n } else { 0.0 }
}

/// JS number → JSON 数字：整数输出为整数（"270" 而非 "270.0"），小数保原样
fn num_value(n: f64) -> serde_json::Value {
    if n.fract() == 0.0 && n.abs() < 9.0e15 {
        serde_json::Value::from(n as i64)
    } else {
        serde_json::Number::from_f64(n).map(serde_json::Value::Number).unwrap_or(serde_json::Value::from(0))
    }
}

/// 同 library.ts summarize()：song.json → SongDetail（含大字段）+ brief 摘要
fn summarize(id: &str, d: &serde_json::Value, learned_at_ms: f64) -> (serde_json::Value, serde_json::Value) {
    use serde_json::Value;
    let source = d.get("source").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let lyrics: Vec<Value> = d.get("lyrics").and_then(|v| v.as_array()).map(|arr| arr.iter()
        .filter(|l| l.get("start").map(|s| s.is_number()).unwrap_or(false) && l.get("text").map(|t| t.is_string()).unwrap_or(false))
        .cloned().collect()).unwrap_or_default();
    let has_lyrics = !lyrics.is_empty();
    let arr_or_empty = |k: &str| -> Value { match d.get(k) { Some(Value::Array(a)) => Value::Array(a.clone()), _ => Value::Array(Vec::new()) } };
    let bpm = match d.get("bpm") { Some(Value::Number(n)) => Value::Number(n.clone()), _ => Value::Null };
    let kind = if d.get("kind").and_then(|v| v.as_str()) == Some("original") { "original" } else { "cover" };
    let learned = num_value(learned_at_ms);
    let title = js_string(d.get("title"), id);
    let artist = js_string(d.get("artist"), "");
    let who = js_string(d.get("who"), "");
    let duration = num_value(num_or_zero(d.get("durationSec")));
    let bvid = bvid_of(id, &source);
    let key_shift = num_value(num_or_zero(d.get("keyShift")));

    let mut bmap = serde_json::Map::new();
    bmap.insert("id".into(), Value::String(id.to_string()));
    bmap.insert("title".into(), Value::String(title.clone()));
    bmap.insert("artist".into(), Value::String(artist.clone()));
    bmap.insert("who".into(), Value::String(who.clone()));
    bmap.insert("source".into(), Value::String(source.clone()));
    bmap.insert("durationSec".into(), duration.clone());
    bmap.insert("bvid".into(), bvid.clone());
    bmap.insert("hasLyrics".into(), Value::Bool(has_lyrics));
    bmap.insert("keyShift".into(), key_shift.clone());
    bmap.insert("learnedAt".into(), learned.clone());
    bmap.insert("kind".into(), Value::String(kind.to_string()));
    let brief = Value::Object(bmap);

    let mut dmap = serde_json::Map::new();
    dmap.insert("id".into(), Value::String(id.to_string()));
    dmap.insert("title".into(), Value::String(title));
    dmap.insert("artist".into(), Value::String(artist));
    dmap.insert("who".into(), Value::String(who));
    dmap.insert("durationSec".into(), duration);
    dmap.insert("bvid".into(), bvid);
    dmap.insert("hasLyrics".into(), Value::Bool(has_lyrics));
    dmap.insert("keyShift".into(), key_shift);
    dmap.insert("kind".into(), Value::String(kind.to_string()));
    dmap.insert("learnedAt".into(), learned);
    dmap.insert("bpm".into(), bpm);
    dmap.insert("beats".into(), arr_or_empty("beats"));
    dmap.insert("downbeats".into(), arr_or_empty("downbeats"));
    dmap.insert("sections".into(), arr_or_empty("sections"));
    dmap.insert("lyrics".into(), Value::Array(lyrics));
    dmap.insert("source".into(), Value::String(source));
    // 2026-12-23 Batch 52：多人/双人合唱/叠唱太多警告（拆主唱没分干净）随歌曲详情带给播放页显示。
    if let Some(w) = d.get("multiSingerWarning") {
        if w.get("detected").and_then(|x| x.as_bool()) == Some(true) {
            dmap.insert("multiSingerWarning".into(), w.clone());
        }
    }
    let detail = Value::Object(dmap);
    (detail, brief)
}

/// 读 <song_dir>/song.json → (detail, brief)；mtime 毫秒同 Node stat.mtimeMs
fn load_detail(song_dir: &Path, id: &str) -> Option<(serde_json::Value, serde_json::Value)> {
    let file = song_dir.join("song.json");
    let meta = fs::metadata(&file).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime_ms = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64() * 1000.0;
    let raw = fs::read_to_string(&file).ok()?;
    let d: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    if d.is_null() {
        return None;
    }
    Some(summarize(id, &d, mtime_ms))
}

/// 同 library.locate()：按 libraryDirs 顺序找第一个含 song.json 的 <root>/<id>
fn locate_dir(dirs: &[PathBuf], id: &str) -> Option<PathBuf> {
    for root in dirs {
        let dir = root.join(id);
        if dir.join("song.json").is_file() {
            return Some(dir);
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                if let Some(v) = hex {
                    out.push(v);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// query 参数（同 URLSearchParams.get：x-www-form-urlencoded 解码 + 解码）
pub(crate) fn query_param(target: &str, key: &str) -> Option<String> {
    let q = target.split_once('?')?.1;
    for pair in q.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

// ---- 路由：GET status ----
fn handle_status(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let engine = fs::read_to_string(ctx.runtime_dir.join("plugin").join("assets").join("engine-version.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.get("engine").and_then(|x| x.as_str()).map(|s| s.to_string()))
        .unwrap_or_else(|| "unknown".to_string());
    let dd = data_dir(ctx);
    let mut dd_str = dd.display().to_string();
    if cfg!(windows) {
        dd_str = dd_str.replace('/', "\\");
    }
    write_json(stream, 200, "OK", &json!({"ok": true, "engineVersion": engine, "dataDir": dd_str}), head_only)
}

// ---- 路由：GET library ----
fn handle_library(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let songs = library_briefs(ctx);
    write_json(stream, 200, "OK", &json!({"ok": true, "songs": songs}), head_only)
}

fn library_briefs(ctx: &Ctx) -> Vec<serde_json::Value> {
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let mut seen: HashSet<String> = HashSet::new();
    let mut items: Vec<(f64, serde_json::Value)> = Vec::new();
    for root in &dirs {
        let Ok(rd) = fs::read_dir(root) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !valid_id(&name) || seen.contains(&name) {
                continue;
            }
            seen.insert(name.clone());
            if let Some((_, brief)) = load_detail(&root.join(&name), &name) {
                let learned = brief.get("learnedAt").and_then(|v| v.as_f64()).unwrap_or(0.0);
                items.push((learned, brief));
            }
        }
    }
    items.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    items.into_iter().map(|(_, b)| b).collect()
}

// ---- 路由：GET song?id= ----
fn handle_song(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    if !valid_id(&id) {
        return write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad id"}), head_only);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let Some(dir) = locate_dir(&dirs, &id) else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "歌库里没有这首"}), head_only);
    };
    let Some((detail, _)) = load_detail(&dir, &id) else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "歌库里没有这首"}), head_only);
    };
    let body = json!({"ok": true, "song": detail}).to_string();
    write_raw(stream, 200, "OK", &[("Content-Type".to_string(), "application/json".to_string()), ("Cache-Control".to_string(), "no-store".to_string())], body.as_bytes(), head_only)
}

// ---- 路由：GET audio?id=（流式 + Range，同 index.ts serveFile） ----
fn audio_content_type(path: &Path) -> &'static str {
    let low = path.to_string_lossy().to_ascii_lowercase();
    if low.ends_with(".flac") {
        "audio/flac"
    } else if low.ends_with(".wav") {
        "audio/wav"
    } else {
        "audio/mpeg"
    }
}

/// 只认单个 `bytes=a-b` / `bytes=a-` / `bytes=-n`；解析不了当全量（同 index.ts serveFile 的正则）
pub(crate) fn parse_range_header(v: &str) -> Option<(Option<u64>, Option<u64>)> {
    let v = v.trim();
    let rest = v.strip_prefix("bytes=")?;
    let (a, b) = rest.split_once('-')?;
    if !a.bytes().all(|c| c.is_ascii_digit()) || !b.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let sa = if a.is_empty() { None } else { Some(a.parse::<u64>().ok()?) };
    let sb = if b.is_empty() { None } else { Some(b.parse::<u64>().ok()?) };
    Some((sa, sb))
}

pub(crate) fn serve_file_range(stream: &mut TcpStream, file: &Path, range: Option<&str>, ctype: &str, cache: &str) -> std::io::Result<()> {
    let meta = fs::metadata(file)?;
    let size = meta.len();
    let mut status = 200u16;
    let mut reason = "OK";
    let mut start: u64 = 0;
    let mut end: u64 = size.saturating_sub(1);
    let mut partial = false;
    if let Some(r) = range {
        if let Some((sa, sb)) = parse_range_header(r) {
            if !(sa.is_none() && sb.is_none()) {
                let st = match sa { Some(v) => v, None => size.saturating_sub(sb.unwrap_or(0)) };
                let en = match (sa, sb) {
                    (Some(_), Some(v)) => v.min(size.saturating_sub(1)),
                    (Some(_), None) => size.saturating_sub(1),
                    (None, _) => size.saturating_sub(1),
                };
                if st > en || st >= size {
                    let head = format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nConnection: close\r\n\r\n", size);
                    stream.write_all(head.as_bytes())?;
                    return stream.flush();
                }
                start = st;
                end = en;
                status = 206;
                reason = "Partial Content";
                partial = true;
            }
        }
    }
    let len: u64 = if size == 0 { 0 } else { end - start + 1 };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nCache-Control: {}\r\nContent-Length: {}\r\n",
        status, reason, ctype, cache, len
    );
    if partial {
        head.push_str(&format!("Content-Range: bytes {}-{}/{}\r\n", start, end, size));
    }
    head.push_str("Connection: close\r\n\r\n");
    stream.write_all(head.as_bytes())?;
    if len == 0 {
        return stream.flush();
    }
    let mut f = fs::File::open(file)?;
    f.seek(SeekFrom::Start(start))?;
    let mut remaining = len;
    let mut buf = [0u8; 65536];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = f.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    stream.flush()
}

fn handle_audio(stream: &mut TcpStream, ctx: &Ctx, target: &str, headers: &[(String, String)]) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    if !valid_id(&id) {
        return write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad id"}), false);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let Some(dir) = locate_dir(&dirs, &id) else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), false);
    };
    // 同 library.audioPath：mix.flac → mix.mp3 → mix.wav；再找 original.(wav|mp3|flac|m4a|aac|ogg)
    let mut file: Option<PathBuf> = None;
    for n in ["mix.flac", "mix.mp3", "mix.wav"] {
        let p = dir.join(n);
        if p.is_file() {
            file = Some(p);
            break;
        }
    }
    if file.is_none() {
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if let Some(ext) = name.strip_prefix("original.") {
                    if ["wav", "mp3", "flac", "m4a", "aac", "ogg"].contains(&ext) {
                        file = Some(e.path());
                        break;
                    }
                }
            }
        }
    }
    let Some(file) = file else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), false);
    };
    let range = headers.iter().find(|(k, _)| k == "range").map(|(_, v)| v.clone());
    serve_file_range(stream, &file, range.as_deref(), audio_content_type(&file), "no-cache")
}

// ---- 路由：GET cache（workCacheStats，同 learner.ts 2026-12-22：keep=1、上限 5GB） ----
fn handle_cache(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let songs_dir = &dirs[0];
    let mut v = crate::learner::work_cache_stats(songs_dir);
    if let Some(o) = v.as_object_mut() {
        o.insert("ok".into(), json!(true));
    }
    write_json(stream, 200, "OK", &v, head_only)
}


// ====================== 2026-12-22 Phase 3 · Batch 3：修音只读数据（GET edit / edit-audio） ======================
// 迁入：GET edit（edit.json + raw.npy + plan.npy + song detail + layers；不调 worker 的 warm）
//       GET edit-audio（name=orig/inst/vocals/lead/back/dry/phrase 由 Rust 流式 Range 直给；name=accomp 仍代理 Node worker）
// 仍留 Node：GET edit-spec（worker spec 频谱）、POST edit-phrase / edit-save / edit-auto /（edit.json 写）与换声桥（Batch 6）。
// 修音进程 edit_worker.py 的常驻管理与 studio.editRuntime 留到后面批次；这里只读文件，不启动任何 python 进程。

/// 2026-12-22 Batch 25：手写 base64 解码（只用于 f0 校验/容错）。
fn b64_decode(s: &str) -> Option<Vec<u8>> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut val = [255u8; 256];
    for (i, c) in T.iter().enumerate() { val[*c as usize] = i as u8; }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut buf = 0u32; let mut bits = 0u32;
    for ch in s.bytes() {
        if ch == b'=' || ch == b'\r' || ch == b'\n' || ch == b' ' { continue; }
        let v = val[ch as usize];
        if v == 255 { return None; }
        buf = (buf << 6) | v as u32; bits += 6;
        if bits >= 8 { bits -= 8; out.push(((buf >> bits) & 0xff) as u8); }
    }
    Some(out)
}

/// 2026-12-22 Batch 25：把 f0 统一成「裸 float32 小端数组」的 base64 并校验帧数：
/// - 前端传的裸 f32 数组（正常）；
/// - 兼容整个 .npy 文件（\x93NUMPY 头）的 base64：解析成裸 f32（以前会把 128 字节头当成 32 个垃圾帧 → 人声音高整体错位 0.32 s）；
/// - 帧数必须等于 edit/plan.npy 的帧数，否则 400 拒绝（不让人声在错位的音高上重唱）。
fn normalize_f0_b64(b64: &str, edit: &Path) -> Result<String, String> {
    let raw = b64_decode(b64.trim()).ok_or_else(|| "f0 base64 解不开".to_string())?;
    let data: Vec<u8>;
    if raw.starts_with(b"\x93NUMPY") {
        let major = raw.get(6).copied().unwrap_or(0);
        let (hs, hl) = if major == 1 {
            if raw.len() < 10 { return Err("f0 .npy 头坏了".into()); }
            (10usize, u16::from_le_bytes([raw[8], raw[9]]) as usize)
        } else {
            if raw.len() < 12 { return Err("f0 .npy 头坏了".into()); }
            (12usize, u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize)
        };
        let start = hs.checked_add(hl).ok_or("f0 .npy 头坏了")?;
        if start > raw.len() { return Err("f0 .npy 头坏了".into()); }
        let header = String::from_utf8_lossy(&raw[hs..start]);
        let body = &raw[start..];
        if header.contains("f4") {
            let n = body.len() / 4 * 4;
            data = body[..n].to_vec();
        } else if header.contains("f8") {
            let mut out = Vec::with_capacity(body.len() / 2);
            for ch in body.chunks_exact(8) {
                let v = f64::from_le_bytes([ch[0], ch[1], ch[2], ch[3], ch[4], ch[5], ch[6], ch[7]]);
                out.extend_from_slice(&(v as f32).to_le_bytes());
            }
            data = out;
        } else {
            return Err("f0 .npy 不是 f4/f8 格式".into());
        }
    } else {
        data = raw;
    }
    let frames = data.len() / 4;
    if frames == 0 { return Err("f0 是空的".into()); }
    if let Some((_, n)) = read_npy_f32(&edit.join("plan.npy")) {
        if n > 0 && frames != n {
            return Err(format!("f0 帧数不对：应为 {} 帧，收到 {} 帧（人声音高会错位，已拒绝）", n, frames));
        }
    }
    Ok(b64_encode(&data[..frames * 4]))
}

/// 当前声音模型档案（settings.voice → voices/<id>/voice.json）→ 精简的 range（音域）；没设过 → null。
fn current_voice_range(ctx: &Ctx) -> (String, String, serde_json::Value) {
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let vid = settings.get("voice").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let mut name = String::new();
    let mut range = serde_json::Value::Null;
    if !vid.is_empty() && !vid.contains("..") && !vid.contains('/') && !vid.contains('\\') {
        let p = dd.join("voices").join(&vid).join("voice.json");
        if let Ok(t) = fs::read_to_string(&p) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')) {
                name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                if let Some(rg) = v.get("range") {
                    if rg.get("lowMidi").is_some() && rg.get("highMidi").is_some() {
                        range = json!({
                            "lowMidi": rg.get("lowMidi"), "highMidi": rg.get("highMidi"),
                            "hasHoarse": rg.get("hoarse").map(|h| h.is_array()).unwrap_or(false),
                            "hoarseFrom": rg.get("hoarseFrom"),
                        });
                    }
                }
            }
        }
    }
    (vid, name, range)
}

/// GET /api/dsh-xiaoman-cover/voice-profile：当前声音模型的音域档案（修音页显示用）。
fn handle_voice_profile(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let (vid, name, range) = current_voice_range(ctx);
    write_json_ns(stream, 200, "OK", &json!({"ok": true, "voice": vid, "name": name, "range": range}), head_only)
}

/// POST /api/dsh-xiaoman-cover/voice-range {lowMidi, highMidi} 或 {clear:true}：给当前声音模型设置/清除舒适音域（MIDI：C4=60）。
/// 只改 lowMidi/highMidi（保留已有 hoarse 沙哑表）；没有沙哑表的声音模型不会自动移调（按哥哥要求）。返回更新后的 range。
fn handle_voice_range(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let vid = settings.get("voice").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if vid.is_empty() || vid.contains("..") || vid.contains('/') || vid.contains('\\') {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "还没选声音模型"}), head_only);
    }
    let p = dd.join("voices").join(&vid).join("voice.json");
    let Some(mut v) = fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok()) else {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "当前声音模型没有 voice.json 档案"}), head_only);
    };
    if b.get("clear") == Some(&json!(true)) {
        if let Some(o) = v.as_object_mut() { o.remove("range"); }
    } else {
        let lo = b.get("lowMidi").and_then(|x| x.as_f64());
        let hi = b.get("highMidi").and_then(|x| x.as_f64());
        let (Some(lo), Some(hi)) = (lo, hi) else {
            return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "要 lowMidi 和 highMidi（MIDI 音高，C4=60）"}), head_only);
        };
        if !(lo >= 30.0 && hi <= 96.0 && hi > lo) {
            return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "音域范围不对：lowMidi < highMidi，且在 30–96（F#1–C7）之间"}), head_only);
        }
        let mut rg = v.get("range").cloned().filter(|x| x.is_object()).unwrap_or_else(|| json!({}));
        if let Some(o) = rg.as_object_mut() {
            o.insert("lowMidi".into(), json!(lo)); o.insert("highMidi".into(), json!(hi));
        }
        if let Some(o) = v.as_object_mut() { o.insert("range".into(), rg); }
    }
    let txt = serde_json::to_string_pretty(&v).unwrap_or_default();
    if let Err(e) = fs::write(&p, txt) {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": format!("写 voice.json 失败：{}", e)}), head_only);
    }
    let rg = v.get("range").cloned().unwrap_or(serde_json::Value::Null);
    let mut out = json!({"ok": true, "voice": vid, "range": rg});
    if let Some(o) = rg.as_object() {
        out["range"] = json!({"lowMidi": o.get("lowMidi"), "highMidi": o.get("highMidi"), "hasHoarse": o.get("hoarse").map(|h| h.is_array()).unwrap_or(false)});
    }
    write_json_ns(stream, 200, "OK", &out, head_only)
}

fn b64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// 同 editor.ts readNpy：解析 .npy（1-D f4/f8）→ float32 小端字节（f8 先转 f32）+ 帧数。
/// Node 对 f4 直接 new Float32Array(body)（按本机小端解释原字节）；f8 → Float32Array.from(Float64Array) 转 f32。这里同样处理。
fn read_npy_f32(file: &Path) -> Option<(Vec<u8>, usize)> {
    let buf = fs::read(file).ok()?;
    if buf.len() < 10 || &buf[1..6] != b"NUMPY" {
        return None;
    }
    let major = buf[6];
    let (hdr_start, header_len) = if major == 1 {
        (10usize, u16::from_le_bytes([buf[8], buf[9]]) as usize)
    } else {
        if buf.len() < 12 {
            return None;
        }
        (12usize, u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]) as usize)
    };
    let start = hdr_start.checked_add(header_len)?;
    if start > buf.len() {
        return None;
    }
    let header = String::from_utf8_lossy(&buf[hdr_start..start]);
    // descr: 找 "'descr'" 后面第一个单引号串（如 '<f4' / '<f8'）
    let mut descr: Option<&str> = None;
    if let Some(i) = header.find("'descr'") {
        let rest = &header[i + 7..];
        if let Some(q1) = rest.find('\'') {
            let rest2 = &rest[q1 + 1..];
            if let Some(q2) = rest2.find('\'') {
                let s = &rest2[..q2];
                if s.contains("f4") {
                    descr = Some("f4");
                } else if s.contains("f8") {
                    descr = Some("f8");
                }
            }
        }
    }
    let body = &buf[start..];
    match descr {
        Some("f4") => {
            let frames = body.len() / 4;
            Some((body[..frames * 4].to_vec(), frames))
        }
        Some("f8") => {
            let n = body.len() / 8;
            let mut out: Vec<u8> = Vec::with_capacity(n * 4);
            for i in 0..n {
                let mut b = [0u8; 8];
                b.copy_from_slice(&body[i * 8..i * 8 + 8]);
                let f = f64::from_le_bytes(b) as f32;
                out.extend_from_slice(&f.to_le_bytes());
            }
            Some((out, n))
        }
        _ => None,
    }
}

/// 同 editor.ts readEditState（edit.json → {format:1, autoKey, key, keyScores?, ops}）
fn read_edit_state(dir: &Path) -> Option<serde_json::Value> {
    let raw = fs::read_to_string(dir.join("edit").join("edit.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let auto_key = num_or_zero(v.get("autoKey"));
    let key_val = match v.get("key") {
        None | Some(serde_json::Value::Null) => auto_key,
        Some(k) => num_or_zero(Some(k)),
    };
    let mut map = serde_json::Map::new();
    map.insert("format".into(), serde_json::Value::from(1));
    map.insert("autoKey".into(), num_value(auto_key));
    map.insert("key".into(), num_value(key_val));
    if let Some(ks) = v.get("keyScores") {
        map.insert("keyScores".into(), ks.clone());
    }
    let ops = match v.get("ops") {
        Some(serde_json::Value::Array(a)) => serde_json::Value::Array(a.clone()),
        _ => serde_json::Value::Array(Vec::new()),
    };
    map.insert("ops".into(), ops);
    Some(serde_json::Value::Object(map))
}

const EDIT_STEMS: [(&str, &str, &str); 6] = [
    ("orig", "orig.mp3", "audio/mpeg"),
    ("inst", "inst.mp3", "audio/mpeg"),
    ("vocals", "vocals.mp3", "audio/mpeg"),
    ("lead", "lead.mp3", "audio/mpeg"),
    ("back", "back.mp3", "audio/mpeg"),
    ("dry", "dry.flac", "audio/flac"),
];

/// 同 index.ts stemsIn(edit)：按固定顺序列出存在的分轨 key
fn stems_in(edit: &Path) -> Vec<String> {
    EDIT_STEMS.iter().filter(|(_, f, _)| edit.join(f).is_file()).map(|(k, _, _)| k.to_string()).collect()
}

/// 同 index.ts editable(id) 的校验部分（不取 studio.editRuntime）：错误 → (409, {ok:false,error,relearn})
fn editable_gate(ctx: &Ctx, id: &str) -> Result<(PathBuf, PathBuf), (u16, serde_json::Value)> {
    if !valid_id(id) {
        return Err((409, json!({"ok": false, "error": "bad id", "relearn": false})));
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let Some(dir) = locate_dir(&dirs, id) else {
        return Err((409, json!({"ok": false, "error": "歌库里没有这首", "relearn": false})));
    };
    if !dir.starts_with(&dirs[0]) {
        return Err((409, json!({"ok": false, "error": "这首在只读的歌库目录里，修不了", "relearn": false})));
    }
    let edit = dir.join("edit");
    // 同 editor.ts hasEdit（2026-12-22）：dry.flac + edit.json 都要在
    if !(edit.join("dry.flac").is_file() && edit.join("edit.json").is_file()) {
        return Err((409, json!({"ok": false, "error": "这首是以前学的，没留下修音要用的分轨：重学一遍就能修", "relearn": true})));
    }
    Ok((dir, edit))
}

fn edit_runtime(ctx: &Ctx, dir: &Path, settings: &serde_json::Value) -> Result<crate::editor::WorkerRuntime, String> {
    use crate::editor::WorkerRuntime;
    let dd = data_dir(ctx);
    let dd_str = crate::studio::norm_path(&dd);
    let own = dir.join("recipe.json");
    let managed = own.is_file();
    let cfg_path: PathBuf = if managed {
        own
    } else {
        PathBuf::from(settings.get("config").and_then(|v| v.as_str()).unwrap_or("").trim())
    };
    let raw = fs::read_to_string(&cfg_path).map_err(|_| "找不到学这首歌时用的配置，修不了".to_string())?;
    let cfg: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|e| format!("配置读不了：{}", e))?;
    let py_cfg = |k: &str| cfg.get(k).and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty());
    let python = py_cfg("python").or_else(|| py_cfg("rvcPython")).unwrap_or_else(|| {
        if managed {
            crate::studio::norm_path(&crate::setup_base::setup_python(&dd.join("engine")))
        } else {
            settings.get("python").and_then(|v| v.as_str()).unwrap_or("").to_string()
        }
    });
    if python.is_empty() {
        return Err("找不到学这首歌时用的配置，修不了".to_string());
    }
    let env = crate::plan::process_env(settings, &dd_str, managed);
    Ok(WorkerRuntime { python, env, cfg: crate::studio::norm_path(&cfg_path) })
}

fn pitch_engine_script(ctx: &Ctx) -> String {
    crate::studio::norm_path(&ctx.runtime_dir.join("plugin").join("assets").join("sing").join("pitch_engine.py"))
}

fn ensure_bridge_for_edit(ctx: &Ctx, dd: &Path, settings: &serde_json::Value) {
    let _ = crate::bridge::ensure_bridge(&ctx.runtime_dir, dd, settings);
    // 2026-12-23 Batch 47：与学歌/重跑一致——ensure_voice_ckpt 拿不到时回退 settings.paths.svcCkpt（之前修音/重唱缺这个回退，settings.voice 失效时不切桥）。
    let ck = crate::bridge::ensure_voice_ckpt(dd, settings).or_else(|| {
        settings.pointer("/paths/svcCkpt").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    });
    if let Some(ck) = ck {
        let base = crate::studio::resolved_svc_url(settings, &crate::studio::norm_path(dd));
        let token = crate::bridge::read_bridge_token(dd);
        crate::bridge::sync_svc_model(&base, &token, &ck);
    }
}

fn measuring_set() -> &'static std::sync::Mutex<HashSet<String>> {
    static M: std::sync::OnceLock<std::sync::Mutex<HashSet<String>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

fn handle_edit(stream: &mut TcpStream, ctx: &Ctx, target: &str, headers: &[(String, String)], head_only: bool) -> std::io::Result<()> {
    let _ = headers;
    let id = query_param(target, "id").unwrap_or_default();
    let (dir, edit) = match editable_gate(ctx, &id) {
        Ok(v) => v,
        Err((st, j)) => return write_json(stream, st, "Conflict", &j, head_only),
    };
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let rt = match edit_runtime(ctx, &dir, &settings) {
        Ok(r) => r,
        Err(e) => return write_json(stream, 409, "Conflict", &json!({"ok": false, "error": e, "relearn": false}), head_only),
    };
    let Some((raw_bytes, frames)) = read_npy_f32(&edit.join("raw.npy")) else {
        // 没有 raw.npy：同 index.ts —— 后台起修音进程 info 现场测音高（同一个 id 不重复测），立即 202
        let mut to_spawn = false;
        if let Ok(mut g) = measuring_set().lock() {
            if g.insert(id.clone()) {
                to_spawn = true;
            }
        }
        if to_spawn {
            if let Some(w) = edit_worker() {
                let edit_s = crate::studio::norm_path(&edit);
                let id2 = id.clone();
                let dir_s = edit_s.clone();
                let cfg_s = rt.cfg.clone();
                std::thread::spawn(move || {
                    let _ = w.call(&rt, &json!({"cmd": "info", "dir": dir_s, "cfg": cfg_s}));
                    if let Ok(mut g) = measuring_set().lock() {
                        g.remove(&id2);
                    }
                });
            }
        }
        return write_json_ns(stream, 202, "Accepted", &json!({"ok": false, "measuring": true, "error": "正在测这首歌的音高，第一次要一两分钟"}), head_only);
    };
    let plan = read_npy_f32(&edit.join("plan.npy"));
    let Some(state) = read_edit_state(&dir) else {
        return write_json(stream, 409, "Conflict", &json!({"ok": false, "error": "修音状态读不到（edit.json）", "relearn": false}), head_only);
    };
    let song = load_detail(&dir, &id).map(|(d, _)| d);
    let title = song.as_ref().and_then(|s| s.get("title")).and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| id.clone());
    let artist = song.as_ref().and_then(|s| s.get("artist")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let lyrics = song.as_ref().and_then(|s| s.get("lyrics")).cloned().unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
    let dur = ((frames as f64) / 100.0 * 10.0).round() / 10.0;
    let layers_val: Vec<serde_json::Value> = stems_in(&edit).into_iter().map(serde_json::Value::String).collect();
    let body = json!({
        "ok": true, "id": id, "title": title, "artist": artist, "durationSec": num_value(dur), "frames": frames,
        "raw": b64_encode(&raw_bytes), "plan": plan.as_ref().map(|(b, _)| b64_encode(b)), "state": state,
        "lyrics": lyrics, "layers": layers_val,
    });
    // 同 index.ts：后台排 warm（准备声音模型与移调伴奏；首次试听要等它）—— 不阻塞响应
    if let Some(w) = edit_worker() {
        let edit_s = crate::studio::norm_path(&edit);
        let cfg_s = rt.cfg.clone();
        let key = state.get("key").cloned().unwrap_or(json!(0));
        std::thread::spawn(move || {
            let _ = w.call(&rt, &json!({"cmd": "warm", "dir": edit_s, "cfg": cfg_s, "key": key}));
        });
    }
    let s = body.to_string();
    write_raw(stream, 200, "OK", &[("Content-Type".to_string(), "application/json".to_string()), ("Cache-Control".to_string(), "no-store".to_string())], s.as_bytes(), head_only)
}

/// GET edit-spec?id=&layer= ：修音进程 spec 出频谱 PNG（edit_worker.py 缓存文件读出）。
fn handle_edit_spec(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    let layer = query_param(target, "layer").unwrap_or_else(|| "vocals".to_string());
    if !EDIT_STEMS.iter().any(|(k, _, _)| *k == layer) {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad layer"}), head_only);
    }
    let (dir, edit) = match editable_gate(ctx, &id) {
        Ok(v) => v,
        Err((_st, j)) => return write_json_ns(stream, 500, "Internal Server Error", &j, head_only),
    };
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let rt = match edit_runtime(ctx, &dir, &settings) {
        Ok(r) => r,
        Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    };
    let Some(w) = edit_worker() else {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "修音进程还没起"}), head_only);
    };
    match w.call(&rt, &json!({"cmd": "spec", "dir": crate::studio::norm_path(&edit), "layer": layer})) {
        Ok(out) => {
            let file = out.get("file").and_then(|v| v.as_str()).unwrap_or("");
            match fs::read(file) {
                Ok(data) => write_raw(stream, 200, "OK", &[("Content-Type".to_string(), "image/png".to_string()), ("Cache-Control".to_string(), "private, max-age=600".to_string())], &data, head_only),
                Err(_) => write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "频谱文件没有生成"}), head_only),
            }
        }
        Err(e) => write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    }
}

/// GET edit-audio?id=&name= ：分轨音频（orig/inst/vocals/lead/back/dry/phrase/accomp）全部 Rust 直给（Range 流式）。
fn handle_edit_audio(stream: &mut TcpStream, ctx: &Ctx, target: &str, headers: &[(String, String)], head_only: bool) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    let (dir, edit) = match editable_gate(ctx, &id) {
        Ok(v) => v,
        Err((st, j)) => return write_json(stream, st, "Conflict", &j, head_only),
    };
    let name = query_param(target, "name").unwrap_or_default();
    if let Some((_, file, ctype)) = EDIT_STEMS.iter().find(|(k, _, _)| *k == name) {
        let p = edit.join(file);
        if !p.is_file() {
            return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有这个分轨"}), head_only);
        }
        let range = headers.iter().find(|(k, _)| k == "range").map(|(_, v)| v.clone());
        return serve_file_range(stream, &p, range.as_deref(), ctype, "private, max-age=3600");
    }
    if name == "phrase" {
        let p = edit.join("phrase.wav");
        if !p.is_file() {
            return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有这个分轨"}), head_only);
        }
        let range = headers.iter().find(|(k, _)| k == "range").map(|(_, v)| v.clone());
        return serve_file_range(stream, &p, range.as_deref(), "audio/wav", "no-store");
    }
    if name == "accomp" {
        let dd = data_dir(ctx);
        let settings = read_settings(&dd);
        let rt = match edit_runtime(ctx, &dir, &settings) {
            Ok(r) => r,
            Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
        };
        let Some(w) = edit_worker() else {
            return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "修音进程还没起"}), head_only);
        };
        let key: f64 = query_param(target, "key").and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0);
        let keyv = if key.is_finite() && key != 0.0 { num_value(key) } else { json!(0) };
        match w.call(&rt, &json!({"cmd": "accomp", "dir": crate::studio::norm_path(&edit), "key": keyv})) {
            Ok(out) => {
                let file = out.get("file").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if !Path::new(&file).is_file() {
                    return write_json_ns(stream, 404, "Not Found", &json!({"ok": false, "error": "没有这个分轨"}), head_only);
                }
                let range = headers.iter().find(|(k, _)| k == "range").map(|(_, v)| v.clone());
                return serve_file_range(stream, Path::new(&file), range.as_deref(), "audio/mpeg", "private, max-age=3600");
            }
            Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
        }
    }
    write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad name"}), head_only)
}

/// 同 index.ts edit-phrase：确保桥 → editable → f0（body.f0 或 ops 经 pitch_engine apply-ops）→ edit_worker phrase → {ok,start,end,renderSec}。
fn handle_edit_phrase(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let (dir, edit) = match editable_gate(ctx, id) {
        Ok(v) => v,
        Err((st, j)) => return write_json_ns(stream, st, "Conflict", &j, head_only),
    };
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    ensure_bridge_for_edit(ctx, &dd, &settings);
    let rt = match edit_runtime(ctx, &dir, &settings) {
        Ok(r) => r,
        Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    };
    let mut f0: Option<String> = b.get("f0").and_then(|v| v.as_str()).filter(|s| s.len() < 4_000_000).map(|s| s.to_string());
    if let Some(ops) = b.get("ops").and_then(|v| v.as_array()) {
        let Some((raw, _)) = read_npy_f32(&edit.join("raw.npy")) else {
            return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "这首的音高读不到"}), head_only);
        };
        let plan = read_npy_f32(&edit.join("plan.npy")).map(|(p, _)| p);
        let ops_slice = serde_json::Value::Array(ops.iter().take(2000).cloned().collect());
        match crate::editor::apply_ops_with_engine(&rt.python, &pitch_engine_script(ctx), &rt.env, &raw, plan.as_deref(), &ops_slice, None) {
            Ok((bytes, _)) => f0 = Some(b64_encode(&bytes)),
            Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
        }
    }
    let start = js_number(b.get("start"));
    let end = js_number(b.get("end"));
    let Some(f0) = f0 else {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "要渲染哪一段？"}), head_only);
    };
    let f0 = match normalize_f0_b64(&f0, &edit) {
        Ok(v) => v,
        Err(e) => return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
    };
    if !(end > start) {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "要渲染哪一段？"}), head_only);
    }
    let end2 = end.min(start + 60.0);
    let key = js_number(b.get("key"));
    let keyv = if key.is_finite() && key != 0.0 { num_value(key) } else { json!(0) };
    let Some(w) = edit_worker() else {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "修音进程还没起"}), head_only);
    };
    let msg = json!({"cmd": "phrase", "dir": crate::studio::norm_path(&edit), "cfg": rt.cfg.clone(), "start": num_value(start), "end": num_value(end2), "f0": f0, "key": keyv});
    match w.call(&rt, &msg) {
        Ok(out) => write_json_ns(stream, 200, "OK", &json!({"ok": true, "start": out.get("start").cloned().unwrap_or(json!(0)), "end": out.get("end").cloned().unwrap_or(json!(0)), "renderSec": out.get("renderSec").cloned().unwrap_or(json!(0))}), head_only),
        Err(e) => write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    }
}

/// 同 index.ts edit-save：确保桥 → editable → f0（body.f0 或 ops 算）→ 写 edit.json（key 截 ±24 整数、ops 最多 2000）→ edit_worker save → 异步 stopBridge。
fn handle_edit_save(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let (dir, edit) = match editable_gate(ctx, id) {
        Ok(v) => v,
        Err((st, j)) => return write_json(stream, st, "Conflict", &j, head_only),
    };
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    // 2026-12-22 Batch 13：起桥/sync 模型（几秒）挪到后台重唱线程里（见下），路由先秒回 started；有手动 ops 时后面 apply-ops 自己不需要桥
    let rt = match edit_runtime(ctx, &dir, &settings) {
        Ok(r) => r,
        Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    };
    let mut f0: Option<String> = b.get("f0").and_then(|v| v.as_str()).filter(|s| s.len() < 4_000_000).map(|s| s.to_string());
    // 2026-12-22 Batch 13：ops 是空数组时不用再调 pitch 引擎 apply-ops（省 ~6 秒，点击后立刻进重唱任务）；有手动改动才重算 f0
    if let Some(ops) = b.get("ops").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
        let Some((raw, _)) = read_npy_f32(&edit.join("raw.npy")) else {
            return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "这首的音高读不到"}), head_only);
        };
        let plan = read_npy_f32(&edit.join("plan.npy")).map(|(p, _)| p);
        let ops_slice = serde_json::Value::Array(ops.iter().take(2000).cloned().collect());
        match crate::editor::apply_ops_with_engine(&rt.python, &pitch_engine_script(ctx), &rt.env, &raw, plan.as_deref(), &ops_slice, None) {
            Ok((bytes, _)) => f0 = Some(b64_encode(&bytes)),
            Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
        }
    }
    let Some(f0) = f0 else {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "没有音高"}), head_only);
    };
    // 2026-12-22 Batch 25：f0 统一成裸 f32（兼容 .npy 文件 base64）并校验帧数 == edit/plan.npy 帧数，不对 → 400
    let f0 = match normalize_f0_b64(&f0, &edit) {
        Ok(v) => v,
        Err(e) => return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
    };
    let kn = js_number(b.get("key"));
    let key = if kn.is_finite() { kn.round().clamp(-24.0, 24.0) } else { 0.0 };
    let state = read_edit_state(&dir).unwrap_or_else(|| json!({"format": 1, "autoKey": 0, "key": 0, "ops": []}));
    let mut new_state = state.clone();
    if let Some(o) = new_state.as_object_mut() {
        o.insert("key".into(), num_value(key));
        if let Some(ops) = b.get("ops").and_then(|v| v.as_array()) {
            o.insert("ops".into(), serde_json::Value::Array(ops.iter().take(2000).cloned().collect()));
        }
    }
    // 2026-12-23 Batch 45（P2-8）：先做前置检查再落盘 edit.json —— 正在学/重唱或修音进程没起时返回失败，用户的音高改动不写盘（之前先写盘后检查，提示失败但改动已生效）。
    if let Some(pre) = crate::learner_svc::global() {
        if pre.any_active() {
            return write_json_ns(stream, 409, "Conflict", &json!({"ok": false, "error": "有歌正在学/重跑/重唱，等它完成再点保存重唱"}), head_only);
        }
    }
    if edit_worker().is_none() {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "修音进程还没起"}), head_only);
    }
    if let Err(e) = crate::editor::write_edit_state(&dir, &new_state) {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": format!("写 edit.json 失败：{}", e)}), head_only);
    }
    let Some(w) = edit_worker() else {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "修音进程还没起"}), head_only);
    };
    // 2026-12-22 Batch 13：整首重唱改成后台任务——立刻返回 {ok:true, started:true, jobId}，学歌进度页（jobs）能看到 running→done/failed；
    // 换声+伴奏移调+混音约 2–3 分钟，之前同步等待时页面没有任何进度反馈。
    let song_meta: serde_json::Value = fs::read_to_string(dir.join("song.json")).ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_else(|| json!({}));
    let title = song_meta.get("title").and_then(|v| v.as_str()).filter(|t| !t.is_empty()).map(|t| t.to_string()).unwrap_or_else(|| id.to_string());
    let artist = song_meta.get("artist").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let Some(svc) = crate::learner_svc::global() else {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "学习任务服务还没就绪"}), head_only);
    };
    if !svc.resing_start(&id, &title, &artist) {
        return write_json_ns(stream, 409, "Conflict", &json!({"ok": false, "error": "有歌正在学/重跑/重唱，等它完成再点保存重唱"}), head_only);
    }
    let msg = json!({"cmd": "save", "dir": crate::studio::norm_path(&edit), "cfg": rt.cfg.clone(), "f0": f0, "key": num_value(key)});
    let rt_dir = ctx.runtime_dir.clone();
    let dd2 = dd.clone();
    let settings2 = settings.clone();
    let sid: String = id.to_string();
    std::thread::spawn(move || {
        use std::sync::atomic::{AtomicBool, Ordering};
        let done = Arc::new(AtomicBool::new(false));
        let (d2, s2, sid2) = (done.clone(), svc.clone(), sid.clone());
        // 估算进度：换声约 2 分钟 → 每 4 秒 +0.03，封顶 0.92（真实阶段只有「整首重唱中」和完成/失败两个确定时刻）
        let ticker = std::thread::spawn(move || {
            let mut p = 0.02f64;
            while !d2.load(Ordering::SeqCst) {
                for _ in 0..4 {
                    if d2.load(Ordering::SeqCst) { return; }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
                if d2.load(Ordering::SeqCst) { break; }
                p = (p + 0.03).min(0.92);
                s2.resing_progress(&sid2, p);
            }
        });
        let ctx2 = Ctx { runtime_dir: rt_dir };
        ensure_bridge_for_edit(&ctx2, &dd2, &settings2);
        match w.call(&rt, &msg) {
            Ok(_) => {
                done.store(true, Ordering::SeqCst);
                let _ = ticker.join();
                // 2026-12-23 Batch 32：先停桥再标 done —— 否则外部（薄 DSH 插件/自动重试）看到 done 立刻发起下一次重唱并拉起桥时，
                // 这一次的 stop_bridge 刚好把桥停掉 → 下一次 save 报 URLError 连接被拒（连续两次修音的竞态）。
                // 2026-12-23 Batch 45：只有没有学歌/重跑任务排队或运行时才停桥（互斥；即便有也留着给它用）。
                if !svc.learner_active() { let _ = crate::bridge::stop_bridge(&settings2, &dd2); }
                svc.resing_done(&sid);
            }
            Err(e) => {
                done.store(true, Ordering::SeqCst);
                let _ = ticker.join();
                let tail: String = e.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect();
                if !svc.learner_active() { let _ = crate::bridge::stop_bridge(&settings2, &dd2); }
                svc.resing_failed(&sid, &tail);
            }
        }
    });
    write_json_ns(stream, 200, "OK", &json!({"ok": true, "started": true, "jobId": id, "title": title}), head_only)
}

/// 同 index.ts edit-auto：pitch_engine auto（缺 raw 先 analyze）→ {ok, plan: base64 f32, report}。
fn handle_edit_auto(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let (dir, edit) = match editable_gate(ctx, id) {
        Ok(v) => v,
        Err((st, j)) => return write_json_ns(stream, if st == 409 { 500 } else { st }, "Internal Server Error", &json!({"ok": false, "error": j.get("error").cloned().unwrap_or(json!(""))}), head_only),
    };
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let rt = match edit_runtime(ctx, &dir, &settings) {
        Ok(r) => r,
        Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    };
    let params = b.get("params").filter(|v| v.is_object() || v.is_array()).cloned();
    match crate::editor::auto_tune_with_engine(&rt.python, &pitch_engine_script(ctx), &rt.env, &edit, params.as_ref(), None) {
        Ok((plan, report)) => write_json_ns(stream, 200, "OK", &json!({"ok": true, "plan": b64_encode(&plan), "report": report}), head_only),
        Err(e) => write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    }
}

// ====================== 2026-12-22 Phase 3 · Batch 4a：只读小路由（asset / telemetry GET） ======================
// Batch 4「学歌编排」本身依赖 studio.check/plan（环境与配方）、bili/youtube 下载、换声桥与 learner 内存状态，
// 不能单独切；先把不依赖这些的只读小路由迁过来。详见 docs/2026-12-22-Phase3-Batch4-学歌编排依赖分析.md。

/// GET /api/dsh-xiaoman-cover/asset?name= ：插件 assets 目录里的静态资源（同 index.ts ASSET_TYPES / 校验 / 缓存头）
fn handle_asset(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
    let name = query_param(target, "name").unwrap_or_default();
    let ok = !name.is_empty()
        && name.len() <= 80
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-');
    if !ok {
        return write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad name"}), head_only);
    }
    let file = ctx.runtime_dir.join("plugin").join("assets").join(&name);
    if !file.is_file() {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有这个文件"}), head_only);
    }
    let ext = match name.rfind('.') {
        Some(i) => name[i..].to_ascii_lowercase(),
        None => String::new(),
    };
    let ctype = match ext.as_str() {
        ".json" => "application/json",
        ".webp" => "image/webp",
        ".png" => "image/png",
        ".jpg" | ".jpeg" => "image/jpeg",
        _ => "application/octet-stream",
    };
    let data = match fs::read(&file) {
        Ok(d) => d,
        Err(_) => return write_json(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "读取失败"}), head_only),
    };
    write_raw(
        stream,
        200,
        "OK",
        &[("Content-Type".to_string(), ctype.to_string()), ("Cache-Control".to_string(), "private, max-age=600".to_string())],
        &data,
        head_only,
    )
}

/// GET /api/dsh-xiaoman-cover/telemetry ：同 telemetry.ts readTelemetry（缺文件/坏 JSON → {asked:false,enabled:false}；sentAt 只保留字符串）
fn handle_telemetry(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    let raw: Option<serde_json::Value> = fs::read_to_string(dd.join("telemetry.json"))
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok());
    let asked = raw.as_ref().and_then(|r| r.get("asked")).map(|v| v == &serde_json::Value::Bool(true)).unwrap_or(false);
    let enabled = raw.as_ref().and_then(|r| r.get("enabled")).map(|v| v == &serde_json::Value::Bool(true)).unwrap_or(false);
    let mut map = serde_json::Map::new();
    map.insert("asked".into(), serde_json::Value::Bool(asked));
    map.insert("enabled".into(), serde_json::Value::Bool(enabled));
    if let Some(sent) = raw.as_ref().and_then(|r| r.get("sentAt")).and_then(|v| v.as_str()) {
        map.insert("sentAt".into(), serde_json::Value::String(sent.to_string()));
    }
    write_json(stream, 200, "OK", &json!({"ok": true, "telemetry": serde_json::Value::Object(map)}), head_only)
}

// ====================== 2026-12-22 Phase 3 · Batch 4b-3：POST telemetry（写 telemetry.json + reportInstallOnce） ======================
// 同 telemetry.ts writeTelemetry / reportInstallOnce + index.ts POST /telemetry：
//   asked: body.asked === undefined ? prev.asked : (body.asked === true)；enabled: body.enabled === true；sentAt: prev.sentAt；
//   writeTelemetry 写紧凑 JSON；reportInstallOnce：disabled / already → {sent:false,reason}；否则 GET 公共计数端点（8s 超时），
//   成功后重读，仍 enabled 且未 sentAt 才写 sentAt=ISO now；失败不重试不抛错 {sent:false,reason:String(e)}。

fn iso_now() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let total_ms = d.as_millis() as i64;
    let days = total_ms.div_euclid(86_400_000);
    let rem = total_ms.rem_euclid(86_400_000);
    let (h, mi, s, ms) = (rem / 3_600_000, (rem / 60_000) % 60, (rem / 1000) % 60, rem % 1000);
    // Howard Hinnant civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dd = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", y, m, dd, h, mi, s, ms)
}

fn telemetry_read(dd: &Path) -> serde_json::Value {
    let raw: Option<serde_json::Value> = fs::read_to_string(dd.join("telemetry.json"))
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok());
    let asked = raw.as_ref().and_then(|r| r.get("asked")).map(|v| v == &serde_json::Value::Bool(true)).unwrap_or(false);
    let enabled = raw.as_ref().and_then(|r| r.get("enabled")).map(|v| v == &serde_json::Value::Bool(true)).unwrap_or(false);
    let mut map = serde_json::Map::new();
    map.insert("asked".into(), serde_json::Value::Bool(asked));
    map.insert("enabled".into(), serde_json::Value::Bool(enabled));
    if let Some(sent) = raw.as_ref().and_then(|r| r.get("sentAt")).and_then(|v| v.as_str()) {
        map.insert("sentAt".into(), serde_json::Value::String(sent.to_string()));
    }
    serde_json::Value::Object(map)
}

fn telemetry_write(dd: &Path, asked: bool, enabled: bool, sent_at: Option<&str>) -> bool {
    if fs::create_dir_all(dd).is_err() {
        return false;
    }
    let mut s = format!("{{\"asked\":{},\"enabled\":{}", asked, enabled);
    if let Some(t) = sent_at {
        s.push_str(&format!(",\"sentAt\":{}", serde_json::Value::String(t.to_string())));
    }
    s.push('}');
    fs::write(dd.join("telemetry.json"), s).is_ok()
}

/// 同 reportInstallOnce：只发一次、失败吞错返回 reason；并发呼叫串行化（Mutex）避免 +2。
static TELEMETRY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn report_install_once(dd: &Path) -> serde_json::Value {
    let _guard = TELEMETRY_LOCK.lock().ok();
    let st = telemetry_read(dd);
    let enabled = st.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
    if !enabled {
        return json!({"sent": false, "reason": "disabled"});
    }
    if st.get("sentAt").and_then(|v| v.as_str()).is_some() {
        return json!({"sent": false, "reason": "already"});
    }
    let mut c = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    c.args(["-sS", "-L", "--fail", "--max-time", "8", "https://abacus.jasoncameron.dev/hit/xiaoman-dsh/sing-install"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match c.output() {
        Ok(out) if out.status.success() => {
            let cur = telemetry_read(dd);
            let cur_enabled = cur.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
            let has_sent = cur.get("sentAt").and_then(|v| v.as_str()).is_some();
            if cur_enabled && !has_sent {
                let asked = cur.get("asked").and_then(|v| v.as_bool()).unwrap_or(false);
                let _ = telemetry_write(dd, asked, true, Some(&iso_now()));
            }
            json!({"sent": true})
        }
        Ok(out) => {
            let status = out.status.code().unwrap_or(0);
            json!({"sent": false, "reason": format!("curl HTTP {}", status)})
        }
        Err(e) => json!({"sent": false, "reason": format!("{}", e)}),
    }
}

fn handle_telemetry_post(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    let parsed: serde_json::Value = if body.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(body).unwrap_or_else(|_| json!({}))
    };
    let obj = parsed.as_object();
    let prev = telemetry_read(&dd);
    let prev_asked = prev.get("asked").and_then(|v| v.as_bool()).unwrap_or(false);
    let asked = match obj.and_then(|o| o.get("asked")) {
        None => prev_asked,
        Some(v) => v == &serde_json::Value::Bool(true),
    };
    let enabled = obj.and_then(|o| o.get("enabled")).map(|v| v == &serde_json::Value::Bool(true)).unwrap_or(false);
    let prev_sent = prev.get("sentAt").and_then(|v| v.as_str()).map(|s| s.to_string());
    let _ = telemetry_write(&dd, asked, enabled, prev_sent.as_deref());
    // 同 index.ts：`const reported = (await reportInstallOnce(dataDir)).sent;` 只回布尔 sent（reason 不进响应）
    let reported = report_install_once(&dd).get("sent").cloned().unwrap_or(json!(false));
    let telemetry = telemetry_read(&dd);
    let s = json!({"ok": true, "telemetry": telemetry, "reported": reported}).to_string();
    #[allow(unused_mut)]
    let mut extra: Vec<(String, String)> = vec![
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Cache-Control".to_string(), "no-store".to_string()),
    ];
    #[cfg(debug_assertions)]
    extra.push(("X-Rust-Direct".to_string(), "telemetry-post".to_string()));
    write_raw(stream, 200, "OK", &extra, s.as_bytes(), head_only)
}


// ====================== 2026-12-22 Phase 3 · Batch 4b：只读状态（pretrain） ======================
// 同 index.ts GET /pretrain = { ok, packs: setup.pretrainState(), current: settings.pretrainModel }
// pretrainStateFor(home)：读 <dataDir>/svc/pretrain/<id>.pt，|文件大小 − 声明大小| ≤ 64KB 视为就绪；PRETRAIN_PACKS 顺序固定 7 个。

const DEFAULT_PRETRAIN_MODEL: &str = "ddsp6.3_6x512_10x2048";

fn handle_pretrain(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    let packs = crate::studio::pretrain_state(&dd);
    let settings = read_settings(&dd);
    let current = match settings.get("pretrainModel").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => DEFAULT_PRETRAIN_MODEL.to_string(),
    };
    write_json(stream, 200, "OK", &json!({"ok": true, "packs": packs, "current": current}), head_only)
}

// ====================== 2026-12-22 Phase 3 · Batch 5a：只读环境/货架/配方/声音（GET settings / studio） ======================
// 实现见 src/studio.rs（对照 studio.ts / setup.ts / shelf.ts / recipe.ts / voices.ts / studio/asr.ts / studio/defaults.ts）。
// Batch 8：直接由 Rust 直答（不再有 Node 回退）。

fn handle_studio_get(stream: &mut TcpStream, ctx: &Ctx, is_settings: bool, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    let body = if is_settings {
        crate::studio::settings_body(&ctx.runtime_dir, &dd)
    } else {
        crate::studio::studio_body(&ctx.runtime_dir, &dd)
    };
    match body {
        Some(v) => {
            let s = v.to_string();
            #[allow(unused_mut)]
            let mut extra: Vec<(String, String)> = vec![
                ("Content-Type".to_string(), "application/json".to_string()),
                ("Cache-Control".to_string(), "no-store".to_string()),
            ];
            #[cfg(debug_assertions)]
            extra.push(("X-Rust-Direct".to_string(), if is_settings { "settings" } else { "studio" }.to_string()));
            write_raw(stream, 200, "OK", &extra, s.as_bytes(), head_only)
        }
        None => write_json(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "插件模型清单（catalog.json）读不到，状态生成不了"}), head_only),
    }
}

fn handle_update(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
    let force = query_param(target, "force").map(|v| v == "1").unwrap_or(false);
    let v = crate::version::update_response(&ctx.runtime_dir, force);
    let s = v.to_string();
    #[allow(unused_mut)]
    let mut extra: Vec<(String, String)> = vec![
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Cache-Control".to_string(), "no-store".to_string()),
    ];
    #[cfg(debug_assertions)]
    extra.push(("X-Rust-Direct".to_string(), "update".to_string()));
    write_raw(stream, 200, "OK", &extra, s.as_bytes(), head_only)
}

// ====================== 2026-12-22 Phase 3 · Batch 5b-7：学歌编排路由（Rust Learner 单例 + SSE） ======================
// 迁入：POST learn / rerun / cancel / job-remove / player / cache-clear / cache-tidy；GET jobs；GET /api/events（SSE）。
// 对照 index.ts 对应 route 与 shell.mjs serveEvents；错误状态/文案按 TS。

fn write_json_ns(stream: &mut TcpStream, status: u16, reason: &str, v: &serde_json::Value, head_only: bool) -> std::io::Result<()> {
    let s = v.to_string();
    write_raw(
        stream,
        status,
        reason,
        &[("Content-Type".to_string(), "application/json".to_string()), ("Cache-Control".to_string(), "no-store".to_string())],
        s.as_bytes(),
        head_only,
    )
}

fn json_body(body: &[u8]) -> serde_json::Value {
    serde_json::from_slice::<serde_json::Value>(body).unwrap_or_else(|_| json!({}))
}

fn handle_jobs(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
    let after = match query_param(target, "after") {
        Some(s) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
        None => 0.0,
    };
    // 2026-12-23 Batch 34：播放器实例传 claim=1&origin=<id> → play 只给一个实例、自己发的命令不回流
    let claim = query_param(target, "claim").map(|v| v == "1").unwrap_or(false);
    let origin = query_param(target, "origin").unwrap_or_default();
    let (jobs, commands) = match crate::learner_svc::global() {
        Some(s) => s.jobs_snapshot_claimed(after, claim, &origin),
        None => (Vec::new(), Vec::new()),
    };
    let dd = data_dir(ctx);
    let missing = crate::studio::settings_body(&ctx.runtime_dir, &dd).and_then(|v| v.get("missing").cloned()).unwrap_or(serde_json::Value::Null);
    // boot：本服务进程启动时间戳。命令队列/编号只在本进程内存里——引擎发现 boot 变了就重置游标（否则服务重启后新命令 id 从 1 起、旧游标会漏命令/错乱）
    static BOOT: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    let boot = *BOOT.get_or_init(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0));
    write_json_ns(stream, 200, "OK", &json!({"ok": true, "jobs": jobs, "missing": missing, "commands": commands, "boot": boot}), head_only)
}

fn handle_access(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    write_json_ns(stream, 200, "OK", &crate::access::public_clients(&dd), head_only)
}

fn handle_access_ui(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    write_json_ns(stream, 200, "OK", &crate::access::ui_credential(&dd), head_only)
}

fn handle_access_log(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let dd = data_dir(ctx);
    let jobs = crate::learner_svc::global().map(|s| s.jobs_snapshot(0.0).0).unwrap_or_default();
    write_json_ns(stream, 200, "OK", &crate::access::log_with_jobs(&dd, &jobs), head_only)
}

fn handle_access_set(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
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
fn handle_access_serve(stream: &mut TcpStream, ctx: &Ctx, headers: &[(String, String)], body: &[u8], head_only: bool) -> std::io::Result<()> {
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

fn handle_learn(stream: &mut TcpStream, ctx: &Ctx, headers: &[(String, String)], body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let dd = data_dir(ctx);
    // 2026-12-24：接入审核——只有登记在 access.json、带对密钥、且被批准（approved）的接入才能让软件学歌；被拒的也留痕
    let client = match crate::access::authorize_learn(&dd, headers, &b) {
        Ok(c) => c,
        Err(resp) => return write_json_ns(stream, 403, "Forbidden", &resp, head_only),
    };
    let local = b.get("file").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let yt = b.get("ytId").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let video_ref = if local.is_empty() && yt.is_empty() { b.get("bvid").and_then(|v| v.as_str()).and_then(crate::bili::parse_video_ref) } else { None };
    let learner = crate::learner_svc::global();
    if (local.is_empty() && yt.is_empty() && video_ref.is_none()) || learner.is_none() {
        let err = if !local.is_empty() { "找不到这个文件" } else if !yt.is_empty() { "没有视频 id" } else { "没有 BV 号" };
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": err}), head_only);
    }
    let learner = learner.unwrap();
    let studio_settings = crate::studio::settings_body(&ctx.runtime_dir, &dd);
    if let Some(lack) = studio_settings.as_ref().and_then(|v| v.get("missing")).and_then(|v| v.as_str()) {
        if !lack.is_empty() {
            let needs = crate::studio::studio_body(&ctx.runtime_dir, &dd).and_then(|v| v.get("needs").cloned()).unwrap_or(json!([]));
            return write_json_ns(stream, 409, "Conflict", &json!({"ok": false, "error": lack, "needs": needs}), head_only);
        }
    }
    let page = if let Some(p) = b.get("page").filter(|v| !v.is_null()) {
        p.clone()
    } else if let Some((_, Some(p))) = &video_ref {
        json!(p)
    } else {
        json!(1)
    };
    let mut req = serde_json::Map::new();
    req.insert("bvid".into(), json!(video_ref.as_ref().map(|(b, _)| b.clone()).unwrap_or_default()));
    if !local.is_empty() {
        req.insert("file".into(), json!(local));
    }
    if !yt.is_empty() {
        req.insert("ytId".into(), json!(yt));
    }
    req.insert("page".into(), page);
    req.insert("title".into(), json!(b.get("title").and_then(|v| v.as_str()).unwrap_or("")));
    if let Some(a) = b.get("artist") {
        req.insert("artist".into(), a.clone());
    }
    req.insert("autoplay".into(), json!(b.get("autoplay").map(|v| v != &serde_json::Value::Bool(false)).unwrap_or(true)));
    req.insert("relearn".into(), json!(b.get("relearn") == Some(&serde_json::Value::Bool(true))));
    // 2026-12-23 Batch 32：把发起会话透传给 Learner（job.session；DSH 薄插件与旧 TS learner 都靠它认会话）
    if let Some(sess) = b.get("session").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        req.insert("session".into(), json!(sess));
    }
    // 2026-12-24：把点歌来源（QQ 群/私聊等）透传给 Learner → job.origin → 桌面版主页提示；via 以登记的接入为准（不能自称）
    let origin_final = crate::access::finalize_origin(&client, &b);
    if let Some(o) = &origin_final {
        req.insert("origin".into(), o.clone());
    }
    let job = learner.learn(&serde_json::Value::Object(req));
    let jid = job.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let jtitle = job.get("title").and_then(|v| v.as_str()).unwrap_or("");
    crate::access::record_allowed(&dd, &client, origin_final.as_ref(), jid, jtitle, if !local.is_empty() { "local" } else if !yt.is_empty() { "youtube" } else { "bilibili" });
    write_json_ns(stream, 200, "OK", &json!({"ok": true, "job": job}), head_only)
}

fn handle_rerun(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let _ = ctx;
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let step = b.get("step").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let Some(learner) = crate::learner_svc::global() else {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "要指定歌曲和节点"}), head_only);
    };
    if id.is_empty() || step.is_empty() {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "要指定歌曲和节点"}), head_only);
    }
    match learner.rerun(&id, &step) {
        Ok(job) => write_json_ns(stream, 200, "OK", &json!({"ok": true, "job": job}), head_only),
        Err(e) => write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
    }
}

fn handle_cancel(stream: &mut TcpStream, _ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let ok = crate::learner_svc::global().map(|s| s.cancel(id)).unwrap_or(false);
    write_json_ns(stream, 200, "OK", &json!({"ok": ok}), head_only)
}

fn handle_job_remove(stream: &mut TcpStream, _ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let ok = crate::learner_svc::global().map(|s| s.remove(id)).unwrap_or(false);
    write_json_ns(stream, 200, "OK", &json!({"ok": ok}), head_only)
}

fn handle_player(stream: &mut TcpStream, _ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    match crate::learner_svc::global().map(|s| s.player(&b)) {
        Some(Ok(())) => write_json_ns(stream, 200, "OK", &json!({"ok": true}), head_only),
        Some(Err(e)) => write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
        None => write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "不认识这个动作"}), head_only),
    }
}

fn handle_cache_clear(stream: &mut TcpStream, _ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let res = crate::learner_svc::global().map(|s| s.cache_clear()).unwrap_or_else(|| json!({"ok": true}));
    write_json_ns(stream, 200, "OK", &res, head_only)
}

fn handle_cache_tidy(stream: &mut TcpStream, _ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let res = crate::learner_svc::global().map(|s| s.cache_tidy()).unwrap_or_else(|| json!({"ok": true}));
    write_json_ns(stream, 200, "OK", &res, head_only)
}

/// 同 shell.mjs serveEvents：先 `: connected`；每 1.5s 比较 jobs 的 [id,state,round(progress*100)] 签名，变了推 `data: {jobs}`，没变推 `: ping`；客户端断开即结束。
fn handle_events(stream: &mut TcpStream, _ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream; charset=utf-8\r\ncache-control: no-cache\r\nconnection: keep-alive\r\n\r\n";
    stream.write_all(head.as_bytes())?;
    stream.write_all(b": connected\n\n")?;
    stream.flush()?;
    if head_only {
        return Ok(());
    }
    let mut last = String::new();
    loop {
        let jobs = crate::learner_svc::global().map(|s| s.jobs_snapshot(0.0).0).unwrap_or_default();
        let sig_vec: Vec<serde_json::Value> = jobs
            .iter()
            .map(|j| {
                json!([
                    j.get("id").cloned().unwrap_or(serde_json::Value::Null),
                    j.get("state").cloned().unwrap_or(serde_json::Value::Null),
                    (j.get("progress").and_then(|v| v.as_f64()).unwrap_or(0.0) * 100.0).round() as i64
                ])
            })
            .collect();
        let sig = serde_json::Value::Array(sig_vec).to_string();
        let msg = if sig != last {
            last = sig;
            format!("data: {}\n\n", json!({"jobs": jobs}))
        } else {
            ": ping\n\n".to_string()
        };
        if stream.write_all(msg.as_bytes()).is_err() {
            break;
        }
        if stream.flush().is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
    Ok(())
}


// ====================== 2026-12-22 Phase 3 · Batch 7a：两轨翻唱（two-track / two-track-status）======================

fn json_str_field(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        _ => "[object Object]".to_string(),
    }
}

/// 同 index.ts two-track 的 slug：title.replace(/[^\w\u4e00-\u9fa5.-]+/g, '-').slice(0,50) || 'song'
fn two_track_slug(title: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for c in title.chars() {
        let ok = c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' || ('\u{4e00}'..='\u{9fa5}').contains(&c);
        if ok {
            out.push(c);
            prev_dash = c == '-';
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let s: String = out.chars().take(50).collect();
    if s.is_empty() { "song".to_string() } else { s }
}

/// POST two-track：{vocals,inst,title,key} → ensureBridge → 后台起 cover_two.py（cwd=歌目录，env=managed + 桥地址/token），
/// 返回 {ok:true,id:"two-<slug>"}；脚本跑完（成功或失败）线程里 stop_bridge 收桥。
fn handle_two_track(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let vocals = json_str_field(b.get("vocals"));
    let inst = json_str_field(b.get("inst"));
    let title = json_str_field(b.get("title")).trim().to_string();
    if vocals.is_empty() || inst.is_empty() || !Path::new(&vocals).exists() || !Path::new(&inst).exists() {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "没找到这两个音频文件"}), head_only);
    }
    if title.is_empty() {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "先给这首歌起个名"}), head_only);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    ensure_bridge_for_edit(ctx, &dd, &settings);
    let id = format!("two-{}", two_track_slug(&title));
    let root = library_dirs(&dd, &settings)[0].clone();
    let dir = root.join(&id);
    if let Err(e) = fs::create_dir_all(&dir) {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": format!("建不了歌目录：{}", e)}), head_only);
    }
    let key = js_number(b.get("key"));
    let key = if key.is_finite() { key } else { 0.0 };
    let key_s = if key.fract() == 0.0 { format!("{}", key as i64) } else { format!("{}", key) };
    let py = crate::studio::norm_path(&dd.join("engine").join("venv").join(if cfg!(windows) { "Scripts" } else { "bin" }).join(if cfg!(windows) { "python.exe" } else { "python" }));
    let script = crate::studio::norm_path(&ctx.runtime_dir.join("plugin").join("assets").join("sing").join("cover_two.py"));
    let dd_str = crate::studio::norm_path(&dd);
    let env = crate::plan::process_env(&settings, &dd_str, true);
    let dir_s = crate::studio::norm_path(&dir);
    let mut c = std::process::Command::new(&py);
    c.arg("-u").arg(&script).args(["--vocals", &vocals, "--inst", &inst, "--title", &title, "--outdir", &dir_s, "--key", &key_s]);
    c.current_dir(&dir).envs(&env).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match c.spawn() {
        Ok(mut child) => {
            let settings2 = settings.clone();
            let dd2 = dd.clone();
            std::thread::spawn(move || {
                let _ = child.wait();
                let _ = crate::bridge::stop_bridge(&settings2, &dd2);
            });
            write_json_ns(stream, 200, "OK", &json!({"ok": true, "id": id}), head_only)
        }
        Err(e) => write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": format!("两轨唱不起来：{}", e)}), head_only),
    }
}

/// GET two-track-status?id=：读 <songsDir>/<id>/status.json（不是 Python 写的？→ waiting/排队中；解析失败 → running/换声中；成功 → 原文 JSON）。
fn handle_two_track_status(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    if !valid_id(&id) {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad id"}), head_only);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let root = library_dirs(&dd, &settings)[0].clone();
    let raw = fs::read_to_string(root.join(&id).join("status.json")).unwrap_or_default();
    if raw.trim().is_empty() {
        return write_json_ns(stream, 200, "OK", &json!({"ok": true, "state": "waiting", "label": "排队中"}), head_only);
    }
    match serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}')) {
        Ok(v) => write_json_ns(stream, 200, "OK", &v, head_only),
        Err(_) => write_json_ns(stream, 200, "OK", &json!({"ok": true, "state": "running", "label": "换声中"}), head_only),
    }
}


// ====================== 2026-12-22 Phase 3 · Batch 8a：reveal / open-dir / open-song-dir（打开数据目录/歌目录）======================

fn lex_abs(p: &str) -> PathBuf {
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

fn open_in_explorer(dir: &str) {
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
fn handle_open_manual(runtime_dir: &Path) -> (u16, serde_json::Value) {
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
/// POST /reveal {path?}：只允许打开 <dataDir> 本身或其子目录（词法解析后大小写不敏感比较，Windows 用分隔符边界）；目标不存在会 mkdir。
fn handle_reveal(dd: &Path, b: &serde_json::Value) -> (u16, serde_json::Value) {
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
fn handle_open_dir(dd: &Path, b: &serde_json::Value) -> (u16, serde_json::Value) {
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
fn handle_open_song_dir(dd: &Path, b: &serde_json::Value) -> (u16, serde_json::Value) {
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

fn valid_public_id(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
}

fn handle_job_status(stream: &mut TcpStream, id: &str, head_only: bool) -> std::io::Result<()> {
    let jobs = crate::learner_svc::global().map(|s| s.jobs_snapshot(0.0).0).unwrap_or_default();
    match jobs.iter().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)) {
        Some(job) => write_json(stream, 200, "OK", &json!({"ok": true, "job": job}), head_only),
        None => write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没这个任务"}), head_only),
    }
}

static HEALTH_CACHE: std::sync::Mutex<Option<(i64, serde_json::Value)>> = std::sync::Mutex::new(None);
static HEALTH_WARMING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn handle_health(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    {
        if let Ok(g) = HEALTH_CACHE.lock() {
            if let Some((at, cached)) = g.as_ref() {
                if now - *at <= 15_000 {
                    return write_json(stream, 200, "OK", cached, head_only);
                }
            }
        }
    }
    // 过期：串行重算一次（同 shell.mjs healthWarming 等这一次算完）
    let _warm = HEALTH_WARMING.lock().ok();
    {
        if let Ok(g) = HEALTH_CACHE.lock() {
            if let Some((at, cached)) = g.as_ref() {
                if now - *at <= 15_000 {
                    return write_json(stream, 200, "OK", cached, head_only);
                }
            }
        }
    }
    let dd = data_dir(ctx);
    let st = crate::studio::studio_body(&ctx.runtime_dir, &dd);
    let val = match st {
        Some(s) => {
            let ready = s.get("ready").and_then(|v| v.as_bool()).unwrap_or(false);
            let needs = s.get("needs").cloned().unwrap_or(json!([]));
            let songs = library_briefs(ctx).len();
            json!({"ok": true, "service": "xiaoman-sing", "ready": ready, "needs": needs, "songs": songs, "version": crate::version::current_version(&ctx.runtime_dir)})
        }
        None => json!({"ok": true, "service": "xiaoman-sing", "ready": false, "needs": ["体检失败（稍后重试）"], "songs": 0, "version": crate::version::current_version(&ctx.runtime_dir)}),
    };
    if val.get("ready").and_then(|v| v.as_bool()).is_some() && val.get("needs").and_then(|v| v.as_array()).map(|a| a.len() != 1 || a[0] != "体检失败（稍后重试）").unwrap_or(false) {
        if let Ok(mut g) = HEALTH_CACHE.lock() {
            *g = Some((now, val.clone()));
        }
    }
    write_json(stream, 200, "OK", &val, head_only)
}

fn ffmpeg_exe(data_dir: &Path) -> String {
    let cand = data_dir.join("engine").join("bin").join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    if cand.exists() { cand.to_string_lossy().to_string() } else { if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }.to_string() }
}

/// /api/file/<id> 与 /files/<id>[.mp3]：同 shell.mjs —— 找到成品音频；mp3 原样流式给 audio/mpeg，flac/wav 用 ffmpeg 转 320k mp3。
fn handle_file_delivery(stream: &mut TcpStream, ctx: &Ctx, raw_id: &str, head_only: bool) -> std::io::Result<()> {
    let id = raw_id.strip_suffix(".mp3").unwrap_or(raw_id);
    if !valid_public_id(id) || !valid_id(id) {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), head_only);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let Some(dir) = locate_dir(&dirs, id) else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), head_only);
    };
    let mut file: Option<PathBuf> = None;
    for n in ["mix.flac", "mix.mp3", "mix.wav"] {
        let p = dir.join(n);
        if p.is_file() {
            file = Some(p);
            break;
        }
    }
    let Some(file) = file else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), head_only);
    };
    let low = file.to_string_lossy().to_ascii_lowercase();
    if low.ends_with(".mp3") {
        return serve_audio_mp3_file(stream, &file, head_only);
    }
    if head_only {
        return write_raw(stream, 200, "OK", &[("Content-Type".to_string(), "audio/mpeg".to_string())], b"", true);
    }
    // flac/wav → ffmpeg 转 mp3 320k 管道输出，Connection: close 表示结束
    let mut c = std::process::Command::new(ffmpeg_exe(&dd));
    c.args(["-v", "error", "-i", &file.to_string_lossy(), "-f", "mp3", "-b:a", "320k", "pipe:1"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(_) => return write_json(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "没有 ffmpeg，转不了 mp3"}), false),
    };
    stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: audio/mpeg\r\nconnection: close\r\n\r\n")?;
    if let Some(mut out) = child.stdout.take() {
        let mut buf = [0u8; 65536];
        loop {
            match out.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if stream.write_all(&buf[..n]).is_err() {
                        let _ = child.kill();
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }
    let _ = child.wait();
    let _ = stream.flush();
    Ok(())
}

fn serve_audio_mp3_file(stream: &mut TcpStream, file: &Path, head_only: bool) -> std::io::Result<()> {
    let meta = match fs::metadata(file) {
        Ok(m) => m,
        Err(_) => return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有音频"}), head_only),
    };
    let size = meta.len();
    stream.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: audio/mpeg\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", size).as_bytes())?;
    if head_only {
        return stream.flush();
    }
    let mut f = fs::File::open(file)?;
    let mut remaining = size;
    let mut buf = [0u8; 65536];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = f.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    stream.flush()
}

fn sing_norm(v: &str) -> String {
    let mut out = String::new();
    for c in v.chars() {
        if "《》【】[]()（）-_·!！?？,，.。:：'\"“”‘’".contains(c) || c.is_whitespace() {
            continue;
        }
        for lc in c.to_lowercase() {
            out.push(lc);
        }
    }
    out
}

fn score_hit(h: &serde_json::Value, q: &str) -> i64 {
    let t = h.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let d = h.get("durationSec").and_then(|v| v.as_f64()).or_else(|| h.get("duration").and_then(|v| v.as_f64())).unwrap_or(0.0);
    let book = if t.contains(&format!("《{}", q)) || t.contains(&format!("《 {}", q)) { 3 } else { 0 };
    // 同 /歌|原唱|无损|完整版|Hi-?Res|MV|伴奏|翻唱|现场|歌词/
    let lyric = t.contains("歌") || t.contains("原唱") || t.contains("无损") || t.contains("完整版") || t.contains("MV") || t.contains("伴奏") || t.contains("翻唱") || t.contains("现场") || t.contains("歌词") || {
        let low = t.to_lowercase();
        low.contains("hi-res") || low.contains("hires")
    };
    let lyric = if lyric { 1 } else { 0 };
    let duration = if (120.0..=420.0).contains(&d) { 2 } else if (45.0..=480.0).contains(&d) { 1 } else { 0 };
    book + lyric + duration
}

fn handle_sing(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let input = json_body(body);
    let sval = |k: &str| input.get(k).map(|v| match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        _ => "[object Object]".to_string(),
    }).unwrap_or_default();
    let q = sval("query").trim().to_string();
    let file = sval("file").trim().to_string();
    if q.is_empty() && file.is_empty() {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "query 或 file 要有一个"}), head_only);
    }
    let mut bvid = String::new();
    let mut page: i64 = 1;
    let mut title = q.clone();
    if file.is_empty() {
        // 先查歌库：已有就直接给（同 shell.mjs 的 norm/包含匹配）
        let songs = library_briefs(ctx);
        let norm = |v: &str| sing_norm(v);
        let target = norm(&q);
        let hit = songs.iter().find(|s| {
            let t = norm(s.get("title").and_then(|v| v.as_str()).unwrap_or(""));
            !t.is_empty() && (t.contains(&target) || target.contains(&t))
        });
        if let Some(h) = hit {
            let id = h.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let t = h.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
            return write_json_ns(stream, 200, "OK", &json!({"ok": true, "jobId": format!("library-{}", id), "title": t, "state": "done", "file": id, "fromLibrary": true}), head_only);
        }
        let m = crate::bili::parse_video_ref(&q);
        if let Some((bv, _)) = m {
            bvid = bv;
        } else {
            let search = |term: &str| -> Vec<serde_json::Value> {
                // 2026-12-22 Batch 5b-9：搜索直接走 Rust bili::search（WBI 签名 + 空结果换 guest 重试一次），不再调 Node /search
                crate::bili::search(term, 1, true).unwrap_or_default()
            };
            let first = search(&q);
            let pick_best = |hits: &Vec<serde_json::Value>| -> Option<(serde_json::Value, i64)> {
                let mut best: Option<(serde_json::Value, i64)> = None;
                for h in hits {
                    let sc = score_hit(h, &q);
                    // JS sort 稳定：同分保留先出现者（sort 降序取第一个），只有严格大于才替换
                    if best.as_ref().map(|(_, b)| sc > *b).unwrap_or(true) {
                        best = Some((h.clone(), sc));
                    }
                }
                best
            };
            let mut best = pick_best(&first);
            let mut best_score = best.as_ref().map(|(_, s)| *s).unwrap_or(0);
            if best_score < 3 {
                let second = search(&format!("{} 原唱", q));
                if let Some(cand) = pick_best(&second) {
                    if cand.1 > best_score {
                        best_score = cand.1;
                        best = Some(cand);
                    }
                }
            }
            let Some((hit, _)) = best else {
                return write_json_ns(stream, 404, "Not Found", &json!({"ok": false, "error": format!("没搜到「{}」", q)}), head_only);
            };
            if best_score < 2 {
                let titles: Vec<String> = first.iter().take(3).filter_map(|h| h.get("title").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
                let err = format!("没搜到像「{}」这首歌的视频（搜到的是：{}）。给个 BV 号或说「歌手 歌名」更准。", q, titles.join(" / "));
                return write_json_ns(stream, 404, "Not Found", &json!({"ok": false, "error": err}), head_only);
            }
            bvid = hit.get("bvid").and_then(|v| v.as_str()).unwrap_or("").to_string();
            page = hit.get("page").and_then(|v| v.as_i64()).unwrap_or(1);
            title = hit.get("title").and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| q.clone());
        }
    }
    let dd = data_dir(ctx);
    let studio_settings = crate::studio::settings_body(&ctx.runtime_dir, &dd);
    if let Some(lack) = studio_settings.as_ref().and_then(|v| v.get("missing")).and_then(|v| v.as_str()) {
        if !lack.is_empty() {
            let needs = crate::studio::studio_body(&ctx.runtime_dir, &dd).and_then(|v| v.get("needs").cloned()).unwrap_or(json!([]));
            return write_json_ns(stream, 409, "Conflict", &json!({"ok": false, "error": lack, "needs": needs}), head_only);
        }
    }
    let Some(learner) = crate::learner_svc::global() else {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "学歌器还没起来"}), head_only);
    };
    let mut req = serde_json::Map::new();
    if !file.is_empty() {
        req.insert("file".into(), json!(file));
    } else {
        req.insert("bvid".into(), json!(bvid));
        req.insert("page".into(), json!(page));
    }
    req.insert("title".into(), json!(title));
    req.insert("artist".into(), json!(sval("artist")));
    req.insert("autoplay".into(), json!(false));
    let job = learner.learn(&serde_json::Value::Object(req));
    let job_id = job.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let job_title = job.get("title").and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty()).unwrap_or(title);
    let state = job.get("state").and_then(|v| v.as_str()).unwrap_or("queued").to_string();
    write_json_ns(stream, 200, "OK", &json!({"ok": true, "jobId": job_id, "title": job_title, "bvid": bvid, "state": state}), head_only)
}
