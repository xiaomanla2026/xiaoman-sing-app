//! 2026-12-22 Phase 3 · Batch 6c-1：换声桥（原 bridge/server.mjs 567 行）纯逻辑基础件。
//!
//! 本轮只落「可单测的桥基础件」，服务循环/子进程与 ensure_bridge 切换留到 6c-2：
//!   - BridgeConfig：从环境变量 + 数据目录推出 HOME/WORK/LOG/ENGINE_LOG/DSVC_HOME/DSVC_PY/DSVC_SERVER/F0_SERVER/
//!     F0_PORT(6845)/ENGINE(127.0.0.1:6844)/IDLE_MS(10 分钟)/F0_IDLE_MS(60 秒)/LOAD_WAIT_MS(240 秒)/CKPT_ROOTS；
//!   - load_token：SVC_BRIDGE_TOKEN 优先；否则 <home>/token 读非空；没有就生成 48 位 hex 用 create_new 原子写，已存在重读（同 server.mjs 竞态语义）；
//!   - ckpt_allowed：只认 .pt/.pth（大小写不敏感）且 resolve 后位于 CKPT_ROOTS 之一内（含相等）；
//!   - pid_alive：Windows 用 kernel32 OpenProcess+GetExitCodeProcess（STILL_ACTIVE=259），其它平台读 /proc 或返回 true；
//!   - parse_multipart：同 server.mjs parseMultipart —— 按 `--boundary` 分块，块头/数据以 `\r\n\r\n` 分界，数据去尾部 `\r\n`，name 取 `name="..."`；
//!   - build_engine_body / convert_fields：同 enginePost/convert —— 引擎 /voiceChangeModel 的 multipart 表单（字段顺序 + sample 文件 + 结尾 --boundary--）。
//!
//! 尚未实现（6c-2）：HTTP 监听 + 鉴权 + /health /adopt /stop-engine /shutdown /reload /f0 /convert、串行队列、DDSP/F0 子进程与 idle 看门狗、
//! multipart 转发到引擎、EADDRINUSE 复用/++端口、宿主 PID 看门狗、以及 bridge.rs 的 ensure_bridge 切到 Rust 桥。

#![allow(dead_code)]

use std::fs;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::io::Read;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command as PCommand, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const BRIDGE_VERSION: i64 = 4;

#[derive(Clone, Debug)]
pub struct BridgeConfig {
    pub home: PathBuf,
    pub work: PathBuf,
    pub log: PathBuf,
    pub engine_log: PathBuf,
    pub dsvc_home: PathBuf,
    pub dsvc_py: PathBuf,
    pub dsvc_server: PathBuf,
    pub f0_server: PathBuf,
    pub f0_port: u16,
    /// 2026-12-23 Batch 49：换声引擎端口（默认 6844；多数据目录并存时由宿主按桥端口错开，避免两个 home 的 engine 撞端口/互相关掉）。
    pub engine_port: u16,
    pub idle_ms: u64,
    pub f0_idle_ms: u64,
    pub load_wait_ms: u64,
    pub ckpt_roots: Vec<PathBuf>,
    pub engine: String,
    pub f0: String,
}

fn env_nonempty(k: &str) -> Option<String> {
    std::env::var(k).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

impl BridgeConfig {
    /// 同 server.mjs 顶部 env 推导。`home` 是桥数据目录（<dataDir>/bridge），`env` 为传入环境（测试可传自定义）。
    pub fn from_home(home: &Path, env: &std::collections::HashMap<String, String>) -> Self {
        let get = |k: &str| env.get(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let num = |k: &str, d: u64| get(k).and_then(|s| s.parse::<u64>().ok()).unwrap_or(d);
        // Windows canonicalize 会返回 \\?\F:\... 前缀；Node 的 bridgeExpRoot/ckpt 白名单都是普通盘符路径，必须去掉前缀再比
        let home_abs = {
            let c = fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
            let s = c.to_string_lossy().to_string();
            PathBuf::from(s.strip_prefix("\\\\?\\").unwrap_or(&s).to_string())
        };
        let work = home.join("work");
        let log = home.join("svc-bridge.log");
        let engine_log = home.join("engine.log");
        let dsvc_home = match get("DSVC_HOME") {
            Some(v) => PathBuf::from(v),
            None => home_abs.parent().map(|p| p.join("svc")).unwrap_or_else(|| home_abs.join("..").join("svc")),
        };
        let dsvc_py = get("DSVC_PY").map(PathBuf::from).unwrap_or_else(|| {
            if cfg!(windows) { dsvc_home.join(".conda").join("python.exe") } else { dsvc_home.join(".conda").join("bin").join("python") }
        });
        let dsvc_server = get("DSVC_SERVER").map(PathBuf::from).unwrap_or_else(|| dsvc_home.join("ddsp63_server.py"));
        let f0_server = get("F0_SERVER").map(PathBuf::from).unwrap_or_else(|| dsvc_home.join("f0_server.py"));
        // 2026-12-23 Batch 49：多 home 隔离——默认按桥实际绑定的 PORT 错开 engine/F0 端口（9881→6844/6845，9882→6846/6847…）；
        // 显式 ENGINE_PORT / F0_PORT 环境变量优先（测试/高级用户可固定）。
        let base_port = num("PORT", 9881) as u16;
        let stride = base_port.saturating_sub(9881) as u32;
        let engine_port: u16 = match get("ENGINE_PORT").and_then(|s| s.parse::<u16>().ok()) {
            Some(v) => v,
            None => (6844u32.saturating_add(stride.saturating_mul(2).min(28000))) as u16,
        };
        let f0_port: u16 = match get("F0_PORT").and_then(|s| s.parse::<u16>().ok()) {
            Some(v) => v,
            None => engine_port.saturating_add(1),
        };
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Some(r) = get("SVC_CKPT_ROOT") {
            roots.push(PathBuf::from(r));
        }
        roots.push(dsvc_home.join("exp"));
        BridgeConfig {
            home: home_abs,
            work,
            log,
            engine_log,
            dsvc_home,
            dsvc_py,
            dsvc_server,
            f0_server,
            f0_port,
            engine_port,
            idle_ms: num("SVC_IDLE_MS", 10 * 60 * 1000),
            // 2026-12-30：f0 服务常驻 5 分钟再回收（原来 60s）。对唱两轨/重跑要在“修音→换声→下一轨修音”之间复用同一个 f0 进程：
            // 否则每轨都要付一次 f0 服务加载 ~13s + RMVPE 首次全曲 ~14s 的冷启动。
            f0_idle_ms: num("SVC_F0_IDLE_MS", 5 * 60 * 1000),
            load_wait_ms: num("SVC_LOAD_WAIT_MS", 240_000),
            ckpt_roots: roots,
            engine: format!("http://127.0.0.1:{}", engine_port),
            f0: format!("http://127.0.0.1:{}", f0_port),
        }
    }
}

fn rand_hex48() -> String {
    // 无需密码学强度也可用的本地令牌：时间纳秒 + pid + 计数 + RandomState 哈希混两轮，取 24 字节=48 hex。
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    static CTR: AtomicU64 = AtomicU64::new(1);
    let mut out = String::new();
    let mut n = 0u64;
    while out.len() < 48 {
        let rs = RandomState::new();
        let mut h = rs.build_hasher();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        h.write_u128(now);
        h.write_u32(std::process::id());
        h.write_u64(CTR.fetch_add(1, Ordering::Relaxed));
        h.write_u64(n);
        out.push_str(&format!("{:016x}", h.finish()));
        n += 1;
    }
    out.truncate(48);
    out
}

/// 同 server.mjs loadToken：env 优先 → 读 token 文件非空 → 没有则原子 create_new 写并返回；EEXIST/写失败时下一轮重读（最多 3 次）→ 兜底随机。
pub fn load_token(home: &Path, env_token: Option<&str>) -> String {
    if let Some(t) = env_token.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        return t.to_string();
    }
    let f = home.join("token");
    for _ in 0..3 {
        if let Ok(t) = fs::read_to_string(&f) {
            let t = t.trim().to_string();
            if !t.is_empty() {
                return t;
            }
        }
        let t = rand_hex48();
        match fs::OpenOptions::new().write(true).create_new(true).open(&f) {
            Ok(mut fh) => {
                let _ = fh.write_all(t.as_bytes());
                return t;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return t,
        }
    }
    rand_hex48()
}

pub fn ckpt_allowed(p: &str, roots: &[PathBuf]) -> bool {
    let low = p.to_ascii_lowercase();
    if !(low.ends_with(".pt") || low.ends_with(".pth")) {
        return false;
    }
    // 非法路径字符（Windows）避免 canonicalize 失败/歧义
    let abs = resolve_path(Path::new(p));
    roots.iter().any(|r| {
        let rr = resolve_path(r);
        abs == rr || abs.starts_with(&rr)
    })
}

/// 解析相对路径里的 .. 与 . （不要求文件存在；不访问文件系统，纯词法）。
pub fn resolve_path(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        use std::path::Component::*;
        match comp {
            Prefix(x) => out.push(x.as_os_str()),
            RootDir => out.push(std::path::MAIN_SEPARATOR.to_string()),
            CurDir => {}
            ParentDir => {
                out.pop();
            }
            Normal(x) => out.push(x),
        }
    }
    let s = out.to_string_lossy().to_string();
    if cfg!(windows) { PathBuf::from(s.to_ascii_lowercase()) } else { out }
}

#[cfg(windows)]
pub fn pid_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> *mut std::ffi::c_void;
        fn CloseHandle(hObject: *mut std::ffi::c_void) -> i32;
        fn GetExitCodeProcess(hProcess: *mut std::ffi::c_void, lpExitCode: *mut u32) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32);
        if h.is_null() {
            // 拒绝访问说明进程存在（EPERM 语义）；其它（不存在等）按死处理
            return std::io::Error::last_os_error().raw_os_error() == Some(5);
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        ok != 0 && code == STILL_ACTIVE
    }
}

