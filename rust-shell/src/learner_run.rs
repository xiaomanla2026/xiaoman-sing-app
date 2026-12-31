//! 2026-12-22 Phase 3 · Batch 5b-3：prepare.py 子进程运行器（事件解析 / 取消 / 25 分钟超时 / 内存看门狗 / kill 进程树）。
//!
//! 对照 TS 正本 learner.ts `runPrepare` / `killTree` / `watchMemory` / `learnMemLimitMb`：
//!   - spawn(command,args,{stdio:['ignore','pipe','pipe'],windowsHide:true,env})，Windows 额外 BELOW_NORMAL_PRIORITY_CLASS；
//!   - stdout 按 `\n` 切行（保留余量 buffer），逐行 JSON.parse：state=failed 记 reason；applyJobEvent 更新 job.nodes；
//!     stepProgress 更新 progress（单调不减）/label；mix done → label「成品出来了，正在补歌词」progress 0.99；
//!     每次变化调用 on_patch(job)（Learner 用它在 patch 里写 jobs.json）；非 JSON 行忽略；
//!   - stderr 保留末尾 500 字符；退出码 0 成功；非 0 时优先级：memOver 报内存超限 → timedOut 报 25 分钟 → reason(来自事件) →
//!     tail 有内容报「学歌程序出错（code）：tail 末 200 字符」→ 否则报显存/被系统结束提示；
//!   - Windows 下 taskkill /pid <pid> /T /F 杀进程树（取消/超时/内存超限都走它）；跳过低优先级失败；killTree 失败吞错；
//!   - watchMemory 每 10s `tasklist /FI PID eq <pid> /FO CSV /NH` 解析 `"([0-9,]+) K"` → MB=num/1024；
//!     超过 learnMemLimitMb（物理内存 60%，clamp 6–24 GB）→ memOver=round(mb/1024)，杀进程树。

#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use crate::learner::{apply_job_event, duet_report, step_progress_for, LEARN_TIMEOUT_MS};

fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut c = Command::new("taskkill");
        c.args(["/pid", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
        let _ = c.status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

#[cfg(windows)]
fn total_mem_mb() -> f64 {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut s = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut s) };
    if ok == 0 {
        return 0.0;
    }
    (s.ull_total_phys as f64) / (1024.0 * 1024.0)
}

#[cfg(not(windows))]
fn total_mem_mb() -> f64 {
    // Linux fallback: read /proc/meminfo MemTotal
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse::<f64>().ok())))
        .map(|kb| kb / 1024.0)
        .unwrap_or(0.0)
}

/// 同 learnMemLimitMb：物理内存 60%，clamp 到 6–24 GB；本机约 60 GB → 24576 MB（24 GB 上限）。
pub fn learn_mem_limit_mb() -> f64 {
    let total_mb = total_mem_mb().round();
    (total_mb * 0.6).round().max(6.0 * 1024.0).min(24.0 * 1024.0)
}

fn tasklist_mb(pid: u32) -> f64 {
    #[cfg(not(windows))]
    {
        let _ = pid;
        return 0.0;
    }
    #[cfg(windows)]
    {
        let mut c = Command::new("tasklist");
        c.args(["/FI", &format!("PID eq {}", pid), "/FO", "CSV", "/NH"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
        let Ok(out) = c.output() else { return 0.0 };
        let s = String::from_utf8_lossy(&out.stdout).to_string();
        // /"([0-9,]+) K"/
        let bytes = s.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'"' {
                let start = i + 1;
                let mut j = start;
                while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b',') {
                    j += 1;
                }
                if j > start && j + 1 < bytes.len() && bytes[j] == b' ' && bytes[j + 1] == b'K' && j + 2 < bytes.len() && bytes[j + 2] == b'"' {
                    let num: String = s[start..j].chars().filter(|c| c.is_ascii_digit()).collect();
                    if let Ok(kb) = num.parse::<f64>() {
                        return kb / 1024.0;
                    }
                }
            }
            i += 1;
        }
        0.0
    }
}

pub struct RunControl {
    pid: u32,
    stop: Arc<AtomicBool>,
}

impl RunControl {
    /// 同 Learner.cancel 对 running：停止当前子进程（Windows taskkill /T /F 连 ffmpeg/msst 子进程一起）。
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::SeqCst);
        kill_tree(self.pid);
    }
    pub fn pid(&self) -> u32 {
        self.pid
    }
}

pub struct Prepared {
    child: Child,
    pid: u32,
    stdout: Option<std::process::ChildStdout>,
    stderr: Option<std::process::ChildStderr>,
}

