//! 2026-12-22 Phase 3 · Batch 7b：训练/数据集基础件（纯逻辑，未接线；训练/数据集路由仍走 Node）。
//!
//! 对照 `src/train.ts` 与 `src/dataset.ts`：
//!   - `patch_yaml(tpl, kv)`：同 patchYaml —— 对每个 key 找第一行 `^\s*key:.*$`，只替换该行（保留缩进、新值 `key: val`），
//!     其余行原样；找不到 key 的行不动（不追加）。
//!   - `parse_step(line)`：同 Trainer.parseStep —— 大小写不敏感 `step[:\s]+(\d+)`，返回末尾数字；无则 None。
//!   - `label_from_log(line)`：同 labelFromLog —— 先 `step[:\s]+\d+`，否则 `epoch[^\d]*(\d+)`；`训练中：<匹配串去首尾空白>`，
//!     都没匹配 → `训练中`。
//!   - `ckpt_names(dir)` / `latest_ckpt(dir, baseline)`：同 ckptNames / latestCkpt —— 只看 `^model_\d+\.pt$`（ASCII），
//!     排除 baseline 里的名字，按数字升序取最后（最大）那个；目录读不了返回空/None。
//!   - `collect_wavs(dir)`：同 collectWav —— 最多下钻两层（depth>2 停），返回 `.wav`（大小写不敏感）文件；子目录先排再进（确定性）。
//!   - `dataset_restore(saved, now_ms)`：同 DatasetPrep 构造器 —— 存档 state=="running" → 改 failed、error「上次拆干声被打断了，重新点一次就行」、endedAt=now。
//!   - `dataset_apply_line(job, line, now_ms)`：同 DatasetPrep.start 的 onLine —— 空行忽略；非 `{` 开头/坏 JSON → tail 追加该行截 200 字符、只留最后 4 行；
//!     JSON 对象事件：`done` → state done、step 完成、segs=Number(e.segs ?? 旧)||旧、endedAt=now；`file` → index/total/name（Number||旧）；
//!     `slice` 且 state==done → segs += Number(e.segs)||0；step 标签：e.state==done 时 step=="file" → 下一个，否则空串；否则 name 非空用 name，再否则 step_name(step)；
//!     结果为空串 → 切段；写回 job.step。返回 true 表示像 Node 那样该 save（done 事件），不影响纯数据更新。

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    let h = hay.to_ascii_lowercase();
    h.find(needle)
}

/// `step[:\s]+(\d+)`：返回 (数字, 匹配原文)（从 step 开头到数字末尾）。
fn match_step(line: &str) -> Option<(u64, String)> {
    let bytes = line.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = find_ci(&line[from..], "step") {
        let start = from + rel;
        let mut i = start + 4;
        let ws_start = i;
        while i < bytes.len() && (bytes[i] == b':' || bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        // [:\s]+ 至少要一个分隔符；纯 "step45" 不算（和 TS 一致）
        if i == ws_start {
            from = start + 4;
            continue;
        }
        let d_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i > d_start {
            let n: u64 = line[d_start..i].parse().unwrap_or(0);
            return Some((n, line[start..i].to_string()));
        }
        from = start + 4;
    }
    None
}

/// `epoch[^\d]*(\d+)`：返回 (数字, 匹配原文)（从 epoch 开头到数字末尾）。
fn match_epoch(line: &str) -> Option<(u64, String)> {
    let start = find_ci(line, "epoch")?;
    let mut idx = start + 5;
    let mut d_start = None;
    for (off, ch) in line[idx..].char_indices() {
        if ch.is_ascii_digit() {
            d_start = Some(idx + off);
            break;
        }
        if ch.is_alphanumeric() {
            // [^\d]* 允许字母；TS 里也是任意非数字，所以继续
        }
    }
    let ds = d_start?;
    idx = ds;
    while idx < line.len() && line.as_bytes()[idx].is_ascii_digit() {
        idx += 1;
    }
    let n: u64 = line[ds..idx].parse().unwrap_or(0);
    Some((n, line[start..idx].to_string()))
}

pub fn parse_step(line: &str) -> Option<u64> {
    match_step(line).map(|(n, _)| n)
}

pub fn label_from_log(line: &str) -> String {
    if let Some((_, m)) = match_step(line) {
        return format!("训练中：{}", m.trim());
    }
    if let Some((_, m)) = match_epoch(line) {
        return format!("训练中：{}", m.trim());
    }
    "训练中".to_string()
}

/// 同 patchYaml：只替换每 key 第一次命中的行，保留该行前导空白；其余行（含其它 key/注释/空行）不动。
pub fn patch_yaml(tpl: &str, kv: &[(String, String)]) -> String {
    let mut lines: Vec<String> = tpl.split('\n').map(|s| s.to_string()).collect();
    for (key, val) in kv {
        for line in lines.iter_mut() {
            let cr = if line.ends_with('\r') { "\r" } else { "" };
            let body = line.trim_end_matches('\r');
            let ws_len = body.len() - body.trim_start_matches([' ', '\t']).len();
            let rest = &body[ws_len..];
            if rest.starts_with(key.as_str()) && rest[key.len()..].starts_with(':') {
                let indent = &body[..ws_len];
                *line = format!("{}{}: {}{}", indent, key, val, cr);
                break;
            }
        }
    }
    lines.join("\n")
}

pub fn ckpt_names(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if let Some(n) = e.file_name().to_str() {
                if let Some(num) = ckpt_number(n) {
                    let _ = num;
                    out.push(n.to_string());
                }
            }
        }
    }
    out
}

