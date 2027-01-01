//! 2026-12-22 Phase 3 · Batch 5b-6：换声桥的宿主侧小工具（plan 副作用）。
//!
//! 对照 TS 正本 studio.ts + studio/bridge.ts + setup/bridge.ts（只搬学歌/计划需要的部分）：
//!   - readBridgeToken：<dataDir>/bridge/token trim；
//!   - ensureBridge：本数据目录的桥（<dataDir>/bridge/server.mjs）已装才处理；GET /health 2s 超时；
//!     同 home 且 bridgeVersion=4 的活桥直接复用（POST /adopt {pid} 登记自己，失败忽略）；否则用 node 起 server.mjs（detached/隐藏窗口，
//!     日志追加 <dataDir>/bridge.log，env: SVC_HOME=dst、[DSVC_HOME=<dataDir>/svc, DSVC_PY=<engine python>]、DSVC_PITCH=settings.pitchEngine、
//!     DSVC_PITCH_ASSETS=<runtime>/plugin/assets/pitch、DSH_BRIDGE_PARENT_PID=当前进程、PORT=resolvedSvcUrl 端口或 9881），
//!     最多等 15×500ms 直到 /health 的 home 是自己的；失败不抛（学歌降级原声，不阻塞）；
//!   - ensureVoiceCkpt：settings.voice → voices 里的 model → 硬链接（失败 copy）到 <dataDir>/svc/exp/voice-import/<id>/model.pth；
//!     缺 config.yaml 时从源模型目录 / 库里其他 exp 借（DEFAULT_SVC_CONFIG 兜底模板本批未迁，借不到就不写，桥启动时会报缺配置）；
//!     返回 safe ckpt 路径（供 plan 的 svcCkpt 用）；
//!   - syncSvcModelRemote：/health 1.5s，ckpt 不同才 POST /reload {ckpt}（15s，带 content-type 与 x-svc-token）；
//!   - restSvcRemote：POST /stop-engine（8s，带 token）忽略失败；
//!   - stopBridge：翻唱全部结束后收桥——/health 1.2s，只认 home==自己的 bridge 且 bridgePid 存在；v4 先 POST /shutdown（6s，带 token）
//!     并轮询 20×150ms 直到 /health 不通；仍在（或旧桥）taskkill /pid /F。
//!
//! HTTP 用 curl 子进程（-w 取状态码），无新 crate；桥本身仍是 Node（Batch 6 再替换）。

#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{json, Value};

use crate::studio;

