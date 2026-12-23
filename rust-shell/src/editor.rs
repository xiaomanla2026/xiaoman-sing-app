//! 2026-12-22 Phase 3 · Batch 6a：修音基础件（EditWorker 常驻进程管理 + pitch_engine 调用 + npy/edit.json 读写），暂未切路由。
//!
//! 对照 TS 正本 editor.ts / pitchEngine.ts：
//!   - EditWorker：串行队列（Mutex），首用启动 `python <assets/sing/edit_worker.py>`（stdin/stdout/stderr 管道、windowsHide、env 加 PYTHONUNBUFFERED=1）；
//!     runtimeKey=JSON([python, DSH_SING_SVC, DSH_SING_SVC_TOKEN, XIAOMAN_SING_HOME]) 变了重启；stderr 保留末尾 2000 字符；
//!     stdout 逐行 JSON，按 id 关联回复；reply.ok→resolve(reply)，否则 reject(Error(reply.error ?? '修音进程出错了'))；
//!     单次调用超时 15 分钟（超时删 pending、报「修音进程太久没回话」并 close）；成功后 idle 5 分钟关闭（后台线程每 30s 检查）；
//!     子进程退出/起不来：报「修音进程退出了（code）[：stderr 末 3 行截 300]」/「修音进程起不来：message」。
//!   - run_pitch_engine：spawn python [script, ...args]（env 加 PYTHONUTF8/PYTHONIOENCODING，timeout 300s），stdout 保留末 200k、stderr 末 8000；
//!     stdout 从后往前找最后一行可解析 JSON；code!=0 或 !data 或 data.ok===false → Error(data.error || stderr 末 3 行 || `修音引擎退出码 code` 截 500)；
//!     超时 kill → 「修音引擎超时」；起不来 → 「修音引擎起不来：message」。
//!   - write_npy：1-D float32 '<f4' fortran_order False，header 对齐 64 字节（10 字节前缀 + dict + pad + '\n'）。
//!   - apply_ops_with_engine：临时目录 xm-pitch-ops-*，写 raw.npy / ops.json / 可选 plan.npy / 可选 params.json，
//!     `apply-ops --raw --ops --out [--plan] [--params]`，读回 f0.npy（无 → 「修音引擎没有写出 F0」），finally 删临时目录。
//!   - auto_tune_with_engine：临时目录 xm-pitch-auto-*，缺 raw.npy 先 `analyze --audio dry --out rawTmp` 并原子 copy 回 edit/raw.npy；
//!     `auto --raw --out-plan --out-report [--dry] [--params]`，读 plan.npy（无 → 「修音引擎没有写出目标 F0」）与 report.json，
//!     原子写回 edit/plan.npy 与 edit/pitch-report.json。
//!   - read_edit_state / write_edit_state：edit/edit.json 归一化 {format:1, autoKey, key, keyScores?, ops}；写为紧凑 JSON。

#![allow(dead_code)]

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

pub const EDIT_WORKER_IDLE: Duration = Duration::from_secs(5 * 60);
pub const EDIT_WORKER_TIMEOUT: Duration = Duration::from_secs(15 * 60);

fn tail_chars(s: &str, n: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= n { s.to_string() } else { chars[chars.len() - n..].iter().collect() }
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    std::env::temp_dir().join(format!("xm-{}-{}-{}", tag, std::process::id(), nanos))
}

// ---------- npy / edit.json ----------

/// 写 1-D float32 .npy（小端 '<f4'，header 对齐 64 字节）。输入是 f32 小端原始字节。
pub fn write_npy_f32(file: &Path, raw_f32_le: &[u8]) -> std::io::Result<()> {
    let n = raw_f32_le.len() / 4;
    let dict = format!("{{'descr': '<f4', 'fortran_order': False, 'shape': ({},), }}", n);
    let pad_base = 10 + dict.len() + 1;
    let pad = (64 - (pad_base % 64)) % 64;
    let mut out: Vec<u8> = Vec::with_capacity(pad_base + pad + n * 4);
    out.extend_from_slice(&[0x93, b'N', b'U', b'M', b'P', b'Y', 1, 0]);
    let header_len = (dict.len() + pad + 1) as u16;
    out.extend_from_slice(&header_len.to_le_bytes());
    out.extend_from_slice(dict.as_bytes());
    for _ in 0..pad { out.push(b' '); }
    out.push(b'\n');
    out.extend_from_slice(&raw_f32_le[..n * 4]);
    fs::write(file, out)
}