/// `^model_\d+\.pt$` → Some(数字)。
fn ckpt_number(name: &str) -> Option<u64> {
    let mid = name.strip_prefix("model_")?.strip_suffix(".pt")?;
    if mid.is_empty() || !mid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    mid.parse().ok()
}

pub fn latest_ckpt(dir: &Path, baseline: &[String]) -> Option<PathBuf> {
    let mut best: Option<(u64, String)> = None;
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let Some(n) = e.file_name().to_str().map(|s| s.to_string()) else { continue };
            let Some(num) = ckpt_number(&n) else { continue };
            if baseline.iter().any(|b| b == &n) {
                continue;
            }
            if best.as_ref().map(|(b, _)| num > *b).unwrap_or(true) {
                best = Some((num, n));
            }
        }
    }
    best.map(|(_, n)| dir.join(n))
}

pub fn collect_wavs(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 2 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let meta = match fs::metadata(&p) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_dir() {
            collect_wavs(&p, out, depth + 1);
        } else if let Some(n) = e.file_name().to_str() {
            if n.to_ascii_lowercase().ends_with(".wav") {
                out.push(p);
            }
        }
    }
}

pub fn dataset_restore(saved: Value, now_ms: i64) -> Value {
    let mut v = saved;
    if let Some(o) = v.as_object_mut() {
        if o.get("state").and_then(|s| s.as_str()) == Some("running") {
            o.insert("state".into(), Value::String("failed".into()));
            o.insert("error".into(), Value::String("上次拆干声被打断了，重新点一次就行".into()));
            o.insert("endedAt".into(), Value::from(now_ms));
        }
    }
    v
}

fn step_name(step: &str) -> &str {
    match step {
        "scan" => "找文件",
        "separate" => "六轨分离",
        "karaoke" => "拆主唱",
        "dereverb" => "去混响",
        "slice" => "切段",
        "" => "处理中",
        other => other,
    }
}

fn js_num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        // JS Number(null)=0，Number([])=0，Number([x])=Number(x)，Number({})=NaN
        Some(Value::Null) | None => 0.0,
        Some(Value::Array(a)) => if a.is_empty() { 0.0 } else { js_num(a.first()) },
        Some(Value::Object(_)) => f64::NAN,
    }
}

fn js_or_num(e: &Value, key: &str, old: f64) -> f64 {
    // Number(e[key] ?? old) || old   （Number(undefined/null) = 0，但 ?? old 保留 old；NaN/0 再 || old）
    let raw = match e.get(key) {
        None | Some(Value::Null) => old,
        other => js_num(other),
    };
    if raw.is_finite() && raw != 0.0 { raw } else if raw.is_nan() { old } else { old } // NaN||old 与 0||old 都等于 old
}