pub fn read_bridge_token(data_dir: &Path) -> String {
    fs::read_to_string(data_dir.join("bridge").join("token")).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn norm(p: &Path) -> String {
    studio::norm_path(p)
}

fn run_curl(method: &str, url: &str, headers: &[(String, String)], body: Option<&str>, timeout_secs: f64) -> Option<(i64, Vec<u8>)> {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    c.args(["-sS", "-L", "--max-time", &format!("{}", timeout_secs), "-X", method, "-w", "\n%{http_code}"]);
    for (k, v) in headers {
        c.args(["-H", &format!("{}: {}", k, v)]);
    }
    if let Some(b) = body {
        c.args(["-H", "content-type: application/json", "--data-binary", b]);
    }
    c.arg(url).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().ok()?;
    let raw = out.stdout;
    let pos = raw.iter().rposition(|&b| b == b'\n')?;
    let code: i64 = String::from_utf8_lossy(&raw[pos + 1..]).trim().parse().ok()?;
    Some((code, raw[..pos].to_vec()))
}

fn get_json(url: &str, timeout_secs: f64) -> Option<(i64, Value)> {
    let (code, body) = run_curl("GET", url, &[], None, timeout_secs)?;
    let v: Value = serde_json::from_slice(&body).ok()?;
    Some((code, v))
}

fn post_json(url: &str, token: &str, body: Option<&Value>, timeout_secs: f64) -> Option<i64> {
    let mut h: Vec<(String, String)> = Vec::new();
    if !token.is_empty() {
        h.push(("x-svc-token".to_string(), token.to_string()));
    }
    let b = body.map(|v| v.to_string());
    let (code, _) = run_curl("POST", url, &h, b.as_deref(), timeout_secs)?;
    Some(code)
}

fn bridge_health(base: &str, timeout_secs: f64) -> Option<Value> {
    get_json(&format!("{}/health", base), timeout_secs).and_then(|(code, v)| if (200..300).contains(&code) { Some(v) } else { None })
}

fn engine_python(data_dir: &Path) -> String {
    let engine = data_dir.join("engine");
    norm(&if cfg!(windows) { engine.join("venv").join("Scripts").join("python.exe") } else { engine.join("venv").join("bin").join("python") })
}

/// 同 Studio.ensureBridge → setup.ensureBridge → installBridgeCtx(..., start=true) 的启动/复用部分。
/// 失败不抛，返回说明文本。
pub fn ensure_bridge(runtime_dir: &Path, data_dir: &Path, settings: &Value) -> String {
    let dst = data_dir.join("bridge");
    // Batch 8：桥的已装判定看 Rust 桥需要的 Python 引擎脚本（插件包已不再带 Node 的 server.mjs；旧 home 残留的 server.mjs 也算已装）
    if !dst.join("ddsp63_server.py").exists() && !dst.join("f0_server.py").exists() && !dst.join("server.mjs").exists() {
        return "还没装过桥，跳过".to_string();
    }
    let data_dir_str = norm(data_dir);
    let base = studio::resolved_svc_url(settings, &data_dir_str);
    let dst_str = norm(&dst);
    let alive = bridge_health(&base, 2.0);
    let right_home = alive.as_ref().and_then(|h| h.get("home")).and_then(|v| v.as_str()) == Some(dst_str.as_str());
    if right_home {
        let pid = alive.as_ref().and_then(|h| h.get("bridgePid")).and_then(|v| v.as_i64()).unwrap_or(0);
        let ver = alive.as_ref().and_then(|h| h.get("bridgeVersion")).and_then(|v| v.as_i64()).unwrap_or(0);
        if pid > 0 && ver == 4 {
            let token = read_bridge_token(data_dir);
            let pids: Vec<i64> = alive
                .as_ref()
                .and_then(|h| h.get("parentPids"))
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
                .filter(|v: &Vec<i64>| !v.is_empty())
                .unwrap_or_else(|| vec![alive.as_ref().and_then(|h| h.get("parentPid")).and_then(|v| v.as_i64()).unwrap_or(0)]);
            if !pids.contains(&(std::process::id() as i64)) {
                let _ = post_json(&format!("{}/adopt", base), &token, Some(&json!({"pid": std::process::id()})), 2.5);
            }
            let ready = alive.as_ref().and_then(|h| h.get("ready")).and_then(|v| v.as_bool()).unwrap_or(false);
            let engine = alive.as_ref().and_then(|h| h.get("engine")).and_then(|v| v.as_str()).unwrap_or("就绪");
            return if ready { format!("桥已经在跑（换声引擎 {}）", engine) } else { "桥已经在跑（引擎空闲，换声时自己起）".to_string() };
        }
    }
    // 2026-12-22 Batch 6c-2：启动 Rust 版换声桥（同一个 exe 的 --svc-bridge 模式），不再起 node.exe server.mjs
    let exe = std::env::current_exe().map(|p| norm(&p)).unwrap_or_else(|_| "xiaoman-rust-shell.exe".to_string());
    let mut c = Command::new(&exe);
    c.args(["--svc-bridge", &dst_str]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // 2026-12-23 Batch 49：多数据目录并存时的端口隔离——优先沿用本 home 的 bridge/port；没有就从 9881 起找一个没人在听的空端口；
    // 并给这台桥的 engine/F0 分配与桥端口错开的端口（避免共用 6844/6845 被另一 home 的桥 probe_port 命中并 shutdown/复用）。
    let want_explicit = settings.pointer("/paths/svcUrl").and_then(|v| v.as_str()).map(|s| !s.trim().is_empty()).unwrap_or(false);
    let env_port: u16 = base.rsplit(':').next().and_then(|s| s.split('/').next()).and_then(|s| s.parse::<u16>().ok()).unwrap_or(9881);
    let port_free = |p: u16| std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], p)), Duration::from_millis(120)).is_err();
    let chosen_port: u16 = if want_explicit {
        env_port
    } else if data_dir.join("bridge").join("port").exists() && port_free(env_port) {
        // 旧 port 文件里的端口现在真的空闲 → 沿用；若已被别的 home 的桥占了，别硬撞（桥会自己 +1 但 engine 端口按旧 base 算会撞）
        env_port
    } else {
        let mut found = 9881u16;
        for p in 9881u16..=9900 {
            if port_free(p) { found = p; break; }
        }
        found
    };
    let port = chosen_port.to_string();
    let pitch = settings.get("pitchEngine").and_then(|v| v.as_str()).unwrap_or("judge").to_string();
    c.env("SVC_HOME", &dst_str);
    if data_dir.join("svc").join("ddsp63_server.py").exists() {
        c.env("DSVC_HOME", norm(&data_dir.join("svc")));
        c.env("DSVC_PY", engine_python(data_dir));
    }
    c.env("DSVC_PITCH", pitch);
    c.env("DSVC_PITCH_ASSETS", norm(&runtime_dir.join("plugin").join("assets").join("pitch")));
    c.env("DSH_BRIDGE_PARENT_PID", std::process::id().to_string());
    c.env("PORT", &port);
    // engine/F0 端口由桥按 PORT 自己错开推导（9881→6844/6845，9882→6846/6847…），不再写死或由宿主猜测。
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP（detached 语义；由桥内宿主 PID 看门狗收尾）
        c.creation_flags(0x0800_0000 | 0x0000_0200);
    }
    if let Err(e) = c.spawn() {
        return format!("桥起不来：{}", e);
    }
    for _ in 0..15 {
        std::thread::sleep(Duration::from_millis(500));
        // 2026-12-23 Batch 49：桥在端口被占时会自己往后找空端口并写 bridge/port —— 每轮重读实际地址再探活（之前一直探旧 base，白等 7.5 秒失败）。
        let cur_base = studio::resolved_svc_url(settings, &data_dir_str);
        if let Some(h) = bridge_health(&cur_base, 2.0) {
            if h.get("home").and_then(|v| v.as_str()) == Some(dst_str.as_str()) {
                return format!("桥已启动（换声引擎 {}）", h.get("engine").and_then(|v| v.as_str()).unwrap_or("就绪"));
            }
        }
    }
    "桥没能起来（不影响学歌，会退回原声）".to_string()
}