#[cfg(not(windows))]
pub fn pid_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    Path::new(&format!("/proc/{}", pid)).exists()
}

/// 同 parseMultipart：按 `--boundary` 切块；块内第一个 `\r\n\r\n` 前是 headers，后面是 data（去掉结尾 \r\n）；name 取 `name="..."`。
pub fn parse_multipart(buf: &[u8], boundary: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let sep = format!("--{}", boundary).into_bytes();
    let find = |hay: &[u8], needle: &[u8], from: usize| -> Option<usize> {
        if from > hay.len() || needle.is_empty() {
            return None;
        }
        hay[from..].windows(needle.len()).position(|w| w == needle).map(|p| p + from)
    };
    let mut idx = match find(buf, &sep, 0) {
        Some(i) => i,
        None => return out,
    };
    loop {
        let next = match find(buf, &sep, idx + sep.len()) {
            Some(n) => n,
            None => break,
        };
        let chunk = &buf[idx + sep.len()..next];
        if let Some(he) = find(chunk, b"\r\n\r\n", 0) {
            let headers = String::from_utf8_lossy(&chunk[..he]).to_string();
            let mut data = &chunk[he + 4..];
            if data.len() >= 2 && &data[data.len() - 2..] == b"\r\n" {
                data = &data[..data.len() - 2];
            }
            let name = headers.find("name=\"").map(|i| {
                let rest = &headers[i + 6..];
                match rest.find('"') {
                    Some(j) => rest[..j].to_string(),
                    None => String::new(),
                }
            }).unwrap_or_default();
            out.push((name, data.to_vec()));
        }
        idx = next;
    }
    out
}

/// /f0 请求体：sample（干声，必填）+ 可选 orig（未分离原曲，作 f0 裁判原曲参考）；顺序 + 结尾同 multipart 规范。
pub fn build_f0_body(data: &[u8], orig: Option<&[u8]>, boundary: &str) -> Vec<u8> {
    let mut body = Vec::with_capacity(data.len() + orig.map(|o| o.len()).unwrap_or(0) + 1024);
    body.extend_from_slice(format!("--{}\r\nContent-Disposition: form-data; name=\"sample\"; filename=\"in.wav\"\r\nContent-Type: audio/wav\r\n\r\n", boundary).as_bytes());
    body.extend_from_slice(data);
    body.extend_from_slice(b"\r\n");
    if let Some(o) = orig {
        body.extend_from_slice(format!("--{}\r\nContent-Disposition: form-data; name=\"orig\"; filename=\"orig.wav\"\r\nContent-Type: audio/wav\r\n\r\n", boundary).as_bytes());
        body.extend_from_slice(o);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{}--\r\n", boundary).as_bytes());
    body
}

/// 同 enginePost：先按顺序拼各普通字段，再拼文件字段（Content-Type: audio/wav），最后 `\r\n--boundary--\r\n`。
pub fn build_engine_body(fields: &[(String, String)], file_field: &str, filename: &str, payload: &[u8], boundary: &str) -> Vec<u8> {
    let mut body = Vec::with_capacity(payload.len() + 1024);
    for (k, v) in fields {
        body.extend_from_slice(format!("--{}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{}\r\n", boundary, k, v).as_bytes());
    }
    body.extend_from_slice(format!("--{}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: audio/wav\r\n\r\n", boundary, file_field, filename).as_bytes());
    body.extend_from_slice(payload);
    body.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());
    body
}

/// 同 convert：sampleRate 44100 / sample_method None / sample_interval 10 / skip_steps 0 / fPitchChange key||0 / sSpeakId 0，
/// f0 非空才带 f0，step 非 0 才带 inferStep（顺序同 TS）。返回引擎 /voiceChangeModel 的 multipart 表单（boundary 由调用方给）。
pub fn convert_fields(key: f64, f0: &str, step: f64, method: &str, t_start: &str) -> Vec<(String, String)> {
    let mut f: Vec<(String, String)> = vec![
        ("sampleRate".into(), "44100".into()),
        ("sample_method".into(), "None".into()),
        ("sample_interval".into(), "10".into()),
        ("skip_steps".into(), "0".into()),
        ("fPitchChange".into(), fmt_num(if key == 0.0 || !key.is_finite() { 0.0 } else { key })),
        ("sSpeakId".into(), "0".into()),
    ];
    if !f0.is_empty() {
        f.push(("f0".into(), f0.to_string()));
    }
    if step != 0.0 && step.is_finite() {
        f.push(("inferStep".into(), fmt_num(step)));
    }
    // 2026-12-30: 推理采样器 / 起点 t_start（可选；空或非法值不发，让引擎用配置默认 euler / 0.0）
    let m = method.trim().to_ascii_lowercase();
    if m == "euler" || m == "rk4" {
        f.push(("method".into(), m));
    }
    let ts = t_start.trim();
    if let Ok(v) = ts.parse::<f64>() {
        if v.is_finite() && (0.0..=1.0).contains(&v) {
            f.push(("tStart".into(), ts.to_string()));
        }
    }
    f
}

fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 9.0e15 { format!("{}", n as i64) } else { format!("{}", n) }
}

pub fn new_boundary() -> String {
    format!("----svcbridge{}", &rand_hex48()[..16])
}

pub fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

pub fn idle_stop_due(now: u128, last_used: u128, idle_ms: u64, busy: bool) -> bool {
    // 同 30s 定时器：busy>0 刷新 lastUsed；lastUsed 0 视为现在开始计时；差值 >= IDLE_MS 才停
    !busy && last_used != 0 && now.saturating_sub(last_used) >= idle_ms as u128
}

pub fn idle_tick(now: u128, last_used: u128, busy: bool) -> u128 {
    if busy || last_used == 0 { now } else { last_used }
}

pub fn duration_from_env(v: Option<&str>, default_ms: u64) -> Duration {
    Duration::from_millis(v.and_then(|s| s.parse::<u64>().ok()).unwrap_or(default_ms))
}

// ====================== 6c-2：常驻桥服务（/health /adopt /stop-engine /shutdown /reload /f0 /convert） ======================
// 进程入口：xiaoman-rust-shell.exe --svc-bridge <home>（main.rs 在 Tauri 初始化前拦截）。

static LOG_LOCK: Mutex<()> = Mutex::new(());

fn iso_utc(ms: u128) -> String {
    let secs = (ms / 1000) as i64;
    let millis = (ms % 1000) as u32;
    let days = secs.div_euclid(86400);
    let sod = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", y, m, d, sod / 3600, (sod % 3600) / 60, sod % 60, millis)
}

fn log_line(path: &Path, msg: &str) {
    let _g = LOG_LOCK.lock();
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {}", iso_utc(now_ms()), msg);
    }
}

struct RtState {
    engine: Option<Child>,
    engine_pid: u32,
    engine_ready: bool,
    f0: Option<Child>,
    f0_pid: u32,
    f0_ready: bool,
    ckpt: String,
    last_used: u128,
    f0_last_used: u128,
    busy: u32,
    last_error: Option<String>,
}

struct BridgeSrv {
    cfg: BridgeConfig,
    token: String,
    parents: Mutex<Vec<i32>>,
    state: Mutex<RtState>,
    queue: Mutex<()>,
    home_health: String,
    parent_pid: i32,
}

impl BridgeSrv {
    fn log(&self, msg: &str) {
        log_line(&self.cfg.log, msg);
    }
}

fn sock(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

fn decode_chunked(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let Some(pos) = data.windows(2).position(|w| w == b"\r\n") else { break };
        let line = String::from_utf8_lossy(&data[..pos]);
        let Ok(n) = usize::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16) else { break };
        data = &data[pos + 2..];
        if n == 0 || data.len() < n { break; }
        out.extend_from_slice(&data[..n]);
        data = &data[n..];
        if data.starts_with(b"\r\n") { data = &data[2..]; }
    }
    out
}

/// 本机 HTTP/1.1 客户端（Connection: close，读完整响应）。用于探活引擎/F0 与转发 /voiceChangeModel、/f0。
fn http_req(port: u16, method: &str, path: &str, headers: &[(String, String)], body: &[u8], timeout: Duration) -> Result<(u16, Vec<u8>), String> {
    let conn_to = timeout.min(Duration::from_secs(5));
    let mut s = TcpStream::connect_timeout(&sock(port), conn_to).map_err(|e| format!("connect: {}", e))?;
    let _ = s.set_read_timeout(Some(timeout));
    let _ = s.set_write_timeout(Some(timeout));
    let mut head = format!("{} {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nContent-Length: {}\r\n", method, path, port, body.len());
    for (k, v) in headers {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    head.push_str("\r\n");
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(body)).and_then(|_| s.flush()).map_err(|e| format!("write: {}", e))?;
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).map_err(|e| format!("read: {}", e))?;
    let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") else { return Err("bad response".to_string()); };
    let hs = String::from_utf8_lossy(&buf[..pos]).to_string();
    let status = hs.split_whitespace().nth(1).and_then(|x| x.parse::<u16>().ok()).ok_or_else(|| "bad status".to_string())?;
    let mut b = buf[pos + 4..].to_vec();
    if hs.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        b = decode_chunked(&b);
    }
    Ok((status, b))
}

fn auth_headers(token: &str) -> Vec<(String, String)> {
    vec![("x-svc-token".to_string(), token.to_string())]
}

fn probe_port(port: u16, token: &str) -> bool {
    matches!(http_req(port, "GET", "/health", &auth_headers(token), b"", Duration::from_millis(1500)), Ok((200, _)))
}

fn remote_pid(port: u16, token: &str) -> u32 {
    if let Ok((200, b)) = http_req(port, "GET", "/health", &auth_headers(token), b"", Duration::from_millis(1500)) {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&b) {
            return v.get("pid").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        }
    }
    0
}

fn spawn_log_pipe<R: Read + Send + 'static>(mut r: R, path: PathBuf) {
    thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match r.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let _g = LOG_LOCK.lock();
                    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
                        let _ = f.write_all(&buf[..n]);
                    }
                }
            }
        }
    });
}