/// 启动 prepare 子进程（stdin 忽略，stdout/stderr 管道，Windows 隐藏窗口 + 低于正常优先级）。
pub fn start_prepare(command: &str, args: &[String], env: &HashMap<String, String>) -> Result<(Prepared, Arc<RunControl>), String> {
    let mut c = Command::new(command);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).env_clear().envs(env);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW(0x08000000) | BELOW_NORMAL_PRIORITY_CLASS(0x00004000)
        c.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    let mut child = c.spawn().map_err(|e| format!("{}", e))?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let control = Arc::new(RunControl { pid, stop: Arc::new(AtomicBool::new(false)) });
    Ok((Prepared { child, pid, stdout, stderr }, control))
}

fn patch_job(job: &mut Value, key: &str, val: Value, on_patch: &mut dyn FnMut(&Value)) {
    let Some(o) = job.as_object_mut() else { return };
    let mut v = val;
    if key == "progress" {
        let old = o.get("progress").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let new = v.as_f64().unwrap_or(0.0);
        v = json!(old.max(new));
    }
    o.insert(key.to_string(), v);
    let snap = job.clone();
    on_patch(&snap);
}

fn tail_last_chars(s: &str, n: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= n {
        s.to_string()
    } else {
        chars[chars.len() - n..].iter().collect()
    }
}

