//! 2026-12-22 Phase 3 · Batch 8k：Setup 主控（setup.ts `Setup.install` + `studio.prepare` 的 Rust 版）。
//!
//! - 全局一份运行状态（steps / running / prepareError），GET studio 的 `env.steps` / `preparing` / `prepareError` 从这里取；
//! - `start_prepare(runtime_dir, data_dir)`：后台线程跑「一键准备」——读 settings/recipe（studio::prepare_plan，含配方兼容检查）→
//!   run_install 十五步（gpu/uv/python/venv/torch/deps/code/sep/asr/svc/bridge/pretrain/opentune/voice/check；各步骤主体在 setup_svc / setup_base）
//!   → 失败汇总成 prepareError；全部通过后按 needs 的 model 类逐个走 setup_svc::shelf_download 补齐；
//! - 步骤失败即中止（后续保持 pending），文案/状态同 TS；uv 环境变量 UV_PYTHON_INSTALL_MIRROR / UV_PYTHON_INSTALL_DIR / UV_CACHE_DIR / UV_LINK_MODE=copy / UV_HTTP_TIMEOUT=120 / PYTHONUTF8=1。
//!
//! 边界：uvr6 配方（settings.separatorEngine == "uvr6"）的 prepare 仍代理 Node（Rust 未迁 UVR6）；
//! install_uv 仅 Windows；uvr6 的 list-models / runtime 探测未迁。

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::setup_base;
use crate::setup_svc::{self, SetupOutcome};
use crate::studio;

static BUSY: AtomicBool = AtomicBool::new(false);

struct RunState {
    steps: Vec<Value>,
    error: Option<String>,
}
static RUN: Mutex<RunState> = Mutex::new(RunState { steps: Vec::new(), error: None });
/// 2026-12-23 Batch 36：当前正在某个准备步骤里下载的（步骤 id, 模型 id），供 /studio 把进度写进那一步
static ACTIVE_DL: Mutex<Option<(String, String)>> = Mutex::new(None);

pub fn active_download() -> Option<(String, String)> {
    ACTIVE_DL.lock().ok().and_then(|g| g.clone())
}

fn fmt_size(n: f64) -> String {
    if n >= 1e9 { format!("{:.1} GB", n / 1e9) } else { format!("{:.0} MB", n / 1e6) }
}

/// 按配方生成步骤表（名字里带真实模型名+大小，和推荐卡/needs 一致）
pub fn steps_for_plan(plan: &studio::PreparePlan, runtime_dir: &Path) -> Vec<Value> {
    let label = |prefix: &str, id: &str| -> String {
        match studio::model_label(runtime_dir, id) {
            Some((name, bytes)) if bytes > 0 => format!("{}（{}，约 {}）", prefix, name, fmt_size(bytes as f64)),
            Some((name, _)) => format!("{}（{}）", prefix, name),
            None => format!("{}（{}）", prefix, id),
        }
    };
    let mut models: Vec<(&str, String)> = Vec::new();
    if let Some(id) = &plan.sep_model {
        models.push(("sep", label("装分离模型", id)));
    } else if plan.sep {
        models.push(("sep", "装分离模型（Logic 六轨）".to_string()));
    }
    if let Some(id) = &plan.kara_model {
        models.push(("kara", label("装拆主唱模型", id)));
    }
    if let Some(id) = &plan.derev_model {
        models.push(("derev", label("装去混响模型", id)));
    }
    // 2026-12-25：一键准备默认带上对唱拆男女声模型（duetMode≠off 且货架有 duet-mf-aufr33 时 plan.duet_model 才有值）
    if let Some(id) = &plan.duet_model {
        models.push(("duet", label("装男女声分离模型", id)));
    }
    if plan.asr {
        models.push(("asr", "装听词组件（Qwen3 ASR + 对齐，约 3.6 GB）".to_string()));
    }
    let mut out = setup_base::build_steps(&models);
    for (id, enabled, detail) in [
        ("voice", plan.default_voice, "已有可用音色，不下载官方默认女声"),
        ("voice_male", plan.voice_male, "只在对唱「两个声部一起换 / 只换男声」且缺男声时按需下载"),
    ] {
        if !enabled {
            if let Some(st) = out.iter_mut().find(|x| x.get("id").and_then(|v| v.as_str()) == Some(id)) {
                if let Some(o) = st.as_object_mut() {
                    o.insert("state".into(), json!("skipped"));
                    o.insert("detail".into(), json!(detail));
                }
            }
        }
    }
    out
}

/// 未跑过准备时按当前配方返回步骤表；跑过（跑中/跑完）返回最近一次的状态。
pub fn steps_for(runtime_dir: &Path, data_dir: &Path) -> Vec<Value> {
    {
        let g = RUN.lock().unwrap_or_else(|e| e.into_inner());
        if !g.steps.is_empty() {
            return g.steps.clone();
        }
    }
    match studio::prepare_plan(runtime_dir, data_dir) {
        Some(p) => steps_for_plan(&p, runtime_dir),
        None => setup_base::initial_steps(),
    }
}

/// 在某个步骤里下载货架模型（同步，带进度）：先查是否已装好；否则 shelf_download，期间 ACTIVE_DL 让 /studio 把进度写进该步骤。
fn download_model_step(runtime_dir: &Path, home: &Path, id: &str, step: &str) -> Result<(String, String), String> {
    let settings = studio::load_settings(home, runtime_dir);
    let label = studio::model_label(runtime_dir, id).map(|(n, _)| n).unwrap_or_else(|| id.to_string());
    if setup_svc::shelf_installed(runtime_dir, home, &settings, id) {
        return Ok(("done".to_string(), format!("已经有了：{}", label)));
    }
    {
        let mut g = ACTIVE_DL.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some((step.to_string(), id.to_string()));
    }
    let r = setup_svc::shelf_download(runtime_dir, home, &settings, id);
    {
        let mut g = ACTIVE_DL.lock().unwrap_or_else(|e| e.into_inner());
        *g = None;
    }
    match r {
        Ok(()) => Ok(("done".to_string(), format!("{} 已装好", label))),
        Err(e) => Err(e),
    }
}

pub fn running() -> bool {
    BUSY.load(Ordering::SeqCst)
}

/// 当前步骤状态（没跑过 → 15 个 pending；跑完/跑中保留最近一次的状态）。
pub fn steps() -> Vec<Value> {
    let g = RUN.lock().unwrap_or_else(|e| e.into_inner());
    if g.steps.is_empty() {
        setup_base::initial_steps()
    } else {
        g.steps.clone()
    }
}