fn stop_engine(srv: &BridgeSrv, why: &str) {
    let (child, pid) = {
        let mut st = srv.state.lock().unwrap();
        let pid = st.engine_pid;
        let c = st.engine.take();
        st.engine_pid = 0;
        st.engine_ready = false;
        st.last_used = 0;
        (c, pid)
    };
    srv.log(&format!("{}，stopping engine{}", why, if pid > 0 { format!(" pid={}", pid) } else { String::new() }));
    if let Some(mut c) = child {
        let _ = c.kill();
        let _ = c.wait();
    } else {
        let _ = http_req(srv.cfg.engine_port, "POST", "/shutdown", &auth_headers(&srv.token), b"", Duration::from_millis(3000));
    }
    for _ in 0..15 {
        if !probe_port(srv.cfg.engine_port, &srv.token) {
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
}

fn stop_f0(srv: &BridgeSrv, why: &str) {
    let port = srv.cfg.f0_port;
    let (child, pid) = {
        let mut st = srv.state.lock().unwrap();
        let pid = st.f0_pid;
        let c = st.f0.take();
        st.f0_pid = 0;
        st.f0_ready = false;
        st.f0_last_used = 0;
        (c, pid)
    };
    srv.log(&format!("{}，stopping f0 service{}", why, if pid > 0 { format!(" pid={}", pid) } else { String::new() }));
    if let Some(mut c) = child {
        let _ = c.kill();
        let _ = c.wait();
    } else {
        let _ = http_req(port, "POST", "/shutdown", &auth_headers(&srv.token), b"", Duration::from_millis(3000));
    }
    for _ in 0..15 {
        if !probe_port(port, &srv.token) {
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
}

fn start_engine(srv: &BridgeSrv) -> Result<(), String> {
    if probe_port(srv.cfg.engine_port, &srv.token) {
        let pid = remote_pid(srv.cfg.engine_port, &srv.token);
        {
            let mut st = srv.state.lock().unwrap();
            st.engine_ready = true;
            st.engine_pid = pid;
        }
        srv.log(&format!("engine already listening, reuse{}", if pid > 0 { format!(" pid={}", pid) } else { String::new() }));
        return Ok(());
    }
    srv.log("engine starting (loading model)");
    let ckpt = srv.state.lock().unwrap().ckpt.clone();
    let mut c = PCommand::new(&srv.cfg.dsvc_py);
    c.arg("-u").arg(&srv.cfg.dsvc_server).current_dir(&srv.cfg.dsvc_home);
    if !ckpt.is_empty() {
        c.env("DSVC_CKPT", &ckpt);
    }
    // ddsp63_server.py 读 DSVC_PORT（默认 6844）；按本桥的 engine_port 传，多个 home 的引擎各自独立端口。
    c.env("DSVC_PORT", srv.cfg.engine_port.to_string());
    c.env("SVC_ENGINE_TOKEN", &srv.token).env("MIOPEN_FIND_MODE", "FAST").env("MIOPEN_DEBUG_DISABLE_FIND_DB", "1");
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) => {
            let msg = format!("engine spawn error: {}", e);
            srv.log(&msg);
            srv.state.lock().unwrap().last_error = Some(msg.clone());
            return Err(msg);
        }
    };
    let pid = child.id();
    if let Some(o) = child.stdout.take() {
        spawn_log_pipe(o, srv.cfg.engine_log.clone());
    }
    if let Some(e) = child.stderr.take() {
        spawn_log_pipe(e, srv.cfg.engine_log.clone());
    }
    {
        let mut st = srv.state.lock().unwrap();
        st.engine = Some(child);
        st.engine_pid = pid;
        st.engine_ready = false;
    }
    let t0 = Instant::now();
    while t0.elapsed().as_millis() < srv.cfg.load_wait_ms as u128 {
        thread::sleep(Duration::from_millis(1000));
        if probe_port(srv.cfg.engine_port, &srv.token) {
            let mut st = srv.state.lock().unwrap();
            st.engine_ready = true;
            srv.log(&format!("engine ready in {}ms", t0.elapsed().as_millis()));
            return Ok(());
        }
        let exited = {
            let mut st = srv.state.lock().unwrap();
            if let Some(ch) = st.engine.as_mut() {
                match ch.try_wait() {
                    Ok(Some(status)) => Some(status.code()),
                    _ => None,
                }
            } else {
                None
            }
        };
        if let Some(code) = exited {
            srv.log(&format!("engine exit code={}", code.map(|c| c.to_string()).unwrap_or_else(|| "null".to_string())));
            let mut st = srv.state.lock().unwrap();
            st.engine = None;
            st.engine_pid = 0;
            st.engine_ready = false;
            return Err("engine died during load, see engine.log".to_string());
        }
    }
    Err("engine load timeout".to_string())
}

fn start_f0(srv: &BridgeSrv) -> Result<(), String> {
    let port = srv.cfg.f0_port;
    if probe_port(port, &srv.token) {
        let pid = remote_pid(port, &srv.token);
        {
            let mut st = srv.state.lock().unwrap();
            st.f0_ready = true;
            st.f0_pid = pid;
        }
        srv.log(&format!("f0 service already listening, reuse{}", if pid > 0 { format!(" pid={}", pid) } else { String::new() }));
        return Ok(());
    }
    if !srv.cfg.f0_server.exists() {
        return Err(format!("f0_server.py not found: {}", srv.cfg.f0_server.to_string_lossy()));
    }
    srv.log("f0 service starting (lightweight pitch extractor only)");
    let ckpt = srv.state.lock().unwrap().ckpt.clone();
    let mut c = PCommand::new(&srv.cfg.dsvc_py);
    c.arg("-u").arg(&srv.cfg.f0_server).current_dir(&srv.cfg.dsvc_home);
    if !ckpt.is_empty() {
        c.env("DSVC_CKPT", &ckpt);
    }
    let pitch = std::env::var("DSVC_PITCH").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "judge".to_string());
    c.env("DSVC_PITCH", pitch).env("F0_PORT", port.to_string()).env("SVC_ENGINE_TOKEN", &srv.token).env("MIOPEN_FIND_MODE", "FAST").env("MIOPEN_DEBUG_DISABLE_FIND_DB", "1");
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) => {
            let msg = format!("f0 spawn error: {}", e);
            srv.log(&msg);
            srv.state.lock().unwrap().last_error = Some(msg.clone());
            return Err(msg);
        }
    };
    let pid = child.id();
    if let Some(o) = child.stdout.take() {
        spawn_log_pipe(o, srv.cfg.engine_log.clone());
    }
    if let Some(e) = child.stderr.take() {
        spawn_log_pipe(e, srv.cfg.engine_log.clone());
    }
    {
        let mut st = srv.state.lock().unwrap();
        st.f0 = Some(child);
        st.f0_pid = pid;
        st.f0_ready = false;
    }
    let t0 = Instant::now();
    while t0.elapsed().as_millis() < srv.cfg.load_wait_ms as u128 {
        thread::sleep(Duration::from_millis(500));
        if probe_port(port, &srv.token) {
            let mut st = srv.state.lock().unwrap();
            st.f0_ready = true;
            srv.log(&format!("f0 ready in {}ms", t0.elapsed().as_millis()));
            return Ok(());
        }
        let exited = {
            let mut st = srv.state.lock().unwrap();
            if let Some(ch) = st.f0.as_mut() {
                match ch.try_wait() {
                    Ok(Some(status)) => Some(status.code()),
                    _ => None,
                }
            } else {
                None
            }
        };
        if let Some(code) = exited {
            srv.log(&format!("f0 exit code={}", code.map(|c| c.to_string()).unwrap_or_else(|| "null".to_string())));
            let mut st = srv.state.lock().unwrap();
            st.f0 = None;
            st.f0_pid = 0;
            st.f0_ready = false;
            return Err("f0 service died during load, see engine.log".to_string());
        }
    }
    Err("f0 service load timeout".to_string())
}

fn ensure_engine(srv: &BridgeSrv) -> Result<(), String> {
    if srv.state.lock().unwrap().engine_ready {
        return Ok(());
    }
    start_engine(srv)
}

fn ensure_f0(srv: &BridgeSrv) -> Result<(), String> {
    if srv.state.lock().unwrap().f0_ready {
        return Ok(());
    }
    start_f0(srv)
}

/// 同 JS enqueue：busy+1 → 等串行锁 → 执行 → busy-1。
fn enqueue<T>(srv: &BridgeSrv, f: impl FnOnce() -> T) -> T {
    {
        let mut st = srv.state.lock().unwrap();
        st.busy += 1;
    }
    let _guard = srv.queue.lock().unwrap();
    let r = f();
    {
        let mut st = srv.state.lock().unwrap();
        st.busy = st.busy.saturating_sub(1);
    }
    r
}

fn truncate_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn convert_work(srv: &BridgeSrv, buf: Vec<u8>, key: f64, f0: String, step: f64, method: String, t_start: String) -> Result<Vec<u8>, String> {
    ensure_engine(srv)?;
    {
        let mut st = srv.state.lock().unwrap();
        st.last_used = now_ms();
    }
    let fields = convert_fields(key, &f0, step, &method, &t_start);
    let boundary = new_boundary();
    let body = build_engine_body(&fields, "sample", "in.wav", &buf, &boundary);
    let headers = vec![
        ("content-type".to_string(), format!("multipart/form-data; boundary={}", boundary)),
        ("content-length".to_string(), body.len().to_string()),
        ("x-svc-token".to_string(), srv.token.clone()),
    ];
    let (status, out) = http_req(srv.cfg.engine_port, "POST", "/voiceChangeModel", &headers, &body, Duration::from_secs(900)).map_err(|e| format!("engine {}", e))?;
    if status != 200 {
        return Err(format!("engine {} {}", status, truncate_chars(&String::from_utf8_lossy(&out), 300)));
    }
    Ok(out)
}

