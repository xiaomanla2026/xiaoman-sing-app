//! HTTP 路由分派（2026-12-27 · 06 Step 2）：从 `shell_http::handle_conn` 原样搬出的 POST/GET/兼容 API 分派。
//!
//! 逻辑零改动：URL、状态码、响应体、头都与搬出前逐字一致；`handle_conn` 只剩「读请求 → 同源防护 → route()」。
//! 各 handler 仍住在 `shell_http.rs`（Step 3 再按域拆到 `handlers/*.rs`），这里通过 `crate::shell_http::*` 调它们。

use crate::http::handlers::*;
use crate::http::protocol::{json_body, write_json, write_json_ns, write_raw};
use crate::http::static_files::find_static;
use crate::shell_http::{bound_port, is_headless, Ctx};
use serde_json::json;
use std::net::TcpStream;
use std::time::Duration;

/// POST 路由（`if method == "POST"` 里 match 的 arm，46 条；测试保证无重复、每条在源码里有 arm）。
#[cfg(test)]
pub(crate) const POST_ROUTES: &[&str] = &[
    "/api/dsh-xiaoman-cover/access/set",
    "/api/dsh-xiaoman-cover/access/serve",
    "/api/dsh-xiaoman-cover/learn",
    "/api/dsh-xiaoman-cover/rerun",
    "/api/dsh-xiaoman-cover/cancel",
    "/api/dsh-xiaoman-cover/job-remove",
    "/api/dsh-xiaoman-cover/player",
    "/api/dsh-xiaoman-cover/cache-clear",
    "/api/dsh-xiaoman-cover/cache-tidy",
    "/api/dsh-xiaoman-cover/edit-phrase",
    "/api/dsh-xiaoman-cover/edit-save",
    "/api/dsh-xiaoman-cover/edit-auto",
    "/api/dsh-xiaoman-cover/two-track",
    "/api/dsh-xiaoman-cover/dataset-start",
    "/api/dsh-xiaoman-cover/dataset-stop",
    "/api/dsh-xiaoman-cover/train-start",
    "/api/dsh-xiaoman-cover/train-stop",
    "/api/dsh-xiaoman-cover/voice-profile",
    "/api/dsh-xiaoman-cover/voice-range",
    "/api/dsh-xiaoman-cover/voice-sync",
    "/api/dsh-xiaoman-cover/voice-check",
    "/api/dsh-xiaoman-cover/voice-import",
    "/api/dsh-xiaoman-cover/voice-use",
    "/api/dsh-xiaoman-cover/voice-remove",
    "/api/dsh-xiaoman-cover/voice-rename",
    "/api/dsh-xiaoman-cover/svc-model",
    "/api/dsh-xiaoman-cover/voice-download",
    "/api/dsh-xiaoman-cover/pretrain-download",
    "/api/dsh-xiaoman-cover/settings",
    "/api/dsh-xiaoman-cover/tour",
    "/api/dsh-xiaoman-cover/recipe",
    "/api/dsh-xiaoman-cover/search",
    "/api/dsh-xiaoman-cover/lyrics-fill",
    "/api/dsh-xiaoman-cover/local-lyrics",
    "/api/dsh-xiaoman-cover/lyrics-match",
    "/api/dsh-xiaoman-cover/song-import",
    "/api/dsh-xiaoman-cover/local-scan",
    "/api/dsh-xiaoman-cover/song-delete",
    "/api/dsh-xiaoman-cover/song-slim",
    "/api/dsh-xiaoman-cover/model",
    "/api/dsh-xiaoman-cover/import",
    "/api/dsh-xiaoman-cover/prepare",
    "/api/dsh-xiaoman-cover/open-manual",
    "/api/dsh-xiaoman-cover/reveal",
    "/api/dsh-xiaoman-cover/open-dir",
    "/api/dsh-xiaoman-cover/open-song-dir",
    "/api/dsh-xiaoman-cover/export",
    "/api/open-url",
    "/api/version/install",
];
/// GET 路由（`if method == "GET"` 里 match 的 arm，26 条；同路径可与 POST 重名，各自表内不重复）。
#[cfg(test)]
pub(crate) const GET_ROUTES: &[&str] = &[
    "/api/dsh-xiaoman-cover/status",
    "/api/dsh-xiaoman-cover/library",
    "/api/dsh-xiaoman-cover/song",
    "/api/dsh-xiaoman-cover/audio",
    "/api/dsh-xiaoman-cover/cache",
    "/api/dsh-xiaoman-cover/edit",
    "/api/dsh-xiaoman-cover/edit-audio",
    "/api/dsh-xiaoman-cover/edit-spec",
    "/api/dsh-xiaoman-cover/two-track-status",
    "/api/dsh-xiaoman-cover/dataset",
    "/api/dsh-xiaoman-cover/train",
    "/api/dsh-xiaoman-cover/asset",
    "/api/dsh-xiaoman-cover/telemetry",
    "/api/dsh-xiaoman-cover/pretrain",
    "/api/dsh-xiaoman-cover/settings",
    "/api/dsh-xiaoman-cover/studio",
    "/api/dsh-xiaoman-cover/update",
    "/api/dsh-xiaoman-cover/local-audio",
    "/api/dsh-xiaoman-cover/browse",
    "/api/dsh-xiaoman-cover/img",
    "/api/dsh-xiaoman-cover/cover",
    "/api/dsh-xiaoman-cover/jobs",
    "/api/dsh-xiaoman-cover/access",
    "/api/dsh-xiaoman-cover/access/ui",
    "/api/dsh-xiaoman-cover/access/log",
    "/api/dsh-xiaoman-cover/voice-profile",
    "/api/version/install-status",
];
/// 旧 shell.mjs 兼容 API 的 GET 路由（3 条）。
#[cfg(test)]
pub(crate) const LEGACY_ROUTES: &[&str] = &[
    "/api/alive",
    "/api/quit",
    "/api/xm-clipboard",
];
/// 不走 `match path.as_str()` 的固定分支（同源放行后的 GET/POST 特例）：`/api/events`(SSE)、`/api/sing`、`/api/health`、`/api/version`、`/api/songs`。
#[cfg(test)]
pub(crate) const FIXED_ROUTES: &[&str] = &["/api/events", "/api/sing", "/api/health", "/api/version", "/api/songs"];