/// 同 index.ts ensureVoiceCkpt：把 settings.voice 的模型链接进桥的 exp/voice-import/<id>/；返回 safe ckpt 路径。
pub fn ensure_voice_ckpt(data_dir: &Path, settings: &Value) -> Option<String> {
    // 2026-12-23 Batch 39：干净安装后 settings.voice 还是 null（一键准备只装了默认音色文件，没写 settings.voice）。
    // /studio 与 plan 都回退到 voices 里的默认音色（当前默认 DEFAULT_VOICE_ID=opencpop-1500 → 旧默认 xiaoman-dsvc → 按 addedAt 倒序第一个），但这里原来要求 settings.voice 非空 →
    // 返回 None → 桥没收到 ckpt → 换声引擎按默认 exp/xiaoman63/model_3000.pt 启动（config.yaml 不存在，engine exit code=1）→
    // 6 段 convert 全失败 → voiceEngine=passthrough → 成品是原唱（猫伟草/新用户《暗恋》踩的就是这个）。
    // 现在：settings.voice 为空 → 回退默认音色；显式非法 id（带路径分隔符/..）仍返回 None。
    let raw = settings.get("voice").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let data_dir_str = norm(data_dir);
    let voices = studio::voices_list(&data_dir_str);
    if !raw.is_empty() && (raw.contains('/') || raw.contains('\\') || raw.contains("..")) {
        return None; // 显式非法 id（路径分隔符/..）仍拒绝
    }
    // 2026-12-23 Batch 49：统一解析 = 显式存在 → 当前默认 DEFAULT_VOICE_ID（opencpop-1500）→ 旧默认 xiaoman-dsvc（老用户兼容兜底）→ voices 第一个
    // （显式 id 已不存在时回退默认，不再静默 None 让桥用错模型）。2027-01-01 ⑥：注释对齐现默认音色；xiaoman-dsvc 只作兼容保留，不在默认路径上。
    let v = voices.iter().find(|v| raw.is_empty() == false && v.get("id").and_then(|x| x.as_str()) == Some(raw.as_str()))
        .or_else(|| voices.iter().find(|v| v.get("id").and_then(|x| x.as_str()) == Some(crate::setup_svc::DEFAULT_VOICE_ID)))
        .or_else(|| voices.iter().find(|v| v.get("id").and_then(|x| x.as_str()) == Some("xiaoman-dsvc")))
        .or_else(|| voices.first())?;
    link_voice_ckpt(data_dir, v)
}

