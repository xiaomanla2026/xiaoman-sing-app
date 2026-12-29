//! 2026-12-30 · 0.4.8：`xiaoman-rust-shell.exe --mcp` —— 内置的 MCP（stdio JSON-RPC）服务。
//!
//! - 不开窗口、不占端口：在 Tauri 初始化前拦截（同 `--svc-bridge` / `--headless`）。
//! - 工具与 DSH 主插件的 12 个 `music_*` 一一对应，直接转发给正在运行的后端（17890；被别的实例占了就按
//!   现有规则找 17900–17920 里同一个数据目录的那个）。
//! - 开关：「更多 → 其他工具 → AI 访问」页写 settings.json 的 `aiAccess`（默认关）；关着时只答应握手/列工具，
//!   执行工具一律拒绝。
//! - 修音的工具（music_pitch / music_pitch_edit / music_pitch_undo）用的音高算法移植自插件的
//!   `src/pitch.ts` + `src/pitchdesk.ts`，结果文字与 DSH 插件一致。

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const API: &str = "/api/dsh-xiaoman-cover";
const PORT: u16 = 17890;
const ALT_START: u16 = 17900;
const ALT_END: u16 = 17920;

// ───────────────────────────── 入口：stdio JSON-RPC ─────────────────────────────

pub fn run_mcp_cli(runtime_dir: PathBuf) {
    let ctx = Ctx { rt: runtime_dir };
    let stdin = std::io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => handle_message(&ctx, &req),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {}", e)}})),
        };
        if let Some(r) = resp {
            if writeln!(out, "{}", r).is_err() || out.flush().is_err() {
                break;
            }
        }
    }
}

struct Ctx {
    rt: PathBuf,
}

fn handle_message(ctx: &Ctx, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
    if method.is_empty() {
        return None;
    }
    if method.starts_with("notifications/") {
        return None;
    }
    let id = id?;
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => Ok(initialize_result(ctx, &params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tool_defs()})),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = match params.get("arguments") {
                Some(a) if a.is_object() => a.clone(),
                _ => json!({}),
            };
            Ok(call_tool_mcp(ctx, name, &args))
        }
        _ => Err((-32601, format!("Method not found: {}", method))),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((code, msg)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": msg}}),
    })
}

fn server_version(rt: &Path) -> String {
    std::fs::read_to_string(rt.join("plugin").join("package.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(|s| s.to_string()))
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

fn initialize_result(ctx: &Ctx, params: &Value) -> Value {
    let pv = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("2024-11-05");
    let enabled = enable_state(ctx).unwrap_or(false);
    let instructions = if enabled {
        "小满的歌（唱歌/学歌/修音）的 MCP 接口。工具与 DSH 主插件的 music_* 一一对应；调用前「小满的歌」软件（或 DSH 唱歌插件）要在运行。"
    } else {
        "AI 访问开关现在是关的：请到「小满的歌」→ 更多 → 其他工具 →「AI 访问」里打开开关，工具才能执行。"
    };
    json!({
        "protocolVersion": pv,
        "capabilities": {"tools": {}},
        "serverInfo": {"name": "xiaoman-sing", "version": server_version(&ctx.rt)},
        "instructions": instructions
    })
}

fn tool_err(text: &str) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": true})
}

fn call_tool_mcp(ctx: &Ctx, name: &str, args: &Value) -> Value {
    let Some(be) = find_backend(ctx) else {
        return tool_err("小满的歌服务没在运行：请先打开「小满的歌」软件（或 DSH 唱歌插件），再试。");
    };
    if !ai_access_enabled(ctx, &be) {
        return tool_err("AI 访问没开：请到「小满的歌」→ 更多 → 其他工具 →「AI 访问」里打开开关，再试。");
    }
    let r: Result<String, String> = match name {
        "music_status" => tool_status(&be),
        "music_prepare" => tool_prepare(&be),
        "music_import_voice" => tool_import_voice(&be, args),
        "music_train" => tool_train(&be, args),
        "music_train_status" => tool_train_status(&be),
        "music_search" => tool_search(&be, args),
        "music_learn" => tool_learn(&be, args),
        "music_play" => tool_play(&be, args),
        "music_control" => tool_control(&be, args),
        "music_pitch" => tool_pitch(&be, args),
        "music_pitch_edit" => tool_pitch_edit(&be, args),
        "music_pitch_undo" => tool_pitch_undo(&be, args),
        _ => Err(format!("不认识的工具：{}", name)),
    };
    match r {
        Ok(text) => json!({"content": [{"type": "text", "text": text}], "isError": false}),
        Err(text) => json!({"content": [{"type": "text", "text": text}], "isError": true}),
    }
}

// ───────────────────────────── 后端发现 / 开关 / HTTP ─────────────────────────────

struct Backend {
    port: u16,
    data_dir: String,
}

fn probe_alive(port: u16) -> Option<Backend> {
    let v = http_request(port, "GET", "/api/alive", None, Duration::from_millis(800)).ok()?;
    if v.get("ok").and_then(|x| x.as_bool()) != Some(true) {
        return None;
    }
    if v.get("service").and_then(|x| x.as_str()) != Some("xiaoman-sing") {
        return None;
    }
    Some(Backend {
        port,
        data_dir: v.get("dataDir").and_then(|x| x.as_str()).unwrap_or("").to_string(),
    })
}

/// 找正在跑的小满的歌服务：优先「同一个数据目录」，否则第一个 xiaoman-sing 服务。
fn find_backend(ctx: &Ctx) -> Option<Backend> {
    let want = crate::shell_http::data_dir_for_runtime(&ctx.rt);
    let mut first: Option<Backend> = None;
    // 2026-12-30：Windows 上连没人监听的 127.0.0.1 端口每个要等满 connect_timeout（实测 0.8s），
    // 顺序扫 22 个端口一次要 17 秒、一次握手要扫两遍（34 秒）。先试 17890（正常情况就在这），
    // 其余备用端口并行探测，连接超时缩到 300ms——没开软件时握手/调用也能秒回。
    if let Some(b) = probe_alive(PORT) {
        if !b.data_dir.is_empty() && crate::same_dir(&b.data_dir, &want) {
            return Some(b);
        }
        first = Some(b);
    }
    let sibs: Vec<(u16, Option<Backend>)> = std::thread::scope(|scope| {
        let hs: Vec<_> = (ALT_START..=ALT_END)
            .map(|p| scope.spawn(move || (p, probe_alive(p))))
            .collect();
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    for (p, got) in sibs {
        let _ = p;
        if let Some(b) = got {
            if !b.data_dir.is_empty() && crate::same_dir(&b.data_dir, &want) {
                return Some(b);
            }
            if first.is_none() {
                first = Some(b);
            }
        }
    }
    first
}

fn settings_ai_access(dir: &Path) -> bool {
    let txt = match std::fs::read_to_string(dir.join("settings.json")) {
        Ok(t) => t,
        Err(_) => return false,
    };
    let v: Value = match serde_json::from_str(txt.trim_start_matches('\u{feff}')) {
        Ok(v) => v,
        Err(_) => return false,
    };
    v.get("aiAccess").and_then(|x| x.as_bool()) == Some(true)
}

fn backend_data_dir(ctx: &Ctx, be: &Backend) -> PathBuf {
    if !be.data_dir.trim().is_empty() {
        PathBuf::from(be.data_dir.trim())
    } else {
        crate::shell_http::data_dir_for_runtime(&ctx.rt)
    }
}

fn ai_access_enabled(ctx: &Ctx, be: &Backend) -> bool {
    settings_ai_access(&backend_data_dir(ctx, be))
}

/// 握手/列表时也想知道开关状态（没有后端 → 读本机默认数据目录）。
fn enable_state(ctx: &Ctx) -> Option<bool> {
    if let Some(be) = find_backend(ctx) {
        return Some(ai_access_enabled(ctx, &be));
    }
    Some(settings_ai_access(&crate::shell_http::data_dir_for_runtime(&ctx.rt)))
}

fn http_request(port: u16, method: &str, path: &str, body: Option<&Value>, timeout: Duration) -> Result<Value, String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(300))
        .map_err(|e| format!("连不上小满的歌服务（127.0.0.1:{}）：{}", port, e))?;
    let _ = s.set_read_timeout(Some(timeout));
    let _ = s.set_write_timeout(Some(Duration::from_secs(30)));
    let body_s = body.map(|b| b.to_string());
    let mut req = format!(
        "{} {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAccept: application/json\r\nConnection: close\r\n",
        method, path, port
    );
    if let Some(b) = &body_s {
        req.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n\r\n", b.len()));
        req.push_str(b);
    } else {
        req.push_str("\r\n");
    }
    s.write_all(req.as_bytes()).map_err(|e| format!("请求小满的歌服务失败：{}", e))?;
    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 16384];
    loop {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > 128 * 1024 * 1024 {
                    break;
                }
            }
            Err(e) => {
                if e.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                if !raw.is_empty() {
                    break;
                }
                return Err(format!("小满的歌服务没有响应：{}", e));
            }
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let (head, body_text) = text.split_once("\r\n\r\n").ok_or_else(|| "小满的歌服务返回了坏响应".to_string())?;
    let status: u16 = head.split_whitespace().nth(1).and_then(|x| x.parse().ok()).unwrap_or(0);
    let val: Value = serde_json::from_str(body_text.trim()).map_err(|_| {
        format!("小满的歌服务返回了非 JSON（HTTP {}）：{}", status, body_text.chars().take(160).collect::<String>())
    })?;
    if !(200..300).contains(&status) {
        let msg = val
            .get("error")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("HTTP {}", status));
        return Err(msg);
    }
    Ok(val)
}

