//! 2026-12-22 Phase 3 · Batch 8b：setup 纯逻辑基础件（未接线；setup.install 长流程仍 Node）。
//!
//! 对照 `setup.ts` 步骤表、`setup/constants.ts` 的 PRETRAIN_PACKS/pretrainUrls、`setup/installers.ts` 的 pretrainSizeOk/pretrainStateFor。

#![allow(dead_code)]

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

/// 2026-12-23 Batch 36：准备步骤按当前配方动态拼（不再固定 15 步 / 不再写死旧「Logic 六轨 4.2 GB / 听词 3.6 GB」文案）。
/// 固定前段：gpu/uv/python/venv/torch/deps/code → 中间是当前配方真正要下载的模型步骤（sep/kara/derev，名字带模型名+大小）→ 固定后段。
pub const BASE_STEPS: [(&str, &str); 7] = [
    ("gpu", "看看显卡"),
    ("uv", "安装工具 uv"),
    ("python", "安装 Python 3.11"),
    ("venv", "建学歌专用环境"),
    ("torch", "安装 PyTorch（约 3 GB）"),
    ("deps", "安装其余依赖"),
    ("code", "放好学歌引擎"),
];
pub const TAIL_STEPS: [(&str, &str); 7] = [
    ("svc", "装换声引擎（约 770 MB）"),
    ("bridge", "架好换声桥"),
    ("pretrain", "装底模（约 1 GB）"),
    ("opentune", "装修音软件 OpenTune（约 200 MB）"),
    ("voice", "装默认音色（约 1.0 GB）"),
    ("voice_male", "装男声音色 nansheng-tenor2（约 1.0 GB，按需）"),
    ("check", "自检"),
];

/// 按「基础步骤 + 当前配方的模型步骤 + 收尾步骤」拼步骤表（初始 state 都是 pending）。
pub fn build_steps(model_steps: &[(&str, String)]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for (id, name) in BASE_STEPS.iter() {
        out.push(json!({"id": id, "name": name, "state": "pending"}));
    }
    for (id, name) in model_steps {
        out.push(json!({"id": id, "name": name, "state": "pending"}));
    }
    for (id, name) in TAIL_STEPS.iter() {
        // 2027-01-01：默认音色改为小满（3000 步）——步骤名跟 setup_svc::DEFAULT_VOICE_NAME 走，不写死
        let nm = if *id == "voice" { format!("装默认音色 {}（约 1.0 GB）", crate::setup_svc::DEFAULT_VOICE_NAME) } else { name.to_string() };
        out.push(json!({"id": id, "name": nm, "state": "pending"}));
    }
    out
}

/// 默认（没有配方信息时/测试用）：基础 7 步 + sep/kara/derev 3 步 + 收尾 6 步 = 16 步。
pub fn initial_steps() -> Vec<Value> {
    build_steps(&[
        ("sep", "装分离模型".to_string()),
        ("kara", "装拆主唱模型".to_string()),
        ("derev", "装去混响模型".to_string()),
    ])
}

/// 同 setup/constants.ts PRETRAIN_PACKS 的 size（字节）；结构参数在 trainer::PRETRAIN_PACKS。
pub const PRETRAIN_SIZES: [(&str, u64); 7] = [
    ("ddsp6.3_6x512_6x512", 98915227),
    ("ddsp6.3_6x512_6x768", 149364635),
    ("ddsp6.3_6x512_6x1024", 219737219),
    ("ddsp6.3_6x512_10x2048", 1037295691),
    ("ddsp6.3_6x1024_6x1024", 329303339),
    ("ddsp6.3_10x1024_6x1024", 413847323),
    ("ddsp6.3_10x1024_6x512", 293025291),
];

/// 同 pretrainUrls(id)：先 hf-mirror 再 huggingface，文件 `<id>.sf_dlc`。
pub fn pretrain_urls(id: &str) -> [String; 2] {
    [
        format!("https://hf-mirror.com/SVCFusion/DDSP6.3-Pretrain/resolve/main/{}.sf_dlc", id),
        format!("https://huggingface.co/SVCFusion/DDSP6.3-Pretrain/resolve/main/{}.sf_dlc", id),
    ]
}