/// 同 DatasetPrep onLine；返回该事件是否触发 save（只有 done 事件会）。
pub fn dataset_apply_line(job: &mut Value, line: &str, now_ms: i64) -> bool {
    let t = line.trim();
    if t.is_empty() {
        return false;
    }
    let parsed: Option<Value> = if t.starts_with('{') { serde_json::from_str::<Value>(t).ok().filter(|v| v.is_object()) } else { None };
    let Some(e) = parsed else {
        let Some(o) = job.as_object_mut() else { return false };
        let mut tail: Vec<Value> = o.get("tail").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        tail.push(Value::String(t.chars().take(200).collect()));
        if tail.len() > 4 {
            let cut = tail.len() - 4;
            tail.drain(0..cut);
        }
        o.insert("tail".into(), Value::Array(tail));
        return false;
    };
    let Some(o) = job.as_object_mut() else { return false };
    let step = match e.get("step") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    };
    if step == "done" {
        let old_segs = js_num(o.get("segs"));
        let segs = js_or_num(&e, "segs", old_segs);
        o.insert("state".into(), Value::String("done".into()));
        o.insert("step".into(), Value::String("完成".into()));
        o.insert("segs".into(), num_value(segs));
        o.insert("endedAt".into(), Value::from(now_ms));
        return true;
    }
    if step == "file" {
        let old_index = js_num(o.get("index"));
        let old_total = js_num(o.get("total"));
        let index = js_or_num(&e, "index", old_index);
        let total = js_or_num(&e, "total", old_total);
        if !index.is_nan() {
            o.insert("index".into(), num_value(index));
        }
        if !total.is_nan() {
            o.insert("total".into(), num_value(total));
        }
        let name = match e.get("name") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.to_string(),
        };
        o.insert("name".into(), Value::String(name));
    }
    if step == "slice" && e.get("state").and_then(|v| v.as_str()) == Some("done") {
        let old_segs = js_num(o.get("segs"));
        let add = js_num(e.get("segs"));
        let add = if add.is_finite() { add } else { 0.0 };
        let ns = if old_segs.is_finite() { old_segs + add } else { add };
        o.insert("segs".into(), num_value(ns));
    }
    let label = match e.get("name") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    };
    let mut new_step = if e.get("state").and_then(|v| v.as_str()) == Some("done") {
        if step == "file" { "下一个".to_string() } else { String::new() }
    } else if !label.is_empty() {
        label
    } else {
        step_name(&step).to_string()
    };
    if new_step.is_empty() {
        new_step = "切段".to_string();
    }
    o.insert("step".into(), Value::String(new_step));
    false
}

fn num_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9.0e15 { Value::from(n as i64) } else { serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::from(0)) }
}

// ====================== 7c：训练配置生成 / 模型名 / 底模表（纯逻辑；仍未起子进程/切路由） ======================

#[derive(Clone, Debug)]
pub struct PretrainPack {
    pub id: &'static str,
    pub aux_layers: u32,
    pub aux_chans: u32,
    pub layers: u32,
    pub chans: u32,
}

/// 同 setup/constants.ts PRETRAIN_PACKS（顺序即回退索引：找不到用第 4 个 6x512_10x2048）。
pub const PRETRAIN_PACKS: [PretrainPack; 7] = [
    PretrainPack { id: "ddsp6.3_6x512_6x512", aux_layers: 6, aux_chans: 512, layers: 6, chans: 512 },
    PretrainPack { id: "ddsp6.3_6x512_6x768", aux_layers: 6, aux_chans: 512, layers: 6, chans: 768 },
    PretrainPack { id: "ddsp6.3_6x512_6x1024", aux_layers: 6, aux_chans: 512, layers: 6, chans: 1024 },
    PretrainPack { id: "ddsp6.3_6x512_10x2048", aux_layers: 6, aux_chans: 512, layers: 10, chans: 2048 },
    PretrainPack { id: "ddsp6.3_6x1024_6x1024", aux_layers: 6, aux_chans: 1024, layers: 6, chans: 1024 },
    PretrainPack { id: "ddsp6.3_10x1024_6x1024", aux_layers: 10, aux_chans: 1024, layers: 6, chans: 1024 },
    PretrainPack { id: "ddsp6.3_10x1024_6x512", aux_layers: 10, aux_chans: 1024, layers: 6, chans: 512 },
];

pub fn pretrain_pack(id: &str) -> &'static PretrainPack {
    PRETRAIN_PACKS.iter().find(|p| p.id == id).unwrap_or(&PRETRAIN_PACKS[3])
}

pub fn batch_for_pack(p: &PretrainPack) -> u32 {
    if p.chans >= 2048 { 30 } else if p.chans >= 1024 { 48 } else { 64 }
}

/// 2026-12-30 哥哥定：验证/保存间隔按「步」算（solver 里是 global_step % interval_val），固定每 150 步一次。
/// 旧规则跟轮数走：epochs<100 时每 5 步就验证/存一次（30 步一轮要验 6 次，时间全耗在验证 + 存 1GB 模型上）。
pub fn train_interval_val(_epochs: i64) -> i64 {
    150
}

/// 同 `Math.max(1, Math.ceil(cut / batch))`（cut/batch 整数除法向上取整）。
pub fn train_steps_per_epoch(cut: usize, batch: u32) -> i64 {
    if batch == 0 { return 1; }
    1.max(((cut as i64) + (batch as i64) - 1) / (batch as i64))
}