/// 2026-12-25 对唱双音色：把指定 id 的音色模型链接进桥的 voice-import/<id>/；只认存在且合法的 id，找不到返回 None（调用方回退当前音色）。
pub fn ensure_voice_ckpt_for(data_dir: &Path, voice_id: &str) -> Option<String> {
    let want = voice_id.trim();
    if want.is_empty() || want.contains('/') || want.contains('\\') || want.contains("..") {
        return None;
    }
    let data_dir_str = norm(data_dir);
    let voices = studio::voices_list(&data_dir_str);
    let v = voices.iter().find(|v| v.get("id").and_then(|x| x.as_str()) == Some(want))?;
    link_voice_ckpt(data_dir, v)
}

/// 把 voices 里的一个音色条目（id + model）链接/复制进桥的 exp/voice-import/<id>/，返回 safe ckpt 路径。
fn link_voice_ckpt(data_dir: &Path, v: &Value) -> Option<String> {
    let id: String = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if id.is_empty() {
        return None;
    }
    let model = v.get("model").and_then(|x| x.as_str())?;
    if !Path::new(model).exists() {
        return None;
    }
    let root = data_dir.join("svc").join("exp");
    let dir = root.join("voice-import").join(id);
    let dst = dir.join("model.pth");
    // 2026-12-23 Batch 48：源模型换了内容（同名/同路径被重训覆盖、或硬链接还指着旧 inode）时刷新 dst；以前只在 dst 不存在时才建链接 → 永远用旧权重。
    let need_refresh = if dst.exists() {
        match (fs::metadata(model).ok(), fs::metadata(&dst).ok()) {
            (Some(a), Some(b)) => a.len() != b.len() || a.modified().ok() != b.modified().ok(),
            _ => true,
        }
    } else { true };
    if need_refresh {
        let _ = fs::create_dir_all(&dir);
        let _ = fs::remove_file(&dst);
        if fs::hard_link(model, &dst).is_err() {
            let _ = fs::copy(model, &dst);
        }
    }
    let cfg_dst = dir.join("config.yaml");
    let cfg_src_for_refresh = Path::new(model).parent().map(|p| p.join("config.yaml"));
    let cfg_stale = match (&cfg_src_for_refresh, fs::metadata(&cfg_dst).ok()) {
        (Some(s), Some(d)) if s.exists() => fs::metadata(s).ok().map(|a| a.len() != d.len() || a.modified().ok() != d.modified().ok()).unwrap_or(false),
        (Some(s), None) if s.exists() => true,
        _ => false,
    };
    if cfg_stale {
        if let Some(src) = &cfg_src_for_refresh { let _ = fs::copy(src, &cfg_dst); }
    }
    if !cfg_dst.exists() {
        let cfg_src = Path::new(model).parent().map(|p| p.join("config.yaml"));
        let mut done = false;
        if let Some(src) = cfg_src {
            if src.exists() && fs::copy(&src, &cfg_dst).is_ok() {
                done = true;
            }
        }
        if !done {
            if let Ok(rd) = fs::read_dir(&root) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy() == "voice-import" {
                        continue;
                    }
                    let c = e.path().join("config.yaml");
                    if c.exists() && fs::copy(&c, &cfg_dst).is_ok() {
                        done = true;
                        break;
                    }
                }
            }
        }
        let _ = done; // DEFAULT_SVC_CONFIG 兜底模板本批未迁
    }
    if dst.exists() { Some(norm(&dst)) } else { None }
}

