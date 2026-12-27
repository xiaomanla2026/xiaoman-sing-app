//! 2026-12-27 · 06 壳模块拆分（Step 3）：`shell_http.rs` 的 handler 按域拆到这里。
//!
//! 从 `shell_http.rs` 原样搬出（纯移动 + 可见性）；URL / 状态码 / 响应体 / 逻辑一律不变。
//! 由 `crate::http::handlers::*` 重导出（routes.rs 用）；门面仍在 `shell_http.rs`。

#![allow(unused_imports)]
//! 设置与遥测：asset/telemetry/pretrain/studio/update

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


// ====================== 2026-12-22 Phase 3 · Batch 4a：只读小路由（asset / telemetry GET） ======================
// Batch 4「学歌编排」本身依赖 studio.check/plan（环境与配方）、bili/youtube 下载、换声桥与 learner 内存状态，
// 不能单独切；先把不依赖这些的只读小路由迁过来。详见 docs/2026-12-22-Phase3-Batch4-学歌编排依赖分析.md。

/// GET /api/dsh-xiaoman-cover/asset?name= ：插件 assets 目录里的静态资源（同 index.ts ASSET_TYPES / 校验 / 缓存头）
pub(crate) fn handle_asset(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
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
pub(crate) fn handle_telemetry(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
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

pub(crate) fn iso_now() -> String {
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

pub(crate) fn telemetry_read(dd: &Path) -> serde_json::Value {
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

pub(crate) fn telemetry_write(dd: &Path, asked: bool, enabled: bool, sent_at: Option<&str>) -> bool {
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
pub(crate) static TELEMETRY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn report_install_once(dd: &Path) -> serde_json::Value {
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

pub(crate) fn handle_telemetry_post(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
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

pub(crate) const DEFAULT_PRETRAIN_MODEL: &str = "ddsp6.3_6x512_10x2048";

pub(crate) fn handle_pretrain(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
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

pub(crate) fn handle_studio_get(stream: &mut TcpStream, ctx: &Ctx, is_settings: bool, head_only: bool) -> std::io::Result<()> {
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

pub(crate) fn handle_update(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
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