fn f0_work(srv: &BridgeSrv, data: Vec<u8>, orig: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    {
        let mut st = srv.state.lock().unwrap();
        st.f0_last_used = now_ms();
    }
    if !srv.cfg.f0_server.exists() {
        {
            let mut st = srv.state.lock().unwrap();
            st.last_used = now_ms();
        }
        ensure_engine(srv)?;
        let boundary = new_boundary();
        let body = build_engine_body(&[], "sample", "in.wav", &data, &boundary);
        let headers = vec![
            ("content-type".to_string(), format!("multipart/form-data; boundary={}", boundary)),
            ("content-length".to_string(), body.len().to_string()),
            ("x-svc-token".to_string(), srv.token.clone()),
        ];
        let (status, out) = http_req(srv.cfg.engine_port, "POST", "/f0", &headers, &body, Duration::from_secs(180)).map_err(|e| format!("engine {}", e))?;
        if status != 200 {
            return Err(format!("engine {} {}", status, truncate_chars(&String::from_utf8_lossy(&out), 200)));
        }
        return Ok(out);
    }
    ensure_f0(srv)?;
    let port = srv.cfg.f0_port;
    let boundary = new_boundary();
    let body = build_f0_body(&data, orig.as_deref(), &boundary);
    let headers = vec![
        ("content-type".to_string(), format!("multipart/form-data; boundary={}", boundary)),
        ("content-length".to_string(), body.len().to_string()),
        ("x-svc-token".to_string(), srv.token.clone()),
    ];
    let (status, out) = http_req(port, "POST", "/f0", &headers, &body, Duration::from_secs(300)).map_err(|e| format!("f0 {}", e))?;
    if status != 200 {
        return Err(format!("f0 {} {}", status, truncate_chars(&String::from_utf8_lossy(&out), 200)));
    }
    Ok(out)
}

fn status_reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "OK",
    }
}

fn respond(stream: &mut TcpStream, status: u16, ctype: &str, extra: &[(String, String)], body: &[u8]) {
    let mut head = format!("HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n", status, status_reason(status), ctype, body.len());
    for (k, v) in extra {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn respond_json(stream: &mut TcpStream, status: u16, v: &serde_json::Value) {
    respond(stream, status, "application/json", &[], v.to_string().as_bytes());
}

struct Req {
    method: String,
    path: String,
    headers: std::collections::HashMap<String, String>,
    body: Vec<u8>,
}

fn read_req(stream: &mut TcpStream) -> Option<Req> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 65536];
    let hdr_end = loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p;
        }
        if buf.len() > 1_000_000 {
            return None;
        }
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..hdr_end]).to_string();
    let mut lines = head.split("\r\n");
    let first = lines.next()?;
    let mut fp = first.split_whitespace();
    let method = fp.next()?.to_string();
    let path = fp.next()?.to_string();
    let mut headers = std::collections::HashMap::new();
    for l in lines {
        if let Some(i) = l.find(':') {
            headers.insert(l[..i].trim().to_ascii_lowercase(), l[i + 1..].trim().to_string());
        }
    }
    let mut rest: Vec<u8> = buf[hdr_end + 4..].to_vec();
    if headers.get("expect").map(|v| v.eq_ignore_ascii_case("100-continue")).unwrap_or(false) {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }
    let chunked = headers.get("transfer-encoding").map(|v| v.to_ascii_lowercase().contains("chunked")).unwrap_or(false);
    let clen: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let body;
    if chunked {
        loop {
            let mut decoded = Vec::new();
            let mut data: &[u8] = &rest;
            let mut complete = false;
            loop {
                let Some(pos) = data.windows(2).position(|w| w == b"\r\n") else { break };
                let line = String::from_utf8_lossy(&data[..pos]);
                let Ok(n) = usize::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16) else { break };
                data = &data[pos + 2..];
                if n == 0 {
                    complete = true;
                    break;
                }
                if data.len() < n + 2 {
                    break;
                }
                decoded.extend_from_slice(&data[..n]);
                data = &data[n + 2..];
            }
            if complete {
                body = decoded;
                break;
            }
            let n = stream.read(&mut tmp).ok()?;
            if n == 0 {
                return None;
            }
            rest.extend_from_slice(&tmp[..n]);
        }
    } else {
        while rest.len() < clen {
            let n = stream.read(&mut tmp).ok()?;
            if n == 0 {
                break;
            }
            rest.extend_from_slice(&tmp[..n]);
        }
        rest.truncate(clen);
        body = rest;
    }
    Some(Req { method, path, headers, body })
}

fn boundary_of(ct: &str) -> Option<String> {
    // 同 /boundary=(.+)$/
    let i = ct.find("boundary=")?;
    let b = ct[i + 9..].trim();
    if b.is_empty() { None } else { Some(b.to_string()) }
}