/// prepareError：null 或字符串。
pub fn prepare_error() -> Value {
    let g = RUN.lock().unwrap_or_else(|e| e.into_inner());
    match &g.error {
        Some(s) => Value::String(s.clone()),
        None => Value::Null,
    }
}

fn with_steps<F: FnOnce(&mut Vec<Value>)>(f: F) {
    let mut g = RUN.lock().unwrap_or_else(|e| e.into_inner());
    if g.steps.is_empty() {
        g.steps = setup_base::initial_steps();
    }
    f(&mut g.steps);
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

fn join_err(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{}；{}", a, b)
    }
}

fn log_line(home: &Path, msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(home.join("setup-prepare.log")) {
        let _ = writeln!(f, "{} {}", now_ms(), msg);
    }
}

// ---------- 常量（同 setup/constants.ts） ----------
const PY_MIRROR: &str = "https://registry.npmmirror.com/-/binary/python-build-standalone";
pub(crate) const TORCH: &str = "2.11.0";
pub(crate) const TORCH_AMD: &str = "2.10.0";
pub(crate) const AMD_FLAVOR: &str = "rocm7.13.0";
pub(crate) const AMD_INDEX: &str = "https://repo.amd.com/rocm/whl-multi-arch/";
pub(crate) const AMD_MIRROR: &str = "https://mirrors.nju.edu.cn/rocm-pypi";
// 2026-12-23 Batch 46：依赖自检补全（与 CHECK/后续 import 一致：imageio_ffmpeg/einops/rotary_embedding_torch/PoPE_pytorch/ml_collections），避免旧 venv 缺包时 deps 步骤跳过安装、之后永远卡在 import 失败。
pub const DEPS_CHECK: &str = "import librosa, soundfile, torchcrepe, faiss, faster_whisper, resampy, numpy, scipy, transformers, pedalboard, loralib, imageio_ffmpeg, einops, rotary_embedding_torch, PoPE_pytorch, ml_collections";
pub const CHECK: &str = "import json, torch, librosa, faiss, faster_whisper, einops, rotary_embedding_torch, PoPE_pytorch, ml_collections, transformers; ok = torch.cuda.is_available(); print(json.dumps({\"torch\": torch.__version__, \"cuda\": ok, \"device\": torch.cuda.get_device_name(0) if ok else None}))";
const DEFAULT_PRETRAIN: &str = "ddsp6.3_6x512_10x2048";

fn uv_env(engine_root: &Path) -> Vec<(String, String)> {
    vec![
        ("UV_PYTHON_INSTALL_MIRROR".into(), PY_MIRROR.into()),
        ("UV_PYTHON_INSTALL_DIR".into(), studio::norm_path(&engine_root.join("python"))),
        ("UV_CACHE_DIR".into(), studio::norm_path(&engine_root.join("uv-cache"))),
        ("UV_LINK_MODE".into(), "copy".into()),
        ("UV_HTTP_TIMEOUT".into(), "120".into()),
        ("PYTHONUTF8".into(), "1".into()),
    ]
}

/// 同 amdChannel：9070/9060/9050 → gfx120X-all；7\d{3} → gfx110X-all；6\d{3} → gfx103X-all；否则 gfx110X-all。
pub fn amd_channel(name: &str) -> &'static str {
    if name.contains("9070") || name.contains("9060") || name.contains("9050") {
        return "gfx120X-all";
    }
    let b = name.as_bytes();
    let has4 = |first: u8| -> bool { (0..b.len().saturating_sub(3)).any(|i| b[i] == first && b[i + 1].is_ascii_digit() && b[i + 2].is_ascii_digit() && b[i + 3].is_ascii_digit()) };
    if has4(b'7') {
        return "gfx110X-all";
    }
    if has4(b'6') {
        return "gfx103X-all";
    }
    "gfx110X-all"
}

// ---------- 状态机辅助 ----------
fn run_step<F>(id: &str, f: F) -> Result<(), String>
where
    F: FnOnce() -> Result<(String, String), String>,
{
    let t0 = Instant::now();
    with_steps(|s| setup_base::step_begin(s, id));
    let r = f();
    let ms = t0.elapsed().as_millis();
    match r {
        Ok((state, detail)) => {
            with_steps(|s| setup_base::step_ok(s, id, &state, &detail, ms));
            Ok(())
        }
        Err(e) => {
            with_steps(|s| setup_base::step_failed(s, id, &e, ms));
            Err(e)
        }
    }
}

fn step_o<F: FnOnce() -> SetupOutcome>(id: &str, f: F) -> Result<(), String> {
    run_step(id, || match f() {
        SetupOutcome::Done(m) => Ok(("done".to_string(), m)),
        // 2026-12-23 Batch 46：「没装成 / 没下下来 / 失败」不是可跳过的成功——之前标 skipped、run_install 返回 Ok → prepareError=null，
        // UI 在准备结束后又看不到步骤 detail，用户只收到 409「还缺听词组件」却看不到原因。
        // 这些步骤（分离/听词/换声引擎/桥）的 Skipped 都意味着缺件或安装失败（没装成、没带 assets/msst、没有 bridge/ 等），
        // 一律按失败上报（可跳过的 pretrain/opentune 走 mark_skip，不经这里）。
        SetupOutcome::Skipped(m) => Err(m),
        SetupOutcome::Failed(m) => Err(m),
    })
}

fn mark_skip(id: &str, detail: &str) {
    let t0 = Instant::now();
    with_steps(|s| setup_base::step_begin(s, id));
    with_steps(|s| setup_base::step_ok(s, id, "skipped", detail, t0.elapsed().as_millis()));
}

#[derive(Clone, Debug)]
pub struct InstallOpts {
    pub sep: bool,
    pub asr: bool,
    /// 2026-12-23 Batch 36：当前配方要装的货架模型（步骤里直接下；None=不走货架，六轨走 install_sep / UVR6 另行处理）
    pub sep_model: Option<String>,
    pub kara_model: Option<String>,
    pub derev_model: Option<String>,
    /// 2026-12-25：对唱拆男女声模型（默认带上；None=关掉对唱/UVR6/旧货架没有）
    pub duet_model: Option<String>,
    pub dir: Option<String>,
    pub pretrain: bool,
    pub opentune: bool,
    pub default_voice: bool,
    /// 2026-12-31：男声音色只在对唱「两个声部一起换 / 只换男声」且缺它时按需下载（不再进默认一键准备）
    pub voice_male: bool,
    pub msst_home: Option<String>,
    pub asr_configured: bool,
}

