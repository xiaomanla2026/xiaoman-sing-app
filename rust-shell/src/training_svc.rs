//! 2026-12-22 Phase 3 · Batch 7e：Trainer 常驻管理（train / train-start / train-stop 切到 Rust）。
//!
//! 对照 train.ts（onDone 自动导入声音/改 settings/reload 尚未迁，训练完只更新 job 状态并保留 ckpt 文件）。

#![allow(dead_code)]

use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::trainer;

struct TrainState {
    jobs: Vec<Value>,
}

pub struct TrainingSvc {
    data_dir: PathBuf,
    runtime_dir: PathBuf,
    svc_dir: PathBuf,
    jobs_file: PathBuf,
    state: Mutex<TrainState>,
    run_lock: Mutex<()>,
    child_pid: Mutex<Option<u32>>,
    cancelled: Mutex<HashSet<String>>,
}

static SVC: OnceLock<Arc<TrainingSvc>> = OnceLock::new();

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn iso_date(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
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
    format!("{:04}-{:02}-{:02}", y, m, d)
}

fn base36(mut n: u64) -> String {
    if n == 0 { return "0".to_string(); }
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    while n > 0 {
        out.push(digits[(n % 36) as usize] as char);
        n /= 36;
    }
    out.iter().rev().collect()
}