fn handle_conn(srv: &Arc<BridgeSrv>, mut stream: TcpStream) {
    let Some(req) = read_req(&mut stream) else { return };
    let url = req.path.split('?').next().unwrap_or("/").to_string();
    if url != "/health" && req.headers.get("x-svc-token").map(|s| s.as_str()) != Some(srv.token.as_str()) {
        return respond_json(&mut stream, 401, &serde_json::json!({"error": "unauthorized"}));
    }
    let method = req.method.as_str();
    if method == "GET" && url == "/health" {
        let (engine_ready, f0_ready, f0_pid, pid, ckpt, last_used, last_error) = {
            let st = srv.state.lock().unwrap();
            (st.engine_ready, st.f0_ready, st.f0_pid, st.engine_pid, st.ckpt.clone(), st.last_used, st.last_error.clone())
        };
        let now = now_ms();
        let model = if ckpt.is_empty() { "待加载".to_string() } else { Path::new(&ckpt).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| ckpt.clone()) };
        let parents = srv.parents.lock().unwrap().clone();
        let h = serde_json::json!({
            "ready": true,
            "engine": "ddsp63",
            "model": model,
            "engineWarm": engine_ready,
            "f0Warm": f0_ready,
            "f0Pid": f0_pid,
            "ckpt": if ckpt.is_empty() { serde_json::Value::Null } else { serde_json::json!(ckpt) },
            "home": srv.home_health,
            "idleMs": if last_used > 0 { serde_json::json!(now.saturating_sub(last_used)) } else { serde_json::Value::Null },
            "pid": pid,
            "bridgePid": std::process::id(),
            "bridgeVersion": BRIDGE_VERSION,
            "parentPid": srv.parent_pid,
            "parentPids": parents,
            "lastError": match last_error { Some(e) => serde_json::json!(e), None => serde_json::Value::Null },
        });
        return respond_json(&mut stream, 200, &h);
    }
    if method == "POST" && url == "/adopt" {
        let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_else(|_| serde_json::json!({}));
        let pid = v.get("pid").and_then(|x| x.as_i64()).unwrap_or(0);
        if pid <= 0 {
            return respond_json(&mut stream, 400, &serde_json::json!({"error": "bad pid"}));
        }
        let pids = {
            let mut p = srv.parents.lock().unwrap();
            if !p.contains(&(pid as i32)) {
                p.push(pid as i32);
            }
            p.clone()
        };
        srv.log(&format!("adopted parent process {}; parents={}", pid, pids.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")));
        return respond_json(&mut stream, 200, &serde_json::json!({"ok": true, "parentPids": pids}));
    }
    if (method == "GET" || method == "POST") && url == "/stop-engine" {
        // 2026-12-30：默认只停换声 engine，不再顺手杀 f0 服务——同一首歌的下一轨修音（对唱两轨）直接复用热着的 f0 进程。
        // 本地 CREPE 兜底前需要腾显存时调用方带 ?f0=1 才连 f0 一起停；f0 自己也按 f0_idle_ms（5 分钟）空闲回收。
        enqueue(srv, || stop_engine(srv, "stopped by request"));
        if req.path.contains("f0=1") {
            enqueue(srv, || stop_f0(srv, "stopped by request"));
        }
        return respond_json(&mut stream, 200, &serde_json::json!({"ok": true}));
    }
    if method == "POST" && url == "/shutdown" {
        srv.log("shutdown requested");
        respond_json(&mut stream, 200, &serde_json::json!({"ok": true}));
        let srv2 = srv.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(80));
            enqueue(&srv2, || stop_engine(&srv2, "bridge shutdown"));
            enqueue(&srv2, || stop_f0(&srv2, "bridge shutdown"));
            std::process::exit(0);
        });
        return;
    }
    if method == "POST" && url == "/reload" {
        let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_else(|_| serde_json::json!({}));
        let ckpt = v.get("ckpt").and_then(|x| x.as_str()).map(|s| s.trim().to_string()).unwrap_or_default();
        if ckpt.is_empty() {
            return respond_json(&mut stream, 400, &serde_json::json!({"error": "缺 ckpt：要一个 .pt 的绝对路径"}));
        }
        if !Path::new(&ckpt).exists() {
            return respond_json(&mut stream, 400, &serde_json::json!({"error": format!("这个路径上没有文件：{}", ckpt)}));
        }
        if !ckpt_allowed(&ckpt, &srv.cfg.ckpt_roots) {
            let roots = srv.cfg.ckpt_roots.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>().join(" 或 ");
            return respond_json(&mut stream, 400, &serde_json::json!({"error": format!("ckpt 只能是模型目录下的 .pt/.pth：{}", roots)}));
        }
        srv.state.lock().unwrap().ckpt = ckpt.clone();
        enqueue(srv, || stop_engine(srv, "switch model"));
        srv.log(&format!("ckpt -> {}（下次换声时加载）", ckpt));
        return respond_json(&mut stream, 200, &serde_json::json!({"ok": true, "ckpt": ckpt, "warm": false}));
    }
    if method == "POST" && url == "/f0" {
        let ct = req.headers.get("content-type").cloned().unwrap_or_default();
        let Some(boundary) = boundary_of(&ct) else {
            return respond_json(&mut stream, 400, &serde_json::json!({"error": "不是 multipart 请求"}));
        };
        let parts = parse_multipart(&req.body, &boundary);
        let Some((_, data)) = parts.iter().find(|(n, d)| n == "file" && !d.is_empty()).map(|(n, d)| (n.clone(), d.clone())) else {
            return respond_json(&mut stream, 400, &serde_json::json!({"error": "没收到 file 字段"}));
        };
        let orig: Option<Vec<u8>> = parts.iter().find(|(n, d)| n == "orig" && !d.is_empty()).map(|(_, d)| d.clone());
        let bytes = data.len();
        let orig_bytes = orig.as_ref().map(|o| o.len()).unwrap_or(0);
        let result = enqueue(srv, || f0_work(srv, data, orig));
        match result {
            Ok(out) => {
                respond(&mut stream, 200, "application/json", &[], &out);
                srv.log(&format!("f0 ok bytes={} orig={}", bytes, orig_bytes));
            }
            Err(e) => {
                let msg = truncate_chars(&e, 300);
                srv.state.lock().unwrap().last_error = Some(msg.clone());
                srv.log(&format!("f0 fail {}", msg));
                respond_json(&mut stream, 500, &serde_json::json!({"error": msg}));
            }
        }
        return;
    }
    if method == "POST" && url == "/convert" {
        let started = now_ms();
        let ct = req.headers.get("content-type").cloned().unwrap_or_default();
        let Some(boundary) = boundary_of(&ct) else {
            return respond_json(&mut stream, 400, &serde_json::json!({"error": "不是 multipart 请求"}));
        };
        let parts = parse_multipart(&req.body, &boundary);
        let Some((_, data)) = parts.iter().find(|(n, _)| n == "file").filter(|(_, d)| !d.is_empty()).cloned() else {
            return respond_json(&mut stream, 400, &serde_json::json!({"error": "没收到 file 字段"}));
        };
        let part_text = |name: &str| -> String {
            parts.iter().find(|(n, _)| n == name).map(|(_, d)| String::from_utf8_lossy(d).to_string()).unwrap_or_default()
        };
        let pitch: f64 = part_text("pitch").trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0);
        let step: f64 = part_text("inferStep").trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0);
        let method_raw = part_text("method").trim().to_ascii_lowercase();
        let method = if method_raw == "euler" || method_raw == "rk4" { method_raw } else { String::new() };
        let t_start_raw = part_text("tStart").trim().to_string();
        let t_start = match t_start_raw.parse::<f64>() {
            Ok(v) if v.is_finite() && (0.0..=1.0).contains(&v) => t_start_raw.clone(),
            _ => String::new(),
        };
        let f0 = part_text("f0");
        let warm = srv.state.lock().unwrap().engine_ready;
        srv.log(&format!("convert in bytes={} pitch={} f0={} warm={}", data.len(), fmt_num(pitch), f0.chars().count(), warm));
        let result = enqueue(srv, || convert_work(srv, data, pitch, f0, step, method, t_start));
        match result {
            Ok(audio) => {
                srv.state.lock().unwrap().last_error = None;
                let ms = now_ms().saturating_sub(started);
                srv.log(&format!("convert ok bytes={} ms={}", audio.len(), ms));
                let extra = vec![(
                    "Content-Disposition".to_string(),
                    format!("inline; filename=\"out.wav\""),
                )];
                let _ = extra;
                respond(&mut stream, 200, "audio/wav", &[], &audio);
            }
            Err(e) => {
                let msg = truncate_chars(&e, 300);
                srv.state.lock().unwrap().last_error = Some(msg.clone());
                srv.log(&format!("convert fail {}", msg));
                respond_json(&mut stream, 500, &serde_json::json!({"error": msg}));
            }
        }
        return;
    }
    respond_json(&mut stream, 404, &serde_json::json!({"error": "not found"}));
}