pub fn pretrain_size_for(id: &str) -> Option<u64> {
    PRETRAIN_SIZES.iter().find(|(i, _)| *i == id).map(|(_, s)| *s)
}

/// 同 pretrainSizeOk：文件存在且 |实际大小 - 期望| <= 64*1024。
pub fn pretrain_size_ok(path: &Path, size: u64) -> bool {
    match fs::metadata(path) {
        Ok(m) => m.is_file() && (m.len() as i128 - size as i128).abs() <= 65536,
        Err(_) => false,
    }
}

/// 同 pretrainStateFor(home)：<home>/svc/pretrain/<id>.pt 逐个检查大小 → [{id,size,ready}]（顺序同 PRETRAIN_PACKS）。
pub fn pretrain_state(home: &Path) -> Vec<Value> {
    let dir = home.join("svc").join("pretrain");
    PRETRAIN_SIZES.iter().map(|(id, size)| {
        let ready = pretrain_size_ok(&dir.join(format!("{}.pt", id)), *size);
        json!({"id": id, "size": size, "ready": ready})
    }).collect()
}

/// 同 Setup.python：<root>/venv/Scripts/python.exe（Windows）或 <root>/venv/bin/python。
pub fn setup_python(root: &Path) -> std::path::PathBuf {
    if cfg!(windows) { root.join("venv").join("Scripts").join("python.exe") } else { root.join("venv").join("bin").join("python") }
}

/// 同 Setup.ready()：读 <root>/ready.json 成功 → {ok: python 与 <root>/code/msst 都存在, info}；读/解析失败 → {ok:false}。
pub fn ready_state(root: &Path) -> Value {
    let Ok(raw) = fs::read_to_string(root.join("ready.json")) else { return json!({"ok": false}) };
    let Ok(info) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else { return json!({"ok": false}) };
    let ok = setup_python(root).exists() && root.join("code").join("msst").exists();
    json!({"ok": ok, "info": info})
}

/// 同 Setup.step/mark 状态转移（纯逻辑，改 steps 数组；onChange/落盘由调用方接）。
pub fn step_begin(steps: &mut [Value], id: &str) {
    if let Some(s) = steps.iter_mut().find(|s| s.get("id").and_then(|v| v.as_str()) == Some(id)) {
        if let Some(o) = s.as_object_mut() {
            o.insert("state".into(), json!("running"));
            o.remove("detail");
            o.remove("sec");
        }
    }
}

/// 成功：state done/skipped 等，detail 写入，sec 四舍五入到秒。
pub fn step_ok(steps: &mut [Value], id: &str, state: &str, detail: &str, ms: u128) {
    if let Some(s) = steps.iter_mut().find(|s| s.get("id").and_then(|v| v.as_str()) == Some(id)) {
        if let Some(o) = s.as_object_mut() {
            o.insert("state".into(), json!(state));
            o.insert("detail".into(), json!(detail));
            o.insert("sec".into(), json!(((ms + 500) / 1000) as i64));
        }
    }
}

/// 失败：state failed，detail 取错误消息末 400 字符，sec 秒。
pub fn step_failed(steps: &mut [Value], id: &str, err: &str, ms: u128) {
    let tail: String = { let c: Vec<char> = err.chars().collect(); if c.len() > 400 { c[c.len() - 400..].iter().collect() } else { err.to_string() } };
    if let Some(s) = steps.iter_mut().find(|s| s.get("id").and_then(|v| v.as_str()) == Some(id)) {
        if let Some(o) = s.as_object_mut() {
            o.insert("state".into(), json!("failed"));
            o.insert("detail".into(), json!(tail));
            o.insert("sec".into(), json!(((ms + 500) / 1000) as i64));
        }
    }
}

/// 同 Setup.install 开头：所有步骤重置 pending 并清 detail/sec。
pub fn reset_steps(steps: &mut [Value]) {
    for s in steps.iter_mut() {
        if let Some(o) = s.as_object_mut() {
            o.insert("state".into(), json!("pending"));
            o.remove("detail");
            o.remove("sec");
        }
    }
}