fn resolve_abs(p: &str) -> PathBuf {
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

fn js_num_opt(v: Option<&Value>, def: f64) -> f64 {
    match v {
        Some(Value::Null) | None => def,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(def),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        _ => f64::NAN,
    }
}

fn detect_device() -> String {
    static DEV: OnceLock<String> = OnceLock::new();
    DEV.get_or_init(|| {
        if let Ok(v) = std::env::var("XIAOMAN_TRAIN_DEVICE") {
            if !v.trim().is_empty() {
                return v.trim().to_string();
            }
        }
        #[cfg(not(windows))]
        { return if crate::studio::ensure_gpu().is_some() { "cuda".to_string() } else { "cpu".to_string() }; }
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-Command", "(Get-CimInstance Win32_VideoController).Name -join ';'"]);
        c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        if let Ok(o) = c.output() {
            let s = String::from_utf8_lossy(&o.stdout).to_ascii_lowercase();
            if s.contains("nvidia") || s.contains("radeon") || s.contains("amd") || s.contains("rx ") {
                return "cuda".to_string();
            }
        }
        "cpu".to_string()
    }).clone()
}

pub fn init(runtime_dir: PathBuf, data_dir: PathBuf) {
    let svc_dir = data_dir.join("svc");
    let jobs_file = svc_dir.join("train-jobs.json");
    let jobs = fs::read_to_string(&jobs_file).ok().and_then(|raw| {
        serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')).ok().map(|v| trainer::restore_train_jobs(&v))
    }).unwrap_or_default();
    let svc = Arc::new(TrainingSvc {
        data_dir, runtime_dir, svc_dir, jobs_file,
        state: Mutex::new(TrainState { jobs }),
        run_lock: Mutex::new(()),
        child_pid: Mutex::new(None),
        cancelled: Mutex::new(HashSet::new()),
    });
    let _ = SVC.set(svc);
}

fn svc() -> Option<Arc<TrainingSvc>> {
    SVC.get().cloned()
}

impl TrainingSvc {
    fn save(&self) {
        let jobs = { self.state.lock().ok().map(|g| g.jobs.clone()).unwrap_or_default() };
        if let Some(parent) = self.jobs_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&self.jobs_file, serde_json::to_string(&jobs).unwrap_or_else(|_| "[]".to_string()));
    }

    fn pick_python(&self) -> String {
        let settings = crate::studio::load_settings(&self.data_dir, &self.runtime_dir);
        let py = settings.get("python").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let cfg = settings.get("config").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if !py.is_empty() && !cfg.is_empty() {
            return py;
        }
        crate::studio::norm_path(&crate::setup_base::setup_python(&self.data_dir.join("engine")))
    }

    fn patch(&self, id: &str, fields: &[(&str, Value)]) {
        {
            let Ok(mut g) = self.state.lock() else { return };
            if let Some(j) = g.jobs.iter_mut().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)) {
                if let Some(o) = j.as_object_mut() {
                    for (k, v) in fields {
                        o.insert((*k).to_string(), v.clone());
                    }
                    o.insert("updatedAt".into(), json!(now_ms()));
                }
            }
        }
        self.save();
    }

    fn is_cancelled(&self, id: &str) -> bool {
        self.cancelled.lock().map(|s| s.contains(id)).unwrap_or(false)
    }

    pub fn snapshot(&self) -> Value {
        let mut jobs = { self.state.lock().ok().map(|g| g.jobs.clone()).unwrap_or_default() };
        let now = now_ms();
        let mut changed = false;
        for j in jobs.iter_mut() {
            let label = j.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if label != "上次训练被打断了" && label != "插件重启过，但训练进程还在跑" {
                continue;
            }
            let dir = j.get("dir").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let mut newest: i64 = 0;
            let mut newest_is_train = false;
            let mut newest_path: Option<PathBuf> = None;
            for name in ["train.log", "preprocess.log"] {
                let p = Path::new(&dir).join(name);
                if let Ok(md) = fs::metadata(&p) {
                    let m = md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
                    if m > newest {
                        newest = m;
                        newest_is_train = name == "train.log";
                        newest_path = Some(p);
                    }
                }
            }
            if newest > 0 && now - newest <= 180_000 {
                let state = if newest_is_train { "training" } else { "preparing" };
                let tail: Vec<String> = newest_path.as_ref().and_then(|p| fs::read_to_string(p).ok()).map(|s| {
                    let mut v: Vec<String> = s.split('\n').map(|x| x.trim_end_matches('\r').to_string()).filter(|x| !x.is_empty()).collect();
                    if v.len() > 12 { v = v[v.len() - 12..].to_vec(); }
                    v
                }).unwrap_or_default();
                if let Some(o) = j.as_object_mut() {
                    o.insert("state".into(), json!(state));
                    o.insert("label".into(), json!("插件重启过，但训练进程还在跑"));
                    o.insert("tail".into(), json!(tail));
                }
                changed = true;
            } else if matches!(j.get("state").and_then(|v| v.as_str()), Some("training") | Some("preparing")) {
                if let Some(o) = j.as_object_mut() {
                    o.insert("state".into(), json!("failed"));
                    o.insert("label".into(), json!("上次训练被打断了"));
                    o.insert("reason".into(), json!("插件重启过，训练进程已不在或已结束；要续训请重新开始"));
                }
                changed = true;
            }
        }
        if changed {
            if let Ok(mut g) = self.state.lock() {
                g.jobs = jobs.clone();
            }
            self.save();
        }
        let start = jobs.len().saturating_sub(10);
        json!({"jobs": jobs[start..].to_vec()})
    }

    pub fn start(self: &Arc<Self>, body: &Value) -> Result<Value, String> {
        let get_str = |k: &str| match body.get(k) {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        let dataset = get_str("datasetDir");
        if dataset.is_empty() {
            return Err("没给干声目录".to_string());
        }
        if !Path::new(&dataset).exists() {
            return Err(format!("目录不存在：{}", dataset));
        }
        let root = get_str("outDir");
        let mut name = get_str("name");
        if name.is_empty() {
            let where_ = if root.is_empty() { resolve_abs(&crate::studio::norm_path(&self.svc_dir.join("exp"))) } else { resolve_abs(&root) };
            let mut n = 1u32;
            loop {
                let dir = where_.join(format!("voice-{}", n));
                if !dir.exists() || trainer::ckpt_names(&dir).is_empty() {
                    break;
                }
                n += 1;
            }
            name = format!("voice-{}", n);
        }
        let name = trainer::sanitize_model_name(&name)?;
        let base_root = if root.is_empty() { resolve_abs(&crate::studio::norm_path(&self.svc_dir.join("exp"))) } else { resolve_abs(&root) };
        let job_dir = resolve_abs(&format!("{}{}{}", base_root.to_string_lossy(), std::path::MAIN_SEPARATOR, name));
        if job_dir.parent() != Some(base_root.as_path()) {
            return Err("模型保存位置不合法".to_string());
        }
        let ts = now_ms();
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos() as u64).unwrap_or(0);
        let id = format!("{}{}", base36(ts.max(0) as u64), &base36(nanos ^ (std::process::id() as u64) << 16)[..4.min(base36(nanos ^ (std::process::id() as u64) << 16).len())]);
        let baseline: Vec<String> = trainer::ckpt_names(&job_dir);
        let job = json!({
            "id": id, "name": name, "dataset": dataset, "state": "queued", "label": "排队中", "tail": [],
            "dir": crate::studio::norm_path(&job_dir), "startedAt": ts, "updatedAt": ts, "baseline": baseline
        });
        {
            let mut g = self.state.lock().map_err(|_| "训练锁坏了".to_string())?;
            g.jobs.push(job.clone());
        }
        self.save();
        let me = self.clone();
        let id2 = id.clone();
        let epochs_f = js_num_opt(body.get("epochs"), 100.0);
        let epochs = if epochs_f.is_finite() { epochs_f as i64 } else { 100 };
        let f0min = js_num_opt(body.get("f0Min"), 65.0);
        let f0max = js_num_opt(body.get("f0Max"), 800.0);
        // 2026-12-30：训练高级项（验证间隔按步 / 随机变调增强 / 优化器），默认 150 步、开、Muon
        let iv_f = js_num_opt(body.get("intervalVal"), 150.0);
        let interval_val = if iv_f.is_finite() { (iv_f as i64).clamp(10, 2000) } else { 150 };
        let use_pitch_aug = body.get("usePitchAug").and_then(|v| v.as_bool()).unwrap_or(true);
        let opt_raw = body.get("optimizer").and_then(|v| v.as_str()).unwrap_or("muon").trim().to_ascii_lowercase();
        let optimizer = if opt_raw == "adamw" { "adamw".to_string() } else { "muon".to_string() };
        std::thread::spawn(move || me.run(&id2, epochs, if f0min.is_finite() { f0min } else { 65.0 }, if f0max.is_finite() { f0max } else { 800.0 }, interval_val, use_pitch_aug, optimizer));
        Ok(job)
    }

    fn run(&self, id: &str, epochs: i64, f0_min: f64, f0_max: f64, interval_val: i64, use_pitch_aug: bool, optimizer: String) {
        let _guard = self.run_lock.lock();
        if self.is_cancelled(id) {
            return;
        }
        let res = self.run_inner(id, epochs, f0_min, f0_max, interval_val, use_pitch_aug, optimizer);
        if let Err(e) = res {
            if !self.is_cancelled(id) && !e.is_empty() {
                let cut: String = { let c: Vec<char> = e.chars().collect(); if c.len() > 300 { c[c.len() - 300..].iter().collect() } else { e } };
                self.patch(id, &[("state", json!("failed")), ("label", json!("没练成")), ("reason", json!(cut))]);
            }
        }
    }

    fn run_inner(&self, id: &str, epochs: i64, f0_min: f64, f0_max: f64, interval_val: i64, use_pitch_aug: bool, optimizer: String) -> Result<(), String> {
        let job = { self.state.lock().ok().and_then(|g| g.jobs.iter().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)).cloned()) }.ok_or_else(|| String::new())?;
        let job_dir = PathBuf::from(job.get("dir").and_then(|v| v.as_str()).unwrap_or(""));
        let dataset = job.get("dataset").and_then(|v| v.as_str()).unwrap_or("").to_string();
        self.patch(id, &[("state", json!("preparing")), ("label", json!("准备数据"))]);
        let svc = self.svc_dir.clone();
        for f in ["train_reflow.py", "configs/reflow.yaml"] {
            if !svc.join(f).exists() {
                return Err(format!("引擎里缺 {}（先在一键准备里装换声引擎）", f));
            }
        }
        let pre_script = if svc.join("preprocess_one.py").exists() { "preprocess_one.py" } else { "preprocess.py" };
        if !svc.join(pre_script).exists() {
            return Err("引擎里缺 preprocess.py / preprocess_one.py".to_string());
        }
        let mut wavs = Vec::new();
        trainer::collect_wavs(Path::new(&dataset), &mut wavs, 0);
        if wavs.len() < 3 {
            return Err(format!("干声只有 {} 个 wav，至少要 3 个", wavs.len()));
        }
        let train_dir = svc.join("data").join("train").join("audio");
        let val_dir = svc.join("data").join("val").join("audio");
        let _ = fs::remove_dir_all(svc.join("data").join("train"));
        let _ = fs::remove_dir_all(svc.join("data").join("val"));
        fs::create_dir_all(&train_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&val_dir).map_err(|e| e.to_string())?;
        let cut = ((wavs.len() as f64) * 0.9).floor().max(1.0) as usize;
        for (i, src) in wavs.iter().enumerate() {
            let base = src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let dst = if i < cut { train_dir.join(format!("{:04}-{}", i + 1, base)) } else { val_dir.join(format!("{:04}-{}", i + 1, base)) };
            if fs::hard_link(src, &dst).is_err() {
                let _ = fs::copy(src, &dst);
            }
        }
        fs::create_dir_all(&job_dir).map_err(|e| e.to_string())?;
        let tpl = fs::read_to_string(svc.join("configs/reflow.yaml")).map_err(|e| e.to_string())?;
        let settings = crate::studio::load_settings(&self.data_dir, &self.runtime_dir);
        let pack_id = settings.get("pretrainModel").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()).unwrap_or("ddsp6.3_6x512_10x2048");
        let pack = trainer::pretrain_pack(pack_id);
        let device = detect_device();
        let inp = trainer::TrainConfigInput { expdir: crate::studio::norm_path(&job_dir), device: device.clone(), epochs, f0_min, f0_max, pack, interval_val, use_pitch_aug, optimizer: optimizer.clone() };
        let cfg = trainer::build_train_cfg(&tpl, &inp);
        let cfg_path = job_dir.join("config.yaml");
        fs::write(&cfg_path, &cfg).map_err(|e| e.to_string())?;
        // 官方源码幂等补丁（只改 engine/svc 副本）
        if let Ok(src) = fs::read_to_string(svc.join("logger/utils.py")) {
            if src.contains("open(path_config, \"r\")") {
                let _ = fs::write(svc.join("logger/utils.py"), src.replace("open(path_config, \"r\")", "open(path_config, \"r\", encoding=\"utf-8\")"));
            }
        }
        if let Ok(src) = fs::read_to_string(svc.join("ddsp/vocoder.py")) {
            let old = "f0 = self.fcpe(_audio, sr=self.sample_rate, decoder_mode=\"local_argmax\", threshold=0.006)";
            let new = "f0 = self.fcpe.infer(_audio, sr=self.sample_rate, f0_min=self.f0_min, f0_max=self.f0_max, decoder_mode=\"local_argmax\", threshold=0.006)";
            if src.contains(old) {
                let _ = fs::write(svc.join("ddsp/vocoder.py"), src.replace(old, new));
            }
        }
        // 2026-12-30：优化器可选（config 里 optimizer: 'adamw' 走 AdamW，默认仍是 Muon_AdamW）；改 engine/svc 副本，幂等
        if let Ok(src) = fs::read_to_string(svc.join("train_reflow.py")) {
            if !src.contains("_XM_OPT_SWITCH") {
                let old = "    optimizer = Muon_AdamW(model, \n                    muon_args={'weight_decay': args.train.weight_decay}, \n                    adamw_args={'weight_decay': 0})";
                let new = "    # _XM_OPT_SWITCH\n    if str(getattr(args, 'optimizer', 'muon')).lower() == 'adamw':\n        optimizer = torch.optim.AdamW(model.parameters(), lr=args.train.lr, weight_decay=args.train.weight_decay)\n    else:\n        optimizer = Muon_AdamW(model, \n                    muon_args={'weight_decay': args.train.weight_decay}, \n                    adamw_args={'weight_decay': 0})";
                let src2 = src.replace("\r\n", "\n");
                if src2.contains(old) {
                    let _ = fs::write(svc.join("train_reflow.py"), src2.replacen(old, new, 1));
                }
            }
        }
        // 2026-12-31：官方 logger/saver.py 开头无条件 `from torch.utils.tensorboard import SummaryWriter`，
        // 而换声引擎的依赖里没装 tensorboard → 训练进程一起步就 ModuleNotFoundError（真机验证抓到的 BUG）。
        // 幂等打容错补丁：缺 tensorboard 时只跳过 tensorboard 日志（log_info.txt 照写），训练照常。
        if let Ok(src) = fs::read_to_string(svc.join("logger/saver.py")) {
            if !src.contains("_XM_TB_GUARD") {
                let mut s2 = src.replace("\r\n", "\n");
                s2 = s2.replace(
                    "from torch.utils.tensorboard import SummaryWriter",
                    "# _XM_TB_GUARD\ntry:\n    from torch.utils.tensorboard import SummaryWriter\nexcept Exception:\n    SummaryWriter = None",
                );
                s2 = s2.replace(
                    "self.writer = SummaryWriter(os.path.join(self.expdir, 'logs'))",
                    "self.writer = SummaryWriter(os.path.join(self.expdir, 'logs')) if SummaryWriter is not None else None",
                );
                s2 = s2.replace(
                    "            self.writer.add_scalar(k, v, self.global_step)",
                    "            if self.writer is not None: self.writer.add_scalar(k, v, self.global_step)",
                );
                s2 = s2.replace(
                    "        self.writer.add_figure(name, fig, self.global_step)",
                    "        if self.writer is not None: self.writer.add_figure(name, fig, self.global_step)",
                );
                s2 = s2.replace(
                    "            self.writer.add_audio(k, v, global_step=self.global_step, sample_rate=self.sample_rate)",
                    "            if self.writer is not None: self.writer.add_audio(k, v, global_step=self.global_step, sample_rate=self.sample_rate)",
                );
                if s2.contains("_XM_TB_GUARD") && s2.contains("SummaryWriter = None") {
                    let _ = fs::write(svc.join("logger/saver.py"), s2);
                }
            }
        }
        // 底模种子 model_0.pt + .seed-pack；baseline 追加
        let base_model = svc.join("pretrain").join(format!("{}.pt", pack.id));
        let seed = job_dir.join("model_0.pt");
        let seed_pack = job_dir.join(".seed-pack");
        let old_pack = fs::read_to_string(&seed_pack).map(|s| s.trim().to_string()).unwrap_or_default();
        if seed.exists() && old_pack != pack.id {
            let _ = fs::remove_file(&seed);
        }
        if base_model.exists() && !seed.exists() {
            let ok = fs::hard_link(&base_model, &seed).is_ok() || fs::copy(&base_model, &seed).is_ok();
            if ok {
                let _ = fs::write(&seed_pack, pack.id);
                let mut g = self.state.lock().map_err(|_| "训练锁坏了".to_string())?;
                if let Some(j) = g.jobs.iter_mut().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)) {
                    if let Some(o) = j.as_object_mut() {
                        let mut bl: Vec<Value> = o.get("baseline").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                        bl.push(json!("model_0.pt"));
                        o.insert("baseline".into(), Value::Array(bl));
                    }
                }
            }
        }
        self.save();
        // 预处理
        self.patch(id, &[("label", json!(format!("预处理（{} 段）", wavs.len())))]);
        let pre_log = job_dir.join("preprocess.log");
        let py = self.pick_python();
        let pre_args = vec![crate::studio::norm_path(&svc.join(pre_script)), "-c".into(), crate::studio::norm_path(&cfg_path)];
        let pre_code = self.spawn_log(&py, &pre_args, &pre_log, id);
        if self.is_cancelled(id) {
            return Ok(());
        }
        if pre_code != 0 {
            return Err(format!("预处理失败（退出码 {}），看 {}", pre_code, crate::studio::norm_path(&pre_log)));
        }
        let steps_per_epoch = trainer::train_steps_per_epoch(cut, trainer::batch_for_pack(pack));
        self.patch(id, &[
            ("state", json!("training")), ("label", json!("训练中")), ("step", json!(0)),
            ("steps", json!(steps_per_epoch * epochs.max(0))), ("trainStartedAt", json!(now_ms())),
        ]);
        let train_log = job_dir.join("train.log");
        let train_args = vec![crate::studio::norm_path(&svc.join("train_reflow.py")), "-c".into(), crate::studio::norm_path(&cfg_path)];
        let code = self.spawn_log(&py, &train_args, &train_log, id);
        if self.is_cancelled(id) {
            return Ok(());
        }
        let mut finished_after_nonzero: Option<(i32, i64)> = None;
        if code != 0 {
            // 2026-12-25：退出码非 0 不等于训练没完成——实跑遇到：3000 步与最后一次验证都跑完、model_3000.pt 已落盘，进程却在收尾时以非 0 退出
            // （官方 solver.py 跑完本身不打印结束语）。只要新权重已落盘、日志里步数已跑满、末次验证完整，就按「练好了」收尾；其余非 0 仍按失败处理。
            let txt = fs::read_to_string(&train_log).unwrap_or_default();
            let (steps, baseline_now): (i64, Vec<String>) = {
                let g = self.state.lock().map_err(|_| "训练锁坏了".to_string())?;
                let jb = g.jobs.iter().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(id));
                let st = jb.and_then(|j| j.get("steps")).and_then(|v| v.as_i64()).unwrap_or(0);
                let bl = jb.and_then(|j| j.get("baseline")).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
                (st, bl)
            };
            if trainer::latest_ckpt(&job_dir, &baseline_now).is_none() || !trainer::log_looks_finished(&txt, steps) {
                return Err(format!("训练进程退出（码 {}），看 {}", code, crate::studio::norm_path(&train_log)));
            }
            finished_after_nonzero = Some((code, steps));
        }
        let baseline: Vec<String> = {
            let g = self.state.lock().map_err(|_| "训练锁坏了".to_string())?;
            g.jobs.iter().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)).and_then(|j| j.get("baseline")).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default()
        };
        let ckpt = trainer::latest_ckpt(&job_dir, &baseline);
        let mut label = match &ckpt {
            Some(c) => format!("练好了：{}", c.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()),
            None => "训练结束了，但没到保存点（模型没存）——把 epochs 调大（比如 300）再训一次".to_string(),
        };
        let mut done_fields: Vec<(&str, Value)> = vec![("state", json!("done")), ("label", json!(label.clone()))];
        if let Some((nzc, st)) = finished_after_nonzero {
            label = format!("{}（训练进程退出码 {}，但步数和最后验证都跑完、模型已保存）", label, nzc);
            done_fields = vec![("state", json!("done")), ("label", json!(label)), ("reason", json!(format!("训练进程退出码 {}（非 0），但日志显示已跑满 {} 步且最后验证完成，视为训练完成", nzc, st)))];
        }
        self.patch(id, &done_fields);
        // 2026-12-22 Batch 7f：onDone —— 收进「她的声音」→ 链接进桥 exp（带 config）→ 改 settings（voice/svcCkpt）→ ensureBridge + /reload
        if let Some(c) = &ckpt {
            let _ = self.auto_import_voice(c);
        }
        Ok(())
    }

    /// 起 python 子进程，stdout/stderr 逐行写日志 + 更新 job tail/step；返回退出码（6 小时超时 → -2，起不来 → -1）。
    fn spawn_log(&self, python: &str, args: &[String], log_file: &Path, id: &str) -> i32 {
        let file = match fs::File::create(log_file) {
            Ok(f) => Arc::new(Mutex::new(f)),
            Err(_) => return -3,
        };
        let mut c = Command::new(python);
        c.args(args).current_dir(&self.svc_dir);
        c.env("PYTHONIOENCODING", "utf-8").env("PYTHONUNBUFFERED", "1").env("MIOPEN_FIND_MODE", "FAST").env("MIOPEN_DEBUG_DISABLE_FIND_DB", "1");
        c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let mut child = match c.spawn() {
            Ok(ch) => ch,
            Err(_) => return -1,
        };
        let pid = child.id();
        if let Ok(mut g) = self.child_pid.lock() {
            *g = Some(pid);
        }
        let mut readers = Vec::new();
        if let Some(o) = child.stdout.take() {
            let me = svc().unwrap_or_else(|| SVC.get().unwrap().clone());
            let lf = file.clone();
            let id_s = id.to_string();
            readers.push(std::thread::spawn(move || {
                for line in BufReader::new(o).lines().map_while(Result::ok) {
                    if let Ok(mut f) = lf.lock() { let _ = writeln!(f, "{}", line); }
                    me.feed_line(&id_s, &line);
                }
            }));
        }
        if let Some(e) = child.stderr.take() {
            let me = svc().unwrap_or_else(|| SVC.get().unwrap().clone());
            let lf = file.clone();
            let id_s = id.to_string();
            readers.push(std::thread::spawn(move || {
                for line in BufReader::new(e).lines().map_while(Result::ok) {
                    if let Ok(mut f) = lf.lock() { let _ = writeln!(f, "{}", line); }
                    me.feed_line(&id_s, &line);
                }
            }));
        }
        let start = Instant::now();
        let mut code = -1;
        loop {
            match child.try_wait() {
                Ok(Some(st)) => { code = st.code().unwrap_or(-1); break; }
                Ok(None) => {
                    if start.elapsed() >= Duration::from_secs(6 * 3600) {
                        #[cfg(windows)]
                        {
                            let mut k = Command::new("taskkill");
                            k.args(["/pid", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                            use std::os::windows::process::CommandExt;
                            k.creation_flags(0x0800_0000);
                            let _ = k.status();
                        }
                        #[cfg(not(windows))]
                        {
                            let _ = child.kill();
                        }
                        let _ = child.wait();
                        code = -2;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(120));
                }
                Err(_) => break,
            }
        }
        for t in readers { let _ = t.join(); }
        if let Ok(mut g) = self.child_pid.lock() {
            if *g == Some(pid) { *g = None; }
        }
        code
    }

    fn feed_line(&self, id: &str, line: &str) {
        if line.is_empty() || self.is_cancelled(id) {
            return;
        }
        let mut need_save = false;
        if let Ok(mut g) = self.state.lock() {
            if let Some(j) = g.jobs.iter_mut().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)) {
                if j.get("state").and_then(|v| v.as_str()) == Some("failed") {
                    return;
                }
                let st = j.get("state").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if let Some(o) = j.as_object_mut() {
                    let mut tail: Vec<Value> = o.get("tail").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    tail.push(json!(line));
                    if tail.len() > 6 { let cut = tail.len() - 6; tail.drain(0..cut); }
                    o.insert("tail".into(), Value::Array(tail));
                    if st == "training" {
                        let step = trainer::parse_step(line);
                        let label = trainer::label_from_log(line);
                        o.insert("label".into(), json!(label));
                        if let Some(s) = step { if s > 0 { o.insert("step".into(), json!(s)); } }
                    }
                    o.insert("updatedAt".into(), json!(now_ms()));
                }
                need_save = true;
            }
        }
        if need_save {
            self.save();
        }
    }

    pub fn stop(&self) -> bool {
        let active = {
            let g = match self.state.lock() { Ok(g) => g, Err(_) => return false };
            g.jobs.iter().rev().find(|j| matches!(j.get("state").and_then(|v| v.as_str()), Some("preparing") | Some("training"))).and_then(|j| j.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
        };
        let Some(id) = active else { return false };
        if let Ok(mut c) = self.cancelled.lock() { c.insert(id.clone()); }
        let pid = self.child_pid.lock().ok().and_then(|mut g| g.take());
        if let Some(pid) = pid {
            #[cfg(windows)]
            {
                let mut k = Command::new("taskkill");
                k.args(["/pid", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                use std::os::windows::process::CommandExt;
                k.creation_flags(0x0800_0000);
                let _ = k.spawn();
            }
            #[cfg(not(windows))]
            {
                let mut k = Command::new("kill");
                k.args(["-9", &pid.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                let _ = k.spawn();
            }
        }
        self.patch(&id, &[("state", json!("failed")), ("label", json!("已取消")), ("reason", json!("你自己取消的"))]);
        true
    }
}


const DEFAULT_SVC_CONFIG: &str = "data:
  block_size: 512
  cnhubertsoft_gate: 10
  duration: 2
  encoder: contentvec768l12tta2x
  encoder_ckpt: pretrain/contentvec/pytorch_model.bin
  encoder_hop_size: 160
  encoder_out_channels: 768
  encoder_sample_rate: 16000
  extensions:
  - wav
  f0_extractor: fcpe
  f0_max: 1400
  f0_min: 65
  sampling_rate: 44100
  train_path: data/train
  valid_path: data/val
  volume_smooth_size: 1024
device: cuda
env:
  expdir: exp/voice-import
  gpu_id: 0
infer:
  infer_step: 25
  method: euler
model:
  n_aux_chans: 512
  n_aux_layers: 6
  n_chans: 2048
  n_layers: 10
  n_spk: 1
  t_start: 0.0
  type: RectifiedFlow
  use_attention: false
  use_norm: true
  use_pitch_aug: true
  win_length: 2048
";

fn is_voice_id(vid: &str) -> bool {
    !vid.is_empty() && !vid.contains('/') && !vid.contains('\\') && !vid.contains("..")
}

/// 同 Voices.newId：去 .pth/.pt/.index → 非 [\w.-] 连续段折成 '-' → 去首尾 '-' → 截 40 字（空则 voice）→ + '-' + Date.now() base36。
pub(crate) fn new_voice_id(name: &str) -> String {
    let low = name.to_ascii_lowercase();
    let mut base = name.to_string();
    for ext in [".pth", ".pt", ".index"] {
        if low.ends_with(ext) { base = name[..name.len() - ext.len()].to_string(); break; }
    }
    let mut out = String::new();
    let mut prev_dash = false;
    for c in base.chars() {
        let ok = c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-';
        if ok { out.push(c); prev_dash = c == '-'; }
        else if !prev_dash { out.push('-'); prev_dash = true; }
    }
    let trimmed = out.trim_matches('-').to_string();
    let cut: String = trimmed.chars().take(40).collect();
    let b = if cut.is_empty() { "voice".to_string() } else { cut };
    format!("{}-{}", b, base36(now_ms().max(0) as u64))
}

/// 同 Voices.importPath：复制 ckpt 到 <dataDir>/voices/<vid>/model.pth（临时文件+改名），同目录同名或唯一 .index 一并复制，写 voice.json。
pub(crate) fn import_voice(data_dir: &Path, ckpt: &Path, name: &str) -> Result<String, String> {
    let low = ckpt.to_string_lossy().to_ascii_lowercase();
    if !(low.ends_with(".pt") || low.ends_with(".pth")) {
        return Err("声音模型是 .pt 或 .pth 文件".to_string());
    }
    let vid = new_voice_id(name);
    let dir = data_dir.join("voices").join(&vid);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("model.pth.part-{}-{}", std::process::id(), now_ms()));
    fs::copy(ckpt, &tmp).map_err(|e| e.to_string())?;
    fs::rename(&tmp, dir.join("model.pth")).map_err(|e| e.to_string())?;
    let folder = ckpt.parent().unwrap_or_else(|| Path::new("."));
    let stem = ckpt.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let idx: Vec<String> = fs::read_dir(folder).ok().map(|rd| rd.flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        if n.to_ascii_lowercase().ends_with(".index") { Some(n) } else { None }
    }).collect()).unwrap_or_default();
    if !idx.is_empty() {
        let exact = idx.iter().find(|f| f.to_ascii_lowercase() == format!("{}.index", stem).to_ascii_lowercase());
        let matched = exact.cloned().or_else(|| if idx.len() == 1 { Some(idx[0].clone()) } else {
            idx.iter().find(|f| f.to_ascii_lowercase().contains(&stem.to_ascii_lowercase())).cloned()
        });
        let Some(m) = matched else { return Err("这个目录里有多个 .index，找不到与模型同名的那个".to_string()); };
        let tmp_idx = dir.join(format!("model.index.part-{}-{}", std::process::id(), now_ms()));
        fs::copy(folder.join(&m), &tmp_idx).map_err(|e| e.to_string())?;
        fs::rename(&tmp_idx, dir.join("model.index")).map_err(|e| e.to_string())?;
    }
    let meta = format!("{{\n  \"name\": {},\n  \"addedAt\": {}\n}}", serde_json::Value::String(if name.is_empty() { stem.clone() } else { name.to_string() }), now_ms());
    fs::write(dir.join("voice.json"), meta).map_err(|e| e.to_string())?;
    Ok(vid)
}

/// 同 toBridgeExp：<dataDir>/svc/exp/voice-import/<name>/model.pth（硬链接或复制），config.yaml 缺时先借源同目录，再借 exp 其它目录，最后写 DEFAULT_SVC_CONFIG。
pub(crate) fn to_bridge_exp(data_dir: &Path, src: &Path, name: &str) -> Result<String, String> {
    let root = data_dir.join("svc").join("exp");
    let dir = root.join("voice-import").join(name);
    let dst = dir.join("model.pth");
    if !dst.exists() {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        if fs::hard_link(src, &dst).is_err() {
            fs::copy(src, &dst).map_err(|e| e.to_string())?;
        }
    }
    let cfg_src = src.parent().map(|p| p.join("config.yaml"));
    let cfg_dst = dir.join("config.yaml");
    if !cfg_dst.exists() {
        let mut done = false;
        if let Some(cs) = &cfg_src {
            if cs.exists() && fs::copy(cs, &cfg_dst).is_ok() { done = true; }
        }
        if !done {
            if let Ok(rd) = fs::read_dir(&root) {
                let mut entries: Vec<_> = rd.flatten().collect();
                entries.sort_by_key(|e| e.file_name());
                for e in entries {
                    if e.file_name().to_string_lossy() == "voice-import" { continue; }
                    let c = e.path().join("config.yaml");
                    if c.exists() && fs::copy(&c, &cfg_dst).is_ok() { done = true; break; }
                }
            }
        }
        if !done { let _ = fs::write(&cfg_dst, DEFAULT_SVC_CONFIG); }
    }
    Ok(crate::studio::norm_path(&dst))
}

impl TrainingSvc {
    /// onDone：同 index.ts trainer.onDone —— importPath(ckpt, 去掉扩展名的文件名) → toBridgeExp(ckpt, id) → settings.voice=id, paths.svcCkpt=safe → 保存 settings.json → ensureBridge → POST /reload {ckpt:safe}。
    fn auto_import_voice(&self, ckpt: &Path) -> Result<(), String> {
        let stem = ckpt.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let lower = stem.to_ascii_lowercase();
        let name = if lower.ends_with(".pth") { stem[..stem.len() - 4].to_string() } else if lower.ends_with(".pt") { stem[..stem.len() - 3].to_string() } else { stem.clone() };
        let id = import_voice(&self.data_dir, ckpt, &name)?;
        if !is_voice_id(&id) { return Err("声音 id 不合法".to_string()); }
        let safe = to_bridge_exp(&self.data_dir, ckpt, &id)?;
        let mut settings = crate::studio::load_settings(&self.data_dir, &self.runtime_dir);
        if let Some(o) = settings.as_object_mut() {
            o.insert("voice".into(), json!(id));
            let mut paths = o.get("paths").cloned().unwrap_or_else(|| json!({}));
            if let Some(po) = paths.as_object_mut() { po.insert("svcCkpt".into(), json!(safe)); }
            o.insert("paths".into(), paths);
        }
        let normed = crate::studio::normalize_settings(&settings, &self.runtime_dir);
        let text = serde_json::to_string_pretty(&normed).map_err(|e| e.to_string())?;
        fs::write(self.data_dir.join("settings.json"), text).map_err(|e| e.to_string())?;
        let _ = crate::bridge::ensure_bridge(&self.runtime_dir, &self.data_dir, &normed);
        let dd_str = crate::studio::norm_path(&self.data_dir);
        let base = crate::studio::resolved_svc_url(&normed, &dd_str);
        let token = crate::bridge::read_bridge_token(&self.data_dir);
        crate::bridge::sync_svc_model(&base, &token, &safe);
        Ok(())
    }
}

pub fn handle_get() -> Value {
    match svc() {
        Some(s) => {
            let snap = s.snapshot();
            let mut o = serde_json::Map::new();
            o.insert("ok".into(), json!(true));
            if let Some(jobs) = snap.get("jobs") { o.insert("jobs".into(), jobs.clone()); }
            Value::Object(o)
        }
        None => json!({"ok": true, "jobs": []}),
    }
}

/// POST /train-start：未给 datasetDir 时尝试最近一个 voices/train/corpus-*（同 index.ts）。
pub fn handle_start(body: &Value) -> Result<Value, String> {
    let Some(s) = svc() else { return Err("插件还在准备，等一下再试".to_string()) };
    let mut b = body.clone();
    let given = b.get("datasetDir").and_then(|v| match v {
        Value::String(x) => Some(x.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }).unwrap_or_default();
    if given.is_empty() {
        let tr = s.data_dir.join("voices").join("train");
        match fs::read_dir(&tr) {
            Ok(rd) => {
                let mut dirs: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|x| x.starts_with("corpus-")).collect();
                dirs.sort();
                let Some(last) = dirs.last() else {
                    return Err("还没有干声语料：先在上面选歌拆，或选一个干声目录再开始训练".to_string());
                };
                if let Some(o) = b.as_object_mut() {
                    o.insert("datasetDir".into(), json!(crate::studio::norm_path(&tr.join(last))));
                }
            }
            Err(_) => return Err("还没有干声语料：先选一个干声目录".to_string()),
        }
    }
    let job = s.start(&b)?;
    Ok(json!({"ok": true, "job": job}))
}

pub fn handle_stop() -> Value {
    let ok = match svc() { Some(s) => s.stop(), None => false };
    json!({"ok": ok})
}