/// 桥进程入口（由 main.rs 在 `--svc-bridge <home>` 时调用；正常不返回，退出走 process::exit）。
pub fn run_bridge_cli(home: &Path) {
    let env: HashMap<String, String> = std::env::vars().collect();
    let cfg = BridgeConfig::from_home(home, &env);
    let _ = fs::create_dir_all(&cfg.work);
    let token = load_token(home, env.get("SVC_BRIDGE_TOKEN").map(|s| s.as_str()));
    let parent_pid: i32 = env.get("DSH_BRIDGE_PARENT_PID").and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let mut ps = Vec::new();
    if parent_pid > 0 {
        ps.push(parent_pid);
    }
    let home_health = crate::studio::norm_path(home);
    let srv = Arc::new(BridgeSrv {
        cfg,
        token,
        parents: Mutex::new(ps),
        state: Mutex::new(RtState {
            engine: None, engine_pid: 0, engine_ready: false,
            f0: None, f0_pid: 0, f0_ready: false,
            ckpt: env.get("DSVC_CKPT").map(|s| s.trim().to_string()).unwrap_or_default(),
            last_used: 0, f0_last_used: 0, busy: 0, last_error: None,
        }),
        queue: Mutex::new(()),
        home_health,
        parent_pid,
    });
    let base_port: u16 = env.get("PORT").and_then(|s| s.trim().parse::<u16>().ok()).unwrap_or(9881);
    let mut port = base_port;
    let listener = loop {
        match TcpListener::bind(sock(port)) {
            Ok(l) => {
                let _ = fs::write(srv.cfg.home.join("port"), port.to_string());
                srv.log(&format!("listening on 127.0.0.1:{}", port));
                break l;
            }
            Err(_e) if port < base_port.saturating_add(20) => {
                // 端口被占：先探是不是本 home 同版本桥，是就退出复用；否则 ++
                let mut h: Option<serde_json::Value> = None;
                for _ in 0..5 {
                    if let Ok((_, b)) = http_req(port, "GET", "/health", &[], b"", Duration::from_millis(700)) {
                        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&b) {
                            if v.get("bridgePid").is_some() {
                                h = Some(v);
                                break;
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(250));
                }
                if let Some(v) = h {
                    if v.get("home").and_then(|x| x.as_str()) == Some(srv.home_health.as_str()) && v.get("bridgeVersion").and_then(|x| x.as_i64()) == Some(BRIDGE_VERSION) {
                        srv.log(&format!("another bridge of this home already on {} (pid={}), exiting to reuse it", port, v.get("bridgePid").and_then(|x| x.as_i64()).unwrap_or(0)));
                        std::process::exit(0);
                    }
                }
                srv.log(&format!("port {} taken by another program, trying {}", port, port + 1));
                port += 1;
                thread::sleep(Duration::from_millis(60));
            }
            Err(e) => {
                srv.log(&format!("listen fail {}", e));
                std::process::exit(1);
            }
        }
    };
    // 30 秒 idle 定时器：引擎 10 分钟空闲 / F0 60 秒空闲停；busy>0 或 last_used=0 时刷新为 now
    {
        let srv_i = srv.clone();
        thread::spawn(move || loop {
            thread::sleep(Duration::from_secs(30));
            let now = now_ms();
            let (er, fr, busy) = {
                let mut st = srv_i.state.lock().unwrap();
                let busy = st.busy > 0;
                if st.engine_ready {
                    if busy || st.last_used == 0 {
                        st.last_used = now;
                    }
                }
                if st.f0_ready {
                    if busy || st.f0_last_used == 0 {
                        st.f0_last_used = now;
                    }
                }
                (st.engine_ready, st.f0_ready, busy)
            };
            if !busy {
                let now = now_ms();
                let engine_due = {
                    let st = srv_i.state.lock().unwrap();
                    st.engine_ready && st.last_used != 0 && now.saturating_sub(st.last_used) >= srv_i.cfg.idle_ms as u128
                };
                if engine_due {
                    let srv2 = srv_i.clone();
                    thread::spawn(move || {
                        enqueue(&srv2, || {
                            let st = srv2.state.lock().unwrap();
                            let secs = now_ms().saturating_sub(st.last_used) / 1000;
                            drop(st);
                            stop_engine(&srv2, &format!("idle {}s", secs));
                        });
                    });
                }
                let f0_due = {
                    let st = srv_i.state.lock().unwrap();
                    st.f0_ready && st.f0_last_used != 0 && now.saturating_sub(st.f0_last_used) >= srv_i.cfg.f0_idle_ms as u128
                };
                if f0_due {
                    let srv2 = srv_i.clone();
                    thread::spawn(move || {
                        enqueue(&srv2, || {
                            let st = srv2.state.lock().unwrap();
                            let secs = now_ms().saturating_sub(st.f0_last_used) / 1000;
                            drop(st);
                            stop_f0(&srv2, &format!("idle {}s", secs));
                        });
                    });
                }
            }
            let _ = er;
            let _ = fr;
        });
    }
    // 子进程意外退出监视（1s）：清掉 ready/pid，下一次 convert 自动重启
    {
        let srv_m = srv.clone();
        thread::spawn(move || loop {
            thread::sleep(Duration::from_secs(1));
            let (er, ep, fr, fp) = {
                let st = srv_m.state.lock().unwrap();
                (st.engine_ready, st.engine_pid, st.f0_ready, st.f0_pid)
            };
            if er && ep > 0 && !pid_alive(ep as i32) {
                let mut st = srv_m.state.lock().unwrap();
                if st.engine_ready && st.engine_pid == ep {
                    if let Some(mut c) = st.engine.take() {
                        let _ = c.try_wait();
                    }
                    st.engine_pid = 0;
                    st.engine_ready = false;
                }
                drop(st);
                srv_m.log("engine exit code=null");
            }
            if fr && fp > 0 && !pid_alive(fp as i32) {
                let mut st = srv_m.state.lock().unwrap();
                if st.f0_ready && st.f0_pid == fp {
                    if let Some(mut c) = st.f0.take() {
                        let _ = c.try_wait();
                    }
                    st.f0_pid = 0;
                    st.f0_ready = false;
                }
                drop(st);
                srv_m.log("f0 exit code=null");
            }
        });
    }
    // 宿主 PID 看门狗（同 v4）：每秒检查；登记的宿主全没了连续两次 → 收子进程并退出
    if parent_pid > 0 {
        let srv_w = srv.clone();
        thread::spawn(move || {
            let mut misses = 0u32;
            loop {
                thread::sleep(Duration::from_secs(1));
                {
                    let mut ps = srv_w.parents.lock().unwrap();
                    let before = ps.len();
                    ps.retain(|p| {
                        let alive = pid_alive(*p);
                        if !alive {
                            srv_w.log(&format!("parent process {} is gone; removed from bridge hosts", p));
                        }
                        alive
                    });
                    let _ = before;
                    if !ps.is_empty() {
                        misses = 0;
                        continue;
                    }
                }
                misses += 1;
                if misses < 2 {
                    continue;
                }
                srv_w.log("no parent process left; bridge exiting");
                {
                    let mut st = srv_w.state.lock().unwrap();
                    if let Some(mut c) = st.engine.take() {
                        let _ = c.kill();
                    }
                    if let Some(mut c) = st.f0.take() {
                        let _ = c.kill();
                    }
                }
                std::process::exit(0);
            }
        });
    }
    for stream in listener.incoming() {
        if let Ok(s) = stream {
            let srv_c = srv.clone();
            thread::spawn(move || handle_conn(&srv_c, s));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn tmp(tag: &str) -> PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-svcb-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn token_env_file_atomic_and_reuse() {
        let d = tmp("tok");
        let t1 = load_token(&d, None);
        assert_eq!(t1.len(), 48);
        assert!(t1.chars().all(|c| c.is_ascii_hexdigit()));
        // 二次读取文件一致
        let t2 = load_token(&d, None);
        assert_eq!(t1, t2);
        assert_eq!(fs::read_to_string(d.join("token")).unwrap(), t1);
        // env 覆盖
        assert_eq!(load_token(&d, Some("abc")), "abc");
        // 空白 token 文件：同 server.mjs 的 wx 语义不覆盖已有文件，循环 3 次后兜底返回一个随机 token（不写盘）
        let d2 = tmp("tok2");
        fs::write(d2.join("token"), "   ").unwrap();
        let t3 = load_token(&d2, None);
        assert_eq!(t3.len(), 48);
        assert!(t3.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(fs::read_to_string(d2.join("token")).unwrap(), "   ");
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&d2);
    }

    #[test]
    fn ckpt_allowed_rules() {
        // Batch 58：自包含临时路径（不依赖回归库），Linux/Windows 通用。
        let root = std::env::temp_dir().join("xm-bridge-ckpt-test");
        let home = root.join("bridge");
        let mut env = HashMap::new();
        env.insert("DSVC_HOME".to_string(), root.join("svc").to_string_lossy().to_string());
        let cfg = BridgeConfig::from_home(&home, &env);
        assert_eq!(cfg.f0_port, 6845);
        assert_eq!(cfg.idle_ms, 600_000);
        assert_eq!(cfg.f0_idle_ms, 300_000);
        assert_eq!(cfg.load_wait_ms, 240_000);
        assert!(cfg.ckpt_roots.len() >= 1);
        let root = &cfg.ckpt_roots[0];
        let ok1 = root.join("voice-import").join("x").join("model.pth");
        let ok2 = root.join("A").join("B.PT");
        let bad1 = root.join("model.txt");
        let bad2 = root.join("..").join("outside").join("model.pt");
        let bad3 = std::env::temp_dir().join("xm-bridge-other").join("model.pt");
        assert!(ckpt_allowed(&ok1.to_string_lossy(), &cfg.ckpt_roots));
        assert!(ckpt_allowed(&ok2.to_string_lossy(), &cfg.ckpt_roots));
        assert!(!ckpt_allowed(&bad1.to_string_lossy(), &cfg.ckpt_roots));
        assert!(!ckpt_allowed(&bad2.to_string_lossy(), &cfg.ckpt_roots));
        assert!(!ckpt_allowed(&bad3.to_string_lossy(), &cfg.ckpt_roots));
        // SVC_CKPT_ROOT 追加
        let extra = std::env::temp_dir().join("xm-extra-models");
        let mut env2 = env.clone();
        env2.insert("SVC_CKPT_ROOT".into(), extra.to_string_lossy().to_string());
        let cfg2 = BridgeConfig::from_home(&home, &env2);
        assert_eq!(cfg2.ckpt_roots.len(), 2);
        assert!(ckpt_allowed(&extra.join("x.pt").to_string_lossy(), &cfg2.ckpt_roots));
        let extra2 = std::env::temp_dir().join("xm-extra-models2").join("x.pt");
        assert!(!ckpt_allowed(&extra2.to_string_lossy(), &cfg2.ckpt_roots));
    }

    #[test]
    fn multipart_parse_and_engine_body_roundtrip() {
        let payload: Vec<u8> = (0u8..=255).chain(0u8..=255).collect(); // 含 0x00/0xFF 二进制
        let fields = convert_fields(3.0, "0.0,440.1,0.0", 50.0, "", "");
        assert_eq!(fields.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), vec!["sampleRate", "sample_method", "sample_interval", "skip_steps", "fPitchChange", "sSpeakId", "f0", "inferStep"]);
        assert_eq!(fields.iter().find(|(k, _)| k == "fPitchChange").unwrap().1, "3");
        assert_eq!(fields.iter().find(|(k, _)| k == "inferStep").unwrap().1, "50");
        // 可选字段缺省
        let f2 = convert_fields(0.0, "", 0.0, "", "");
        assert!(!f2.iter().any(|(k, _)| k == "f0" || k == "inferStep" || k == "method" || k == "tStart"));
        assert_eq!(f2.iter().find(|(k, _)| k == "fPitchChange").unwrap().1, "0");
        // 2026-12-30: 采样器 / 起点透传；非法值忽略
        let f3 = convert_fields(0.0, "", 0.0, "rk4", "0.2");
        assert_eq!(f3.iter().find(|(k, _)| k == "method").unwrap().1, "rk4");
        assert_eq!(f3.iter().find(|(k, _)| k == "tStart").unwrap().1, "0.2");
        let f4 = convert_fields(0.0, "", 0.0, "bad", "2.0");
        assert!(!f4.iter().any(|(k, _)| k == "method" || k == "tStart"));
        let f5 = convert_fields(0.0, "", 0.0, "euler", "auto");
        assert_eq!(f5.iter().find(|(k, _)| k == "method").unwrap().1, "euler");
        assert!(!f5.iter().any(|(k, _)| k == "tStart"));
        let boundary = new_boundary();
        assert!(boundary.starts_with("----svcbridge") && boundary.len() == 4 + 9 + 16);
        let body = build_engine_body(&fields, "sample", "in.wav", &payload, &boundary);
        let parts = parse_multipart(&body, &boundary);
        assert_eq!(parts.len(), fields.len() + 1);
        for (i, (k, v)) in fields.iter().enumerate() {
            assert_eq!(&parts[i].0, k);
            assert_eq!(parts[i].1, v.as_bytes());
        }
        let last = parts.last().unwrap();
        assert_eq!(last.0, "sample");
        assert_eq!(last.1, payload);
        // 桥 /convert 的入参解析：file + pitch + inferStep + f0
        let in_fields = vec![
            ("file".to_string(), payload.clone()),
            ("pitch".to_string(), b"2".to_vec()),
            ("inferStep".to_string(), b"50".to_vec()),
            ("f0".to_string(), b"0,440".to_vec()),
        ];
        let mut inb = Vec::new();
        for (k, v) in &in_fields {
            inb.extend_from_slice(format!("--{}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n", boundary, k).as_bytes());
            inb.extend_from_slice(v);
            inb.extend_from_slice(b"\r\n");
        }
        inb.extend_from_slice(format!("--{}--\r\n", boundary).as_bytes());
        let got = parse_multipart(&inb, &boundary);
        assert_eq!(got.len(), 4);
        assert_eq!(got[0].0, "file");
        assert_eq!(got[0].1, payload);
        assert_eq!(String::from_utf8_lossy(&got[1].1), "2");
        assert_eq!(String::from_utf8_lossy(&got[3].1), "0,440");
        // 无 boundary 分隔 → 空
        assert!(parse_multipart(b"not multipart", "xx").is_empty());
    }

    #[test]
    fn idle_and_pid_helpers() {
        let now = 1_000_000u128;
        assert_eq!(idle_tick(now, 500, true), now);
        assert_eq!(idle_tick(now, 0, false), now);
        assert_eq!(idle_tick(now, 500, false), 500);
        assert!(!idle_stop_due(now, 999_701, 1000, false)); // 差 299 < 1000
        assert!(idle_stop_due(now, 999_000, 1000, false)); // 差 1000
        assert!(!idle_stop_due(now, 500, 1000, true)); // busy 不停
        assert!(!idle_stop_due(now, 0, 1000, false));
        assert!(pid_alive(std::process::id() as i32));
        assert!(!pid_alive(0));
        assert!(!pid_alive(999_999_999));
    }
}