/// Batch 39：默认音色安装成功后，如果 settings.json 里 voice 为空/null，就写入 xiaoman-dsvc（只改这一个字段，原子替换）。
fn persist_default_voice_setting(home: &Path) {
    // 2026-12-23 Batch 46：读/解析失败时绝不能拿空对象写回（以前会覆盖成只剩 {"voice":"xiaoman-dsvc"}，用户的歌库/配方/路径全丢）；
    // 写回统一走 settings_svc 的原子写（互斥+唯一 tmp+重试）。
    let sp = home.join("settings.json");
    let raw = match fs::read_to_string(&sp) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "{}".to_string(),
        Err(e) => { crate::log(&format!("[rust-shell] persist_default_voice_setting: 读 settings 失败，不写回：{e}")); return; }
    };
    let mut cur: Value = match serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) {
        Ok(v) if v.is_object() => v,
        Ok(_) => { crate::log("[rust-shell] persist_default_voice_setting: settings 不是对象，不写回"); return; }
        Err(e) => { crate::log(&format!("[rust-shell] persist_default_voice_setting: 解析 settings 失败，不写回：{e}")); return; }
    };
    let has = cur.get("voice").and_then(|v| v.as_str()).map(|s| !s.trim().is_empty()).unwrap_or(false);
    if has {
        return;
    }
    if let Some(o) = cur.as_object_mut() {
        o.insert("voice".into(), json!(setup_svc::DEFAULT_VOICE_ID));
    }
    if let Err(e) = crate::settings_svc::atomic_write_settings(home, &cur) {
        crate::log(&format!("[rust-shell] persist_default_voice_setting: 写回失败（忽略）：{e}"));
    }
}