/// 同 install 里的 gpu 步骤文案（无独显 / AMD 含 6000 系 RDNA2 提示 / NVIDIA 显存 GB + 驱动）。
pub fn gpu_detail(vendor: &str, name: &str, memory_mb: f64, driver: &str) -> String {
    if vendor.is_empty() {
        return "没找到独立显卡（N 卡/A 卡都没有）：分离一首歌要几个小时，这套插件不推荐装".to_string();
    }
    if vendor == "amd" {
        let mut s = format!("{}（AMD）：会装 AMD 官方 ROCm 版 torch（2.10+rocm7.13），分离/修音/训练都走显卡", name);
        let b = name.as_bytes();
        let mut warn = false;
        for i in 0..b.len().saturating_sub(3) {
            if b[i] == b'6' && b[i + 1..i + 4].iter().all(|c| c.is_ascii_digit()) && (i == 0 || !b[i - 1].is_ascii_digit()) {
                warn = true;
                break;
            }
        }
        if warn {
            s.push_str("。注意：6000 系（RDNA2）在 Windows 上的 ROCm 支持是实验性的，学歌时可能驱动崩溃、甚至电脑重启");
        }
        return s;
    }
    format!("{}，显存 {} GB，驱动 {}", name, (memory_mb / 1024.0).round() as i64, driver)
}

// ====================== 2026-12-22 Batch 8d：下载校验基础件（SHA-256 + verify_file；未接线） ======================

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_compress(state: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K256[i]).wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b; b = a; a = t1.wrapping_add(t2);
    }
    for (x, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) { *x = x.wrapping_add(v); }
}

/// 标准 SHA-256（FIPS 180-4），流式更新：process 喂数据块，finish 出 32 字节摘要。
pub struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total: u64,
}

impl Sha256 {
    pub fn new() -> Self {
        Sha256 { state: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19], buf: [0; 64], buf_len: 0, total: 0 }
    }
    pub fn update(&mut self, mut data: &[u8]) {
        self.total += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let b = self.buf;
                sha256_compress(&mut self.state, &b);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            sha256_compress(&mut self.state, &data[..64]);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }
    pub fn finalize(mut self) -> [u8; 32] {
        let bits = self.total * 8;
        self.update_no_count(&[0x80]);
        while self.buf_len != 56 { self.update_no_count(&[0]); }
        self.update_no_count(&bits.to_be_bytes());
        let mut out = [0u8; 32];
        for (i, w) in self.state.iter().enumerate() { out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes()); }
        out
    }
    fn update_no_count(&mut self, d: &[u8]) {
        for &b in d {
            self.buf[self.buf_len] = b;
            self.buf_len += 1;
            if self.buf_len == 64 {
                let blk = self.buf;
                sha256_compress(&mut self.state, &blk);
                self.buf_len = 0;
            }
        }
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn sha256_file(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut f = fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 4 * 1024 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 { break; }
        h.update(&buf[..n]);
    }
    Some(h.finalize().iter().map(|b| format!("{:02x}", b)).collect())
}