/// 读请求并过同源防护之后的所有分派（原 `handle_conn` 自 `if method == "POST" {` 起至函数尾的 343 行）。
pub(crate) fn route(stream: &mut TcpStream, ctx: &Ctx, method: &str, target: &str, path: &str, headers: &[(String, String)], body: &[u8], head_only: bool) -> std::io::Result<()> {
    if method == "POST" {
        match path {
            "/api/version/install" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let j = crate::self_update::start_install(&ctx.runtime_dir, &dd, &b, is_headless());
                return write_json_ns(stream, 200, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/access/set" => return handle_access_set(stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/access/serve" => return handle_access_serve(stream, ctx, &headers, &body, head_only),
            "/api/dsh-xiaoman-cover/learn" => return handle_learn(stream, ctx, &headers, &body, head_only),
            "/api/dsh-xiaoman-cover/rerun" => return handle_rerun(stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/cancel" => return handle_cancel(stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/job-remove" => return handle_job_remove(stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/player" => return handle_player(stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/cache-clear" => return handle_cache_clear(stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/cache-tidy" => return handle_cache_tidy(stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/edit-phrase" => return handle_edit_phrase(stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/edit-save" => return handle_edit_save(stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/edit-auto" => return handle_edit_auto(stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/two-track" => return handle_two_track(stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/dataset-start" => {
                let b = json_body(&body);
                return match crate::dataset_svc::handle_start(&b) {
                    Ok(j) => write_json_ns(stream, 200, "OK", &j, head_only),
                    Err(e) => write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
                };
            }
            "/api/dsh-xiaoman-cover/dataset-stop" => return write_json_ns(stream, 200, "OK", &crate::dataset_svc::handle_stop(), head_only),
            "/api/dsh-xiaoman-cover/train-start" => {
                let b = json_body(&body);
                return match crate::training_svc::handle_start(&b) {
                    Ok(j) => write_json_ns(stream, 200, "OK", &j, head_only),
                    Err(e) => write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
                };
            }
            "/api/dsh-xiaoman-cover/train-stop" => return write_json_ns(stream, 200, "OK", &crate::training_svc::handle_stop(), head_only),
            "/api/dsh-xiaoman-cover/voice-profile" => return handle_voice_profile(stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/voice-range" => return handle_voice_range(stream, ctx, &body, head_only),
            "/api/dsh-xiaoman-cover/voice-sync" => {
                let dd = data_dir(ctx);
                let (st, j) = crate::voices_svc::voice_sync(&ctx.runtime_dir, &dd);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-check" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::voice_check(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-import" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::voice_import(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-use" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::voice_use(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-remove" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::voice_remove(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-rename" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::voice_rename(&dd, &b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/svc-model" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::voices_svc::svc_model(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/voice-download" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::setup_svc::handle_voice_download(&ctx.runtime_dir, &dd, &b);
                let reason = if st == 400 { "Bad Request" } else { "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/pretrain-download" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::setup_svc::handle_pretrain_download(&ctx.runtime_dir, &dd, &b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            // 2026-12-22 Batch 9c：保存设置（含 recipe 校验 / 音高提取器准备）与首次引导标记 tour 由 Rust 直答；
            // separatorEngine 切到 uvr6 的分支仍整条代理 Node（Rust 未迁 UVR6 运行时）。
            "/api/dsh-xiaoman-cover/settings" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::settings_svc::handle_settings_post(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/tour" => {
                let dd = data_dir(ctx);
                let (st, j) = crate::settings_svc::handle_tour(&ctx.runtime_dir, &dd);
                let reason = if st == 500 { "Internal Server Error" } else { "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 9b：选配方（内置/自定义校验）由 Rust 直答并落盘 settings.json
            "/api/dsh-xiaoman-cover/recipe" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::recipe_svc::handle_recipe_post(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 10f：搜索（B 站搜索 / B 站视频链接解析 / YouTube yt-dlp 搜索）由 Rust 直答
            "/api/dsh-xiaoman-cover/search" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::search_svc::handle_search(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 502 => "Bad Gateway", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 10d：后台补歌词（plan → prepare.py --lyrics-only，pythonw 后台进程）
            "/api/dsh-xiaoman-cover/lyrics-fill" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::lyrics_fill::handle_lyrics_fill(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 10c：在线歌词匹配（QQ 音乐优先、网易云兜底；lyrics-match 写回 song.json）
            "/api/dsh-xiaoman-cover/local-lyrics" => {
                let b = json_body(&body);
                let (st, j) = crate::lyrics_svc::handle_local_lyrics(&b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/lyrics-match" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::lyrics_svc::handle_lyrics_match(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 10b：本地音频导入成品库（song-import）与扫描本地音频（local-scan）
            "/api/dsh-xiaoman-cover/song-import" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::library_svc::handle_song_import(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/local-scan" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::library_svc::handle_local_scan(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 10a：曲库成品目录删除 / 瘦身（只动 settings.songsDir 下的成品，只读歌库不碰）
            "/api/dsh-xiaoman-cover/song-delete" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::songs_svc::handle_song_delete(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/song-slim" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::songs_svc::handle_song_slim(&ctx.runtime_dir, &dd, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 9a：货架写路径（下载入队 / 从本地目录导入）
            "/api/dsh-xiaoman-cover/model" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::shelf_svc::handle_model(&ctx.runtime_dir, &dd, &b);
                let reason = if st == 404 { "Not Found" } else { "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/import" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::shelf_svc::handle_import(&ctx.runtime_dir, &dd, &b);
                let reason = if st == 400 { "Bad Request" } else { "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            // 2026-12-22 Batch 8k：一键准备（Setup 主控）改由 Rust 直答；uvr6 配方仍回退代理 Node（Rust 未迁 UVR6）
            "/api/dsh-xiaoman-cover/prepare" => {
                let dd = data_dir(ctx);
                crate::setup_run::start_prepare(&ctx.runtime_dir, &dd);
                return write_json_ns(stream, 200, "OK", &json!({"ok": true, "started": true}), head_only);
            }
            // 2026-12-26：打开详细说明书（桌面版带 bundle-runtime/docs/manual.html；DSH 插件模式回退到插件 docs 里的说明书 html）
            "/api/dsh-xiaoman-cover/open-manual" => {
                let (st, j) = handle_open_manual(&ctx.runtime_dir);
                let reason = match st { 404 => "Not Found", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            // 2026-12-27：用系统默认浏览器打开外链（Linux 壳 WebKitGTK 不会自己开 `<a target="_blank">`）
            "/api/open-url" => {
                let b = json_body(&body);
                let (st, j) = handle_open_url(&b);
                let reason = if st == 400 { "Bad Request" } else { "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            "/api/dsh-xiaoman-cover/reveal" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = handle_reveal(&dd, &b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/open-dir" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = handle_open_dir(&dd, &b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            "/api/dsh-xiaoman-cover/open-song-dir" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = handle_open_song_dir(&dd, &b);
                return write_json_ns(stream, st, "OK", &j, head_only);
            }
            // 2027-01-01：作品卡导出——后端直接写到 <dataDir>/exports/（不走浏览器下载）
            "/api/dsh-xiaoman-cover/export" => {
                let dd = data_dir(ctx);
                let b = json_body(&body);
                let (st, j) = crate::export_svc::handle_export(&dd, &ctx.runtime_dir, &b);
                let reason = match st { 400 => "Bad Request", 404 => "Not Found", 500 => "Internal Server Error", _ => "OK" };
                return write_json_ns(stream, st, reason, &j, head_only);
            }
            _ => {}
        }
    }

    // 2026-12-22 Phase 3 Batch 2：只读数据路由由 Rust 直接读文件（Node 对照语义）；
    // 其余 /api/dsh-xiaoman-cover/* 仍代理给 Node 插件宿主。
    if method == "POST" && path == "/api/dsh-xiaoman-cover/telemetry" {
        return handle_telemetry_post(stream, ctx, &body, head_only);
    }
    if method == "GET" {
        match path {
            "/api/version/install-status" => {
                return write_json_ns(stream, 200, "OK", &crate::self_update::status_json(), head_only);
            }
            "/api/dsh-xiaoman-cover/status" => return handle_status(stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/library" => return handle_library(stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/song" => return handle_song(stream, ctx, &target, head_only),
            "/api/dsh-xiaoman-cover/audio" => return handle_audio(stream, ctx, &target, &headers),
            "/api/dsh-xiaoman-cover/cache" => return handle_cache(stream, ctx, head_only),
            // 2026-12-22 Batch 3（修音只读数据）：GET edit / edit-audio（stem/phrase 由 Rust 直答；accomp / raw 缺失时的 measuring / 其余写操作仍代理 Node worker）
            "/api/dsh-xiaoman-cover/edit" => return handle_edit(stream, ctx, &target, &headers, head_only),
            "/api/dsh-xiaoman-cover/edit-audio" => return handle_edit_audio(stream, ctx, &target, &headers, head_only),
            // 2026-12-22 Batch 6b：修音频谱（edit_worker.py spec）+ 写路径；warming/measuring 也在 Rust 起 worker
            "/api/dsh-xiaoman-cover/edit-spec" => return handle_edit_spec(stream, ctx, &target, head_only),
            "/api/dsh-xiaoman-cover/two-track-status" => return handle_two_track_status(stream, ctx, &target, head_only),
            "/api/dsh-xiaoman-cover/dataset" => return write_json_ns(stream, 200, "OK", &crate::dataset_svc::handle_get(), head_only),
            "/api/dsh-xiaoman-cover/train" => return write_json_ns(stream, 200, "OK", &crate::training_svc::handle_get(), head_only),
            // 2026-12-22 Batch 4a（只读小路由）：asset 静态资源 / telemetry 读取（POST 写+上报仍代理 Node）
            "/api/dsh-xiaoman-cover/asset" => return handle_asset(stream, ctx, &target, head_only),
            "/api/dsh-xiaoman-cover/telemetry" => return handle_telemetry(stream, ctx, head_only),
            // 2026-12-22 Batch 4b（只读状态）：训练底模准备状态（只查文件大小，同 setup/installers.ts pretrainStateFor）
            "/api/dsh-xiaoman-cover/pretrain" => return handle_pretrain(stream, ctx, head_only),
            // 2026-12-22 Batch 5a（只读环境/货架/配方/声音状态）：GET settings / studio 由 Rust 直答；Batch 8 起无回退
            "/api/dsh-xiaoman-cover/settings" => return handle_studio_get(stream, ctx, true, head_only),
            "/api/dsh-xiaoman-cover/studio" => return handle_studio_get(stream, ctx, false, head_only),
            // 2026-12-22 Batch 4b-2：版本检查（npm 镜像/官方 + CHANGELOG 四源，curl 子进程，6h 缓存）由 Rust 直答
            "/api/dsh-xiaoman-cover/update" => return handle_update(stream, ctx, &target, head_only),
            // 2026-12-22 Batch 10a：本地音频流式播放（单段 Range）/ 目录浏览 / B站封面图代理
            "/api/dsh-xiaoman-cover/local-audio" => return crate::songs_svc::handle_local_audio(stream, &target, &headers),
            "/api/dsh-xiaoman-cover/browse" => {
                let dd = data_dir(ctx);
                return crate::songs_svc::handle_browse(stream, &ctx.runtime_dir, &dd, &target, head_only);
            }
            "/api/dsh-xiaoman-cover/img" => return crate::songs_svc::handle_img(stream, &target, head_only),
            // 2026-12-22 Batch 10e：封面（B站封面缓存/在线搜专辑封面/生成标题图/默认封面兜底）改由 Rust 直答
            "/api/dsh-xiaoman-cover/cover" => {
                let dd = data_dir(ctx);
                return crate::covers_svc::handle_cover(stream, &ctx.runtime_dir, &dd, &target, head_only);
            }
            // 2026-12-22 Batch 5b-7：学歌进度（Rust Learner 单例）
            "/api/dsh-xiaoman-cover/jobs" => return handle_jobs(stream, ctx, &target, head_only),
            // 2026-12-24：接入审核与调用记录（只读 + 桌面界面的凭据）
            "/api/dsh-xiaoman-cover/access" => return handle_access(stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/access/ui" => return handle_access_ui(stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/access/log" => return handle_access_log(stream, ctx, head_only),
            "/api/dsh-xiaoman-cover/voice-profile" => return handle_voice_profile(stream, ctx, head_only),
            _ => {}
        }
    }
    if method == "GET" && path == "/api/events" {
        return handle_events(stream, ctx, head_only);
    }

    // 2026-12-22 Batch 5b-8：shell.mjs 对外 API 收尾（health/songs/sing/job/file）由 Rust 直答；/api/sing 用 Rust Learner 入队。
    if method == "POST" && path == "/api/sing" {
        return handle_sing(stream, ctx, &body, head_only);
    }
    if method == "GET" {
        if path == "/api/health" {
            return handle_health(stream, ctx, head_only);
        }
        // 2026-12-25（0.4.5）：桌面版「检查更新」恢复——读本地版本 + 四路更新源查最新正式版（Rust version.rs，同旧 Node 壳 /api/version）
        if path == "/api/version" {
            let force = query_param(&target, "force").map(|v| v == "1").unwrap_or(false);
            let v = crate::version::app_update_response(&ctx.runtime_dir, force);
            return write_json(stream, 200, "OK", &v, head_only);
        }
        if path == "/api/songs" {
            return write_json(stream, 200, "OK", &json!({"ok": true, "songs": library_briefs(ctx)}), head_only);
        }
        if let Some(rest) = path.strip_prefix("/api/job/") {
            return handle_job_status(stream, rest, head_only);
        }
        if let Some(rest) = path.strip_prefix("/api/file/") {
            return handle_file_delivery(stream, ctx, rest, head_only);
        }
        if let Some(rest) = path.strip_prefix("/files/") {
            let id = rest.strip_suffix(".mp3").unwrap_or(rest);
            return handle_file_delivery(stream, ctx, id, head_only);
        }
    }

    match path {
        "/api/alive" => {
            // 2026-12-23 Batch 45：带 dataDir/port/pid —— 桌面端与 DSH 插件凭它区分「是不是同一个数据目录的服务」，
            // 不再只看 HTTP 200 就复用（之前 DSH 先开真实库服务 → fresh-2 桌面静默连到真实库）。
            let dd = data_dir(ctx);
            write_json(stream, 200, "OK", &json!({"ok": true, "service": "xiaoman-sing", "alive": true,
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
                            return write_json(stream, 403, "Forbidden", &json!({"ok": false, "error": "停止服务需要宿主令牌"}), head_only);
                        }
                    }
                }
                // 无窗口模式下没有托盘可点：允许 /api/quit 退出本进程。
                // 不在这里同步 close 常驻修音 worker（它的互斥锁可能正被一次 warm/试听持有，会卡住退出）；
                // 直接退出进程后，python 子进程的 stdin 管道断开即读到 EOF 自行退出，桥子进程有 parentPid 看门狗。
                let r = write_json(stream, 200, "OK", &json!({"ok": true, "quitting": true}), head_only);
                crate::log("[rust-shell] headless quit via /api/quit");
                if let Some(s) = crate::learner_svc::global() { s.fail_running_on_exit("服务被停止（/api/quit），任务中断，请重新发起"); }
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(250));
                    std::process::exit(0);
                });
                return r;
            }
            write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "Windows 请在托盘里退出"}), head_only)
        }
        "/api/xm-clipboard" => handle_clipboard(stream, &method, &body, head_only),
        _ => {
            if path == "/" || path.starts_with("/ui/") {
                if let Some((data, mime)) = find_static(&ctx.runtime_dir.join("ui"), &path) {
                    return write_raw(stream, 200, "OK", &[("Content-Type".to_string(), mime.to_string())], &data, head_only);
                }
                return write_raw(stream, 404, "Not Found", &[("Content-Type".to_string(), "text/plain; charset=utf-8".to_string())], b"not found", head_only);
            }
            // Batch 8：无 Node 宿主可代理——未匹配的路径（旧桌面壳的 /api/version* 等）一律 404 JSON
            write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "not found"}), head_only)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FIXED_ROUTES, GET_ROUTES, LEGACY_ROUTES, POST_ROUTES};

    fn dupes(xs: &[&'static str]) -> Vec<&'static str> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for x in xs {
            if !seen.insert(*x) {
                out.push(*x);
            }
        }
        out
    }

    #[test]
    fn route_tables_have_no_duplicates() {
        assert!(dupes(POST_ROUTES).is_empty(), "duplicate POST routes: {:?}", dupes(POST_ROUTES));
        assert!(dupes(GET_ROUTES).is_empty(), "duplicate GET routes: {:?}", dupes(GET_ROUTES));
        assert!(dupes(LEGACY_ROUTES).is_empty(), "duplicate LEGACY routes: {:?}", dupes(LEGACY_ROUTES));
        assert!(dupes(FIXED_ROUTES).is_empty(), "duplicate FIXED routes: {:?}", dupes(FIXED_ROUTES));
    }

    #[test]
    fn route_tables_are_api_paths() {
        for p in POST_ROUTES.iter().chain(GET_ROUTES.iter()).chain(LEGACY_ROUTES.iter()) {
            assert!(p.starts_with("/api/"), "not an /api/ path: {}", p);
            assert!(!p.contains('?') && !p.contains(' '), "route must be a bare path: {}", p);
        }
    }

    /// 防漂移：表里的每条路径在 routes.rs 的 match 里必须有 arm（直接扫嵌在二进制里的源码）。
    #[test]
    fn every_listed_route_has_a_match_arm() {
        let src = include_str!("routes.rs");
        for p in POST_ROUTES.iter().chain(GET_ROUTES.iter()).chain(LEGACY_ROUTES.iter()) {
            let arm = format!("\"{}\" =>", p);
            let alt = format!("\"{}\" |", p);
            assert!(src.contains(&arm) || src.contains(&alt), "listed route has no match arm: {}", p);
        }
    }

    #[test]
    fn fixed_routes_appear_in_dispatch_source() {
        let src = include_str!("routes.rs");
        for p in FIXED_ROUTES {
            assert!(src.contains(&format!("path == \"{}\"", p)) || src.contains(&format!("\"{}\"", p)), "fixed route missing: {}", p);
        }
    }
}