/// 2026-12-25：男声音色装好后，如果 settings.json 里 duetVoiceMale 为空/null，就写入 nansheng-tenor2（只改这一个字段，原子替换；已有值不动）。
fn persist_duet_voice_setting(home: &Path) {
    let sp = home.join("settings.json");
    let raw = match fs::read_to_string(&sp) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "{}".to_string(),
        Err(e) => { crate::log(&format!("[rust-shell] persist_duet_voice_setting: 读 settings 失败，不写回：{e}")); return; }
    };
    let mut cur: Value = match serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) {
        Ok(v) if v.is_object() => v,
        Ok(_) => { crate::log("[rust-shell] persist_duet_voice_setting: settings 不是对象，不写回"); return; }
        Err(e) => { crate::log(&format!("[rust-shell] persist_duet_voice_setting: 解析 settings 失败，不写回：{e}")); return; }
    };
    let has = cur.get("duetVoiceMale").and_then(|v| v.as_str()).map(|s| !s.trim().is_empty()).unwrap_or(false);
    if has {
        return;
    }
    if let Some(o) = cur.as_object_mut() {
        o.insert("duetVoiceMale".into(), json!(setup_svc::MALE_VOICE_ID));
    }
    if let Err(e) = crate::settings_svc::atomic_write_settings(home, &cur) {
        crate::log(&format!("[rust-shell] persist_duet_voice_setting: 写回失败（忽略）：{e}"));
    }
}
/// 同 Setup.install 的 15 个步骤（顺序、文案、失败即中止）。返回 Err 时对应步骤已标 failed。
pub fn run_install(engine_root: &Path, runtime_dir: &Path, home: &Path, o: &InstallOpts) -> Result<(), String> {
    let uv = engine_root.join(if cfg!(windows) { "uv.exe" } else { "uv" });
    let uv_s = studio::norm_path(&uv);
    let py = setup_base::setup_python(engine_root);
    let py_s = studio::norm_path(&py);
    let plugin = runtime_dir.join("plugin");
    let engine_src = plugin.join("engine");
    let env = uv_env(engine_root);

    // gpu：每次重装重新探测一次（同 TS gpuTried=false）
    let t_gpu = Instant::now();
    with_steps(|s| setup_base::step_begin(s, "gpu"));
    let gpu = studio::detect_gpu();
    let gpu_detail = match &gpu {
        Some(v) => setup_base::gpu_detail(
            v.get("vendor").and_then(|x| x.as_str()).unwrap_or(""),
            v.get("name").and_then(|x| x.as_str()).unwrap_or(""),
            v.get("memoryMB").and_then(|x| x.as_f64()).unwrap_or(0.0),
            v.get("driver").and_then(|x| x.as_str()).unwrap_or(""),
        ),
        None => setup_base::gpu_detail("", "", 0.0, ""),
    };
    with_steps(|s| setup_base::step_ok(s, "gpu", "done", &gpu_detail, t_gpu.elapsed().as_millis()));

    // uv
    run_step("uv", || setup_svc::install_uv(engine_root).map(|m| ("done".to_string(), m)))?;

    // python（国内镜像偶尔 TLS 抖动：失败再试一次）
    run_step("python", || {
        let args = vec!["python".to_string(), "install".into(), "3.11".into()];
        if setup_svc::run_command(&uv_s, &args, &env, None).is_err() {
            setup_svc::run_command(&uv_s, &args, &env, None)?;
        }
        Ok(("done".to_string(), "Python 3.11".to_string()))
    })?;

    // venv
    run_step("venv", || {
        if py.exists() {
            return Ok(("done".to_string(), "已经有了".to_string()));
        }
        let args = vec!["venv".to_string(), studio::norm_path(&engine_root.join("venv")), "--python".into(), "3.11".into()];
        setup_svc::run_command(&uv_s, &args, &env, None)?;
        Ok(("done".to_string(), String::new()))
    })?;

    // torch
    run_step("torch", || {
        let have = setup_svc::run_command(&py_s, &["-c".into(), "import torch; print(torch.__version__)".into()], &env, None)
            .map(|o| o.trim().to_string())
            .unwrap_or_default();
        let vendor = gpu.as_ref().and_then(|g| g.get("vendor")).and_then(|v| v.as_str()).unwrap_or("");
        let gname = gpu.as_ref().and_then(|g| g.get("name")).and_then(|v| v.as_str()).unwrap_or("");
        let driver = gpu.as_ref().and_then(|g| g.get("driver")).and_then(|v| v.as_str()).unwrap_or("");
        if vendor == "amd" {
            if have.starts_with(TORCH_AMD) && have.contains("+rocm") {
                return Ok(("done".to_string(), format!("PyTorch {}（AMD ROCm，已经有了）", have)));
            }
            let mut base: Vec<String> = vec![
                "pip".into(),
                "install".into(),
                "--python".into(),
                py_s.clone(),
                format!("torch=={}+{}", TORCH_AMD, AMD_FLAVOR),
                format!("torchaudio=={}+{}", TORCH_AMD, AMD_FLAVOR),
            ];
            if !have.is_empty() {
                for s in ["--reinstall-package", "torch", "--reinstall-package", "torchaudio"] {
                    base.push(s.into());
                }
            } else {
                // 2027-01-01：torch 导入失败（上次安装被中断可能留下不全的 rocm_sdk 包，uv 又以为已装好）→ 强制重装整组修复
                base.push("--reinstall".into());
            }
            let chan = amd_channel(gname);
            let mut a1 = base.clone();
            a1.extend([
                "--index-url".into(),
                format!("{}/{}/", AMD_MIRROR, chan),
                "--extra-index-url".into(),
                setup_svc::TSINGHUA.into(),
                "--index-strategy".into(),
                "unsafe-best-match".into(),
            ]);
            if setup_svc::run_command(&uv_s, &a1, &env, None).is_ok() {
                return Ok(("done".to_string(), format!("PyTorch {}+{}（AMD ROCm，国内镜像）", TORCH_AMD, AMD_FLAVOR)));
            }
            let mut a2 = base.clone();
            a2.extend([
                "--index-url".into(),
                AMD_INDEX.into(),
                "--extra-index-url".into(),
                setup_svc::TSINGHUA.into(),
                "--index-strategy".into(),
                "unsafe-best-match".into(),
            ]);
            setup_svc::run_command(&uv_s, &a2, &env, None)?;
            return Ok(("done".to_string(), format!("PyTorch {}+{}（AMD ROCm，官方源）", TORCH_AMD, AMD_FLAVOR)));
        }
        let flavor = if vendor == "nvidia" {
            if driver.split('.').next().and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) >= 570 { "cu128" } else { "cu126" }
        } else {
            "cpu"
        };
        if have.starts_with(TORCH) && have.contains(&format!("+{}", flavor)) {
            return Ok(("done".to_string(), format!("PyTorch {}（已经有了）", have)));
        }
        let mut base: Vec<String> = vec!["pip".into(), "install".into(), "--python".into(), py_s.clone(), format!("torch=={}", TORCH), format!("torchaudio=={}", TORCH)];
        if !have.is_empty() {
            for s in ["--reinstall-package", "torch", "--reinstall-package", "torchaudio"] {
                base.push(s.into());
            }
        } else {
            // 2027-01-01：torch 导入失败 → 强制重装整组（修被中断留下的半截安装）
            base.push("--reinstall".into());
        }
        let mut a1 = base.clone();
        a1.extend(["--index-url".into(), format!("https://download.pytorch.org/whl/{}", flavor)]);
        if setup_svc::run_command(&uv_s, &a1, &env, None).is_err() {
            let mut a2 = base.clone();
            a2.extend([
                "--index-url".into(),
                setup_svc::TSINGHUA.into(),
                "--find-links".into(),
                format!("https://mirrors.aliyun.com/pytorch-wheels/{}/", flavor),
            ]);
            setup_svc::run_command(&uv_s, &a2, &env, None)?;
        }
        Ok(("done".to_string(), format!("PyTorch {}（{}）", TORCH, flavor)))
    })?;

    // deps
    run_step("deps", || {
        let deps_ok = setup_svc::run_command(&py_s, &["-c".into(), DEPS_CHECK.into()], &env, None).is_ok();
        if !deps_ok {
            let req = studio::norm_path(&engine_src.join("requirements.txt"));
            let args = vec!["pip".to_string(), "install".into(), "--python".into(), py_s.clone(), "-r".into(), req, "--index-url".into(), setup_svc::TSINGHUA.into()];
            setup_svc::run_command(&uv_s, &args, &env, None)?;
        }
        let out = setup_svc::run_command(&py_s, &["-c".into(), "import imageio_ffmpeg; print(imageio_ffmpeg.get_ffmpeg_exe())".into()], &env, None)?;
        let ff = out.trim().lines().last().unwrap_or("").trim().to_string();
        fs::create_dir_all(engine_root.join("bin")).map_err(|e| format!("建 engine/bin 失败：{}", e))?;
        let ff_to = engine_root.join("bin").join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
        fs::copy(&ff, &ff_to).map_err(|e| format!("复制 ffmpeg 失败（{} → {}）：{}", ff, studio::norm_path(&ff_to), e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&ff_to, fs::Permissions::from_mode(0o755));
        }
        // 下载缓存和环境一样大（约 5 GB）；只在这次真的装过东西才清
        if !deps_ok {
            let _ = setup_svc::run_command(&uv_s, &["cache".into(), "clean".into()], &env, None);
        }
        Ok(("done".to_string(), String::new()))
    })?;

    // code
    run_step("code", || {
        let code_dir = engine_root.join("code");
        let _ = fs::remove_dir_all(&code_dir);
        setup_svc::copy_dir_all(&engine_src, &code_dir).map_err(|e| format!("复制学歌引擎失败：{}", e))?;
        Ok(("done".to_string(), String::new()))
    })?;

    // sep / kara / derev：2026-12-23 Batch 36 —— 按当前配方在「装分离模型 / 装拆主唱模型 / 装去混响模型」步骤里直接下载对应货架模型（推荐=KIM/becruily/anvuew），不再先标“分离代码放好”后面再补模型；六轨配方仍走 install_sep
    let assets_msst = plugin.join("assets").join("msst");
    match &o.sep_model {
        Some(id) => run_step("sep", || {
            // 2026-12-23 Battle 37：货架模型（KIM 等）只下权重——MSST 的推理代码与 configs（inference.py/utils/models/configs）也必须放进 <home>/msst，
            // 以前是 install_sep 放好的；改成货架直下后漏了这一步 → 新用户学歌 separate 阶段报 run_msst: cannot locate inference.py
            match setup_svc::install_sep(home, &assets_msst, false, o.dir.as_deref(), o.msst_home.as_deref()) {
                SetupOutcome::Failed(e) => return Err(e),
                SetupOutcome::Skipped(e) => return Err(e),
                SetupOutcome::Done(_) => {}
            }
            download_model_step(runtime_dir, home, id, "sep")
        })?,
        None => step_o("sep", || setup_svc::install_sep(home, &assets_msst, o.sep, o.dir.as_deref(), o.msst_home.as_deref()))?,
    }
    if let Some(id) = &o.kara_model {
        run_step("kara", || download_model_step(runtime_dir, home, id, "kara"))?;
    }
    if let Some(id) = &o.derev_model {
        run_step("derev", || download_model_step(runtime_dir, home, id, "derev"))?;
    }
    // 2026-12-25：对唱拆男女声模型（aufr33，527MB）——和一键准备其它模型同一条 download_model_step（进度写进 duet 步骤）
    if let Some(id) = &o.duet_model {
        run_step("duet", || download_model_step(runtime_dir, home, id, "duet"))?;
    }
    // 2026-12-23 Batch 40：推荐配方（KIM）恢复装听词组件（Qwen3 ASR + 对齐，约 3.6 GB）；否则学完歌没有歌词
    if o.asr {
        step_o("asr", || setup_svc::install_asr(home, o.dir.as_deref(), o.asr_configured))?;
    }

    // svc（干净安装先装引擎再放桥脚本：桥启动时要知道 DSVC_HOME/DSVC_PY）
    step_o("svc", || setup_svc::install_svc(home, runtime_dir))?;

    // bridge：只放脚本，不在这里起常驻桥
    step_o("bridge", || setup_svc::install_bridge(home, runtime_dir, false))?;

    // pretrain
    if !o.pretrain {
        mark_skip("pretrain", "当前配方不装底模（训练时在训练页自己选、自己下）");
    } else {
        step_o("pretrain", || setup_svc::install_pretrain_sync(home, DEFAULT_PRETRAIN))?;
    }

    // opentune
    if !o.opentune {
        mark_skip("opentune", "当前配方不装修音软件");
    } else if !cfg!(windows) {
        mark_skip("opentune", "OpenTune 只提供 Windows 版本，这台机器跳过");
    } else {
        run_step("opentune", || setup_svc::install_opentune(home).map(|m| ("done".to_string(), m)))?;
    }

    // voice
    if !o.default_voice {
        mark_skip("voice", "已有可用音色，不下载官方默认女声");
    } else {
        run_step("voice", || match setup_svc::install_default_voice(home) {
            Ok(m) => {
                // 2026-12-23 Batch 39：默认音色装好后把 settings.voice 写成 xiaoman-dsvc（干净安装原来是 null → 换声桥拿不到 ckpt → 原唱）
                persist_default_voice_setting(home);
                Ok(("done".to_string(), m))
            }
            // 2026-12-23 Batch 46：默认音色下载失败按步骤失败处理（不再静默 skipped → needs 缺 voice 但 prepareError=null）
            Err(e) => Err(format!("默认音色没下下来（{}）；可以之后在「她的声音」里自己导入，或再点一次一键准备重试", e)),
        })?;
    }

    // voice_male（2026-12-31：不再跟着默认一键准备下载；只在「两个声部一起换 / 只换男声」且缺男声时按需下载）
    if !o.voice_male {
        mark_skip("voice_male", "只在对唱「两个声部一起换 / 只换男声」且缺男声时按需下载");
    } else {
        run_step("voice_male", || match setup_svc::install_male_voice(home) {
            Ok(m) => {
                persist_duet_voice_setting(home);
                Ok(("done".to_string(), m))
            }
            Err(e) => Err(format!("男声音色没下下来（{}）；可以之后在「她的声音」里自己导入，或再点一次一键准备重试", e)),
        })?;
    }

    // 2026-12-23 Batch 54：默认音高提取器 = 三裁判 F0（judge）——一键准备时把 pitchy-sing 模型与 swift-f0/pesto/onnxruntime 依赖备好（rmvpe/fcpe 无需额外依赖）。
    {
        let settings_now = studio::load_settings(home, runtime_dir);
        let pe_now = settings_now.get("pitchEngine").and_then(|v| v.as_str()).unwrap_or("judge").to_string();
        crate::settings_svc::ensure_pitch_ready(runtime_dir, home, &settings_now, &pe_now)
            .map_err(|e| format!("音高提取器（{}）没准备成：{}", pe_now, e))?;
    }

    // check
    run_step("check", || {
        let out = setup_svc::run_command(&py_s, &["-c".into(), CHECK.into()], &env, None)?;
        let last = out.trim().lines().last().unwrap_or("").trim().to_string();
        let info: Value = serde_json::from_str(&last).map_err(|e| format!("自检输出解析失败：{}（{}）", e, last))?;
        let mut obj = info.as_object().cloned().unwrap_or_default();
        obj.insert("at".to_string(), json!(now_ms()));
        let text = serde_json::to_string_pretty(&Value::Object(obj)).map_err(|e| e.to_string())?;
        fs::write(engine_root.join("ready.json"), text).map_err(|e| format!("写 ready.json 失败：{}", e))?;
        let cuda = info.get("cuda").and_then(|v| v.as_bool()).unwrap_or(false);
        let dev = info.get("device").and_then(|v| v.as_str()).unwrap_or("");
        Ok(("done".to_string(), if cuda { format!("能用显卡：{}", dev) } else { "只能用 CPU（会很慢）".to_string() }))
    })?;

    Ok(())
}