/// 同 setup/runtime.ts verifyFile：文件存在且大小严格等于 size；给了 sha256 还要求十六进制摘要一致（大小写不敏感比较十六进制小写）。
pub fn verify_file(path: &Path, size: u64, sha256: Option<&str>) -> bool {
    let Ok(m) = fs::metadata(path) else { return false };
    if !m.is_file() || m.len() != size { return false; }
    let Some(want) = sha256 else { return true };
    sha256_file(path).map(|got| got.eq_ignore_ascii_case(want)).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-setup-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn steps_and_constants_match_ts() {
        let s = initial_steps();
        assert_eq!(s.len(), 17);
        let ids: Vec<&str> = s.iter().map(|x| x["id"].as_str().unwrap()).collect();
        assert_eq!(ids, vec!["gpu","uv","python","venv","torch","deps","code","sep","kara","derev","svc","bridge","pretrain","opentune","voice","voice_male","check"]);
        assert_eq!(s[3]["name"], "建学歌专用环境");
        assert!(s.iter().all(|x| x["state"] == "pending"));
        // 按配方的动态模型步骤：名字里带模型名，固定前后段不变
        let dyn_s = build_steps(&[("sep", "装分离模型（KIM，约 0.9 GB）".to_string()), ("kara", "装拆主唱模型（becruily，约 1.7 GB）".to_string())]);
        let dyn_ids: Vec<&str> = dyn_s.iter().map(|x| x["id"].as_str().unwrap()).collect();
        assert_eq!(dyn_ids, vec!["gpu","uv","python","venv","torch","deps","code","sep","kara","svc","bridge","pretrain","opentune","voice","voice_male","check"]);
        assert!(dyn_s[7]["name"].as_str().unwrap().contains("KIM"));
        // 底模 id 与 trainer::PRETRAIN_PACKS 一一对应且顺序一致
        let pack_ids: Vec<&str> = crate::trainer::PRETRAIN_PACKS.iter().map(|p| p.id).collect();
        let setup_ids: Vec<&str> = PRETRAIN_SIZES.iter().map(|(i, _)| *i).collect();
        assert_eq!(pack_ids, setup_ids);
        assert_eq!(pretrain_size_for("ddsp6.3_6x512_10x2048"), Some(1037295691));
        assert_eq!(pretrain_size_for("ddsp6.3_6x512_6x512"), Some(98915227));
        assert_eq!(pretrain_size_for("nope"), None);
        assert_eq!(pretrain_urls("ddsp6.3_6x512_6x512"), [
            "https://hf-mirror.com/SVCFusion/DDSP6.3-Pretrain/resolve/main/ddsp6.3_6x512_6x512.sf_dlc".to_string(),
            "https://huggingface.co/SVCFusion/DDSP6.3-Pretrain/resolve/main/ddsp6.3_6x512_6x512.sf_dlc".to_string(),
        ]);
    }

    #[test]
    fn pretrain_size_tolerance_and_state() {
        let d = tmp("pre");
        let f = d.join("x.pt");
        let make = |len: usize| { let mut fh = fs::File::create(&f).unwrap(); fh.write_all(&vec![0u8; len]).unwrap(); };
        let base = 200_000usize;
        make(base + 65536);
        assert!(pretrain_size_ok(&f, base as u64));       // +64 KiB 边界允许
        make(base - 65536);
        assert!(pretrain_size_ok(&f, base as u64));       // -64 KiB 允许
        make(base + 65537);
        assert!(!pretrain_size_ok(&f, base as u64));      // +64 KiB+1 不允许
        make(base - 65537);
        assert!(!pretrain_size_ok(&f, base as u64));
        assert!(!pretrain_size_ok(&d.join("missing.pt"), base as u64));
        assert!(!pretrain_size_ok(&d, base as u64));      // 目录不算
        // 空 home：7 个包全部 ready=false，顺序/size 正确
        let st = pretrain_state(&d);
        assert_eq!(st.len(), 7);
        assert_eq!(st[3]["id"], "ddsp6.3_6x512_10x2048");
        assert_eq!(st[3]["size"], 1037295691);
        assert!(st.iter().all(|x| x["ready"] == false));
        // 放入与期望相差 0 的 sparse 文件（set_len 不实际写数据）→ ready
        let pdir = d.join("svc").join("pretrain");
        fs::create_dir_all(&pdir).unwrap();
        let fh = fs::File::create(pdir.join("ddsp6.3_6x512_6x512.pt")).unwrap();
        fh.set_len(98915227).unwrap();
        let st2 = pretrain_state(&d);
        assert_eq!(st2[0]["ready"], true);
        assert_eq!(st2[1]["ready"], false);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn ready_and_step_state_machine() {
        let root = tmp("root");
        assert_eq!(ready_state(&root), json!({"ok": false}));
        fs::write(root.join("ready.json"), r#"{"torch":"2.11.0","cuda":true}"#).unwrap();
        assert_eq!(ready_state(&root)["ok"], false);
        assert_eq!(ready_state(&root)["info"]["cuda"], true);
        let py = setup_python(&root); fs::create_dir_all(py.parent().unwrap()).unwrap();
        fs::write(&py, b"").unwrap();
        fs::create_dir_all(root.join("code").join("msst")).unwrap();
        let r = ready_state(&root);
        assert_eq!(r["ok"], true);
        assert_eq!(r["info"]["torch"], "2.11.0");
        fs::write(root.join("ready.json"), "not json").unwrap();
        assert_eq!(ready_state(&root), json!({"ok": false}));
        let mut steps = initial_steps();
        step_begin(&mut steps, "torch");
        assert_eq!(steps[4]["state"], "running");
        step_ok(&mut steps, "torch", "done", "PyTorch 2.11.0（cu128）", 1499);
        assert_eq!(steps[4]["state"], "done");
        assert_eq!(steps[4]["detail"], "PyTorch 2.11.0（cu128）");
        assert_eq!(steps[4]["sec"], 1);
        step_begin(&mut steps, "deps");
        let long = "x".repeat(450) + "END";
        step_failed(&mut steps, "deps", &long, 2500);
        assert_eq!(steps[5]["state"], "failed");
        assert_eq!(steps[5]["sec"], 3);
        assert!(steps[5]["detail"].as_str().unwrap().ends_with("END"));
        assert_eq!(steps[5]["detail"].as_str().unwrap().chars().count(), 400);
        reset_steps(&mut steps);
        assert!(steps.iter().all(|s| s["state"] == "pending" && s.get("detail").is_none() && s.get("sec").is_none()));
        assert!(gpu_detail("", "", 0.0, "").starts_with("没找到独立显卡"));
        let amd = gpu_detail("amd", "AMD Radeon RX 7900 XTX", 24576.0, "31.0");
        assert!(amd.contains("ROCm 版 torch") && !amd.contains("6000 系"));
        assert!(gpu_detail("amd", "AMD Radeon RX 6800 XT", 16384.0, "31.0").contains("6000 系（RDNA2）"));
        assert_eq!(gpu_detail("nvidia", "NVIDIA GeForce RTX 4090", 24564.0, "570.1"), "NVIDIA GeForce RTX 4090，显存 24 GB，驱动 570.1");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sha256_vectors_and_verify_file() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        // 跨 64 字节块边界（55/56/57/63/64/65）：自包含常数（Batch 58，用 hashlib 独立算好；不再依赖回归库的 Python）
        let vectors: [(usize, &str); 9] = [
            (55, "d5e285683cd4efc02d021a5c62014694958901005d6f71e89e0989fac77e4072"),
            (56, "04c26261370ee7541549d16dee320c723e3fd14671e66a099afe0a377c16888e"),
            (57, "ae14a2563ccf969d99aca69ce6bb74981f734bbf9f655f73b8f06db68cab5217"),
            (63, "75220b47218278e656f2013bb8f0c455a25eaf01e86c64924e9d48d89776d6f2"),
            (64, "7ce100971f64e7001e8fe5a51973ecdfe1ced42befe7ee8d5fd6219506b5393c"),
            (65, "9537c5fdf120482f7d58d25e9ed583f52c02b4e304ea814db1633ad565aed7e9"),
            (119, "000b48d4edf0fa7bee3c6236ecd2785baa5db4eeb8bb54341b029e0d9fa5fb0c"),
            (120, "13f05a0b594787f5ecd315edc96141bd3243203d1b7d4f0836f37308b276ba98"),
            (1000, "44f8354494a5ba03ba1792a8d3e9c534c47a9181980fde7a3f44b06ef2ae7c7f"),
        ];
        for (n, expect) in vectors {
            assert_eq!(sha256_hex(&vec![b'x'; n]), expect, "n={}", n);
        }
        let d = tmp("sha");
        let f = d.join("x.bin");
        fs::write(&f, b"abc").unwrap();
        assert!(verify_file(&f, 3, Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")));
        assert!(verify_file(&f, 3, Some("BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD")));
        assert!(verify_file(&f, 3, None));
        assert!(!verify_file(&f, 4, None));
        assert!(!verify_file(&f, 3, Some("00")));
        assert!(!verify_file(&d.join("nope"), 3, None));
        assert!(!verify_file(&d, 0, None));
        let _ = fs::remove_dir_all(&d);
    }
}