/// 2026-12-25：训练进程退出码非 0 时，判断训练是不是「其实已经跑完了」。
/// 官方 reflow/solver.py 跑完最后一轮不打印任何结束语——只在 train.log 里留下最后一步 `step: N` 和一段 `<validation>` + `loss: 数值`
/// （中间隔着几十个样本的采样进度条）。所以认：全文里最大的 step（parse_step 规则）≥ 总步数，且最后一个 `<validation>` 之后有 `loss: 数字`。
/// steps<=0（不知道总步数）时只要求有 step 行 + 末段验证。
pub fn log_looks_finished(log_text: &str, steps: i64) -> bool {
    let mut max_step: u64 = 0;
    for line in log_text.lines() {
        if let Some(s) = parse_step(line) {
            if s > max_step { max_step = s; }
        }
    }
    let reached = if steps > 0 { max_step >= steps as u64 } else { max_step > 0 };
    let after = match log_text.rfind("<validation>") {
        Some(i) => &log_text[i + "<validation>".len()..],
        None => "",
    };
    reached && has_loss_value(after)
}

/// 一段文本里有没有 `loss:` 后面跟着数字（允许空格/制表符；`loss: nan` 不算）。
fn has_loss_value(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i + 5 <= b.len() {
        if &b[i..i + 5] == b"loss:" {
            let mut j = i + 5;
            while j < b.len() && (b[j] == b' ' || b[j] == b'\t') { j += 1; }
            if j < b.len() && (b[j].is_ascii_digit() || (b[j] == b'-' && j + 1 < b.len() && b[j + 1].is_ascii_digit())) {
                return true;
            }
            i += 5;
        } else {
            i += 1;
        }
    }
    false
}

pub struct TrainConfigInput {
    pub expdir: String,
    pub device: String,
    pub epochs: i64,
    pub f0_min: f64,
    pub f0_max: f64,
    pub pack: &'static PretrainPack,
    /// 2026-12-30：每多少步验证/保存一次（<=0 用默认 train_interval_val）
    pub interval_val: i64,
    /// 2026-12-30：训练时随机变调数据增强（写 config 的 use_pitch_aug）
    pub use_pitch_aug: bool,
    /// 2026-12-30：优化器 "muon"（默认，Muon_AdamW）/ "adamw"
    pub optimizer: String,
}

fn replace_first_key_line(tpl: &str, key: &str, val: &str) -> String {
    patch_yaml(tpl, &[(key.to_string(), val.to_string())])
}

/// 同 Trainer.run() 里配置生成段（按 TS 顺序）：
/// patchYaml(train_path=data/train, valid_path=data/val, expdir=<反斜杠→/>, device='<device>', infer_step=25)
/// → epochs=epochs → interval_val=150 → n_chans/n_layers/n_aux_chans/n_aux_layers=pack.*
/// → f0_extractor='fcpe' → f0_min=round(f0Min) → f0_max=round(f0Max) → batch_size=batch(pack) → lr=0.0002 → cache_all_data=false。
/// 每个 key 只替换它第一次出现的 `^\s*key:.*$` 行；没出现的 key 不追加。
pub fn build_train_cfg(tpl: &str, inp: &TrainConfigInput) -> String {
    let expdir = inp.expdir.replace('\\', "/");
    let device_val = format!("'{}'", inp.device);
    let mut cfg = patch_yaml(
        tpl,
        &[
            ("train_path".to_string(), "data/train".to_string()),
            ("valid_path".to_string(), "data/val".to_string()),
            ("expdir".to_string(), expdir),
            ("device".to_string(), device_val),
            ("infer_step".to_string(), "25".to_string()),
        ],
    );
    cfg = replace_first_key_line(&cfg, "epochs", &format!("{}", inp.epochs));
    let iv = if inp.interval_val > 0 { inp.interval_val } else { train_interval_val(inp.epochs) };
    cfg = replace_first_key_line(&cfg, "interval_val", &format!("{}", iv));
    cfg = replace_first_key_line(&cfg, "use_pitch_aug", if inp.use_pitch_aug { "true" } else { "false" });
    let opt = match inp.optimizer.trim().to_ascii_lowercase().as_str() { "adamw" => "adamw", _ => "muon" };
    if cfg.lines().any(|l| l.trim_start().starts_with("optimizer:")) {
        cfg = replace_first_key_line(&cfg, "optimizer", &format!("'{}'", opt));
    } else {
        if !cfg.ends_with('\n') { cfg.push('\n'); }
        cfg.push_str(&format!("optimizer: '{}'\n", opt));
    }
    let p = inp.pack;
    cfg = replace_first_key_line(&cfg, "n_chans", &format!("{}", p.chans));
    cfg = replace_first_key_line(&cfg, "n_layers", &format!("{}", p.layers));
    cfg = replace_first_key_line(&cfg, "n_aux_chans", &format!("{}", p.aux_chans));
    cfg = replace_first_key_line(&cfg, "n_aux_layers", &format!("{}", p.aux_layers));
    cfg = replace_first_key_line(&cfg, "f0_extractor", "'fcpe'");
    cfg = replace_first_key_line(&cfg, "f0_min", &format!("{}", inp.f0_min.round() as i64));
    cfg = replace_first_key_line(&cfg, "f0_max", &format!("{}", inp.f0_max.round() as i64));
    cfg = replace_first_key_line(&cfg, "batch_size", &format!("{}", batch_for_pack(p)));
    cfg = replace_first_key_line(&cfg, "lr", "0.0002");
    cfg = replace_first_key_line(&cfg, "cache_all_data", "false");
    cfg
}