fn failed_summary() -> String {
    steps()
        .iter()
        .filter(|x| x.get("state").and_then(|v| v.as_str()) == Some("failed"))
        .map(|x| {
            let name = x.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let detail = x.get("detail").and_then(|v| v.as_str()).unwrap_or("没装成");
            format!("{}：{}", name, detail)
        })
        .collect::<Vec<_>>()
        .join("；")
}

/// 后台启动「一键准备」（对应 studio.prepare + POST /prepare）。已在跑时直接返回 true（同 TS `if (this.preparing) return`，接口照旧 200 started）。
pub fn start_prepare(runtime_dir: &Path, data_dir: &Path) -> bool {
    if BUSY.swap(true, Ordering::SeqCst) {
        return true;
    }
    {
        let steps0 = studio::prepare_plan(runtime_dir, data_dir).map(|p| steps_for_plan(&p, runtime_dir)).unwrap_or_else(setup_base::initial_steps);
        let mut g = RUN.lock().unwrap_or_else(|e| e.into_inner());
        g.steps = steps0;
        g.error = None;
    }
    let rt = runtime_dir.to_path_buf();
    let dd = data_dir.to_path_buf();
    std::thread::spawn(move || {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_prepare(&rt, &dd)));
        let err = match res {
            Ok(e) => e,
            Err(_) => Some("一键准备异常中断（看 setup-prepare.log）".to_string()),
        };
        match &err {
            Some(e) => log_line(&dd, &format!("一键准备结束：{}", e)),
            None => log_line(&dd, "一键准备完成"),
        }
        {
            let mut g = RUN.lock().unwrap_or_else(|e| e.into_inner());
            g.error = err;
        }
        BUSY.store(false, Ordering::SeqCst);
    });
    true
}