/// 读 1-D f4/f8 .npy → (f32 小端字节, 帧数)；复用 shell_http 的解析语义（这里独立实现供模块自用）。
/// 把裸 f32 little-endian 数据包成合法 .npy（v1.0，descr '<f4'，1-D，header 对齐 64 字节）。2026-12-22 Batch 15。
pub fn npy_f32_bytes(data: &[u8]) -> Vec<u8> {
    let n = data.len() / 4;
    let mut header = format!("{{'descr': '<f4', 'fortran_order': False, 'shape': ({},), }}", n).into_bytes();
    let rem = (10 + header.len() + 1) % 64;
    let pad = if rem == 0 { 0 } else { 64 - rem };
    header.extend(std::iter::repeat(b' ').take(pad));
    header.push(b'\n');
    let mut out = Vec::with_capacity(10 + header.len() + n * 4);
    out.extend_from_slice(b"\x93NUMPY\x01\x00");
    out.extend_from_slice(&(header.len() as u16).to_le_bytes());
    out.extend_from_slice(&header);
    out.extend_from_slice(&data[..n * 4]);
    out
}

pub fn read_npy_f32(file: &Path) -> Option<(Vec<u8>, usize)> {
    let buf = fs::read(file).ok()?;
    if buf.len() < 10 || &buf[1..6] != b"NUMPY" { return None; }
    let major = buf[6];
    let (hdr_start, header_len) = if major == 1 {
        (10usize, u16::from_le_bytes([buf[8], buf[9]]) as usize)
    } else {
        if buf.len() < 12 { return None; }
        (12usize, u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]) as usize)
    };
    let start = hdr_start.checked_add(header_len)?;
    if start > buf.len() { return None; }
    let header = String::from_utf8_lossy(&buf[hdr_start..start]);
    let mut descr: Option<&str> = None;
    if let Some(i) = header.find("'descr'") {
        let rest = &header[i + 7..];
        if let Some(q1) = rest.find('\'') {
            let rest2 = &rest[q1 + 1..];
            if let Some(q2) = rest2.find('\'') {
                let s = &rest2[..q2];
                if s.contains("f4") { descr = Some("f4"); } else if s.contains("f8") { descr = Some("f8"); }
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
            let mut out = Vec::with_capacity(n * 4);
            for i in 0..n {
                let mut b = [0u8; 8];
                b.copy_from_slice(&body[i * 8..i * 8 + 8]);
                out.extend_from_slice(&(f64::from_le_bytes(b) as f32).to_le_bytes());
            }
            Some((out, n))
        }
        _ => None,
    }
}

/// 同 editor.ts readEditState：归一化 edit.json；读不到 → None。
pub fn read_edit_state(song_dir: &Path) -> Option<Value> {
    let raw = fs::read_to_string(song_dir.join("edit").join("edit.json")).ok()?;
    let v: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let jnum = |x: Option<&Value>| -> f64 {
        match x {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
            Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
            Some(Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
            _ => 0.0,
        }
    };
    let auto_key = jnum(v.get("autoKey"));
    let key = match v.get("key") {
        None | Some(Value::Null) => auto_key,
        k => jnum(k),
    };
    let mut m = Map::new();
    m.insert("format".into(), json!(1));
    m.insert("autoKey".into(), num_val(auto_key));
    m.insert("key".into(), num_val(key));
    if let Some(ks) = v.get("keyScores") { if !ks.is_null() { m.insert("keyScores".into(), ks.clone()); } }
    let ops = match v.get("ops") { Some(Value::Array(a)) => Value::Array(a.clone()), _ => json!([]) };
    m.insert("ops".into(), ops);
    Some(Value::Object(m))
}

fn num_val(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9.0e15 { Value::from(n as i64) } else { serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::from(0)) }
}