fn svc(be: &Backend, method: &str, path: &str, body: Option<&Value>, timeout: Duration) -> Result<Value, String> {
    let full = format!("{}{}", API, path);
    http_request(be.port, method, &full, body, timeout)
}

fn get(be: &Backend, path: &str) -> Result<Value, String> {
    svc(be, "GET", path, None, Duration::from_secs(90))
}

fn post(be: &Backend, path: &str, body: &Value) -> Result<Value, String> {
    svc(be, "POST", path, Some(body), Duration::from_secs(300))
}

// ───────────────────────────── 小工具 ─────────────────────────────

fn strv(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn arr(v: &Value, k: &str) -> Vec<Value> {
    v.get(k).and_then(|x| x.as_array()).cloned().unwrap_or_default()
}

fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

fn nstr(x: f64) -> String {
    if x.is_finite() && x.fract() == 0.0 {
        format!("{}", x as i64)
    } else {
        format!("{}", x)
    }
}

fn jnum(x: f64) -> Value {
    if x.is_finite() && x.fract() == 0.0 {
        json!(x as i64)
    } else {
        json!(x)
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|x| x != 0.0).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

fn num_arg(args: &Value, key: &str) -> Option<f64> {
    match args.get(key) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()),
        Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
        Some(Value::Null) => Some(0.0),
        _ => None,
    }
}

fn gb(b: f64) -> String {
    if b >= 1e9 {
        format!("{} GB", fmt1(b / 1e9))
    } else {
        format!("{} MB", js_round(b / 1e6).max(1.0) as i64)
    }
}

/// 同 JS `Number.toFixed(1)`：按 f64 的精确十进制值四舍五入到 1 位小数（恰好 0.05 的平局进位，不按 Rust 的银行家舍入）。
fn fmt1(x: f64) -> String {
    if !x.is_finite() || x < 0.0 {
        return format!("{:.1}", x);
    }
    let s = format!("{:.17}", x);
    let (int_part, frac) = match s.split_once('.') {
        Some((a, b)) => (a, b),
        None => (s.as_str(), ""),
    };
    let bytes: Vec<char> = frac.chars().collect();
    let d1 = bytes.first().and_then(|c| c.to_digit(10)).unwrap_or(0);
    let d2 = bytes.get(1).and_then(|c| c.to_digit(10)).unwrap_or(0);
    let mut int_v: u64 = int_part.parse().unwrap_or(0);
    let mut first = d1;
    if d2 >= 5 {
        if first == 9 {
            int_v += 1;
            first = 0;
        } else {
            first += 1;
        }
    }
    format!("{}.{}", int_v, first)
}