/// 同步执行「一键准备」（Batch 10g：学歌任务缺模型时自动补，对应 Node learner.ts 的 `await this.options.prepare()` → `st.prepare()`）。
/// 已在准备中（BUSY）→ 直接返回 None（同 TS `if (this.preparing) return`，随后调用方的再检查会照常报缺）。
/// 返回 prepareError（None = 没有错误信息；调用方应再用 check_missing 判断是否仍然缺）。
pub fn prepare_blocking(runtime_dir: &Path, data_dir: &Path) -> Option<String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return None;
    }
    {
        let steps0 = studio::prepare_plan(runtime_dir, data_dir).map(|p| steps_for_plan(&p, runtime_dir)).unwrap_or_else(setup_base::initial_steps);
        let mut g = RUN.lock().unwrap_or_else(|e| e.into_inner());
        g.steps = steps0;
        g.error = None;
    }
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_prepare(runtime_dir, data_dir)));
    let err = match res {
        Ok(e) => e,
        Err(_) => Some("一键准备异常中断（看 setup-prepare.log）".to_string()),
    };
    match &err {
        Some(e) => log_line(data_dir, &format!("自动补模型 prepare 结束：{}", e)),
        None => log_line(data_dir, "自动补模型 prepare 完成"),
    }
    {
        let mut g = RUN.lock().unwrap_or_else(|e| e.into_inner());
        g.error = err.clone();
    }
    BUSY.store(false, Ordering::SeqCst);
    err
}