/// 同 editor.ts writeEditState：JSON.stringify(state) 紧凑写入 edit/edit.json。
pub fn write_edit_state(song_dir: &Path, state: &Value) -> std::io::Result<()> {
    fs::write(song_dir.join("edit").join("edit.json"), state.to_string())
}

// ---------- pitch_engine ----------

/// 同 pitchEngine.ts runPitchEngine：stdout 找最后一行 JSON；失败信息按 TS 优先级。
pub fn run_pitch_engine(python: &str, script: &str, args: &[String], env: &HashMap<String, String>, timeout_ms: u64) -> Result<Value, String> {
    let mut c = Command::new(python);
    c.arg(script).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    c.envs(env).env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = c.spawn().map_err(|e| format!("修音引擎起不来：{}", e))?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_buf: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let err_buf: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let t_out = stdout.map(|o| {
        let b = out_buf.clone();
        std::thread::spawn(move || {
            let mut r = o;
            let mut buf = [0u8; 8192];
            while let Ok(n) = r.read(&mut buf) {
                if n == 0 { break; }
                if let Ok(mut g) = b.lock() {
                    g.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if g.chars().count() > 200_000 { *g = tail_chars(&g, 200_000); }
                }
            }
        })
    });
    let t_err = stderr.map(|e| {
        let b = err_buf.clone();
        std::thread::spawn(move || {
            let mut r = e;
            let mut buf = [0u8; 4096];
            while let Ok(n) = r.read(&mut buf) {
                if n == 0 { break; }
                if let Ok(mut g) = b.lock() {
                    g.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if g.chars().count() > 8000 { *g = tail_chars(&g, 8000); }
                }
            }
        })
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if start.elapsed().as_millis() as u64 >= timeout_ms {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(_) => { let _ = child.kill(); let _ = child.wait(); break None; }
        }
    };
    let _ = pid;
    if let Some(t) = t_out { let _ = t.join(); }
    if let Some(t) = t_err { let _ = t.join(); }
    let Some(status) = status else { return Err("修音引擎超时".to_string()); };
    let out = out_buf.lock().map(|g| g.clone()).unwrap_or_default();
    let err = err_buf.lock().map(|g| g.clone()).unwrap_or_default();
    let mut data: Option<Value> = None;
    for line in out.trim().split('\n').rev() {
        if let Ok(v) = serde_json::from_str::<Value>(line.trim_end_matches('\r')) {
            data = Some(v);
            break;
        }
    }
    let code = status.code().unwrap_or(-1);
    if code != 0 || data.is_none() || data.as_ref().and_then(|d| d.get("ok")).and_then(|v| v.as_bool()) == Some(false) {
        let msg = data.as_ref().and_then(|d| d.get("error")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string())
            .or_else(|| {
                let lines: Vec<&str> = err.trim().split('\n').map(|s| s.trim_end_matches('\r')).filter(|s| !s.trim().is_empty()).collect();
                if lines.is_empty() { None } else { Some(lines[lines.len().saturating_sub(3)..].join(" ")) }
            })
            .unwrap_or_else(|| format!("修音引擎退出码 {}", code));
        return Err(tail_chars(&msg, 500));
    }
    Ok(data.unwrap())
}

fn atomic_copy(src: &Path, dst: &Path) -> std::io::Result<()> {
    let tmp = format!("{}.tmp-{}", dst.to_string_lossy(), std::process::id());
    fs::copy(src, &tmp)?;
    let r = fs::rename(&tmp, dst);
    if r.is_err() { let _ = fs::remove_file(&tmp); }
    r
}

fn atomic_write(dst: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = format!("{}.tmp-{}", dst.to_string_lossy(), std::process::id());
    fs::write(&tmp, data)?;
    let r = fs::rename(&tmp, dst);
    if r.is_err() { let _ = fs::remove_file(&tmp); }
    r
}

/// 同 applyOpsWithEngine：ops 交给 pitch_engine apply-ops，返回 f0（f32 小端原始字节 + 帧数）。
pub fn apply_ops_with_engine(
    python: &str,
    script: &str,
    env: &HashMap<String, String>,
    raw_f32_le: &[u8],
    plan_f32_le: Option<&[u8]>,
    ops: &Value,
    params: Option<&Value>,
) -> Result<(Vec<u8>, usize), String> {
    let dir = temp_dir("pitch-ops");
    fs::create_dir_all(&dir).map_err(|e| format!("{}", e))?;
    let res = (|| -> Result<(Vec<u8>, usize), String> {
        let raw_path = dir.join("raw.npy");
        let ops_path = dir.join("ops.json");
        let out_path = dir.join("f0.npy");
        write_npy_f32(&raw_path, raw_f32_le).map_err(|e| format!("{}", e))?;
        fs::write(&ops_path, ops.to_string()).map_err(|e| format!("{}", e))?;
        let mut args: Vec<String> = vec!["apply-ops".into(), "--raw".into(), raw_path.to_string_lossy().to_string(), "--ops".into(), ops_path.to_string_lossy().to_string(), "--out".into(), out_path.to_string_lossy().to_string()];
        if let Some(p) = plan_f32_le {
            let plan_path = dir.join("plan.npy");
            write_npy_f32(&plan_path, p).map_err(|e| format!("{}", e))?;
            args.push("--plan".into());
            args.push(plan_path.to_string_lossy().to_string());
        }
        if let Some(pr) = params {
            let params_path = dir.join("params.json");
            fs::write(&params_path, pr.to_string()).map_err(|e| format!("{}", e))?;
            args.push("--params".into());
            args.push(params_path.to_string_lossy().to_string());
        }
        run_pitch_engine(python, script, &args, env, 300_000)?;
        read_npy_f32(&out_path).ok_or_else(|| "修音引擎没有写出 F0".to_string())
    })();
    let _ = fs::remove_dir_all(&dir);
    res
}

/// 同 autoTuneWithEngine：缺 raw 先 analyze；auto 产出 plan/report 并原子写回 edit/。
pub fn auto_tune_with_engine(
    python: &str,
    script: &str,
    env: &HashMap<String, String>,
    edit_dir: &Path,
    params: Option<&Value>,
    dry_override: Option<&Path>,
) -> Result<(Vec<u8>, Value), String> {
    let dir = temp_dir("pitch-auto");
    fs::create_dir_all(&dir).map_err(|e| format!("{}", e))?;
    let res = (|| -> Result<(Vec<u8>, Value), String> {
        let raw_in_edit = edit_dir.join("raw.npy");
        let dry = match dry_override {
            Some(p) if p.is_file() => p.to_path_buf(),
            _ => edit_dir.join("dry.flac"),
        };
        let raw_path: PathBuf;
        if !raw_in_edit.is_file() {
            if !dry.is_file() {
                return Err("缺干声和 raw.npy，无法修音".to_string());
            }
            let tmp_raw = dir.join("raw.npy");
            run_pitch_engine(python, script, &["analyze".into(), "--audio".into(), dry.to_string_lossy().to_string(), "--out".into(), tmp_raw.to_string_lossy().to_string()], env, 300_000)?;
            atomic_copy(&tmp_raw, &raw_in_edit).map_err(|e| format!("{}", e))?;
            raw_path = raw_in_edit.clone();
        } else {
            raw_path = raw_in_edit.clone();
        }
        let plan_tmp = dir.join("plan.npy");
        let report_tmp = dir.join("report.json");
        let mut args: Vec<String> = vec!["auto".into(), "--raw".into(), raw_path.to_string_lossy().to_string(), "--out-plan".into(), plan_tmp.to_string_lossy().to_string(), "--out-report".into(), report_tmp.to_string_lossy().to_string()];
        if dry.is_file() {
            args.push("--dry".into());
            args.push(dry.to_string_lossy().to_string());
        }
        // 2026-12-22 Batch 20：以修音页当前 plan（学歌的基准 plan）为底做保护——引擎重算后与底 plan 差 >50 cents 的帧回退到底 plan，
        // 「一键自动修音」只做小幅音准微调，不再把 37–39 s / 123.8 s 这类段改成别的音；移调仍按当前声音模型档案走。
        let base_in = edit_dir.join("plan.npy");
        if base_in.is_file() {
            let base_tmp = dir.join("base-plan.npy");
            if fs::copy(&base_in, &base_tmp).is_ok() {
                args.push("--base-plan".into());
                args.push(base_tmp.to_string_lossy().to_string());
            }
        }
        if let Some(pr) = params {
            if pr.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
                let params_path = dir.join("params.json");
                fs::write(&params_path, pr.to_string()).map_err(|e| format!("{}", e))?;
                args.push("--params".into());
                args.push(params_path.to_string_lossy().to_string());
            }
        }
        run_pitch_engine(python, script, &args, env, 300_000)?;
        let plan = read_npy_f32(&plan_tmp).ok_or_else(|| "修音引擎没有写出目标 F0".to_string())?;
        let report_text = fs::read_to_string(&report_tmp).map_err(|e| format!("{}", e))?;
        let report: Value = serde_json::from_str(report_text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}", e))?;
        // 2026-12-22 Batch 15：修音页的 edit/plan.npy 一律存「未移调基准」；引擎 whole_transpose 已把 plan 乘过 2^(k/12)，这里除回去。
        // 否则页面带 key=k 保存时引擎 f0_t = f0 × 2^(k/12) 会把人声移两次（人声 +2k、伴奏 +k → 跑调、找不到调）。
        let mut plan_bytes = plan.0;
        let ak = report.get("autoKeyShift").and_then(|v| v.as_i64()).unwrap_or(0);
        let mode = report.pointer("/rangeFix/mode").and_then(|v| v.as_str()).unwrap_or("");
        if ak != 0 && mode == "whole_transpose" {
            let g = 2.0f64.powf(-(ak as f64) / 12.0) as f32;
            let mut off = 0usize;
            while off + 4 <= plan_bytes.len() {
                let v = f32::from_le_bytes([plan_bytes[off], plan_bytes[off + 1], plan_bytes[off + 2], plan_bytes[off + 3]]);
                let nv = if v > 0.0 { v * g } else { v };
                plan_bytes[off..off + 4].copy_from_slice(&nv.to_le_bytes());
                off += 4;
            }
            // 写成合法 .npy（v1.0, '<f4', 1-D）——只写纯 f32 数据会被 numpy/Rust read_npy_f32 当成坏文件
            let _ = fs::write(&plan_tmp, npy_f32_bytes(&plan_bytes));
        }
        atomic_copy(&plan_tmp, &edit_dir.join("plan.npy")).map_err(|e| format!("{}", e))?;
        atomic_write(&edit_dir.join("pitch-report.json"), report_text.as_bytes()).map_err(|e| format!("{}", e))?;
        Ok((plan_bytes, report))
    })();
    let _ = fs::remove_dir_all(&dir);
    res
}