fn clock(s: f64) -> String {
    let m = (s / 60.0).floor() as i64;
    let r = (s % 60.0).floor() as i64;
    format!("{}:{:02}", m, r)
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

// ───────────────────────────── 工具执行 ─────────────────────────────

fn tool_status(be: &Backend) -> Result<String, String> {
    let s = get(be, "/studio")?;
    let lib = get(be, "/library")?;
    let jb = get(be, "/jobs")?;
    let songs = arr(&lib, "songs");
    let jobs = arr(&jb, "jobs");
    let running = jobs.iter().find(|j| strv(j, "state") == "running" && strv(j, "kind") != "resing");
    let resing_running = jobs.iter().find(|j| strv(j, "state") == "running" && strv(j, "kind") == "resing");
    let queued: Vec<&Value> = jobs.iter().filter(|j| strv(j, "state") == "queued").collect();
    let ended_all: Vec<&Value> = jobs
        .iter()
        .filter(|j| {
            let st = strv(j, "state");
            (st == "done" || st == "failed") && strv(j, "kind") != "resing" && !truthy(j.get("rerun"))
        })
        .collect();
    let ended: Vec<&Value> = ended_all[ended_all.len().saturating_sub(3)..].to_vec();
    let needs = arr(&s, "needs");
    let mut lines: Vec<String> = Vec::new();
    let ready = s.get("ready").and_then(|v| v.as_bool()).unwrap_or(false);
    if strv(&s, "mode") == "manual" {
        lines.push("学歌：用的是用户自己配的环境（手动模式）。".into());
    } else if ready {
        lines.push("学歌：准备好了，可以学。".into());
    } else {
        let parts: Vec<String> = needs
            .iter()
            .map(|n| {
                let nm = strv(n, "name");
                let bytes = n.get("bytes").and_then(|v| v.as_f64()).unwrap_or(0.0);
                if bytes > 0.0 {
                    format!("{}（{}）", nm, gb(bytes))
                } else {
                    nm
                }
            })
            .collect();
        lines.push(format!("学歌：还没准备好，缺 {}。", parts.join("、")));
    }
    if truthy(s.get("preparing")) {
        let steps = arr(s.get("env").unwrap_or(&Value::Null), "steps");
        let items: Vec<String> = steps
            .iter()
            .filter(|x| strv(x, "state") != "pending")
            .map(|x| {
                let st = strv(x, "state");
                let tail = if st == "done" {
                    "✓".to_string()
                } else if st == "running" {
                    "进行中".to_string()
                } else if st == "failed" {
                    format!("失败：{}", strv(x, "detail"))
                } else {
                    String::new()
                };
                format!("{} {}", strv(x, "name"), tail)
            })
            .collect();
        lines.push(format!("正在一键准备：{}", items.join("；")));
    }
    let perr = strv(&s, "prepareError");
    if !perr.is_empty() {
        lines.push(format!("上次准备失败：{}", perr));
    }
    if let Some(gpu) = s.get("env").and_then(|e| e.get("gpu")).filter(|g| !g.is_null()) {
        let name = strv(gpu, "name");
        let mem = gpu.get("memoryMB").and_then(|v| v.as_f64()).unwrap_or(0.0);
        lines.push(format!("显卡：{}，{} GB", name, js_round(mem / 1024.0) as i64));
    }
    let voices = arr(&s, "voices");
    let cur_voice = s.get("voice").and_then(|v| v.as_str()).unwrap_or("");
    let vtxt = if voices.is_empty() {
        "还没有（要一个声音模型 .pt，用 music_import_voice 导入）".to_string()
    } else {
        voices
            .iter()
            .map(|v| {
                let name = strv(v, "name");
                if !cur_voice.is_empty() && strv(v, "id") == cur_voice {
                    format!("{}（在用）", name)
                } else {
                    name
                }
            })
            .collect::<Vec<_>>()
            .join("、")
    };
    lines.push(format!("她的声音：{}", vtxt));
    lines.push(format!(
        "配方：{}",
        s.get("recipe").and_then(|r| r.get("name")).and_then(|v| v.as_str()).unwrap_or("")
    ));
    lines.push(format!("歌库：{} 首", songs.len()));
    if let Some(j) = running {
        let prog = j.get("progress").and_then(|v| v.as_f64()).unwrap_or(0.0);
        lines.push(format!(
            "正在学《{}》：{} {}%",
            strv(j, "title"),
            strv(j, "label"),
            js_round(prog * 100.0) as i64
        ));
    }
    if let Some(j) = resing_running {
        let prog = j.get("progress").and_then(|v| v.as_f64()).unwrap_or(0.0);
        lines.push(format!("正在重唱《{}》{}%", strv(j, "title"), js_round(prog * 100.0) as i64));
    }
    if !queued.is_empty() {
        lines.push(format!(
            "排队：{}",
            queued.iter().map(|j| format!("《{}》", strv(j, "title"))).collect::<Vec<_>>().join("、")
        ));
    }
    if !ended.is_empty() {
        let parts: Vec<String> = ended
            .iter()
            .map(|j| {
                let title = strv(j, "title");
                if strv(j, "state") == "done" {
                    format!("《{}》学会了", title)
                } else {
                    let reason = j
                        .get("reason")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("原因不明");
                    format!("《{}》没学成（{}）", title, reason)
                }
            })
            .collect();
        lines.push(format!("最近学的：{}", parts.join("；")));
    }
    Ok(lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"))
}

fn tool_prepare(be: &Backend) -> Result<String, String> {
    let s = get(be, "/studio")?;
    let needs = arr(&s, "needs");
    if needs.is_empty() {
        return Ok("已经准备好了，不用再装。".into());
    }
    let work: Vec<&Value> = needs.iter().filter(|n| strv(n, "kind") != "voice").collect();
    if !work.is_empty() {
        let _ = svc(be, "POST", "/prepare", Some(&json!({})), Duration::from_secs(60));
    }
    let voice = needs.iter().find(|n| strv(n, "kind") == "voice");
    let mut out: Vec<String> = Vec::new();
    if !work.is_empty() {
        let parts: Vec<String> = work
            .iter()
            .map(|n| {
                let nm = strv(n, "name");
                let bytes = n.get("bytes").and_then(|v| v.as_f64()).unwrap_or(0.0);
                if bytes > 0.0 {
                    format!("{}（{}）", nm, gb(bytes))
                } else {
                    nm
                }
            })
            .collect();
        out.push(format!("开始准备：{}。在后台进行，用 music_status 看进度。", parts.join("、")));
    }
    if voice.is_some() {
        out.push("还缺她的声音：需要一个声音模型文件（DDSP-SVC 6.3 训出来的 .pt）。问用户模型文件在哪，用 music_import_voice 导入；或者让用户在唱歌面板的「学歌设置」里把文件拖进去。".into());
    }
    Ok(out.join("\n"))
}

fn tool_import_voice(be: &Backend, args: &Value) -> Result<String, String> {
    let path = strv(args, "path");
    let mut body = serde_json::Map::new();
    body.insert("path".into(), json!(path));
    if truthy(args.get("name")) {
        body.insert("name".into(), json!(strv(args, "name")));
    }
    let r = svc(be, "POST", "/voice-import", Some(&Value::Object(body)), Duration::from_secs(900))?;
    Ok(format!("导入好了（{}）。之后学歌用这个声音。", strv(&r, "id")))
}

fn tool_train(be: &Backend, args: &Value) -> Result<String, String> {
    let mut body = serde_json::Map::new();
    body.insert("datasetDir".into(), json!(strv(args, "datasetDir")));
    if truthy(args.get("name")) {
        body.insert("name".into(), json!(strv(args, "name")));
    }
    if let Some(e) = args.get("epochs").and_then(|v| v.as_f64()) {
        body.insert("epochs".into(), jnum(e));
    }
    let r = post(be, "/train-start", &Value::Object(body))?;
    let job = r.get("job").cloned().unwrap_or_else(|| json!({}));
    Ok(format!(
        "开始训练「{}」（默认 100 轮）：先预处理再训练，都在后台。进度用 music_train_status 看；练好的 model_*.pt 会在 {} 里。",
        strv(&job, "name"),
        strv(&job, "dir")
    ))
}

fn tool_train_status(be: &Backend) -> Result<String, String> {
    let r = get(be, "/train")?;
    let jobs = arr(&r, "jobs");
    if jobs.is_empty() {
        return Ok("还没训过。要训就给 music_train 一个干声目录。".into());
    }
    let tail = &jobs[jobs.len().saturating_sub(3)..];
    let parts: Vec<String> = tail
        .iter()
        .map(|j| {
            let reason = strv(j, "reason");
            let mut s = format!(
                "「{}」{}：{}{}\n目录：{}",
                strv(j, "name"),
                strv(j, "state"),
                strv(j, "label"),
                if reason.is_empty() { String::new() } else { format!("（{}）", reason) },
                strv(j, "dir")
            );
            let tl = arr(j, "tail");
            if !tl.is_empty() {
                let lines: Vec<String> = tl[tl.len().saturating_sub(3)..]
                    .iter()
                    .map(|x| x.as_str().map(|s| s.to_string()).unwrap_or_else(|| x.to_string()))
                    .collect();
                s.push_str(&format!("\n日志：{}", lines.join(" / ")));
            }
            s
        })
        .collect();
    Ok(parts.join("\n\n"))
}

fn find_song(be: &Backend, want: &str) -> Result<Option<Value>, String> {
    let w = want.trim();
    if w.is_empty() {
        return Ok(None);
    }
    let r = get(be, "/library")?;
    let songs = arr(&r, "songs");
    if let Some(s) = songs.iter().find(|s| strv(s, "id") == w) {
        return Ok(Some(s.clone()));
    }
    if let Some(s) = songs.iter().find(|s| strv(s, "title") == w) {
        return Ok(Some(s.clone()));
    }
    if let Some(s) = songs.iter().find(|s| {
        let t = strv(s, "title");
        t.contains(w) || w.contains(&t)
    }) {
        return Ok(Some(s.clone()));
    }
    Ok(None)
}

fn tool_search(be: &Backend, args: &Value) -> Result<String, String> {
    let q = strv(args, "query").trim().to_string();
    let lib = get(be, "/library")?;
    let songs = arr(&lib, "songs");
    let first = q.to_lowercase().split_whitespace().next().unwrap_or("").to_string();
    let mine: Vec<Value> = songs
        .iter()
        .filter(|s| format!("{} {}", strv(s, "title"), strv(s, "artist")).to_lowercase().contains(&first))
        .take(5)
        .cloned()
        .collect();
    let mut hits: Vec<Value> = Vec::new();
    if !q.is_empty() {
        if let Ok(r) = post(be, "/search", &json!({"q": q})) {
            hits = arr(&r, "hits");
        }
    }
    let line1 = format!(
        "{}；B 站上{}。",
        if mine.is_empty() { "她还不会唱".to_string() } else { format!("她会唱 {} 首", mine.len()) },
        if hits.is_empty() { "没找到".to_string() } else { format!("找到 {} 个", hits.len().min(8)) }
    );
    let mine_txt = if mine.is_empty() {
        "她还不会唱这首。".to_string()
    } else {
        format!(
            "她已经会唱：\n{}",
            mine.iter()
                .map(|s| {
                    let artist = strv(s, "artist");
                    format!(
                        "- 《{}》{}{}（歌库 id：{}）",
                        strv(s, "title"),
                        if artist.is_empty() { "" } else { " " },
                        artist,
                        strv(s, "id")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    let hits_txt = if hits.is_empty() {
        "B 站上没搜到（或者搜索暂时用不了）。".to_string()
    } else {
        format!(
            "B 站上：\n{}",
            hits.iter()
                .take(8)
                .map(|h| {
                    let dur = h.get("durationSec").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let views = h.get("views");
                    let views_txt = if truthy(views) {
                        format!(" · {} 播放", views.and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| views.unwrap().to_string()))
                    } else {
                        String::new()
                    };
                    format!(
                        "- {}  {}  · {} · {}{}  （猜的歌名：{}）",
                        strv(h, "bvid"),
                        strv(h, "title"),
                        strv(h, "up"),
                        clock(dur),
                        views_txt,
                        strv(h, "guess")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    Ok(format!("{}\n\n{}\n\n{}", line1, mine_txt, hits_txt))
}

fn tool_learn(be: &Backend, args: &Value) -> Result<String, String> {
    let local = strv(args, "file").trim().to_string();
    let bv = strv(args, "bvid").trim().to_string();
    let title = strv(args, "title");
    if local.is_empty() && bv.is_empty() {
        return Ok("要么给本地文件路径，要么给 BV 号。".into());
    }
    let relearn = truthy(args.get("relearn"));
    let mut body = serde_json::Map::new();
    body.insert("bvid".into(), json!(if !local.is_empty() { "" } else { &bv }));
    body.insert("title".into(), json!(title));
    body.insert("autoplay".into(), json!(!relearn));
    if !local.is_empty() {
        body.insert("file".into(), json!(local));
    }
    let artist = strv(args, "artist");
    if !artist.is_empty() {
        body.insert("artist".into(), json!(artist));
    }
    if let Some(p) = args.get("page").and_then(|v| v.as_f64()) {
        body.insert("page".into(), jnum(p));
    }
    if relearn {
        body.insert("relearn".into(), json!(true));
    }
    let r = match post(be, "/learn", &Value::Object(body)) {
        Ok(r) => r,
        Err(e) => return Err(format!("{}\n可以先调 music_prepare。", e)),
    };
    let job = r.get("job").cloned().unwrap_or_else(|| json!({}));
    let job_id = strv(&job, "id");
    let job_title = strv(&job, "title");
    let mut busy = false;
    if let Ok(jr) = get(be, "/jobs") {
        busy = arr(&jr, "jobs")
            .iter()
            .any(|j| strv(j, "state") == "running" && strv(j, "id") != job_id);
    }
    if strv(&job, "state") == "queued" && busy {
        Ok(format!("排上了《{}》，前面还有歌在学。在后台学，学会了会自动放，不用等。", job_title))
    } else {
        Ok(format!("开始学《{}》，在后台学，大约 3 分钟，学会了会自动放，不用等。", job_title))
    }
}

fn tool_play(be: &Backend, args: &Value) -> Result<String, String> {
    let want = strv(args, "song").trim().to_string();
    if want.is_empty() {
        return Ok("要放哪首？告诉我歌名或歌库 id。".into());
    }
    let hit = match find_song(be, &want)? {
        Some(h) => h,
        None => return Ok(format!("歌库里没有「{}」。可以先用 music_search 找、music_learn 学。", want)),
    };
    let id = strv(&hit, "id");
    post(be, "/player", &json!({"action": "play", "song": id}))?;
    Ok(format!("在放《{}》。", strv(&hit, "title")))
}

fn tool_control(be: &Backend, args: &Value) -> Result<String, String> {
    let action = strv(args, "action").trim().to_string();
    let allowed = ["pause", "resume", "stop", "next", "prev", "seek", "volume"];
    if !allowed.contains(&action.as_str()) {
        return Ok(format!("不支持这个动作：{}", action));
    }
    if action == "seek" || action == "volume" {
        let v = match num_arg(args, "value") {
            Some(v) if v.is_finite() => v,
            _ => {
                return Ok(if action == "seek" { "跳到第几秒？给个秒数。".into() } else { "音量给 0 到 1 之间。".into() });
            }
        };
        post(be, "/player", &json!({"action": action, "value": v}))?;
    } else {
        post(be, "/player", &json!({"action": action}))?;
    }
    Ok("好的。".into())
}

// ───────────────────────────── 音高（移植自 pitch.ts / pitchdesk.ts） ─────────────────────────────

const FPS: f64 = 100.0;
const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const HOARSE_FROM: f64 = 42.0;
const HOARSE: [f64; 44] = [
    0.68, 0.73, 0.68, 0.74, 0.57, 0.56, 0.39, 0.34, 0.24, 0.19, 0.24, 0.14, 0.16, 0.14, 0.14, 0.17, 0.10, 0.08,
    0.07, 0.08, 0.05, 0.05, 0.05, 0.05, 0.04, 0.04, 0.04, 0.05, 0.03, 0.03, 0.04, 0.03, 0.04, 0.07, 0.06, 0.28,
    0.56, 0.83, 0.97, 0.98, 1.0, 0.99, 1.0, 1.0,
];
const HER_LOW: f64 = 58.0;
const HER_HIGH: f64 = 76.0;

fn midi_of(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

fn hz_of(m: f64) -> f64 {
    440.0 * 2f64.powf((m - 69.0) / 12.0)
}

fn note_name(m: f64) -> String {
    let r = js_round(m);
    let idx = (((r % 12.0) + 12.0) % 12.0) as usize;
    let oct = (r / 12.0).floor() as i64 - 1;
    format!("{}{}", NAMES[idx], oct)
}

fn hoarse_at(m: f64) -> f64 {
    let i = (js_round(m) - HOARSE_FROM).clamp(0.0, (HOARSE.len() - 1) as f64) as usize;
    HOARSE[i]
}

fn pct(x: f64) -> String {
    format!("{}%", js_round(x * 100.0) as i64)
}

fn key_text(k: f64) -> String {
    if k == 0.0 {
        "原调".into()
    } else if k > 0.0 {
        format!("升 {}", nstr(k))
    } else {
        format!("降 {}", nstr(-k))
    }
}

fn clock1(s: f64) -> String {
    let m = (s / 60.0).floor() as i64;
    let r = s % 60.0;
    let t = fmt1(r);
    format!("{}:{:0>4}", m, t)
}

#[derive(Clone)]
struct LyricLine {
    start: f64,
    end: f64,
    text: String,
}

#[derive(Clone)]
struct Section {
    start_sec: f64,
    end_sec: f64,
    kind: String,
}

#[derive(Clone)]
struct Note {
    a: usize,
    b: usize,
    midi: f64,
}

#[derive(Clone)]
enum Mark {
    Cut(usize),
    Join(usize, usize),
}

struct PitchDoc {
    id: String,
    title: String,
    artist: String,
    duration_sec: f64,
    lyrics: Vec<LyricLine>,
    sections: Vec<Section>,
    raw: Vec<f32>,
    plan: Option<Vec<f32>>,
    auto_key: f64,
    key: f64,
    ops: Vec<Value>,
}

fn median_midi(f: &[f32], a: usize, b: usize) -> f64 {
    let mut ms: Vec<f64> = Vec::new();
    let hi = b.min(f.len());
    for i in a..hi {
        if f[i] > 0.0 {
            ms.push(midi_of(f[i] as f64));
        }
    }
    ms.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    if ms.is_empty() {
        0.0
    } else {
        ms[ms.len() >> 1]
    }
}

fn median_of(f: &[f32], a: usize, b: usize) -> Option<f64> {
    let mut ms: Vec<f64> = Vec::new();
    let hi = b.min(f.len());
    for i in a..hi {
        if f[i] > 0.0 {
            ms.push(midi_of(f[i] as f64));
        }
    }
    if ms.is_empty() {
        return None;
    }
    ms.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    Some(ms[ms.len() >> 1])
}

fn auto_notes(f: &[f32]) -> Vec<Note> {
    let split = 0.8f64;
    let min_frames = 8usize;
    let min_jump = 2usize;
    let max_gap = 4i64;

    // 1) voiced runs -> notes
    let mut raw_notes: Vec<Note> = Vec::new();
    let mut i = 0usize;
    while i < f.len() {
        if !(f[i] > 0.0) {
            i += 1;
            continue;
        }
        let run_start = i;
        while i < f.len() && f[i] > 0.0 {
            i += 1;
        }
        let run_end = i;
        let mut a = run_start;
        while a < run_end {
            let mut refm = midi_of(f[a] as f64);
            if run_end - a >= 3 {
                let mut s = [midi_of(f[a] as f64), midi_of(f[a + 1] as f64), midi_of(f[a + 2] as f64)];
                s.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
                refm = s[1];
            }
            let mut b = a + 1;
            while b < run_end {
                let m = midi_of(f[b] as f64);
                if (m - refm).abs() > split {
                    let mut sustained = b + min_jump <= run_end;
                    if sustained {
                        for k in b..b + min_jump {
                            if (midi_of(f[k] as f64) - refm).abs() <= split {
                                sustained = false;
                                break;
                            }
                        }
                    }
                    if sustained {
                        break;
                    }
                }
                b += 1;
            }
            raw_notes.push(Note { a, b, midi: median_midi(f, a, b) });
            a = b;
        }
    }

    // 2) absorb notes shorter than minFrames into a neighbour
    let mut merged = raw_notes;
    let mut idx = 0usize;
    while idx < merged.len() {
        if merged[idx].b - merged[idx].a >= min_frames || merged.len() == 1 {
            idx += 1;
            continue;
        }
        if idx > 0 {
            let pa = merged[idx - 1].a;
            let nb = merged[idx].b;
            merged[idx - 1].b = nb;
            merged[idx - 1].midi = median_midi(f, pa, nb);
            merged.remove(idx);
            if idx > 1 {
                idx -= 1;
            }
        } else {
            let qa = merged[0].a;
            let qb = merged[1].b;
            merged[1].a = qa;
            merged[1].midi = median_midi(f, qa, qb);
            merged.remove(0);
        }
    }

    // 3) short unvoiced gaps (<= maxGapFrames) on the same pitch resume the note; adjacent same-pitch notes join
    let mut out: Vec<Note> = Vec::new();
    for n in merged {
        if let Some(prev) = out.last_mut() {
            let gap = n.a as i64 - prev.b as i64;
            if gap >= 0 && gap <= max_gap && (n.midi - prev.midi).abs() < split {
                prev.b = n.b;
                prev.midi = median_midi(f, prev.a, prev.b);
                continue;
            }
        }
        out.push(n);
    }
    out
}

fn marks_of(ops: &[Value]) -> Vec<Mark> {
    let mut out = Vec::new();
    for o in ops {
        match o.get("kind").and_then(|v| v.as_str()) {
            Some("cut") => {
                let a = o.get("a").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as usize;
                out.push(Mark::Cut(a));
            }
            Some("join") => {
                let a = o.get("a").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as usize;
                let b = o.get("b").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as usize;
                out.push(Mark::Join(a, b));
            }
            _ => {}
        }
    }
    out
}

fn notes_of(f: &[f32], marks: &[Mark], offset: usize) -> Vec<Note> {
    let mut out = auto_notes(f);
    for m in marks {
        match m {
            Mark::Cut(ca) => {
                let c = *ca as i64 - offset as i64;
                let mut next: Vec<Note> = Vec::new();
                for n in out {
                    let da = c - n.a as i64;
                    let db = n.b as i64 - c;
                    if da >= 2 && db >= 2 {
                        let cu = c as usize;
                        let m1 = median_midi(f, n.a, cu);
                        let m2 = median_midi(f, cu, n.b);
                        next.push(Note { a: n.a, b: cu, midi: m1 });
                        next.push(Note { a: cu, b: n.b, midi: m2 });
                    } else {
                        next.push(n);
                    }
                }
                out = next;
            }
            Mark::Join(ma, mb) => {
                let a = *ma as i64 - offset as i64;
                let b = *mb as i64 - offset as i64;
                let hit: Vec<usize> = out
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| (n.a as i64) < b && (n.b as i64) > a)
                    .map(|(i, _)| i)
                    .collect();
                if hit.len() < 2 {
                    continue;
                }
                let lo = hit.iter().map(|&i| out[i].a).min().unwrap();
                let hi = hit.iter().map(|&i| out[i].b).max().unwrap();
                let mut next: Vec<Note> = out
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| !hit.contains(i))
                    .map(|(_, n)| n)
                    .collect();
                next.push(Note { a: lo, b: hi, midi: median_midi(f, lo, hi) });
                next.sort_by_key(|n| n.a);
                out = next;
            }
        }
    }
    out
}

/// 默认参数的 compose（retuneMs/transitionMs=0、tolerance=0、maxCorrectionCents=250、outOfRange='keep'）。
fn compose(raw: &[f32], plan: Option<&[f32]>, ops: &[Value]) -> Vec<f32> {
    let base: &[f32] = plan.unwrap_or(raw);
    let mut f: Vec<f32> = base.to_vec();
    for (k, op) in ops.iter().enumerate() {
        let kind = op.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        if kind == "cut" || kind == "join" || kind == "key" {
            continue;
        }
        let a = op.get("a").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as usize;
        let b = (op.get("b").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as usize).min(f.len());
        if kind == "snap" || kind == "tune" {
            let center = if kind == "snap" {
                1.0
            } else {
                op.get("center").and_then(|v| v.as_f64()).unwrap_or(1.0)
            };
            let flatten = if kind == "snap" {
                0.0
            } else {
                op.get("flatten").and_then(|v| v.as_f64()).unwrap_or(0.0)
            };
            let sub: Vec<f32> = if a < f.len() { f[a..b].to_vec() } else { Vec::new() };
            let marks = marks_of(&ops[..k]);
            let notes = notes_of(&sub, &marks, a);
            for n in &notes {
                let center_shift = (js_round(n.midi) - n.midi) * center;
                let cents = center_shift.abs() * 100.0;
                let mut applied_center = center_shift;
                let mut out_of_range = false;
                if cents <= 0.0 {
                    applied_center = 0.0;
                } else if cents > 250.0 {
                    out_of_range = true;
                    applied_center = 0.0;
                }
                if out_of_range {
                    continue;
                }
                let target_midi = n.midi + applied_center;
                let start = a + n.a;
                let end = (a + n.b).min(f.len());
                for i in start..end {
                    if f[i] > 0.0 {
                        let nm = target_midi + (midi_of(f[i] as f64) - n.midi) * (1.0 - flatten);
                        f[i] = hz_of(nm) as f32;
                    }
                }
            }
            continue;
        }
        let a_raw = op.get("a").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let hz_arr = if kind == "draw" { op.get("hz").and_then(|v| v.as_array()).cloned() } else { None };
        for i in a..b {
            match kind {
                "source" => {
                    let src = op.get("source").and_then(|v| v.as_str()).unwrap_or("plan");
                    if src == "raw" {
                        if i < raw.len() {
                            f[i] = raw[i];
                        }
                    } else {
                        let bp = plan.unwrap_or(raw);
                        if i < bp.len() {
                            f[i] = bp[i];
                        }
                    }
                }
                "draw" => {
                    let idx = i as i64 - a_raw as i64;
                    if idx >= 0 {
                        if let Some(hz) = hz_arr.as_ref().and_then(|arr| arr.get(idx as usize)).and_then(|v| v.as_f64()) {
                            if f[i] > 0.0 && hz > 0.0 {
                                f[i] = hz as f32;
                            }
                        }
                    }
                }
                _ => {
                    if f[i] > 0.0 {
                        let st = op.get("semitones").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        f[i] = ((f[i] as f64) * 2f64.powf(st / 12.0)) as f32;
                    }
                }
            }
        }
    }
    f
}

struct Look {
    inside_count: usize,
    out: Vec<Note>,
    fixed: f64,
    edited: f64,
    hoarse: f64,
    low: Option<f64>,
    high: Option<f64>,
}

fn look(doc: &PitchDoc, f: &[f32], notes: &[Note], a: usize, b: usize) -> Look {
    let key = doc.key;
    let inside: Vec<&Note> = notes.iter().filter(|n| n.a < b && n.b > a).collect();
    let mut hoarse_sum = 0.0f64;
    let mut total = 0usize;
    for n in &inside {
        let d = (n.b - n.a) as f64;
        hoarse_sum += hoarse_at(n.midi + key) * d;
        total += n.b - n.a;
    }
    let out: Vec<Note> = inside
        .iter()
        .filter(|n| {
            let m = js_round(n.midi + key);
            m > HER_HIGH || m < HER_LOW
        })
        .map(|n| (*n).clone())
        .collect();
    let base: &[f32] = doc.plan.as_deref().unwrap_or(&doc.raw);
    let mut fixed = 0usize;
    let mut edited = 0usize;
    let end = b.min(f.len());
    for i in a..end {
        if i < doc.raw.len() && i < base.len() && doc.raw[i] > 0.0 && base[i] > 0.0 {
            if (midi_of(base[i] as f64) - midi_of(doc.raw[i] as f64)).abs() > 1.0 {
                fixed += 1;
            }
        }
        if i < f.len() && i < base.len() && f[i] > 0.0 && base[i] > 0.0 {
            if (midi_of(f[i] as f64) - midi_of(base[i] as f64)).abs() > 0.3 {
                edited += 1;
            }
        }
    }
    let mut low: Option<f64> = None;
    let mut high: Option<f64> = None;
    for n in &inside {
        let m = n.midi + key;
        low = Some(low.map_or(m, |x: f64| x.min(m)));
        high = Some(high.map_or(m, |x: f64| x.max(m)));
    }
    Look {
        inside_count: inside.len(),
        out,
        fixed: fixed as f64 / FPS,
        edited: edited as f64 / FPS,
        hoarse: if total > 0 { hoarse_sum / total as f64 } else { 0.0 },
        low,
        high,
    }
}

fn phrases_of(notes: &[Note]) -> Vec<LyricLine> {
    let mut out: Vec<LyricLine> = Vec::new();
    for n in notes {
        let a = n.a as f64 / FPS;
        let b = n.b as f64 / FPS;
        if let Some(last) = out.last_mut() {
            if a - last.end < 0.6 {
                last.end = b;
                continue;
            }
        }
        out.push(LyricLine { start: a, end: b, text: String::new() });
    }
    out
}

fn section_label(kind: &str) -> &str {
    match kind {
        "chorus" => "响的段（多半是副歌）",
        "verse" => "中等的段",
        "quiet" => "轻的段",
        other => other,
    }
}

fn section_at<'a>(sections: &'a [Section], t: f64) -> Option<&'a str> {
    sections
        .iter()
        .find(|s| t >= s.start_sec && t < s.end_sec)
        .map(|s| s.kind.as_str())
}

fn overview(doc: &PitchDoc) -> String {
    let f = compose(&doc.raw, doc.plan.as_deref(), &doc.ops);
    let notes = notes_of(&f, &marks_of(&doc.ops), 0);
    let lines: Vec<LyricLine> = if !doc.lyrics.is_empty() { doc.lyrics.clone() } else { phrases_of(&notes) };
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut rows: Vec<String> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let a = js_round(l.start * FPS).max(0.0) as usize;
        let le = if l.end != 0.0 { l.end } else { l.start + 4.0 };
        let b = js_round(le * FPS).max(0.0) as usize;
        let s = look(doc, &f, &notes, a, b);
        if s.inside_count == 0 {
            continue;
        }
        let mut nth = 0usize;
        if !l.text.is_empty() {
            let c = seen.get(&l.text).copied().unwrap_or(0) + 1;
            seen.insert(l.text.clone(), c);
            nth = c;
        }
        let sec = section_at(&doc.sections, l.start);
        let mut flags: Vec<String> = Vec::new();
        flags.push(format!("唱 {}–{}", note_name(s.low.unwrap_or(0.0)), note_name(s.high.unwrap_or(0.0))));
        flags.push(format!("沙 {}", pct(s.hoarse)));
        if !s.out.is_empty() {
            let mut names: Vec<String> = Vec::new();
            for n in &s.out {
                let nm = note_name(n.midi + doc.key);
                if !names.contains(&nm) {
                    names.push(nm);
                }
            }
            flags.push(format!("出音域 {} 个（{}）", s.out.len(), names.join(" ")));
        }
        if s.fixed >= 0.1 {
            flags.push(format!("自动修过 {} 秒", fmt1(s.fixed)));
        }
        if s.edited >= 0.1 {
            flags.push(format!("改过 {} 秒", fmt1(s.edited)));
        }
        let text_part = if l.text.is_empty() { "（一句）".to_string() } else { format!("「{}」", l.text) };
        let nth_part = if nth > 1 { format!("（这句第 {} 次出现）", nth) } else { String::new() };
        let sec_part = sec.map(|k| format!(" · {}", section_label(k))).unwrap_or_default();
        rows.push(format!(
            "{}. [{}–{}] {}{}{} · {}",
            i + 1,
            clock1(l.start),
            clock1(le),
            text_part,
            nth_part,
            sec_part,
            flags.join(" · ")
        ));
    }
    let all = look(doc, &f, &notes, 0, f.len());
    let all_range = match (all.low, all.high) {
        (Some(lo), Some(hi)) => format!("{}–{}", note_name(lo), note_name(hi)),
        _ => "—".to_string(),
    };
    let mut out: Vec<String> = Vec::new();
    out.push(format!(
        "《{}》{} · {} · 歌库 id：{}",
        doc.title,
        if doc.artist.is_empty() { String::new() } else { format!(" {}", doc.artist) },
        clock1(doc.duration_sec),
        doc.id
    ));
    out.push(format!(
        "调：现在{}（学的时候自动选的是{}）。她唱着不哑的音域是 {}–{}，「沙」是她唱那些音时沙哑的比例（大肥鱼默认声音实测；10% 以下听着干净，30% 以上明显哑，高过 E5 会破）。音名都是她实际唱的音（算上了移调）。",
        key_text(doc.key),
        key_text(doc.auto_key),
        note_name(HER_LOW),
        note_name(HER_HIGH)
    ));
    out.push(format!(
        "整首：唱 {}，平均沙 {}，出音域的音 {} 个，自动修正改过 {} 秒（和声把音测低了一个八度的地方，升回去了），改过 {} 秒，改动 {} 步。",
        all_range,
        pct(all.hoarse),
        all.out.len(),
        fmt1(all.fixed),
        fmt1(all.edited),
        doc.ops.len()
    ));
    out.push(String::new());
    out.extend(rows);
    out.push(String::new());
    out.push("要看某一段每个音：music_pitch 带上 start、end（秒）。".into());
    out.join("\n")
}

fn detail(doc: &PitchDoc, start: f64, end: f64) -> String {
    let f = compose(&doc.raw, doc.plan.as_deref(), &doc.ops);
    let notes = notes_of(&f, &marks_of(&doc.ops), 0);
    let key = doc.key;
    let a = js_round(start * FPS).max(0.0) as usize;
    let b = (js_round(end * FPS).max(0.0) as usize).min(f.len());
    let base: &[f32] = doc.plan.as_deref().unwrap_or(&doc.raw);
    let inside: Vec<&Note> = notes.iter().filter(|n| n.a < b && n.b > a).collect();
    let lyric = doc
        .lyrics
        .iter()
        .filter(|l| l.end > start && l.start < end)
        .map(|l| l.text.clone())
        .collect::<Vec<_>>()
        .join(" / ");
    let mut rows: Vec<String> = Vec::new();
    for (k, n) in inside.iter().enumerate() {
        let m = n.midi + key;
        let cents = js_round((n.midi - js_round(n.midi)) * 100.0) as i64;
        let jump = if k > 0 {
            js_round(n.midi - inside[k - 1].midi) as i64
        } else {
            0
        };
        let raw_m = median_of(&doc.raw, n.a, n.b);
        let base_m = median_of(base, n.a, n.b);
        let mut flags: Vec<String> = Vec::new();
        let mr = js_round(m);
        if mr > HER_HIGH {
            flags.push("高出音域".into());
        } else if mr < HER_LOW {
            flags.push("低出音域".into());
        }
        if let Some(rm) = raw_m {
            if (n.midi - rm).abs() > 6.0 {
                flags.push(format!(
                    "原来测到的是 {}（差 {} 个半音）",
                    note_name(rm + key),
                    js_round(n.midi - rm) as i64
                ));
            }
        }
        if let Some(bm) = base_m {
            if (n.midi - bm).abs() > 0.3 {
                flags.push(format!("改过（自动修的是 {}）", note_name(bm + key)));
            }
        }
        if jump.abs() >= 10 {
            flags.push(format!("比上一个音{} {} 个半音", if jump > 0 { "高" } else { "低" }, jump.abs()));
        }
        let cents_part = if cents != 0 {
            format!("（{} {} 音分）", if cents > 0 { "偏高" } else { "偏低" }, cents.abs())
        } else {
            String::new()
        };
        let flags_part = if flags.is_empty() { String::new() } else { format!(" · {}", flags.join(" · ")) };
        rows.push(format!(
            "- {}–{} {}{} · 沙 {}{}",
            clock1(n.a as f64 / FPS),
            clock1(n.b as f64 / FPS),
            note_name(m),
            cents_part,
            pct(hoarse_at(m)),
            flags_part
        ));
    }
    let mut out: Vec<String> = Vec::new();
    out.push(format!(
        "《{}》{}–{}{}：{} 个音（调：{}；音名是她实际唱的音）",
        doc.title,
        clock1(start),
        clock1(end),
        if lyric.is_empty() { String::new() } else { format!("「{}」", lyric) },
        inside.len(),
        key_text(key)
    ));
    out.extend(rows);
    out.push(format!("歌库 id：{}", doc.id));
    out.join("\n")
}

fn to_op(change: &Value, frames: usize) -> Result<Value, String> {
    let sa = change.get("start").and_then(|v| v.as_f64());
    let sb = change.get("end").and_then(|v| v.as_f64());
    let bad_time = || {
        let sd = change.get("start").and_then(|v| v.as_f64()).map(nstr).unwrap_or_else(|| "undefined".into());
        let ed = change.get("end").and_then(|v| v.as_f64()).map(nstr).unwrap_or_else(|| "undefined".into());
        format!("时间不对：{}–{}", sd, ed)
    };
    let (start, end) = match (sa, sb) {
        (Some(s), Some(e)) if s.is_finite() && e.is_finite() => (s, e),
        _ => return Err(bad_time()),
    };
    let a = js_round(start * FPS).max(0.0) as usize;
    let b = (js_round(end * FPS).max(0.0) as usize).min(frames);
    if !(b > a) {
        return Err(bad_time());
    }
    let action = change.get("action").and_then(|v| v.as_str()).unwrap_or("");
    match action {
        "shift" => {
            let s = change.get("semitones").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let st = (js_round(s * 10.0) / 10.0).clamp(-24.0, 24.0);
            Ok(json!({"a": a, "b": b, "kind": "shift", "semitones": jnum(st)}))
        }
        "snap" => Ok(json!({"a": a, "b": b, "kind": "snap"})),
        "reset" => Ok(json!({"a": a, "b": b, "kind": "source", "source": "plan"})),
        "use_measured" => Ok(json!({"a": a, "b": b, "kind": "source", "source": "raw"})),
        "tune" => {
            let center = (change.get("center").and_then(|v| v.as_f64()).unwrap_or(100.0) / 100.0).clamp(0.0, 1.0);
            let flatten = (change.get("flatten").and_then(|v| v.as_f64()).unwrap_or(0.0) / 100.0).clamp(0.0, 1.0);
            Ok(json!({"a": a, "b": b, "kind": "tune", "center": jnum(center), "flatten": jnum(flatten)}))
        }
        other => Err(format!("不认识的改法 {}", other)),
    }
}

fn to_f32(b64: &str) -> Result<Vec<f32>, String> {
    let raw = crate::http::handlers::edit::b64_decode(b64.trim()).ok_or_else(|| "音高数据解不开".to_string())?;
    let mut out = Vec::with_capacity(raw.len() / 4);
    for ch in raw.chunks_exact(4) {
        out.push(f32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]));
    }
    Ok(out)
}

fn from_f32(a: &[f32]) -> String {
    let mut bytes = Vec::with_capacity(a.len() * 4);
    for x in a {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    crate::http::handlers::edit::b64_encode(&bytes)
}

fn parse_lyrics(v: &Value) -> Vec<LyricLine> {
    v.as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|l| {
                    let start = l.get("start").and_then(|x| x.as_f64())?;
                    let end = l.get("end").and_then(|x| x.as_f64()).unwrap_or(0.0);
                    let text = l.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    Some(LyricLine { start, end, text })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_sections(v: &Value) -> Vec<Section> {
    v.as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|s| {
                    let start_sec = s.get("startSec").and_then(|x| x.as_f64())?;
                    let end_sec = s.get("endSec").and_then(|x| x.as_f64())?;
                    let kind = s.get("kind").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    Some(Section { start_sec, end_sec, kind })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn open_pitch(be: &Backend, want: &str) -> Result<PitchDoc, String> {
    let w = want.trim();
    if w.is_empty() {
        return Err("歌名或歌库 id 是什么？".into());
    }
    let hit = find_song(be, w)?.ok_or_else(|| format!("歌库里没有「{}」", want))?;
    let id = strv(&hit, "id");
    let path = format!("/edit?id={}", url_encode(&id));
    let mut ed: Option<Value> = None;
    for _ in 0..150 {
        match get(be, &path) {
            Ok(v) => {
                if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                    ed = Some(v);
                    break;
                }
                if !truthy(v.get("measuring")) {
                    return Err(v.get("error").and_then(|x| x.as_str()).unwrap_or("这首的音高读不到").to_string());
                }
            }
            Err(e) => {
                if !e.contains("正在测这首歌的音高") {
                    return Err(e);
                }
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    let ed = ed.ok_or_else(|| "这首的音高还没测好，过一会儿再看".to_string())?;
    let hit_title = strv(&hit, "title");
    let hit_artist = strv(&hit, "artist");
    let mut song = json!({
        "id": id,
        "title": hit_title,
        "artist": hit_artist,
        "lyrics": ed.get("lyrics").cloned().unwrap_or(json!([])),
        "sections": [],
        "durationSec": ed.get("durationSec").cloned().unwrap_or(json!(0)),
    });
    if let Ok(sr) = get(be, &format!("/song?id={}", url_encode(&id))) {
        if let Some(s) = sr.get("song").filter(|s| s.is_object()) {
            song = s.clone();
        }
    }
    let title = {
        let t = strv(&song, "title");
        if !t.is_empty() {
            t
        } else if !hit_title.is_empty() {
            hit_title
        } else {
            id.clone()
        }
    };
    let artist = strv(&song, "artist");
    let duration_sec = song
        .get("durationSec")
        .and_then(|v| v.as_f64())
        .or_else(|| ed.get("durationSec").and_then(|v| v.as_f64()))
        .unwrap_or(0.0);
    let lyrics_val = song
        .get("lyrics")
        .filter(|v| v.is_array())
        .cloned()
        .or_else(|| ed.get("lyrics").filter(|v| v.is_array()).cloned())
        .unwrap_or_else(|| json!([]));
    let sections_val = song.get("sections").filter(|v| v.is_array()).cloned().unwrap_or_else(|| json!([]));
    let lyrics = parse_lyrics(&lyrics_val);
    let sections = parse_sections(&sections_val);
    let raw = to_f32(ed.get("raw").and_then(|v| v.as_str()).unwrap_or(""))?;
    let plan = match ed.get("plan") {
        Some(Value::String(s)) if !s.is_empty() => Some(to_f32(s)?),
        _ => None,
    };
    let st = ed.get("state").cloned().unwrap_or_else(|| json!({}));
    let auto_key = st.get("autoKey").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let key = st.get("key").and_then(|v| v.as_f64()).unwrap_or(auto_key);
    let ops = st.get("ops").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    Ok(PitchDoc {
        id,
        title,
        artist,
        duration_sec,
        lyrics,
        sections,
        raw,
        plan,
        auto_key,
        key,
        ops,
    })
}

fn save_pitch(be: &Backend, id: &str, doc: &PitchDoc, ops: &[Value], key: f64) -> Result<f64, String> {
    let k = js_round(key.clamp(-24.0, 24.0));
    let base: &[f32] = doc.plan.as_deref().unwrap_or(&doc.raw);
    let f0 = from_f32(base);
    let ops_use: Vec<Value> = ops.iter().take(2000).cloned().collect();
    let body = json!({"id": id, "f0": f0, "key": k, "ops": ops_use});
    let r = post(be, "/edit-save", &body)?;
    let ping = || {
        let _ = svc(be, "POST", "/player", Some(&json!({"action": "edited", "song": id})), Duration::from_secs(30));
    };
    if let Some(sec) = r.get("sec").and_then(|v| v.as_f64()) {
        ping();
        return Ok(sec);
    }
    let deadline = Instant::now() + Duration::from_secs(15 * 60);
    let target_id = format!("resing::{}", id);
    loop {
        let jr = get(be, "/jobs")?;
        let jobs = arr(&jr, "jobs");
        let mut cands: Vec<Value> = jobs
            .into_iter()
            .filter(|j| {
                strv(j, "kind") == "resing"
                    && (strv(j, "songId") == id || strv(j, "id") == target_id)
            })
            .collect();
        cands.sort_by(|a, b| {
            let sa = a.get("startedAt").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let sb = b.get("startedAt").and_then(|v| v.as_f64()).unwrap_or(0.0);
            sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
        });
        if let Some(j) = cands.first() {
            let state = strv(j, "state");
            if state == "done" {
                ping();
                let st = j.get("startedAt").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let en = j.get("endedAt").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let sec = if st != 0.0 && en != 0.0 { ((en - st) / 1000.0).max(0.0).round() } else { 0.0 };
                return Ok(sec);
            }
            if state == "failed" {
                let reason = j.get("reason").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("重唱没成");
                return Err(reason.to_string());
            }
            if state == "canceled" || state == "cancelled" {
                return Err("重唱被取消了".into());
            }
        }
        if Instant::now() > deadline {
            return Err("整首重唱超过 15 分钟还没完".into());
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
}

fn tool_pitch(be: &Backend, args: &Value) -> Result<String, String> {
    let doc = open_pitch(be, &strv(args, "song"))?;
    let start = args.get("start").and_then(|v| v.as_f64());
    let end = args.get("end").and_then(|v| v.as_f64());
    if let (Some(s), Some(e)) = (start, end) {
        if e > s {
            return Ok(detail(&doc, s, e));
        }
    }
    Ok(overview(&doc))
}

fn tool_pitch_edit(be: &Backend, args: &Value) -> Result<String, String> {
    let wrap = |e: String| format!("没改成：{}", e);
    let doc = open_pitch(be, &strv(args, "song")).map_err(&wrap)?;
    let changes: Vec<Value> = args.get("changes").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let key_opt = args.get("key").and_then(|v| v.as_f64());
    if changes.is_empty() && key_opt.is_none() {
        return Ok("没说要改什么。".into());
    }
    let mut added: Vec<Value> = Vec::new();
    for c in &changes {
        added.push(to_op(c, doc.raw.len()).map_err(&wrap)?);
    }
    let key = match key_opt {
        Some(k) => js_round(k),
        None => doc.key,
    };
    if key != doc.key {
        added.push(json!({"a": 0, "b": 0, "kind": "key", "key": doc.key}));
    }
    let mut all_ops = doc.ops.clone();
    all_ops.extend(added);
    let sec = save_pitch(be, &doc.id, &doc, &all_ops, key).map_err(&wrap)?;
    let after = open_pitch(be, &doc.id).map_err(&wrap)?;
    let mut parts: Vec<String> = Vec::new();
    for c in &changes {
        let st = c.get("start").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let en = c.get("end").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let d = detail(&after, (st - 0.3).max(0.0), en + 0.3);
        let lines: Vec<&str> = d.split('\n').collect();
        let keep = lines.len().saturating_sub(1);
        parts.push(lines[..keep].join("\n"));
    }
    let key_note = if key_opt.is_some() && key != doc.key {
        format!(
            "调从{} {} 换成{} {}。",
            if doc.key >= 0.0 { "升" } else { "降" },
            nstr(doc.key.abs()),
            if key >= 0.0 { "升" } else { "降" },
            nstr(key.abs())
        )
    } else {
        String::new()
    };
    let mut out: Vec<String> = Vec::new();
    out.push(format!("改好了，整首重新唱完（{} 秒），播放器里已经是新的。{}", nstr(sec), key_note));
    out.extend(parts);
    out.push(format!("这首现在一共 {} 步改动；music_pitch_undo 能撤销，修音页里也能看、能撤销。", after.ops.len()));
    out.push(format!("歌库 id：{}", doc.id));
    Ok(out.join("\n"))
}

fn tool_pitch_undo(be: &Backend, args: &Value) -> Result<String, String> {
    let wrap = |e: String| format!("没撤成：{}", e);
    let doc = open_pitch(be, &strv(args, "song")).map_err(&wrap)?;
    if doc.ops.is_empty() {
        return Ok("这首没有改动可以撤销。".into());
    }
    let steps = args.get("steps").and_then(|v| v.as_f64()).unwrap_or(1.0);
    let want = js_round(steps).max(1.0).min(doc.ops.len() as f64) as usize;
    let mut ops = doc.ops.clone();
    let mut key = doc.key;
    let mut removed = 0usize;
    while removed < want && !ops.is_empty() {
        let last = ops.pop().unwrap();
        if last.get("kind").and_then(|v| v.as_str()) == Some("key") {
            key = last.get("key").and_then(|v| v.as_f64()).unwrap_or(0.0);
        }
        removed += 1;
    }
    let sec = save_pitch(be, &doc.id, &doc, &ops, key).map_err(&wrap)?;
    Ok(format!(
        "撤销了 {} 步，重新唱完（{} 秒）。还剩 {} 步改动。\n歌库 id：{}",
        removed,
        nstr(sec),
        ops.len(),
        doc.id
    ))
}

// ───────────────────────────── 工具清单（与 DSH 主插件 music_* 一一对应） ─────────────────────────────

fn tool_defs() -> Vec<Value> {
    vec![
        json!({
            "name": "music_status",
            "description": "小满的歌（唱歌/学歌插件）的状态：学歌准备好了没有、还缺什么（环境、模型、她的声音）、显卡、歌库有几首、正在学哪首。用户想听歌、想学歌，或者问唱歌怎么样了，先看这个。缺环境或模型就直接 music_prepare，不用问用户（默认就是最好的）；唯一要用户给的是她的声音模型（DDSP-SVC 6.3 训的 .pt）。",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "music_prepare",
            "description": "一键准备学歌：装学歌环境（Python + PyTorch，插件自己的目录，不碰用户别的环境）、下载当前配方要的模型。后台进行，几分钟到半小时（看网速），进度用 music_status 看。用户不用做任何选择，直接调。",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "music_import_voice",
            "description": "导入她的声音：一个 DDSP-SVC 6.3 训出来的 .pt（同一文件夹里的 .index 会一起带上）。导入后学歌就用这个声音。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": ".pth 文件在这台电脑上的完整路径"},
                    "name": {"type": "string", "description": "给这个声音起个名字（可选）"}
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "music_train",
            "description": "训一个她自己的音色模型：给一个干声 wav 目录（清唱、朗读的干声，越干净越好），后台用官方 DDSP-SVC 6.3 走「预处理 → 训练」。要显卡：N 卡 CUDA、A 卡 ROCm 都能跑，没显卡只能 CPU（很慢）。语料至少 3 个 wav。训完给同目录下 model_*.pt 的路径，用户可以在学歌设置里把它设成换声模型。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "datasetDir": {"type": "string", "description": "干声 wav 所在目录（绝对路径，会递归找两层）"},
                    "name": {"type": "string", "description": "模型名（建训练目录用）；不给就按日期生成"},
                    "epochs": {"type": "number", "description": "训练轮数，默认 100（语料多就少轮）"}
                },
                "required": ["datasetDir"]
            }
        }),
        json!({
            "name": "music_train_status",
            "description": "看训音色模型的进度：排队/预处理/训练到哪一步、最近几行日志、练好的 model_*.pt 在哪。",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "music_search",
            "description": "找歌：先在她已经学会的歌里找，再去 B 站搜视频。B 站结果里挑一个「有人声在唱一整首歌」的视频去学（不要纯音乐、教学、合集）；原唱、高音质的版本最好。也可以直接给 BV 号或视频链接。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "歌名，可以加歌手；或者 BV 号 / 视频链接"}
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "music_learn",
            "description": "让她学一首歌（B 站视频，或本地音频文件）：在用户电脑上分离人声、换成她的声音，一首大约 3 分钟（看显卡）。在后台学，学会了播放器会自动放（正在放别的就排在下一首），不用等它学完：告诉用户大概几分钟后会放，这一轮就可以结束。学完不会主动通知；可以用 music_status 看进度。歌名要准（对歌词要用）。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "bvid": {"type": "string", "description": "BV 号或视频链接（从 B 站学时给）"},
                    "file": {"type": "string", "description": "本地音频文件的绝对路径（wav/mp3/flac/m4a）——有 F 盘无损库或网盘下好的文件时用这个，音质比 B 站好"},
                    "title": {"type": "string", "description": "歌名（干净的歌名，不要「MV」「高音质」这些）"},
                    "artist": {"type": "string", "description": "原唱歌手（知道就填，对歌词更准）"},
                    "page": {"type": "number", "description": "分 P（默认第 1 个）"},
                    "relearn": {"type": "boolean", "description": "已经会唱也重学一遍（以前学的歌没留修音要用的分轨，要修音得先重学；旧的那版学成之前一直在）"}
                },
                "required": ["title"]
            }
        }),
        json!({
            "name": "music_play",
            "description": "放一首已经学会的歌：在用户的播放器里直接放出来（不用打开唱歌页面）。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "song": {"type": "string", "description": "歌库 id（music_search 给的），或者歌名"}
                },
                "required": ["song"]
            }
        }),
        json!({
            "name": "music_control",
            "description": "控制播放器：暂停、继续、停、下一首、上一首、跳到第几秒、调音量。用户说「暂停一下」「换下一首」「声音小点」「倒回去」时用。只控制正在放的那首，不换歌（换歌用 music_play）。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "description": "pause 暂停 / resume 继续 / stop 停 / next 下一首 / prev 上一首 / seek 跳到第几秒 / volume 音量"},
                    "value": {"type": "number", "description": "seek 给秒数；volume 给 0–1（0.6 大约是平时音量）"}
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "music_pitch",
            "description": "修音：看一首歌她要唱的音高。不带时间：整首每句歌词一行——时间、唱到哪些音（她实际唱的音，算上了移调）、沙不沙（按她的声音实测）、出没出音域、自动修正改过哪里、改过哪里、这句是第几次出现、在响的段（多半是副歌）还是轻的段。带 start/end（秒）：这一段每个音一行，和原来测到的差多少、比前一个音跳了多少。用户说哪里唱得哑、跑调、高音破了、某句不对，先用这个找到是哪几个音。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "song": {"type": "string", "description": "歌库 id 或歌名"},
                    "start": {"type": "number", "description": "从第几秒（看一段时带上）"},
                    "end": {"type": "number", "description": "到第几秒"}
                },
                "required": ["song"]
            }
        }),
        json!({
            "name": "music_pitch_edit",
            "description": "修音：改一首歌她要唱的音高，改完整首重新唱、重新混音（约 20 秒），播放器里换成新的；修音页开着也会刷新。一次可以改好几处。改法（start/end 是秒）：shift 升降 semitones 个半音（12 = 一个八度，可以带小数）；snap 每个音对准最近的半音（颤音留着）；tune 对准 center%（0–100）、把音里的起伏拉直 flatten%（0–100，太多会像机器）；reset 恢复成自动修正的结果；use_measured 用原来测到的音（不要自动修正）。key 是整首升降几个半音（伴奏跟着移），不改就不填。改动和修音页是同一份记录，用户在修音页里能看到、能撤销。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "song": {"type": "string", "description": "歌库 id 或歌名"},
                    "changes": {
                        "type": "array",
                        "description": "这一次的改动，按顺序做",
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "properties": {
                                "start": {"type": "number", "description": "从第几秒"},
                                "end": {"type": "number", "description": "到第几秒"},
                                "action": {"type": "string", "enum": ["shift", "snap", "tune", "reset", "use_measured"], "description": "怎么改"},
                                "semitones": {"type": "number", "description": "shift 用：升几个半音（负数是降）"},
                                "center": {"type": "number", "description": "tune 用：往半音对准多少（0–100，默认 100）"},
                                "flatten": {"type": "number", "description": "tune 用：起伏拉直多少（0–100，默认 0）"}
                            },
                            "required": ["start", "end", "action"]
                        }
                    },
                    "key": {"type": "number", "description": "整首升降几个半音（她唱的调）；不改就不填"}
                },
                "required": ["song"]
            }
        }),
        json!({
            "name": "music_pitch_undo",
            "description": "修音：撤销一首歌最近几步改动（不管是用户在修音页改的还是你改的），撤完重新唱整首（约 20 秒）。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "song": {"type": "string", "description": "歌库 id 或歌名"},
                    "steps": {"type": "number", "description": "撤几步（默认 1）"}
                },
                "required": ["song"]
            }
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_name_and_midi() {
        assert_eq!(note_name(69.0), "A4");
        assert_eq!(note_name(58.0), "A#3");
        assert_eq!(note_name(76.0), "E5");
        assert!((midi_of(440.0) - 69.0).abs() < 1e-9);
        assert!((hz_of(69.0) - 440.0).abs() < 1e-9);
    }

    #[test]
    fn auto_notes_short_sine_run() {
        // 50 frames at A4 (440Hz), then 50 frames at C5 (~523.25Hz)
        let mut f: Vec<f32> = vec![0.0; 10];
        f.extend(std::iter::repeat(440.0f32).take(50));
        f.extend(std::iter::repeat(523.25f32).take(50));
        f.extend(std::iter::repeat(0.0f32).take(10));
        let notes = auto_notes(&f);
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].a, 10);
        assert_eq!(notes[0].b, 60);
        assert_eq!(notes[1].a, 60);
        assert_eq!(notes[1].b, 110);
        assert_eq!(note_name(notes[0].midi), "A4");
        assert_eq!(note_name(notes[1].midi), "C5");
    }

    #[test]
    fn to_op_shift_and_tune() {
        let op = to_op(&json!({"start": 1.0, "end": 2.0, "action": "shift", "semitones": 2.5}), 1000).unwrap();
        assert_eq!(op["a"], 100);
        assert_eq!(op["b"], 200);
        assert_eq!(op["kind"], "shift");
        assert_eq!(op["semitones"], 2.5);
        let bad = to_op(&json!({"start": 2.0, "end": 2.0, "action": "snap"}), 1000);
        assert!(bad.is_err());
        let op2 = to_op(&json!({"start": 0.0, "end": 1.0, "action": "tune"}), 1000).unwrap();
        assert_eq!(op2["center"], 1);
        assert_eq!(op2["flatten"], 0);
    }

    #[test]
    fn f32_roundtrip() {
        let a = vec![0.0f32, 440.0, 523.25, -1.5];
        let b64 = from_f32(&a);
        let b = to_f32(&b64).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn url_encode_chinese() {
        assert_eq!(url_encode("local-张靓颖-木兰星"), "local-%E5%BC%A0%E9%9D%93%E9%A2%96-%E6%9C%A8%E5%85%B0%E6%98%9F");
    }

    #[test]
    fn js_to_fixed_1_rounding() {
        assert_eq!(fmt1(0.25), "0.3");
        assert_eq!(fmt1(0.15), "0.1");
        assert_eq!(fmt1(2.15), "2.1");
        assert_eq!(fmt1(13.25), "13.3");
        assert_eq!(fmt1(4.5), "4.5");
        assert_eq!(fmt1(0.0), "0.0");
        assert_eq!(clock1(133.25), "2:13.3");
        assert_eq!(clock1(5.3), "0:05.3");
    }

    #[test]
    fn compose_shift_doubles_pitch() {
        let raw = vec![440.0f32; 10];
        let ops = vec![json!({"a": 0, "b": 10, "kind": "shift", "semitones": 12})];
        let f = compose(&raw, None, &ops);
        assert!((f[0] - 880.0).abs() < 0.01);
        let ops2 = vec![json!({"a": 0, "b": 0, "kind": "key", "key": 2})];
        let f2 = compose(&raw, None, &ops2);
        assert!((f2[0] - 440.0).abs() < 0.01);
    }
}