fn run_prepare(runtime_dir: &Path, data_dir: &Path) -> Option<String> {
    let Some(plan) = studio::prepare_plan(runtime_dir, data_dir) else {
        return Some("读不到插件模型清单（catalog.json），没法准备".to_string());
    };
    // 配方不兼容（如 flash-attn 配非 N 卡）就别装，别等装完才开始报错
    if let Some(c) = plan.compat {
        return Some(c);
    }
    let engine_root = data_dir.join("engine");
    let opts = InstallOpts {
        sep: plan.sep,
        asr: plan.asr,
        sep_model: plan.sep_model.clone(),
        kara_model: plan.kara_model.clone(),
        derev_model: plan.derev_model.clone(),
        duet_model: plan.duet_model.clone(),
        dir: plan.dir.clone(),
        pretrain: plan.pretrain,
        opentune: plan.opentune,
        default_voice: plan.default_voice,
        voice_male: plan.voice_male,
        msst_home: plan.msst_home.clone(),
        asr_configured: plan.asr_configured,
    };
    let mut err = String::new();
    if run_install(&engine_root, runtime_dir, data_dir, &opts).is_err() {
        err = failed_summary();
    }
    // 一键准备 = 把 needs() 里所有「模型」类都补齐（分离/拆主唱/歌词/默认音色）；whisper 备选不自动下。
    // 同 TS prepare：安装步骤有失败也只记 prepareError 不提前 return，仍然继续补齐货架模型。
    let settings = studio::load_settings(data_dir, runtime_dir);
    for id in &plan.model_ids {
        if setup_svc::shelf_installed(runtime_dir, data_dir, &settings, id) {
            continue;
        }
        if let Err(e) = setup_svc::shelf_download(runtime_dir, data_dir, &settings, id) {
            err = join_err(&err, &format!("模型「{}」没下成：{}", id, e));
        }
    }
    // Batch 10g：UVR6 的一键准备 —— 先确保运行环境，再按清单补权重/合奏模型（同 TS studio.prepare）
    let settings2 = studio::load_settings(data_dir, runtime_dir);
    if let Some(uvr_plan) = crate::uvr6::uvr6_plan(&settings2, data_dir, runtime_dir) {
        if let Err(e) = crate::uvr6::ensure_uvr6_runtime(data_dir) {
            err = join_err(&err, &format!("UVR6 运行环境：{}", e));
        }
        let catalog = studio::load_catalog(runtime_dir).unwrap_or_else(|| json!({}));
        let recipe = studio::resolve_recipe(&catalog, settings2.get("recipe"));
        let usev = recipe.get("use").cloned().unwrap_or_else(|| json!({}));
        let truthy_use = |k: &str| usev.get(k).map(|v| !v.is_null() && v.as_str().map(|x| !x.is_empty()).unwrap_or(true)).unwrap_or(false);
        let uk = truthy_use("karaoke");
        let ud = truthy_use("dereverb");
        let md = uvr_plan.get("modelsDir").and_then(|v| v.as_str()).unwrap_or("");
        let installed = crate::uvr6::list_uvr6_models(runtime_dir, data_dir, md);
        for req in crate::uvr6::uvr6_requirements(&uvr_plan, uk, ud) {
            if crate::uvr6::is_uvr6_installed(&req, &installed) {
                continue;
            }
            let name = req.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let label = req.get("label").and_then(|v| v.as_str()).unwrap_or("");
            match crate::uvr6::find_uvr6_catalog_model(&catalog, name) {
                None => err = join_err(&err, &format!("UVR6 {}「{}」找不到下载源，请手动放进 UVR6 模型目录", label, name)),
                Some(cm) => {
                    let id = cm.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    if let Err(e) = setup_svc::shelf_download(runtime_dir, data_dir, &settings2, &id) {
                        err = join_err(&err, &format!("UVR6 {}「{}」没下成：{}", label, name, e));
                    }
                }
            }
        }
    }
    if err.is_empty() {
        None
    } else {
        Some(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 会改全局 RUN/ACTIVE_DL 的测试串行，避免并行互相污染
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn amd_channel_matches_ts() {
        assert_eq!(amd_channel("AMD Radeon RX 9070 XT"), "gfx120X-all");
        assert_eq!(amd_channel("AMD Radeon RX 9060 XT"), "gfx120X-all");
        assert_eq!(amd_channel("AMD Radeon RX 7900 XTX"), "gfx110X-all");
        assert_eq!(amd_channel("AMD Radeon RX 7800 XT"), "gfx110X-all");
        assert_eq!(amd_channel("AMD Radeon RX 6800 XT"), "gfx103X-all");
        assert_eq!(amd_channel("AMD Radeon RX 6600"), "gfx103X-all");
        assert_eq!(amd_channel("AMD Radeon Graphics"), "gfx110X-all");
        assert_eq!(amd_channel("AMD Ryzen 7 7840HS"), "gfx110X-all");
    }

    #[test]
    fn steps_initially_pending_and_error_null() {
        let _lk = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // 注意：其它测试不启动主控，所以这里看到的是初始 16 步
        let s = steps();
        assert_eq!(s.len(), 17);
        assert_eq!(s[0]["id"], "gpu");
        assert_eq!(s[16]["id"], "check");
        assert!(s.iter().all(|x| x["state"] == "pending"));
        assert!(!running());
    }

    #[test]
    fn uv_env_and_check_script_constants() {
        let env = uv_env(Path::new("F:/fake/engine"));
        let get = |k: &str| env.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
        assert_eq!(get("UV_PYTHON_INSTALL_MIRROR").unwrap(), PY_MIRROR);
        assert!(get("UV_PYTHON_INSTALL_DIR").unwrap().replace('\\', "/").ends_with("engine/python"));
        assert!(get("UV_CACHE_DIR").unwrap().replace('\\', "/").ends_with("engine/uv-cache"));
        assert_eq!(get("UV_LINK_MODE").unwrap(), "copy");
        assert_eq!(get("UV_HTTP_TIMEOUT").unwrap(), "120");
        assert_eq!(get("PYTHONUTF8").unwrap(), "1");
        assert!(CHECK.starts_with("import json, torch, librosa"));
        assert!(CHECK.contains("torch.cuda.get_device_name(0) if ok else None"));
        assert!(DEPS_CHECK.contains("pedalboard, loralib"));
    }

    #[test]
    fn skip_marks_steps_and_failure_aborts_later_steps() {
        let _lk = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // 直接对全局状态的写入会干扰其它并行测试；这里只验证 run_step 在闭包 Err 时的状态迁移是真实的
        // （运行后把状态复位成初始）
        let r = run_step("uv", || Err::<(String, String), String>("模拟 uv 失败".to_string()));
        assert!(r.is_err());
        let s = steps();
        let uv = s.iter().find(|x| x["id"] == "uv").unwrap();
        assert_eq!(uv["state"], "failed");
        assert_eq!(uv["detail"], "模拟 uv 失败");
        let python = s.iter().find(|x| x["id"] == "python").unwrap();
        assert_eq!(python["state"], "pending");
        let r2 = run_step("python", || Ok(("skipped".to_string(), "当前配方不用".to_string())));
        assert!(r2.is_ok());
        let s = steps();
        assert_eq!(s.iter().find(|x| x["id"] == "python").unwrap()["state"], "skipped");
        assert_eq!(s.iter().find(|x| x["id"] == "python").unwrap()["detail"], "当前配方不用");
        mark_skip("kara", "当前配方不用拆主唱");
        let s = steps();
        let kara = s.iter().find(|x| x["id"] == "kara").unwrap();
        assert_eq!(kara["state"], "skipped");
        assert_eq!(kara["detail"], "当前配方不用拆主唱");
        // 收尾复位，避免影响其它测试（steps_initially_pending_and_error_null）
        let mut g = RUN.lock().unwrap_or_else(|e| e.into_inner());
        g.steps.clear();
        g.error = None;
    }

    #[test]
    fn prepare_plan_recommended_and_fast() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-plan-{}-{}", std::process::id(), n));
        let rt = d.join("runtime");
        fs::create_dir_all(rt.join("plugin").join("assets")).unwrap();
        let catalog = json!({
            "mirror": "",
            "models": [
                {"id": "sep-deux", "name": "Deux", "files": [{"name": "w.bin", "size": 3, "sources": []}]},
                {"id": "kara-becruily", "name": "Kara", "files": [{"name": "k.bin", "size": 3, "sources": []}]},
                {"id": "derev-anvuew", "name": "Derev", "files": [{"name": "d.bin", "size": 3, "sources": []}]}
            ],
            "steps": [],
            "recipes": [
                {"id": "recommended", "name": "推荐", "use": {"separate": "logic-roformer", "karaoke": "kara-becruily", "dereverb": "derev-anvuew", "lyrics": "whisper-large-v3", "pitch": true}},
                {"id": "fast", "name": "快速", "use": {"separate": "sep-deux", "karaoke": null, "dereverb": null, "lyrics": null, "pitch": true}}
            ]
        });
        fs::write(rt.join("plugin").join("assets").join("catalog.json"), catalog.to_string()).unwrap();
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("settings.json"), r#"{"recipe":{"id":"fast"}}"#).unwrap();
        let plan = studio::prepare_plan(&rt, &home).unwrap();
        assert!(plan.compat.is_none());
        assert!(!plan.sep && !plan.asr && !plan.pretrain && !plan.opentune);
        assert!(plan.default_voice);
        assert_eq!(plan.model_ids, vec!["sep-deux".to_string()]);
        assert!(!plan.asr_configured);
        assert!(plan.dir.is_none() && plan.msst_home.is_none());
        // 推荐配方：安装 sep/asr/pretrain/opentune；whisper 不自动下
        fs::write(home.join("settings.json"), r#"{"recipe":{"id":"recommended"},"paths":{"installDir":"F:/fake-install"}}"#).unwrap();
        let plan = studio::prepare_plan(&rt, &home).unwrap();
        assert!(plan.compat.is_none());
        assert!(plan.sep && plan.asr && plan.pretrain && plan.opentune);
        assert_eq!(plan.dir.as_deref(), Some("F:/fake-install"));
        assert!(!plan.model_ids.contains(&"whisper-large-v3".to_string()));
        assert!(plan.model_ids.contains(&"kara-becruily".to_string()));
        // 听词三件套都在（默认 dataDir/asr；没有 installDir 时）→ asr_configured
        // 2026-12-23 Batch 46：填了 installDir 时 ASR 装在 <installDir>/asr（asr_route 同口径），这里换回默认路径验证。
        fs::write(home.join("settings.json"), r#"{"recipe":{"id":"recommended"}}"#).unwrap();
        let asr = home.join("asr");
        fs::create_dir_all(&asr).unwrap();
        for f in [crate::setup_svc::ASR_CLI_NAME, "qwen3-asr-1.7b-q8_0.gguf", "qwen3-forced-aligner-0.6b-q8_0.gguf"] {
            fs::write(asr.join(f), b"x").unwrap();
        }
        let plan = studio::prepare_plan(&rt, &home).unwrap();
        assert!(plan.asr_configured);
        let _ = fs::remove_dir_all(&d);
    }


    #[test]
    fn prepare_blocking_without_catalog_fails_cleanly_and_resets_busy() {
        let _lk = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-prep-blk-{}-{}", std::process::id(), n));
        let rt = d.join("runtime");
        let home = d.join("home");
        fs::create_dir_all(&rt).unwrap();
        fs::create_dir_all(&home).unwrap();
        // 假 runtime 没有 catalog.json → prepare_plan 为 None → 直接返回错误文案，不进入 15 步安装（不触网）
        let e1 = prepare_blocking(&rt, &home);
        assert_eq!(e1.as_deref(), Some("读不到插件模型清单（catalog.json），没法准备"));
        assert!(!running(), "BUSY 必须在返回前复位");
        assert_eq!(steps().len(), 17);
        // 再调一次仍得到同样错误（不是返回 None 的「正在准备」路径）
        let e2 = prepare_blocking(&rt, &home);
        assert_eq!(e2.as_deref(), Some("读不到插件模型清单（catalog.json），没法准备"));
        assert!(!running());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn prepare_plan_includes_duet_model_by_default() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-plan-duet-{}-{}", std::process::id(), n));
        let rt = d.join("runtime");
        let home = d.join("home");
        fs::create_dir_all(rt.join("plugin").join("assets")).unwrap();
        fs::create_dir_all(&home).unwrap();
        let catalog = json!({
            "mirror": "",
            "models": [
                {"id": "sep-deux", "name": "Deux", "files": [{"name": "w.bin", "size": 3, "sources": []}]},
                {"id": "duet-mf-aufr33", "name": "男/女声分离（aufr33，527MB）", "step": "duet", "files": [{"name": "bs_male_female_aufr33.ckpt", "size": 7, "sources": []}]}
            ],
            "steps": [],
            "recipes": [
                {"id": "recommended", "name": "推荐", "use": {"separate": "sep-deux", "karaoke": null, "dereverb": null, "lyrics": null, "pitch": true}}
            ]
        });
        fs::write(rt.join("plugin").join("assets").join("catalog.json"), catalog.to_string()).unwrap();
        // 默认（duetMode 没写 = auto）：一键准备带上对唱模型，缺件清单有它，步骤表多一步「装男女声分离模型」
        fs::write(home.join("settings.json"), r#"{"recipe":{"id":"recommended"}}"#).unwrap();
        let plan = studio::prepare_plan(&rt, &home).unwrap();
        assert_eq!(plan.duet_model.as_deref(), Some("duet-mf-aufr33"));
        assert!(plan.model_ids.contains(&"duet-mf-aufr33".to_string()));
        let (_recipe, needs) = studio::recipe_and_needs(&rt, &home).unwrap();
        assert!(needs.iter().any(|x| x["id"] == "duet-mf-aufr33" && x["kind"] == "model"), "{:?}", needs);
        let steps = steps_for_plan(&plan, &rt);
        assert!(steps.iter().any(|x| x["id"] == "duet" && x["name"].as_str().unwrap_or("").contains("装男女声分离模型")), "{:?}", steps);
        // 关掉对唱（duetMode=off）：不要求、不下、不列步骤
        fs::write(home.join("settings.json"), r#"{"recipe":{"id":"recommended"},"duetMode":"off"}"#).unwrap();
        let plan = studio::prepare_plan(&rt, &home).unwrap();
        assert!(plan.duet_model.is_none());
        assert!(!plan.model_ids.contains(&"duet-mf-aufr33".to_string()));
        let (_recipe, needs) = studio::recipe_and_needs(&rt, &home).unwrap();
        assert!(!needs.iter().any(|x| x["id"] == "duet-mf-aufr33"));
        let steps = steps_for_plan(&plan, &rt);
        assert!(!steps.iter().any(|x| x["id"] == "duet"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn voice_defaults_and_male_on_demand_needs() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-voice-needs-{}-{}", std::process::id(), n));
        let rt = d.join("runtime");
        let home = d.join("home");
        fs::create_dir_all(rt.join("plugin").join("assets")).unwrap();
        fs::create_dir_all(&home).unwrap();
        let catalog = json!({
            "mirror": "",
            "models": [],
            "steps": [],
            "recipes": [{"id": "fast", "name": "快速", "use": {"separate": null, "karaoke": null, "dereverb": null, "lyrics": null, "pitch": true}}]
        });
        fs::write(rt.join("plugin").join("assets").join("catalog.json"), catalog.to_string()).unwrap();
        let needs_voice_ids = |needs: &[Value]| -> Vec<String> {
            needs.iter().filter(|x| x["kind"] == "voice").filter_map(|x| x["id"].as_str().map(|s| s.to_string())).collect()
        };
        // 全新：默认女声（opencpop-1500）要下；对唱默认只换女声 → 男声不算缺件
        fs::write(home.join("settings.json"), r#"{"recipe":{"id":"fast"}}"#).unwrap();
        let plan = studio::prepare_plan(&rt, &home).unwrap();
        assert!(plan.default_voice, "fresh needs default voice");
        assert!(!plan.voice_male, "default duet=female must not require male voice");
        let (_r, needs) = studio::recipe_and_needs(&rt, &home).unwrap();
        assert_eq!(needs_voice_ids(&needs), vec![crate::setup_svc::DEFAULT_VOICE_ID.to_string()]);
        // 两个声部一起换：缺男声 → needs 里出现 nansheng-tenor2，plan.voice_male = true
        fs::write(home.join("settings.json"), r#"{"recipe":{"id":"fast"},"duetTarget":"both"}"#).unwrap();
        let plan = studio::prepare_plan(&rt, &home).unwrap();
        assert!(plan.voice_male);
        let (_r, needs) = studio::recipe_and_needs(&rt, &home).unwrap();
        let ids = needs_voice_ids(&needs);
        assert!(ids.contains(&crate::setup_svc::DEFAULT_VOICE_ID.to_string()), "{:?}", ids);
        assert!(ids.contains(&crate::setup_svc::MALE_VOICE_ID.to_string()), "{:?}", ids);
        // 用户自己导入/训练了音色（不必下官方默认女声 / 官方男声）：默认女声与男声都不再算缺件
        let own = home.join("voices").join("my-own-voice");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("model.pth"), b"x").unwrap();
        fs::write(own.join("voice.json"), r#"{"name":"我的声音"}"#).unwrap();
        fs::write(home.join("settings.json"), r#"{"recipe":{"id":"fast"},"voice":"my-own-voice","duetTarget":"both","duetVoiceMale":"my-own-voice"}"#).unwrap();
        let plan = studio::prepare_plan(&rt, &home).unwrap();
        assert!(!plan.default_voice, "own voice satisfies voice need; do not force official download");
        assert!(!plan.voice_male, "male track uses my own voice, no official male needed");
        let (_r, needs) = studio::recipe_and_needs(&rt, &home).unwrap();
        assert!(needs_voice_ids(&needs).is_empty(), "{:?}", needs_voice_ids(&needs));
        // 男声轨空/缺省 = 官方男声 nansheng-tenor2；明确选它且没装 → 又是缺件
        fs::write(home.join("settings.json"), r#"{"recipe":{"id":"fast"},"voice":"my-own-voice","duetTarget":"both","duetVoiceMale":""}"#).unwrap();
        let (_r, needs) = studio::recipe_and_needs(&rt, &home).unwrap();
        let ids = needs_voice_ids(&needs);
        assert!(ids.contains(&crate::setup_svc::MALE_VOICE_ID.to_string()), "{:?}", ids);
        assert!(!ids.contains(&crate::setup_svc::DEFAULT_VOICE_ID.to_string()), "{:?}", ids);
        let _ = fs::remove_dir_all(&d);
    }

}