// ---------- EditWorker ----------

#[derive(Clone)]
pub struct WorkerRuntime {
    pub python: String,
    pub env: HashMap<String, String>,
    pub cfg: String,
}

struct WorkerInner {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    rx: Option<Receiver<Value>>,
    stderr: Arc<Mutex<String>>,
    python: String,
    runtime_key: String,
    next_id: u64,
    last_used: Instant,
}

pub struct EditWorker {
    script: String,
    inner: Mutex<WorkerInner>,
}

impl EditWorker {
    pub fn new(script: &str) -> Self {
        EditWorker {
            script: script.to_string(),
            inner: Mutex::new(WorkerInner {
                child: None, stdin: None, rx: None, stderr: Arc::new(Mutex::new(String::new())),
                python: String::new(), runtime_key: String::new(), next_id: 1, last_used: Instant::now(),
            }),
        }
    }

    /// 后台 idle 回收线程（5 分钟无调用关进程释放显存）。
    pub fn spawn_idle_reaper(self: &Arc<Self>) {
        let w = self.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            if let Ok(mut g) = w.inner.lock() {
                if g.child.is_some() && g.last_used.elapsed() >= EDIT_WORKER_IDLE {
                    w.close_locked(&mut g);
                }
            }
        });
    }

    fn close_locked(&self, g: &mut WorkerInner) {
        if let Some(mut c) = g.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        g.stdin = None;
        g.rx = None;
    }

    pub fn close(&self) {
        if let Ok(mut g) = self.inner.lock() {
            self.close_locked(&mut g);
        }
    }

    fn runtime_key(rt: &WorkerRuntime) -> String {
        let get = |k: &str| rt.env.get(k).cloned().unwrap_or_default();
        format!("[{:?},{:?},{:?},{:?}]", rt.python, get("DSH_SING_SVC"), get("DSH_SING_SVC_TOKEN"), get("XIAOMAN_SING_HOME"))
    }

    fn start_locked(&self, g: &mut WorkerInner, rt: &WorkerRuntime) -> Result<(), String> {
        let key = Self::runtime_key(rt);
        if g.child.is_some() && g.python == rt.python && g.runtime_key == key {
            return Ok(());
        }
        self.close_locked(g);
        let mut c = Command::new(&rt.python);
        c.arg(&self.script).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).envs(&rt.env).env("PYTHONUNBUFFERED", "1");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let mut child = c.spawn().map_err(|e| format!("修音进程起不来：{}", e))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let err_buf = Arc::new(Mutex::new(String::new()));
        g.stderr = err_buf.clone();
        if let Some(mut e) = stderr {
            let b = err_buf.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n) = e.read(&mut buf) {
                    if n == 0 { break; }
                    if let Ok(mut s) = b.lock() {
                        s.push_str(&String::from_utf8_lossy(&buf[..n]));
                        if s.chars().count() > 2000 { *s = tail_chars(&s, 2000); }
                    }
                }
            });
        }
        let (tx, rx) = mpsc::channel::<Value>();
        if let Some(o) = stdout {
            std::thread::spawn(move || {
                let reader = BufReader::new(o);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        if v.is_object() {
                            if tx.send(v).is_err() { break; }
                        }
                    }
                }
            });
        }
        g.child = Some(child);
        g.stdin = stdin;
        g.rx = Some(rx);
        g.python = rt.python.clone();
        g.runtime_key = key;
        g.last_used = Instant::now();
        Ok(())
    }

    /// 同 EditWorker.call：串行执行一条命令；成功回完整 reply（含 ok:true）。
    pub fn call(&self, rt: &WorkerRuntime, msg: &Value) -> Result<Value, String> {
        let mut g = self.inner.lock().map_err(|_| "修音进程锁坏了".to_string())?;
        if g.child.is_some() && g.last_used.elapsed() >= EDIT_WORKER_IDLE {
            self.close_locked(&mut g);
        }
        self.start_locked(&mut g, rt)?;
        let id = g.next_id;
        g.next_id += 1;
        let mut req = msg.as_object().cloned().unwrap_or_default();
        req.insert("id".into(), json!(id));
        let line = format!("{}\n", Value::Object(req));
        if let Some(si) = g.stdin.as_mut() {
            if si.write_all(line.as_bytes()).is_err() || si.flush().is_err() {
                self.close_locked(&mut g);
                return Err("修音进程退出了（写入失败）".to_string());
            }
        } else {
            return Err("修音进程退出了（没有 stdin）".to_string());
        }
        let deadline = Instant::now() + EDIT_WORKER_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.close_locked(&mut g);
                return Err("修音进程太久没回话".to_string());
            }
            let rx = g.rx.as_ref().ok_or_else(|| "修音进程退出了".to_string())?;
            match rx.recv_timeout(remaining) {
                Ok(reply) => {
                    if reply.get("id").and_then(|v| v.as_u64()) != Some(id) {
                        continue;
                    }
                    g.last_used = Instant::now();
                    if reply.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                        return Ok(reply);
                    }
                    let e = reply.get("error").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("修音进程出错了");
                    return Err(e.to_string());
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.close_locked(&mut g);
                    return Err("修音进程太久没回话".to_string());
                }
                Err(RecvTimeoutError::Disconnected) => {
                    let tail = g.stderr.lock().map(|s| s.trim().split('\n').rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ")).unwrap_or_default();
                    let code_s = g.child.as_mut().and_then(|c| c.try_wait().ok().flatten()).and_then(|s| s.code()).map(|c| c.to_string()).unwrap_or_else(|| "null".to_string());
                    self.close_locked(&mut g);
                    let tail = if tail.chars().count() > 300 { tail_chars(&tail, 300) } else { tail };
                    return Err(format!("修音进程退出了（{}）{}", code_s, if tail.is_empty() { String::new() } else { format!("：{}", tail) }));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn py() -> String {
        // 2026-12-23 Batch 58：自包含测试夹具——不再依赖已删的回归库；可用 XIAOMAN_TEST_PYTHON 指定，或自动找 PATH/常见路径里的 Python 3。
        if let Ok(p) = std::env::var("XIAOMAN_TEST_PYTHON") {
            let p = p.trim();
            if !p.is_empty() && Path::new(p).exists() {
                return p.to_string();
            }
        }
        for name in ["python3", "python"] {
            let ok = std::process::Command::new(name)
                .arg("--version")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                return name.to_string();
            }
        }
        for p in [
            r"C:\Users\Administrator\AppData\Local\Programs\Python\Python312\python.exe",
            r"F:\DSH\aibundle-venv\Scripts\python.exe",
            "/usr/bin/python3",
            "/usr/local/bin/python3",
        ] {
            if Path::new(p).exists() {
                return p.to_string();
            }
        }
        panic!("找不到可用的 Python 3 解释器：请安装 python3 或设置环境变量 XIAOMAN_TEST_PYTHON 指向 python 可执行文件");
    }

    fn tmp_script(tag: &str, body: &str) -> PathBuf {
        let dir = temp_dir(tag);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("s.py");
        fs::write(&p, body).unwrap();
        p
    }

    #[test]
    fn npy_roundtrip_and_edit_state_normalize() {
        let dir = temp_dir("npy");
        fs::create_dir_all(&dir).unwrap();
        let vals: Vec<f32> = vec![0.0, 1.5, -2.25, 440.0];
        let bytes: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
        let f = dir.join("a.npy");
        write_npy_f32(&f, &bytes).unwrap();
        let (got, n) = read_npy_f32(&f).unwrap();
        assert_eq!(n, 4);
        assert_eq!(got, bytes);
        let raw = fs::read(&f).unwrap();
        assert_eq!(&raw[..8], &[0x93, b'N', b'U', b'M', b'P', b'Y', 1, 0]);
        // f8 → f32
        let mut f8 = vec![0x93, b'N', b'U', b'M', b'P', b'Y', 1, 0];
        let dict = "{'descr': '<f8', 'fortran_order': False, 'shape': (2,), }";
        let pad = (64 - ((10 + dict.len() + 1) % 64)) % 64;
        let hdr_len = dict.len() + pad + 1;
        f8.extend_from_slice(&(hdr_len as u16).to_le_bytes());
        f8.extend_from_slice(dict.as_bytes());
        for _ in 0..pad { f8.push(b' '); }
        f8.push(b'\n');
        for v in [1.5f64, -3.25] { f8.extend_from_slice(&v.to_le_bytes()); }
        let f8p = dir.join("b.npy");
        fs::write(&f8p, &f8).unwrap();
        let (g8, n8) = read_npy_f32(&f8p).unwrap();
        assert_eq!(n8, 2);
        let exp: Vec<u8> = [1.5f32, -3.25f32].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(g8, exp);
        // edit state
        let edit = dir.join("edit");
        fs::create_dir_all(&edit).unwrap();
        fs::write(edit.join("edit.json"), "\u{feff}{\"autoKey\":\"3\",\"key\":null,\"ops\":[{\"a\":0,\"b\":1,\"kind\":\"cut\"}]}").unwrap();
        let st = read_edit_state(&dir).unwrap();
        assert_eq!(st, json!({"format":1,"autoKey":3,"key":3,"ops":[{"a":0,"b":1,"kind":"cut"}]}));
        write_edit_state(&dir, &st).unwrap();
        assert_eq!(read_edit_state(&dir).unwrap(), st);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_pitch_engine_parses_last_json_and_errors() {
        let env: HashMap<String, String> = std::env::vars().collect();
        let ok_script = tmp_script("pe-ok", "import json,sys\nprint('noise')\nprint(json.dumps({'ok':True,'v':1}))\n");
        let r = run_pitch_engine(&py(), &ok_script.to_string_lossy(), &["x".into()], &env, 5000).unwrap();
        assert_eq!(r["v"], 1);
        let err_script = tmp_script("pe-err", "import json,sys\nsys.stderr.write('err line\\n')\nprint(json.dumps({'ok':False,'error':'bad params'}))\nsys.exit(2)\n");
        let e = run_pitch_engine(&py(), &err_script.to_string_lossy(), &[], &env, 5000).unwrap_err();
        assert_eq!(e, "bad params");
        let tail_script = tmp_script("pe-tail", "import sys\nsys.stderr.write('boom tail\\n')\nsys.exit(3)\n");
        let e = run_pitch_engine(&py(), &tail_script.to_string_lossy(), &[], &env, 5000).unwrap_err();
        assert_eq!(e, "boom tail");
        // timeout
        let slow = tmp_script("pe-slow", "import time\ntime.sleep(5)\n");
        let e = run_pitch_engine(&py(), &slow.to_string_lossy(), &[], &env, 300).unwrap_err();
        assert_eq!(e, "修音引擎超时");
        let _ = fs::remove_dir_all(ok_script.parent().unwrap());
        let _ = fs::remove_dir_all(err_script.parent().unwrap());
        let _ = fs::remove_dir_all(tail_script.parent().unwrap());
        let _ = fs::remove_dir_all(slow.parent().unwrap());
    }

    #[test]
    fn edit_worker_serial_calls_error_and_restart() {
        let script = tmp_script(
            "ew",
            r#"
import json, sys, os
for line in sys.stdin:
    try: m = json.loads(line)
    except Exception: continue
    if m.get("cmd") == "fail":
        print(json.dumps({"id": m["id"], "ok": False, "error": "boom"}), flush=True)
    else:
        print(json.dumps({"id": m["id"], "ok": True, "pid": os.getpid(), "echo": m}), flush=True)
"#,
        );
        let w = EditWorker::new(&script.to_string_lossy());
        let rt = WorkerRuntime { python: py(), env: std::env::vars().collect(), cfg: String::new() };
        let r1 = w.call(&rt, &json!({"cmd":"ping","x":1})).unwrap();
        assert_eq!(r1["echo"]["x"], 1);
        assert_eq!(r1["echo"]["id"], 1);
        let r2 = w.call(&rt, &json!({"cmd":"ping"})).unwrap();
        assert_eq!(r2["pid"], r1["pid"]);
        assert_eq!(r2["echo"]["id"], 2);
        let e = w.call(&rt, &json!({"cmd":"fail"})).unwrap_err();
        assert_eq!(e, "boom");
        // 换 runtime（不同 python 字符串也换）→ 重启新进程 pid 变
        let mut rt2 = WorkerRuntime { python: py(), env: std::env::vars().collect(), cfg: String::new() };
        rt2.env.insert("XIAOMAN_SING_HOME".into(), "F:/changed-home".into());
        let r3 = w.call(&rt2, &json!({"cmd":"ping"})).unwrap();
        assert_ne!(r3["pid"], r1["pid"]);
        w.close();
        let _ = fs::remove_dir_all(script.parent().unwrap());
    }
}

#[cfg(test)]
mod npy_fmt_tests {
    use super::*;

    #[test]
    fn npy_f32_bytes_roundtrips_through_read_npy_f32() {
        let data: Vec<f32> = vec![0.0, 440.0, 261.6256, 1.5];
        let mut raw = Vec::new();
        for v in &data { raw.extend_from_slice(&v.to_le_bytes()); }
        let npy = npy_f32_bytes(&raw);
        let tmp = std::env::temp_dir().join(format!("xm-npy-fmt-{}.npy", std::process::id()));
        fs::write(&tmp, &npy).unwrap();
        let (back, frames) = read_npy_f32(&tmp).expect("read_npy_f32 应能读回自己写的 .npy");
        let _ = fs::remove_file(&tmp);
        assert_eq!(frames, data.len());
        assert_eq!(back, raw);
        assert_eq!(&npy[..8], b"\x93NUMPY\x01\x00");
        assert_eq!((10 + npy[8] as usize + (npy[9] as usize) * 256) % 64, 0, "header 对齐 64 字节");
    }
}