/// 同 syncSvcModelRemote：桥在用的 ckpt 不同才 POST /reload；fire-and-forget 语义由调用方决定（这里同步等待最多 15s，失败忽略）。
pub fn sync_svc_model(base: &str, token: &str, ckpt: &str) {
    if ckpt.is_empty() {
        return;
    }
    // 2026-12-23 Batch 48：同一路径的权重内容变了（mtime/size 变化）也要 /reload，不能只看 health.ckpt 路径字符串相同就跳过。
    let sig = fs::metadata(ckpt).ok().map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)));
    let mut seen = synced_sigs().lock().unwrap_or_else(|e| e.into_inner());
    let same_sig = sig.is_some() && seen.get(ckpt).copied() == sig;
    if let Some((_, h)) = get_json(&format!("{}/health", base), 1.5) {
        if h.get("ckpt").and_then(|v| v.as_str()) == Some(ckpt) && same_sig {
            return;
        }
    }
    // 2026-12-23 Batch 56：reload 失败（桥刚起/暂忙/401）重试几次，别一次没赶上就静默退回原唱。
    let mut ok = None;
    for attempt in 0..4u64 {
        let code = post_json(&format!("{}/reload", base), token, Some(&json!({"ckpt": ckpt})), 15.0);
        if matches!(code, Some(c) if (200..300).contains(&c)) { ok = code; break; }
        if attempt < 3 { std::thread::sleep(std::time::Duration::from_millis(250 * (attempt + 1))); }
    }
    if let Some(s) = sig {
        if ok.is_some() { seen.insert(ckpt.to_string(), s); }
    }
}

fn synced_sigs() -> &'static std::sync::Mutex<std::collections::HashMap<String, (u64, u64)>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, (u64, u64)>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// 同 restSvcRemote：让桥先把引擎卸掉把显存还给学歌；失败忽略。
pub fn rest_svc(base: &str, token: &str) {
    let _ = post_json(&format!("{}/stop-engine", base), token, None, 8.0);
}