/// 等子进程结束并把事件并入 job（同 runPrepare）。成功 Ok(())，失败 Err(文案同 TS)。
pub fn wait_prepare(mut prepared: Prepared, job: &mut Value, control: Arc<RunControl>, on_patch: &mut dyn FnMut(&Value)) -> Result<(), String> {
    let pid = prepared.pid;
    let done = Arc::new(AtomicBool::new(false));
    let timed_out = Arc::new(AtomicBool::new(false));
    let mem_over = Arc::new(Mutex::new(0u32));

    // stderr 线程：保留末尾 500 字符
    let tail_buf: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let stderr_handle = prepared.stderr.take().map(|mut err| {
        let tail_buf = tail_buf.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let chunk = String::from_utf8_lossy(&buf[..n]).to_string();
                if let Ok(mut t) = tail_buf.lock() {
                    t.push_str(&chunk);
                    if t.chars().count() > 500 {
                        *t = tail_last_chars(&t, 500);
                    }
                }
            }
        })
    });

    // 25 分钟超时线程
    let timer_handle = {
        let done = done.clone();
        let timed_out = timed_out.clone();
        std::thread::spawn(move || {
            let steps = (LEARN_TIMEOUT_MS / 100).max(1);
            for _ in 0..steps {
                if done.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if !done.load(Ordering::SeqCst) {
                timed_out.store(true, Ordering::SeqCst);
                kill_tree(pid);
            }
        })
    };

    // 内存看门狗：每 10s 查一次 tasklist（Windows）；超过上限杀进程树并记 memOver
    let mem_handle = {
        let done = done.clone();
        let mem_over = mem_over.clone();
        std::thread::spawn(move || {
            loop {
                for _ in 0..100 {
                    if done.load(Ordering::SeqCst) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                if done.load(Ordering::SeqCst) {
                    return;
                }
                let mb = tasklist_mb(pid);
                if mb >= learn_mem_limit_mb() {
                    if let Ok(mut m) = mem_over.lock() {
                        *m = (mb / 1024.0).round() as u32;
                    }
                    kill_tree(pid);
                }
            }
        })
    };

    // stdout 逐行读
    let mut reason = String::new();
    let mut buffer = String::new();
    if let Some(out) = prepared.stdout.take() {
        let mut reader = BufReader::new(out);
        let mut raw = Vec::<u8>::new();
        loop {
            raw.clear();
            match reader.read_until(b'\n', &mut raw) {
                Ok(0) => break,
                Ok(_) => {
                    let chunk = String::from_utf8_lossy(&raw).to_string();
                    buffer.push_str(&chunk);
                    while let Some(pos) = buffer.find('\n') {
                        let line: String = buffer.drain(..=pos).collect();
                        let line = line.trim_end_matches('\n').trim_end_matches('\r');
                        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
                        let step = v.get("step").and_then(|x| x.as_str()).unwrap_or("");
                        let state = v.get("state").and_then(|x| x.as_str()).unwrap_or("");
                        if state == "failed" {
                            reason = match v.get("reason") {
                                Some(Value::String(s)) => s.clone(),
                                Some(Value::Null) | None => String::new(),
                                Some(other) => other.to_string(),
                            };
                        }
                        let old_nodes = job.get("nodes").and_then(|n| n.as_array()).cloned();
                        if let Some(next) = apply_job_event(old_nodes.as_ref(), &v) {
                            patch_job(job, "nodes", Value::Array(next), on_patch);
                        }
                        if let Some(duet) = duet_report(&v) {
                            patch_job(job, "duet", duet, on_patch);
                        }
                        if let Some((p, label)) = step_progress_for(job, step, state) {
                            patch_job(job, "progress", json!(p), on_patch);
                            patch_job(job, "label", json!(label), on_patch);
                        }
                        if step == "mix" && state == "done" {
                            patch_job(job, "label", json!("成品出来了，正在补歌词"), on_patch);
                            patch_job(job, "progress", json!(0.99), on_patch);
                        }
                    }
                }
                Err(_) => break,
            }
        }
        // 结尾没有换行的残余行也尝试解析（TS 的 split 余量在 close 时被丢弃；这里更宽松，不影响正常事件）
        let last = buffer.trim_end_matches('\n').trim_end_matches('\r');
        if !last.is_empty() {
            if let Ok(v) = serde_json::from_str::<Value>(last) {
                let step = v.get("step").and_then(|x| x.as_str()).unwrap_or("");
                let state = v.get("state").and_then(|x| x.as_str()).unwrap_or("");
                if state == "failed" {
                    reason = v.get("reason").and_then(|x| x.as_str()).unwrap_or("").to_string();
                }
                let old_nodes = job.get("nodes").and_then(|n| n.as_array()).cloned();
                if let Some(next) = apply_job_event(old_nodes.as_ref(), &v) {
                    patch_job(job, "nodes", Value::Array(next), on_patch);
                }
                if let Some(duet) = duet_report(&v) {
                    patch_job(job, "duet", duet, on_patch);
                }
                if let Some((p, label)) = step_progress_for(job, step, state) {
                    patch_job(job, "progress", json!(p), on_patch);
                    patch_job(job, "label", json!(label), on_patch);
                }
                if step == "mix" && state == "done" {
                    patch_job(job, "label", json!("成品出来了，正在补歌词"), on_patch);
                    patch_job(job, "progress", json!(0.99), on_patch);
                }
            }
        }
    }
    let status = prepared.child.wait();
    done.store(true, Ordering::SeqCst);
    let _ = control.stop.swap(true, Ordering::SeqCst);
    if let Some(h) = stderr_handle {
        let _ = h.join();
    }
    let _ = timer_handle.join();
    let _ = mem_handle.join();
    let tail_text = tail_buf.lock().map(|t| t.trim().to_string()).unwrap_or_default();
    let mo = mem_over.lock().map(|m| *m).unwrap_or(0);
    let code = status.ok().and_then(|s| s.code());
    if mo > 0 {
        return Err(format!("内存超限：学歌程序占用 {} GB，已自动停下（这个配方不适合这台显卡，换「推荐」配方）", mo));
    }
    if let Some(c) = code {
        if c == 0 {
            return Ok(());
        }
    }
    if timed_out.load(Ordering::SeqCst) {
        return Err("学得太久，停了（超过 25 分钟）".to_string());
    }
    if !reason.is_empty() {
        return Err(reason);
    }
    match code {
        None => Err("学歌进程意外结束".to_string()),
        Some(c) => {
            if !tail_text.is_empty() {
                Err(format!("学歌程序出错（{}）：{}", c, tail_last_chars(&tail_text, 200)))
            } else {
                Err(format!("学歌程序出错（{}），但没有错误输出——多半是显卡显存不够、进程被系统结束了。关掉别的占显存的程序（或换「推荐」配方）再试", c))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    fn test_python() -> std::path::PathBuf {
        // 2026-12-23 Batch 58：自包含测试夹具——不依赖回归库；可用 XIAOMAN_TEST_PYTHON 指定或自动找 Python 3。
        if let Ok(p) = std::env::var("XIAOMAN_TEST_PYTHON") {
            let p = p.trim();
            if !p.is_empty() && std::path::Path::new(p).exists() {
                return std::path::PathBuf::from(p);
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
                return std::path::PathBuf::from(name);
            }
        }
        for p in [
            r"C:\Users\Administrator\AppData\Local\Programs\Python\Python312\python.exe",
            r"F:\DSH\aibundle-venv\Scripts\python.exe",
            "/usr/bin/python3",
            "/usr/local/bin/python3",
        ] {
            if std::path::Path::new(p).exists() {
                return std::path::PathBuf::from(p);
            }
        }
        panic!("找不到可用的 Python 3 解释器：请安装 python3 或设置环境变量 XIAOMAN_TEST_PYTHON 指向 python 可执行文件");
    }

    fn tmp_script(tag: &str, body: &str) -> std::path::PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("xm-rust-run-{}-{}-{}.py", tag, std::process::id(), n));
        fs::write(&p, body).unwrap();
        p
    }

    fn base_job() -> Value {
        json!({"id":"t","state":"running","label":"去 B 站取这首歌","progress":0.0,"nodes":null})
    }

    fn run_script(script: &std::path::Path, job: &mut Value) -> (Result<(), String>, usize) {
        let env: HashMap<String, String> = std::env::vars().collect();
        let (prep, ctl) = start_prepare(&test_python().to_string_lossy(), &["-u".to_string(), script.to_string_lossy().to_string()], &env).unwrap();
        let mut patches = 0usize;
        let r = wait_prepare(prep, job, ctl, &mut |_| patches += 1);
        (r, patches)
    }

    #[test]
    fn events_update_nodes_progress_and_mix_done_label() {
        let script = tmp_script(
            "ok",
            r#"
import json, sys, time
def emit(**k):
    print(json.dumps(k), flush=True)
emit(step="chain", state="start", steps=["load","separate","mix"])
emit(step="load", state="start")
time.sleep(0.05)
emit(step="load", state="done", sec=0.1)
emit(step="separate", state="start")
emit(step="separate", state="done", sec=0.2)
emit(step="mix", state="start")
emit(step="mix", state="done", sec=0.3)
"#,
        );
        let mut job = base_job();
        let (r, patches) = run_script(&script, &mut job);
        let _ = fs::remove_file(&script);
        assert!(r.is_ok(), "run should succeed: {:?}", r);
        let nodes = job["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[0]["state"], "done");
        assert_eq!(nodes[0]["sec"], 0.1);
        assert_eq!(nodes[2]["state"], "done");
        // mix done 的专门 patch 把 label 置为「成品出来了，正在补歌词」、progress 0.99（同 TS；后续歌词事件在真实管线里由 Learner 的 label 收尾覆盖）
        assert!((job["progress"].as_f64().unwrap() - 0.99).abs() < 1e-9);
        assert_eq!(job["label"], "成品出来了，正在补歌词");
        assert!(patches > 5);
    }

    #[test]
    fn failed_event_reason_wins_and_nonzero_exit_without_reason_uses_stderr_tail() {
        let script = tmp_script(
            "fail",
            r#"
import json, sys
print(json.dumps({"step":"chain","state":"start","steps":["load","separate","mix"]}), flush=True)
print(json.dumps({"step":"load","state":"start"}), flush=True)
print(json.dumps({"step":"load","state":"done","sec":0.01}), flush=True)
print(json.dumps({"step":"separate","state":"start"}), flush=True)
print(json.dumps({"step":"error","state":"failed","reason":"stage separate 失败: oom"}), flush=True)
sys.stderr.write("traceback tail here\n")
sys.exit(3)
"#,
        );
        let mut job = base_job();
        let (r, _) = run_script(&script, &mut job);
        let _ = fs::remove_file(&script);
        // TS runPrepare：任何 state==="failed" 的事件都会记 reason，close 时 reason 优先于退出码/stderr 尾部
        assert_eq!(r.unwrap_err(), "stage separate 失败: oom");
        let nodes = job["nodes"].as_array().unwrap();
        assert_eq!(nodes[1]["state"], "failed");
        assert_eq!(nodes[1]["reason"], "stage separate 失败: oom");

        let script2 = tmp_script("fail2", "import sys\nsys.stderr.write('only tail\\n')\nsys.exit(2)\n");
        let mut job2 = base_job();
        let (r2, _) = run_script(&script2, &mut job2);
        let _ = fs::remove_file(&script2);
        assert_eq!(r2.unwrap_err(), "学歌程序出错（2）：only tail");
    }

    #[test]
    fn cancel_kills_child_tree_and_returns_quickly() {
        let script = tmp_script("sleep", "import time\ntime.sleep(30)\n");
        let env: HashMap<String, String> = std::env::vars().collect();
        let (prep, ctl) = start_prepare(&test_python().to_string_lossy(), &["-u".to_string(), script.to_string_lossy().to_string()], &env).unwrap();
        let t0 = Instant::now();
        let pid = ctl.pid();
        assert!(pid > 0);
        let canceller = {
            let ctl = ctl.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(400));
                ctl.cancel();
            })
        };
        let mut job = base_job();
        let r = wait_prepare(prep, &mut job, ctl, &mut |_| {});
        let _ = canceller.join();
        let _ = fs::remove_file(&script);
        assert!(r.is_err());
        assert!(t0.elapsed() < Duration::from_secs(10), "cancel took too long: {:?}", t0.elapsed());
    }
}