/// 同 Trainer.start 的名字清洗：去首尾空白；非法字符连续段折成 `-`（保留 ASCII 字母数字/`_`/`.`/`-`/中文 \u4e00-\u9fa5）；
/// 去掉开头与结尾的所有 `.`；空 / "." / ".." / Windows 保留名（con prn aux nul com\d lpt\d，大小写不敏感）→ Err。
pub fn sanitize_model_name(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    let mut out = String::new();
    let mut prev_dash = false;
    for c in s.chars() {
        let ok = c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' || ('\u{4e00}'..='\u{9fa5}').contains(&c);
        if ok {
            out.push(c);
            prev_dash = c == '-';
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let name = out.trim_matches('.').to_string();
    let low = name.to_ascii_lowercase();
    let reserved = matches!(low.as_str(), "con" | "prn" | "aux" | "nul" | "com1" | "com2" | "com3" | "com4" | "com5" | "com6" | "com7" | "com8" | "com9" | "lpt1" | "lpt2" | "lpt3" | "lpt4" | "lpt5" | "lpt6" | "lpt7" | "lpt8" | "lpt9");
    if name.is_empty() || name == "." || name == ".." || reserved {
        return Err("模型名不合法（不能是 . / .. 或系统保留名）".to_string());
    }
    Ok(name)
}

/// 同 Trainer.start 未给名字时：在 outDir（或 svcDir/exp）下找第一个 voice-N，目录不存在或目录里还没有 model_*.pt 就复用。
pub fn next_voice_name(base_root: &Path) -> String {
    let mut n = 1u32;
    loop {
        let dir = base_root.join(format!("voice-{}", n));
        if !dir.exists() || ckpt_names(&dir).is_empty() {
            return format!("voice-{}", n);
        }
        n += 1;
    }
}

/// 同 Trainer 构造器：读回的 train-jobs 存档里 state 是 queued/preparing/training 的 → state failed、label「上次训练被打断了」；
/// 其它原样；非数组 → 空。
pub fn restore_train_jobs(raw: &Value) -> Vec<Value> {
    let Some(arr) = raw.as_array() else { return Vec::new() };
    arr.iter().map(|j| {
        let mut v = j.clone();
        if let Some(o) = v.as_object_mut() {
            let st = o.get("state").and_then(|x| x.as_str()).unwrap_or("");
            if matches!(st, "queued" | "preparing" | "training") {
                o.insert("state".into(), Value::String("failed".into()));
                o.insert("label".into(), Value::String("上次训练被打断了".into()));
            }
        }
        v
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tmp(tag: &str) -> PathBuf {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-trainer-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn parse_step_and_label_rules() {
        assert_eq!(parse_step("epoch: 12 | 1/ 2 | step: 45"), Some(45));
        assert_eq!(parse_step("STEP 7 done"), Some(7));
        assert_eq!(parse_step("step:45"), Some(45));
        assert_eq!(parse_step("step45"), None);
        assert_eq!(parse_step("no progress here"), None);
        assert_eq!(parse_step("step: first then step: 99"), Some(99));
        assert_eq!(label_from_log("epoch: 12 | 1/ 2 | step: 45"), "训练中：step: 45");
        assert_eq!(label_from_log("Epoch 3 loss 0.1"), "训练中：Epoch 3");
        assert_eq!(label_from_log("epochs: abc"), "训练中");
        assert_eq!(label_from_log("loading weights"), "训练中");
        assert_eq!(label_from_log("  step:\t12  "), "训练中：step:\t12");
    }

    #[test]
    fn patch_yaml_only_first_matching_line() {
        let tpl = "data:\n  train: a\n  epochs: 100000   # steps\n  model:\n    epochs: 5\nlr: 0.0001\n";
        let kv = vec![
            ("epochs".to_string(), "200".to_string()),
            ("data".to_string(), "X".to_string()),
            ("missing".to_string(), "9".to_string()),
            ("lr".to_string(), "0.01".to_string()),
        ];
        let out = patch_yaml(tpl, &kv);
        let expect = "data: X\n  train: a\n  epochs: 200\n  model:\n    epochs: 5\nlr: 0.01\n";
        assert_eq!(out, expect);
        // 不存在的 key 不追加
        assert_eq!(patch_yaml("a: 1\n", &[("b".into(), "2".into())]), "a: 1\n");
        // 保持 \r\n 行尾
        assert_eq!(patch_yaml("x: 1\r\ny: 2\r\n", &[("y".into(), "3".into())]), "x: 1\r\ny: 3\r\n");
    }

    #[test]
    fn ckpt_latest_and_collect_wavs() {
        let d = tmp("ckpt");
        for n in ["model_9.pt", "model_10.pt", "model_100.pt", "model_x.pt", "model_2.pt.bak", "other.pt", "MODEL_5.PT"] {
            fs::write(d.join(n), b"x").unwrap();
        }
        let mut names = ckpt_names(&d);
        names.sort();
        assert_eq!(names, vec!["model_10.pt", "model_100.pt", "model_9.pt"]);
        assert_eq!(latest_ckpt(&d, &[]).unwrap(), d.join("model_100.pt"));
        // 排除 baseline 后取剩下的最大
        assert_eq!(latest_ckpt(&d, &["model_100.pt".to_string()]).unwrap(), d.join("model_10.pt"));
        assert_eq!(latest_ckpt(&d, &["model_100.pt".into(), "model_10.pt".into(), "model_9.pt".into()]), None);
        assert_eq!(latest_ckpt(&d.join("nope"), &[]), None);
        // collectWavs：两层子目录 + wav 大小写；三层不再进
        let w = tmp("wav");
        fs::create_dir_all(w.join("sub/deep")).unwrap();
        fs::create_dir_all(w.join("sub/deep/too")).unwrap();
        fs::write(w.join("a.wav"), b"").unwrap();
        fs::write(w.join("b.WAV"), b"").unwrap();
        fs::write(w.join("c.mp3"), b"").unwrap();
        fs::write(w.join("sub/d.wav"), b"").unwrap();
        fs::write(w.join("sub/deep/e.wav"), b"").unwrap();
        fs::write(w.join("sub/deep/too/f.wav"), b"").unwrap();
        let mut got = Vec::new();
        collect_wavs(&w, &mut got, 0);
        let rel: Vec<String> = got.iter().map(|p| p.strip_prefix(&w).unwrap().to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(rel, vec!["a.wav", "b.WAV", "sub/d.wav", "sub/deep/e.wav"]);
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&w);
    }

    #[test]
    fn dataset_events_reducer() {
        // running 存档恢复
        let saved = json!({"id":"u1","state":"running","mode":"song","step":"去混响","segs":3,"out":"x","startedAt":1,"tail":[]});
        let r = dataset_restore(saved, 999);
        assert_eq!(r["state"], "failed");
        assert_eq!(r["error"], "上次拆干声被打断了，重新点一次就行");
        assert_eq!(r["endedAt"], 999);
        assert_eq!(dataset_restore(json!({"state":"done","endedAt":5}), 999)["state"], "done");
        let mut job = json!({"id":"u1","state":"running","mode":"song","step":"准备","segs":0,"out":"x","startedAt":1,"tail":[]});
        assert!(!dataset_apply_line(&mut job, "", 10));
        assert!(!dataset_apply_line(&mut job, "plain log line", 10));
        let long = "z".repeat(250);
        dataset_apply_line(&mut job, &long, 10);
        for i in 0..4 { dataset_apply_line(&mut job, &format!("line{}", i), 10); }
        let tail: Vec<String> = job["tail"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        assert_eq!(tail.len(), 4);
        assert_eq!(tail[0], "line0");
        assert_eq!(tail[3], "line3");
        // file 事件：index/total/name + state running，label 空 → step_name(file)="file"
        dataset_apply_line(&mut job, r#"{"step":"file","index":2,"total":5,"name":"晴天"}"#, 11);
        assert_eq!((job["index"].as_i64(), job["total"].as_i64()), (Some(2), Some(5)));
        assert_eq!(job["name"], "晴天");
        assert_eq!(job["step"], "晴天");
        // 非数字 index 0 → 保留旧值
        dataset_apply_line(&mut job, r#"{"step":"file","index":0,"total":0,"name":""}"#, 12);
        assert_eq!((job["index"].as_i64(), job["total"].as_i64()), (Some(2), Some(5)));
        // slice done 累加 segs；state done 且 step slice 名称空 → 空串→切段
        dataset_apply_line(&mut job, r#"{"step":"slice","state":"done","segs":4}"#, 13);
        assert_eq!(job["segs"], 4);
        dataset_apply_line(&mut job, r#"{"step":"slice","state":"done","segs":2}"#, 14);
        assert_eq!(job["segs"], 6);
        // 非 done 的 step 名称映射
        assert!(!dataset_apply_line(&mut job, r#"{"step":"separate","state":"running"}"#, 15));
        assert_eq!(job["step"], "六轨分离");
        assert!(!dataset_apply_line(&mut job, r#"{"step":"file","state":"done"}"#, 16));
        assert_eq!(job["step"], "下一个");
        // done 事件：state done、step 完成、segs 更新、endedAt、返回 true
        assert!(dataset_apply_line(&mut job, r#"{"step":"done","segs":9}"#, 100));
        assert_eq!(job["state"], "done");
        assert_eq!(job["step"], "完成");
        assert_eq!(job["segs"], 9);
        assert_eq!(job["endedAt"], 100);
        // done 事件不带 segs → 保留旧 9
        let mut j2 = json!({"state":"running","step":"x","segs":7,"tail":[]});
        assert!(dataset_apply_line(&mut j2, r#"{"step":"done"}"#, 5));
        assert_eq!(j2["segs"], 7);
    }

    #[test]
    fn train_cfg_and_pack_values() {
        let tpl = "train_path: data/tr\nvalid_path: data/va\nexpdir: exp/tpl\ndevice: cuda\ninfer_step: 50\n  epochs: 100000\n  interval_val: 1\n  n_chans: 1024\n  n_layers: 6\n  n_aux_chans: 1024\n  n_aux_layers: 6\n  f0_extractor: 'rmvpe'\n  f0_min: 50\n  f0_max: 2000\n  batch_size: 16\n  lr: 0.001\n  cache_all_data: true\n";
        assert_eq!(pretrain_pack("nope").id, "ddsp6.3_6x512_10x2048");
        assert_eq!(pretrain_pack("ddsp6.3_6x1024_6x1024").chans, 1024);
        assert_eq!(pretrain_pack("ddsp6.3_10x1024_6x512").aux_layers, 10);
        let p512 = pretrain_pack("ddsp6.3_6x512_6x512");
        let p768 = pretrain_pack("ddsp6.3_6x512_6x768");
        let p1024 = pretrain_pack("ddsp6.3_6x512_6x1024");
        let p2048 = pretrain_pack("ddsp6.3_6x512_10x2048");
        assert_eq!((batch_for_pack(p512), batch_for_pack(p768), batch_for_pack(p1024), batch_for_pack(p2048)), (64, 64, 48, 30));
        // 2026-12-30：验证/保存间隔固定 150 步，不随轮数变
        for e in [5, 99, 100, 600, 1200] {
            assert_eq!(train_interval_val(e), 150);
        }
        assert_eq!(train_steps_per_epoch(10, 30), 1);
        assert_eq!(train_steps_per_epoch(31, 30), 2);
        assert_eq!(train_steps_per_epoch(100, 30), 4);
        let inp = TrainConfigInput { expdir: "F:\\exp\\我的模型".into(), device: "cuda".into(), epochs: 200, f0_min: 65.4, f0_max: 800.6, pack: p2048, interval_val: 0, use_pitch_aug: true, optimizer: "muon".into() };
        let out = build_train_cfg(tpl, &inp);
        let expect = "train_path: data/train\nvalid_path: data/val\nexpdir: F:/exp/我的模型\ndevice: 'cuda'\ninfer_step: 25\n  epochs: 200\n  interval_val: 150\n  n_chans: 2048\n  n_layers: 10\n  n_aux_chans: 512\n  n_aux_layers: 6\n  f0_extractor: 'fcpe'\n  f0_min: 65\n  f0_max: 801\n  batch_size: 30\n  lr: 0.0002\n  cache_all_data: false\noptimizer: 'muon'\n";
        assert_eq!(out, expect);
        // 小 epochs：interval 150；cpu 设备；模板缺 key 不追加
        let inp2 = TrainConfigInput { expdir: "exp/x".into(), device: "cpu".into(), epochs: 5, f0_min: 50.0, f0_max: 1300.0, pack: p1024, interval_val: 0, use_pitch_aug: true, optimizer: "muon".into() };
        let out2 = build_train_cfg("epochs: 1\nbatch_size: 2\n", &inp2);
        assert_eq!(out2, "epochs: 5\nbatch_size: 48\noptimizer: 'muon'\n");
        let inp3 = TrainConfigInput { expdir: "exp/x".into(), device: "cuda".into(), epochs: 5, f0_min: 65.0, f0_max: 800.0, pack: p2048, interval_val: 0, use_pitch_aug: false, optimizer: "adamw".into() };
        let out3 = build_train_cfg("use_pitch_aug: true \n", &inp3);
        assert!(out3.contains("use_pitch_aug: false"));
        assert!(out3.contains("optimizer: 'adamw'"));
    }

    #[test]
    fn model_name_and_restore_jobs() {
        assert_eq!(sanitize_model_name("  晴天  Live! v2  ").unwrap(), "晴天-Live-v2");
        assert_eq!(sanitize_model_name("..foo..").unwrap(), "foo");
        assert_eq!(sanitize_model_name("a/b\\c").unwrap(), "a-b-c");
        assert_eq!(sanitize_model_name("voice_1.2").unwrap(), "voice_1.2");
        assert_eq!(sanitize_model_name("COM10").unwrap(), "COM10");
        for bad in ["", ".", "..", "...", "CON", "con", "Prn", "aux", "NUL", "com1", "LPT9"] {
            assert_eq!(sanitize_model_name(bad).unwrap_err(), "模型名不合法（不能是 . / .. 或系统保留名）", "bad={bad}");
        }
        let root = tmp("voice");
        fs::create_dir_all(root.join("voice-1")).unwrap();
        fs::write(root.join("voice-1/model_5.pt"), b"x").unwrap();
        fs::create_dir_all(root.join("voice-2")).unwrap(); // 空目录：没模型，复用
        assert_eq!(next_voice_name(&root), "voice-2");
        fs::write(root.join("voice-2/model_1.pt"), b"x").unwrap();
        assert_eq!(next_voice_name(&root), "voice-3");
        let _ = fs::remove_dir_all(&root);
        let raw = json!([
            {"id":"a","state":"queued","label":"排队中"},
            {"id":"b","state":"preparing","label":"准备数据"},
            {"id":"c","state":"training","label":"训练中","step":3},
            {"id":"d","state":"done","label":"练好了：model_10.pt"},
            {"id":"e","state":"failed","label":"没练成"}
        ]);
        let got = restore_train_jobs(&raw);
        assert_eq!(got[0]["state"], "failed"); assert_eq!(got[0]["label"], "上次训练被打断了");
        assert_eq!(got[1]["label"], "上次训练被打断了");
        assert_eq!(got[2]["state"], "failed"); assert_eq!(got[2]["step"], 3);
        assert_eq!(got[3]["state"], "done"); assert_eq!(got[3]["label"], "练好了：model_10.pt");
        assert_eq!(got[4]["state"], "failed"); assert_eq!(got[4]["label"], "没练成");
        assert!(restore_train_jobs(&json!({"not":"array"})).is_empty());
    }

    #[test]
    fn log_looks_finished_detects_completed_training() {
        let bar: String = (0..60).map(|i| format!("sample time step:  76%|######   | 19/25 [00:00<00:00, {}.00it/s]\n", 170 + i)).collect();
        let full = format!("epoch: 119 |  24/ 25 | exp | batch/s: 2.00 | lr: 0.0002 | loss: 0.174 | time: 1:05:43.7 | step: 3000\n --- <validation> --- \n{}loss: 0.383. \n", bar);
        assert!(log_looks_finished(&full, 3000));
        assert!(!log_looks_finished(&full, 3001));      // 没跑满
        assert!(log_looks_finished(&full, 2500));       // 超过总步数也算跑满
        assert!(!log_looks_finished(&full.replacen("loss: 0.383", "loss: nan", 1), 3000)); // 验证没给出数值
        let cut = &full[..full.rfind("loss: 0.383").unwrap()];
        assert!(!log_looks_finished(cut, 3000));         // 验证跑到一半（没有 loss 行）
        let early = "epoch: 3 | 5/ 25 | exp | step: 80\nsample time step: 25/25\n --- <validation> --- \nloss: 0.5\n";
        assert!(!log_looks_finished(early, 3000));       // 中途退出：步数没满
        let no_val = "epoch: 119 |  24/ 25 | exp | step: 3000\n";
        assert!(!log_looks_finished(no_val, 3000));      // 步数到了但没有验证结果
        assert!(log_looks_finished("step: 3000\n<validation>\nloss: 0.383", 0)); // 不知道总步数时只认 step + 验证
        assert!(!log_looks_finished("", 3000));
    }
}