/// 同 stopBridgeNow：翻唱/重跑全部结束后收桥（只关 home 是自己的那把桥）。
pub fn stop_bridge(settings: &Value, data_dir: &Path) -> String {
    let data_dir_str = norm(data_dir);
    let base = studio::resolved_svc_url(settings, &data_dir_str);
    let dst_str = norm(&data_dir.join("bridge"));
    let Some((_, h)) = get_json(&format!("{}/health", base), 1.2) else { return "桥不在".to_string() };
    let pid = h.get("bridgePid").and_then(|v| v.as_i64()).unwrap_or(0);
    let ver = h.get("bridgeVersion").and_then(|v| v.as_i64()).unwrap_or(0);
    if pid <= 0 || h.get("home").and_then(|v| v.as_str()) != Some(dst_str.as_str()) {
        return "桥不在或不是自己的".to_string();
    }
    let token = read_bridge_token(data_dir);
    if ver >= 4 {
        if let Some(code) = post_json(&format!("{}/shutdown", base), &token, None, 6.0) {
            if (200..300).contains(&code) {
                for _ in 0..20 {
                    std::thread::sleep(Duration::from_millis(150));
                    let alive = run_curl("GET", &format!("{}/health", base), &[], None, 0.4).is_some();
                    if !alive {
                        return "桥已收（/shutdown）".to_string();
                    }
                }
            }
        }
    }
    // 旧桥或 /shutdown 没停掉：taskkill /pid pid /F
    let mut c = if cfg!(windows) { Command::new("taskkill") } else { Command::new("kill") };
    if cfg!(windows) { c.args(["/pid", &pid.to_string(), "/F"]); } else { c.args(["-9", &pid.to_string()]); } c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let _ = c.status();
    if cfg!(windows) { "桥已收（taskkill）".to_string() } else { "桥已收（kill）".to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_ckpt_links_existing_model_and_borrows_config() {
        // Batch 58：自包含夹具（临时目录）——不依赖已删的回归库。
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-voice-link-{}-{}", std::process::id(), n));
        let vd = d.join("voices").join("xiaoman-dsvc");
        fs::create_dir_all(&vd).unwrap();
        fs::write(vd.join("model.pth"), b"voice-fixture").unwrap();
        fs::write(vd.join("voice.json"), r#"{"name":"小满","addedAt":1}"#).unwrap();
        let ed = d.join("svc").join("exp").join("xiaoman-dsvc");
        fs::create_dir_all(&ed).unwrap();
        fs::write(ed.join("config.yaml"), b"cfg-fixture").unwrap();
        let settings = serde_json::json!({"voice": "xiaoman-dsvc"});
        let p = ensure_voice_ckpt(&d, &settings).expect("safe ckpt path");
        let p_win = p.replace('/', "\\");
        assert!(p_win.ends_with("svc\\exp\\voice-import\\xiaoman-dsvc\\model.pth"), "{}", p);
        assert!(Path::new(&p).exists());
        let cfg = d.join("svc").join("exp").join("voice-import").join("xiaoman-dsvc").join("config.yaml");
        assert!(cfg.exists());
        assert_eq!(fs::read(&cfg).unwrap(), b"cfg-fixture");
        // 显式非法 id → None
        assert!(ensure_voice_ckpt(&d, &serde_json::json!({"voice": "../x"})).is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn voice_ckpt_falls_back_to_installed_default_when_settings_voice_is_null() {
        // 模拟干净新用户：settings 里 voice 缺失/null；voices/xiaoman-dsvc 已装；svc/exp/xiaoman-dsvc 有 config.yaml
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-voice-fb-{}-{}", std::process::id(), n));
        let vd = d.join("voices").join("xiaoman-dsvc");
        fs::create_dir_all(&vd).unwrap();
        fs::write(vd.join("model.pth"), b"x").unwrap();
        fs::write(vd.join("voice.json"), r#"{"name":"小满","addedAt":1}"#).unwrap();
        let ed = d.join("svc").join("exp").join("xiaoman-dsvc");
        fs::create_dir_all(&ed).unwrap();
        fs::write(ed.join("config.yaml"), b"cfg").unwrap();
        let out = ensure_voice_ckpt(&d, &serde_json::json!({"voice": null}));
        let p = out.expect("fallback ckpt");
        assert!(p.replace('/', "\\").ends_with("svc\\exp\\voice-import\\xiaoman-dsvc\\model.pth"), "{}", p);
        assert!(Path::new(&p).exists());
        assert!(d.join("svc").join("exp").join("voice-import").join("xiaoman-dsvc").join("config.yaml").exists());
        // 没有任何音色时仍返回 None（不崩）
        let empty = std::env::temp_dir().join(format!("xm-voice-none-{}-{}", std::process::id(), n));
        fs::create_dir_all(&empty).unwrap();
        assert!(ensure_voice_ckpt(&empty, &serde_json::json!({})).is_none());
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&empty);
    }

    #[test]
    fn voice_ckpt_prefers_current_default_over_legacy() {
        // 2027-01-01 ⑥：新默认 opencpop-1500 与旧默认 xiaoman-dsvc 都在、settings.voice 为 null 时，优先选当前默认（即使旧默认 addedAt 更新排第一）
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-voice-def-{}-{}", std::process::id(), n));
        for (id, added) in [("opencpop-1500", 1), ("xiaoman-dsvc", 2)] {
            let vd = d.join("voices").join(id);
            fs::create_dir_all(&vd).unwrap();
            fs::write(vd.join("model.pth"), format!("model-{}", id)).unwrap();
            fs::write(vd.join("voice.json"), format!(r#"{{"name":"{}","addedAt":{}}}"#, id, added)).unwrap();
        }
        let out = ensure_voice_ckpt(&d, &serde_json::json!({"voice": null})).expect("default ckpt");
        assert!(out.replace('/', "\\").ends_with("svc\\exp\\voice-import\\opencpop-1500\\model.pth"), "{}", out);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn token_and_stop_bridge_offline_are_safe() {
        // Batch 58：用临时目录，不再依赖回归库。
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let data = std::env::temp_dir().join(format!("xm-bridge-offline-{}-{}", std::process::id(), n));
        fs::create_dir_all(&data).unwrap();
        assert_eq!(read_bridge_token(&data), "");
        let settings = serde_json::json!({"paths": {"svcUrl": "http://127.0.0.1:1"}});
        let r = stop_bridge(&settings, &data);
        assert_eq!(r, "桥不在");
        rest_svc("http://127.0.0.1:1", "");
        sync_svc_model("http://127.0.0.1:1", "", "F:/nope.pt");
        let _ = fs::remove_dir_all(&data);
    }
}
