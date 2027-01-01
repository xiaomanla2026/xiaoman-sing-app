//! 2026-12-22 Phase 3 · Batch 5a：环境/模型货架/配方/声音的只读状态（Rust 直读，复刻插件宿主语义）。
//!
//! 对照 TS 正本（plugin/dsh-sing-xiaoman/src，2026-12-22 版）：
//!   - index.ts：normalize(readSettings) / validRecipeChoice / DEFAULTS
//!   - studio.ts：status() / needs() / check() / recipeCompat() / pathDefaults() / voiceState()
//!   - setup.ts：ready() / pretrainState() / ensureGpu()（setup/runtime.ts detectGpu）
//!   - shelf.ts：loadCatalog 的数据（catalog.json）/ installed() / bytes() / status() / ensureShared()
//!   - recipe.ts：resolveRecipe / modelsFor / msstComplete；studio/asr.ts resolveAsrRoute；studio/defaults.ts
//!   - voices.ts：list()（只读）
//!
//! 边界：只读。POST /prepare、/model、/import、/settings、/recipe、voice-* 等写路径仍代理 Node；
//! 一旦本进程里出现过可能改变 Node 内存态（preparing / setup.running / setup.steps / shelf busy）的写请求，
//! shell_http 会把后续 GET studio/settings 继续代理 Node（见 shell_http::STUDIO_NODE_DIRTY）；
//! separatorEngine=uvr6 时 UVR6 的 list-models / runtime 探测需跑 Python，本批未迁，也交回 Node。

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{json, Map, Value};

// ---------- 路径小工具（输出字符串对齐 Node path.join 在 Windows 上的反斜杠） ----------

pub fn norm_path(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    if cfg!(windows) {
        s.replace('/', "\\")
    } else {
        s
    }
}

fn j(base: &str, parts: &[&str]) -> String {
    let mut p = PathBuf::from(base);
    for x in parts {
        p.push(x);
    }
    norm_path(&p)
}

fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

fn read_json_file(p: &Path) -> Option<Value> {
    let s = fs::read_to_string(p).ok()?;
    serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()
}

fn num_value(n: f64) -> Value {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.0e15 {
        Value::from(n as i64)
    } else {
        serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::from(0))
    }
}

fn js_number(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        Some(Value::Null) | None => 0.0,
        _ => f64::NAN,
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|x| x != 0.0 && !x.is_nan()).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn trim_or(v: Option<&Value>, d: &str) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        _ => d.to_string(),
    }
}

// Batch 55b：空白/空串也落回默认值（UVR6 默认模型名清空后不该存成空串）
fn trim_or_default(v: Option<&Value>, d: &str) -> String {
    match v {
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
        _ => d.to_string(),
    }
}

// ---------- settings normalize（同 index.ts normalize / DEFAULTS / validRecipeChoice） ----------

pub fn valid_recipe_choice(raw: &Value) -> bool {
    if !raw.is_object() {
        return false;
    }
    let Some(id) = raw.get("id").and_then(|v| v.as_str()) else { return false };
    if !["recommended", "fast", "light", "custom"].contains(&id) {
        return false;
    }
    if id == "custom" {
        return raw.get("custom").map(|c| c.is_object()).unwrap_or(false);
    }
    true
}

fn clamp_max_sec(value: Option<&Value>) -> Value {
    let n = js_number(value);
    if !n.is_finite() || n <= 0.0 {
        return Value::from(600);
    }
    let r = (n.round() as f64).clamp(10.0, 7200.0);
    Value::from(r as i64)
}

fn default_settings(runtime_dir: &Path) -> Map<String, Value> {
    let msst_entry = norm_path(&runtime_dir.join("plugin").join("assets").join("sing").join("run_msst.py"));
    let mut paths = Map::new();
    for k in [
        "msstPython", "msstHome", "msstEntry", "logicCfg", "logicCkpt", "karaCfg", "karaCkpt", "dereverbCfg",
        "dereverbCkpt", "svcUrl", "svcCkpt", "whisperCli", "whisperGgml", "asrCli", "asrModel", "asrAligner",
        "modelsDir", "installDir", "uvr6Cli", "uvr6ModelsDir",
    ] {
        paths.insert(k.to_string(), Value::String(String::new()));
    }
    let mut m = Map::new();
    m.insert("libraries".into(), json!([]));
    m.insert("python".into(), json!(""));
    m.insert("config".into(), json!(""));
    m.insert("remote".into(), json!(""));
    m.insert("maxSec".into(), json!(600));
    m.insert("songsDir".into(), json!(""));
    m.insert("recipe".into(), json!({"id": "recommended"}));
    m.insert("voice".into(), Value::Null);
    m.insert("pitchEngine".into(), json!("judge"));
    m.insert("lyricsEngine".into(), json!("auto"));
    m.insert("duetMode".into(), json!("auto"));
    m.insert("duetTarget".into(), json!("female"));
    m.insert("duetVoiceFemale".into(), json!(""));
    m.insert("duetVoiceMale".into(), json!(crate::setup_svc::MALE_VOICE_ID));
    m.insert("separatorEngine".into(), json!("msst"));
    // 2026-12-23 Batch 55：UVR6 引擎默认模型 = 推荐配方同一套共享三件套（已随推荐准备下载好，切 UVR6 不用再下别的）
    m.insert("uvr6Model".into(), json!("MB-Roformer-Kim"));
    m.insert("uvr6Method".into(), json!("mdx"));
    m.insert("uvr6KaraokeModel".into(), json!("mel_band_roformer_karaoke_becruily.ckpt"));
    m.insert("uvr6KaraokeMethod".into(), json!("mdx"));
    m.insert("uvr6DereverbModel".into(), json!("dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt"));
    m.insert("uvr6DereverbMethod".into(), json!("mdx"));
    m.insert("uvr6EnsembleModels".into(), json!([]));
    m.insert("uvr6EnsembleAlgorithm".into(), json!("Max Spec/Min Spec"));
    m.insert("harmonyMix".into(), json!(0.4));
    m.insert("accompanimentMix".into(), json!(0.8));
    m.insert("pretrainModel".into(), json!("ddsp6.3_6x512_10x2048"));
    m.insert("mirror".into(), json!(""));
    // 2026-12-30 0.4.8：设置页「AI 访问（MCP）」开关，默认关（照 Argus）。
    m.insert("aiAccess".into(), json!(false));
    // 2026-12-30 0.4.9：「立即更新」下载源偏好（自动 / 仅 GitHub / 仅官方镜像 / 仅加速代理）
    m.insert("updateSource".into(), json!("auto"));
    m.insert("tourSeen".into(), json!(false));
    m.insert("paths".into(), Value::Object(paths));
    let _ = msst_entry; // 默认 msstEntry 由 normalize 单独处理
    m
}

pub fn normalize_settings(raw: &Value, runtime_dir: &Path) -> Value {
    let d = default_settings(runtime_dir);
    let mut out = Map::new();
    let rv = |k: &str| raw.get(k);

    out.insert("libraries".into(), match rv("libraries").and_then(|v| v.as_array()) {
        Some(a) => Value::Array(a.iter().filter(|x| x.as_str().map(|s| !s.trim().is_empty()).unwrap_or(false)).cloned().collect()),
        None => json!([]),
    });
    for k in ["python", "config", "remote"] {
        out.insert(k.into(), Value::String(trim_or(rv(k), "")));
    }
    out.insert("maxSec".into(), clamp_max_sec(rv("maxSec")));
    out.insert("songsDir".into(), Value::String(trim_or(rv("songsDir"), "")));
    out.insert("recipe".into(), match rv("recipe") {
        Some(r) if valid_recipe_choice(r) => {
            let id = r.get("id").and_then(|v| v.as_str()).unwrap_or("recommended");
            if id == "custom" {
                json!({"id": "custom", "custom": r.get("custom").cloned().unwrap_or(Value::Null)})
            } else {
                json!({"id": id})
            }
        }
        _ => json!({"id": "recommended"}),
    });
    out.insert("voice".into(), match rv("voice") {
        Some(Value::String(s)) if !s.is_empty() => Value::String(s.clone()),
        _ => Value::Null,
    });
    out.insert("pitchEngine".into(), Value::String(match rv("pitchEngine").and_then(|v| v.as_str()) {
        Some("fcpe") => "fcpe", Some("swiftf0") => "swiftf0", Some("pesto") => "pesto",
        Some("pitchy-sing") => "pitchy-sing", Some("judge") => "judge", Some("rmvpe") => "rmvpe", _ => "judge",
    }.to_string()));
    out.insert("lyricsEngine".into(), Value::String(match rv("lyricsEngine").and_then(|v| v.as_str()) {
        Some("qwen") => "qwen", Some("whisper") => "whisper", _ => "auto",
    }.to_string()));
    out.insert("duetMode".into(), Value::String(match rv("duetMode").and_then(|v| v.as_str()) {
        Some("on") => "on", Some("off") => "off", _ => "auto",
    }.to_string()));
    out.insert("duetTarget".into(), Value::String(match rv("duetTarget").and_then(|v| v.as_str()) {
        Some("male") => "male", Some("both") => "both", _ => "female",
    }.to_string()));
    // 2026-12-25 对唱双音色：女声轨/男声轨各用哪个音色（voice id）。
    // 2026-12-31：女声轨空 = 跟随当前换声音色 settings.voice；男声轨空/缺省 = 官方男声 nansheng-tenor2（按需下载）。
    out.insert("duetVoiceFemale".into(), Value::String(trim_or(rv("duetVoiceFemale"), "")));
    out.insert("duetVoiceMale".into(), {
        let v = trim_or(rv("duetVoiceMale"), "");
        Value::String(if v.is_empty() { crate::setup_svc::MALE_VOICE_ID.to_string() } else { v })
    });
    out.insert("separatorEngine".into(), Value::String(match rv("separatorEngine").and_then(|v| v.as_str()) {
        Some("uvr6") => "uvr6", _ => "msst",
    }.to_string()));
    out.insert("uvr6Model".into(), Value::String(trim_or_default(rv("uvr6Model"), "MB-Roformer-Kim")));
    out.insert("uvr6Method".into(), Value::String(match rv("uvr6Method").and_then(|v| v.as_str()) {
        Some("vr") => "vr", Some("demucs") => "demucs", _ => "mdx",
    }.to_string()));
    out.insert("uvr6KaraokeModel".into(), Value::String(trim_or_default(rv("uvr6KaraokeModel"), "mel_band_roformer_karaoke_becruily.ckpt")));
    out.insert("uvr6KaraokeMethod".into(), Value::String(match rv("uvr6KaraokeMethod").and_then(|v| v.as_str()) {
        Some("vr") => "vr", Some("demucs") => "demucs", _ => "mdx",
    }.to_string()));
    out.insert("uvr6DereverbModel".into(), Value::String(trim_or_default(rv("uvr6DereverbModel"), "dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt")));
    out.insert("uvr6DereverbMethod".into(), Value::String(match rv("uvr6DereverbMethod").and_then(|v| v.as_str()) {
        Some("vr") => "vr", Some("demucs") => "demucs", _ => "mdx",
    }.to_string()));
    out.insert("uvr6EnsembleModels".into(), match rv("uvr6EnsembleModels").and_then(|v| v.as_array()) {
        Some(a) => Value::Array(a.iter().filter_map(|x| x.as_str().map(|s| s.trim()).filter(|s| !s.is_empty())).map(|s| Value::String(s.to_string())).collect()),
        None => json!([]),
    });
    let alg = trim_or(rv("uvr6EnsembleAlgorithm"), "Max Spec/Min Spec");
    out.insert("uvr6EnsembleAlgorithm".into(), Value::String(if alg.is_empty() { "Max Spec/Min Spec".to_string() } else { alg }));
    out.insert("harmonyMix".into(), match rv("harmonyMix") {
        Some(Value::Number(n)) => {
            let x = n.as_f64().unwrap_or(0.4).max(0.0).min(1.0);
            num_value(x)
        }
        _ => json!(0.4),
    });
    out.insert("accompanimentMix".into(), match rv("accompanimentMix") {
        Some(Value::Number(n)) => {
            let x = n.as_f64().unwrap_or(0.8).max(0.0).min(1.5);
            num_value(x)
        }
        _ => json!(0.8),
    });
    out.insert("pretrainModel".into(), Value::String(trim_or(rv("pretrainModel"), "ddsp6.3_6x512_10x2048")));
    out.insert("mirror".into(), Value::String(trim_or(rv("mirror"), "")));
    out.insert("aiAccess".into(), json!(rv("aiAccess").map(|v| v == &Value::Bool(true)).unwrap_or(false)));
    out.insert("updateSource".into(), Value::String(match rv("updateSource").and_then(|v| v.as_str()) {
        Some("github") => "github",
        Some("mirror") => "mirror",
        Some("hf") => "hf",
        Some("proxy") => "proxy",
        _ => "auto",
    }.to_string()));
    out.insert("tourSeen".into(), json!(rv("tourSeen").map(|v| v == &Value::Bool(true)).unwrap_or(false)));

    let rp = rv("paths");
    let mut paths = Map::new();
    let dp = d.get("paths").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    for k in [
        "msstPython", "msstHome", "msstEntry", "logicCfg", "logicCkpt", "karaCfg", "karaCkpt", "dereverbCfg",
        "dereverbCkpt", "svcUrl", "svcCkpt", "whisperCli", "whisperGgml", "asrCli", "asrModel", "asrAligner",
        "modelsDir", "installDir", "uvr6Cli", "uvr6ModelsDir",
    ] {
        let dflt = dp.get(k).and_then(|v| v.as_str()).unwrap_or("");
        let v = trim_or(rp.and_then(|p| p.get(k)), dflt);
        paths.insert(k.to_string(), Value::String(v));
    }
    let entry = trim_or(rp.and_then(|p| p.get("msstEntry")), "");
    let entry = if entry.is_empty() {
        norm_path(&runtime_dir.join("plugin").join("assets").join("sing").join("run_msst.py"))
    } else {
        entry
    };
    paths.insert("msstEntry".into(), Value::String(entry));
    out.insert("paths".into(), Value::Object(paths));
    // 保持与 DEFAULTS 相同的字段顺序（不影响 JSON 语义，只方便肉眼对照）
    let mut ordered = Map::new();
    for k in [
        "libraries", "python", "config", "remote", "maxSec", "songsDir", "recipe", "voice", "pitchEngine",
        "lyricsEngine", "duetMode", "duetTarget", "duetVoiceFemale", "duetVoiceMale", "separatorEngine", "uvr6Model", "uvr6Method", "uvr6KaraokeModel", "uvr6KaraokeMethod",
        "uvr6DereverbModel", "uvr6DereverbMethod", "uvr6EnsembleModels", "uvr6EnsembleAlgorithm", "harmonyMix",
        "accompanimentMix", "pretrainModel", "mirror", "tourSeen", "paths",
        "aiAccess", "updateSource",
    ] {
        if let Some(v) = out.remove(k) {
            ordered.insert(k.to_string(), v);
        }
    }
    Value::Object(ordered)
}

/// 读 <dataDir>/settings.json → normalize；读不到/坏 JSON → DEFAULTS（同 index.ts readSettings）。
pub fn load_settings(data_dir: &Path, runtime_dir: &Path) -> Value {
    let raw = read_json_file(&data_dir.join("settings.json")).unwrap_or(Value::Null);
    normalize_settings(&raw, runtime_dir)
}

// ---------- catalog / recipe / shelf ----------

pub fn load_catalog(runtime_dir: &Path) -> Option<Value> {
    read_json_file(&runtime_dir.join("plugin").join("assets").join("catalog.json"))
}

pub fn load_step_schemas(runtime_dir: &Path) -> Option<Vec<Value>> {
    let raw = read_json_file(&runtime_dir.join("plugin").join("assets").join("steps.json"))?;
    let arr = raw.get("steps").and_then(|v| v.as_array())?;
    let mut out = Vec::new();
    for s in arr {
        let Some(obj) = s.as_object() else { continue };
        let mut m = obj.clone();
        for (k, dflt) in [("needs", json!([])), ("inputs", json!([])), ("outputs", json!([])), ("backends", json!([]))] {
            if !m.get(k).map(|v| !v.is_null()).unwrap_or(false) {
                m.insert(k.to_string(), dflt);
            }
        }
        if !m.get("group").map(|v| !v.is_null()).unwrap_or(false) {
            m.insert("group".into(), json!("output"));
        }
        if !m.get("params").map(|v| v.is_array()).unwrap_or(false) {
            m.insert("params".into(), json!([]));
        }
        out.push(Value::Object(m));
    }
    Some(out)
}

pub fn resolve_recipe(catalog: &Value, choice: Option<&Value>) -> Value {
    let id = choice.and_then(|c| c.get("id")).and_then(|v| v.as_str()).unwrap_or("recommended");
    if id == "custom" {
        if let Some(custom) = choice.and_then(|c| c.get("custom")).filter(|c| c.is_object()) {
            return json!({"id": "custom", "name": "自定义", "use": custom});
        }
    }
    let recipes = catalog.get("recipes").and_then(|v| v.as_array());
    let first = recipes.and_then(|a| a.first());
    let found = recipes.and_then(|a| a.iter().find(|r| r.get("id").and_then(|v| v.as_str()) == Some(id))).or(first);
    match found {
        Some(r) => json!({"id": r.get("id").cloned().unwrap_or(json!("")), "name": r.get("name").cloned().unwrap_or(json!("")), "use": r.get("use").cloned().unwrap_or(json!({}))}),
        None => json!({"id": "", "name": "", "use": {}}),
    }
}

pub fn msst_complete(home: &str) -> bool {
    if home.trim().is_empty() || !exists(home) {
        return false;
    }
    [
        "inference.py",
        "utils/audio_utils.py",
        "models",
        "configs/dereverb_mel_band_roformer_anvuew.yaml",
        "pretrain/dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt",
    ]
    .iter()
    .all(|f| Path::new(home).join(f).exists())
}

pub fn models_for(usev: &Value) -> Vec<String> {
    match usev.get("lyrics") {
        Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

pub fn shelf_dir(settings: &Value, data_dir: &str) -> String {
    let md = settings.pointer("/paths/modelsDir").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if md.is_empty() { j(data_dir, &["models"]) } else { md }
}

pub fn pretrain_dir(settings: &Value, data_dir: &str) -> String {
    let msst_home = settings.pointer("/paths/msstHome").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let install_dir = settings.pointer("/paths/installDir").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    // 2026-12-23 Batch 46：填了「安装目录」时，install_sep 把代码/configs 装到 <installDir>/msst、install_asr 装到 <installDir>/asr，
    // 货架权重也必须落到 <installDir>/msst/pretrain（之前只看 msstHome/dataDir → 权重与代码分居两地，needs 却说全齐、学歌找不到 inference.py）。
    if !msst_home.is_empty() {
        j(&msst_home, &["pretrain"])
    } else if !install_dir.is_empty() {
        j(&install_dir, &["msst", "pretrain"])
    } else {
        j(data_dir, &["msst", "pretrain"])
    }
}

/// 2026-12-23 Batch 46：这个配方要不要装/查听词组件（Qwen3 ASR）。studio_needs / prepare_plan / steps 共用一份口径（不再按中文显示名「推荐」判断）。
pub fn wants_asr(recipe_id: &str, usev: &Value) -> bool {
    let sep = usev.get("separate").and_then(|v| v.as_str()).unwrap_or("");
    if sep == "logic-roformer" || recipe_id == "recommended" {
        return true;
    }
    // 自定义配方里用 KIM 系（Mel-RoFormer 分离，例如 sep-kimmel-bleedless / sep-kim / sep-kim-mel）同样要听词，否则歌词静默为空
    // 2026-12-30：推荐配方的分离模型已换成 Resurrection（sep-resurrection），自定义用它时也同样要听词。
    sep.starts_with("sep-kim") || sep == "sep-kimmel-bleedless" || sep == "sep-resurrection"
}

fn model_files(model: &Value) -> Vec<&Value> {
    model.get("files").and_then(|v| v.as_array()).map(|a| a.iter().collect()).unwrap_or_default()
}

fn is_yaml(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low.ends_with(".yaml") || low.ends_with(".yml")
}

pub fn model_bytes(model: &Value) -> u64 {
    model_files(model).iter().filter_map(|f| f.get("size").and_then(|v| v.as_u64())).sum()
}

/// 2026-12-23 Batch 36：准备步骤显示用——取某模型在货架 catalog 里的（名字，总字节）。找不到返回 None。
pub fn model_label(runtime_dir: &Path, id: &str) -> Option<(String, u64)> {
    let catalog = load_catalog(runtime_dir)?;
    let arr = catalog.get("models")?.as_array()?;
    let m = arr.iter().find(|m| m.get("id").and_then(|v| v.as_str()) == Some(id))?;
    Some((model_name(&catalog, id), model_bytes(m)))
}

fn stat_size(p: &str) -> Option<u64> {
    if p.is_empty() { return None; }
    fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len())
}

fn link_or_copy(src: &str, dst: &str) {
    if let Some(parent) = Path::new(dst).parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::hard_link(src, dst).is_ok() { return; }
    let _ = fs::copy(src, dst);
}

/// 同 Shelf.installed()：MSST 权重认 msst/pretrain 或旧 models/<id>/；uvrDir 认 models/uvr6/<uvrDir>/；共享模型要两处都有（ensureShared）。
pub fn shelf_installed(catalog: &Value, shelf: &str, pre: &str, id: &str) -> bool {
    let Some(models) = catalog.get("models").and_then(|v| v.as_array()) else { return false };
    let Some(m) = models.iter().find(|m| m.get("id").and_then(|v| v.as_str()) == Some(id)) else { return false };
    let is_msst = truthy(m.get("msst"));
    let uvr_dir = m.get("uvrDir").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
    if is_msst && uvr_dir.is_some() {
        return ensure_shared(m, shelf, pre);
    }
    for f in model_files(m) {
        let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let size = f.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        // 2026-12-23 Batch 49：msst 的 yaml 也要校验（以前跳过 → config 缺了仍算已装，needs 为空、学歌才报错）。
        // 候选：pretrain/<name>（货架下载位置）、旧 models/<id>/<name>、msst/configs/<name>（插件自带/install_sep 复制位置）。
        let mut cands: Vec<String> = Vec::new();
        if is_msst && !pre.is_empty() {
            cands.push(j(pre, &[name]));
            cands.push(j(shelf, &[id, name]));
            if is_yaml(name) {
                if let Some(msst_dir) = Path::new(pre).parent() {
                    cands.push(j(&norm_path(msst_dir), &["configs", name]));
                }
            }
        } else if let Some(ud) = uvr_dir {
            cands.push(j(shelf, &["uvr6", ud, name]));
        } else {
            cands.push(j(shelf, &[id, name]));
        }
        let hit = cands.iter().any(|p| stat_size(p) == Some(size));
        if !hit {
            return false;
        }
    }
    true
}

fn ensure_shared(m: &Value, shelf: &str, pre: &str) -> bool {
    let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let ud = m.get("uvrDir").and_then(|v| v.as_str()).unwrap_or("");
    let weights: Vec<&Value> = model_files(m).into_iter().filter(|f| !is_yaml(f.get("name").and_then(|v| v.as_str()).unwrap_or(""))).collect();
    if weights.is_empty() {
        return true;
    }
    let mut all = true;
    for f in weights {
        let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let size = f.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let pre_path = if pre.is_empty() { String::new() } else { j(pre, &[name]) };
        let old = j(shelf, &[id, name]);
        let uv = j(shelf, &["uvr6", ud, name]);
        let ok = |p: &str| -> bool { !p.is_empty() && stat_size(p) == Some(size) };
        let mut pre_ok = ok(&pre_path);
        let old_ok = ok(&old);
        let mut uv_ok = ok(&uv);
        if !pre_ok && old_ok {
            link_or_copy(&old, &pre_path);
            pre_ok = ok(&pre_path);
        }
        if !pre_ok && uv_ok {
            link_or_copy(&uv, &pre_path);
            pre_ok = ok(&pre_path);
        }
        if pre_ok && !uv_ok {
            link_or_copy(&pre_path, &uv);
            uv_ok = ok(&uv);
        }
        if !pre_ok || !uv_ok {
            all = false;
        }
    }
    all
}

pub fn shelf_status(catalog: &Value, shelf: &str, pre: &str) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(models) = catalog.get("models").and_then(|v| v.as_array()) {
        for m in models {
            let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let mut item = json!({"id": id, "installed": shelf_installed(catalog, shelf, pre, id), "bytes": model_bytes(m)});
            // Batch 9a：Rust 货架下载的进度/错误（同 Shelf.status：只在存在时出现 downloading / error 字段）
            if let Some(p) = crate::shelf_svc::busy_progress(id) {
                item["downloading"] = p;
            }
            if let Some(e) = crate::shelf_svc::error_of(id) {
                item["error"] = Value::String(e);
            }
            out.push(item);
        }
    }
    out
}

// ---------- setup（ready / GPU / steps / pretrain） ----------

pub fn setup_ready(data_dir: &Path, settings: &Value) -> bool {
    // 2027-01-01：ready.json 能解析 + python 在（自检写过了）；分离代码在 <data>/msst（Rust 版 install_sep 放的位置）
    // 或用户自配 msst 目录，旧安装也可能还留在 engine/code/msst。
    // 以前只看 setup_base::ready_state 的 ok（要求 engine/code/msst 存在）：新版 engine/code 不再带 msst →
    // 全新安装准备全过，needs 仍报缺「学歌环境」、ready 永远 false。
    let root = data_dir.join("engine");
    let st = crate::setup_base::ready_state(&root);
    let parsed = st.get("info").map(|v| v.is_object()).unwrap_or(false);
    if !parsed {
        return false;
    }
    if !crate::setup_base::setup_python(&root).exists() {
        return false;
    }
    // 只看分离代码（inference.py）在不在；去混响等模型是别的 needs 管的（快速配方本来就不装去混响，不能拿 msst_complete 判）。
    let has_code = |p: &str| !p.is_empty() && Path::new(p).join("inference.py").exists();
    if has_code(&norm_path(&data_dir.join("msst"))) {
        return true;
    }
    let p = settings.get("paths");
    let user = p.and_then(|x| x.get("msstHome")).and_then(|v| v.as_str()).unwrap_or("").trim();
    if has_code(user) {
        return true;
    }
    let inst = p.and_then(|x| x.get("installDir")).and_then(|v| v.as_str()).unwrap_or("").trim();
    if !inst.is_empty() && has_code(&j(inst, &["msst"])) {
        return true;
    }
    root.join("code").join("msst").exists()
}

pub fn pretrain_state(data_dir: &Path) -> Vec<Value> {
    crate::setup_base::pretrain_state(data_dir)
}

fn run_cmd(cmd: &str, args: &[&str]) -> Option<String> {
    let mut c = Command::new(cmd);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = c.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

static GPU_CACHE: OnceLock<Option<Value>> = OnceLock::new();

/// 同 Setup.ensureGpu()：首次探测后缓存（含「没有 GPU」）。detectGpu 的 Windows 路径：nvidia-smi ×4 → powershell CIM 查 AMD。
pub fn ensure_gpu() -> Option<Value> {
    GPU_CACHE.get_or_init(detect_gpu).clone()
}

pub(crate) fn detect_gpu() -> Option<Value> {
    let smis = ["nvidia-smi", "/usr/lib/wsl/lib/nvidia-smi", r"C:\Windows\System32\nvidia-smi.exe", r"C:\Program Files\NVIDIA Corporation\NVSMI\nvidia-smi.exe"];
    for smi in smis {
        if let Some(out) = run_cmd(smi, &["--query-gpu=name,memory.total,driver_version", "--format=csv,noheader,nounits"]) {
            let rows: Vec<Vec<String>> = out.trim().split(|c| c == '\n' || c == '\r').filter(|l| !l.trim().is_empty()).map(|l| l.split(',').map(|x| x.trim().to_string()).collect()).collect();
            let pick = std::env::var("CUDA_VISIBLE_DEVICES").ok().and_then(|v| v.split(',').next().and_then(|x| x.trim().parse::<i64>().ok()));
            let idx = match pick {
                Some(i) if i >= 0 && (i as usize) < rows.len() => i as usize,
                _ => 0,
            };
            if let Some(row) = rows.get(idx) {
                if let Some(name) = row.get(0) {
                    if !name.is_empty() {
                        let mem_n = row.get(1).and_then(|s| s.parse::<f64>().ok()).filter(|n| n.is_finite() && *n != 0.0).unwrap_or(0.0);
                        return Some(json!({"name": name, "memoryMB": num_value(mem_n), "driver": row.get(2).cloned().unwrap_or_default(), "vendor": "nvidia"}));
                    }
                }
            }
        }
    }
    #[cfg(not(windows))]
    if let Some(v) = detect_amd_linux() { return Some(v); }
    #[cfg(windows)]
    if let Some(out) = run_cmd(
        "powershell.exe",
        &["-NoProfile", "-Command", "Get-CimInstance Win32_VideoController | Where-Object { $_.Name -match 'AMD|Radeon' } | Select-Object -First 1 -ExpandProperty Name"],
    ) {
        let name = out.trim().to_string();
        if !name.is_empty() {
            let mut mem = 0i64;
            if let Some(q) = run_cmd(
                "powershell.exe",
                &["-NoProfile", "-Command", "Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0*' -ErrorAction SilentlyContinue | ForEach-Object { $_.'HardwareInformation.qwMemorySize' } | Where-Object { $_ -gt 0 } | Sort-Object -Descending | Select-Object -First 1"],
            ) {
                if let Ok(bytes) = q.trim().parse::<f64>() {
                    if bytes.is_finite() && bytes > 0.0 {
                        mem = (bytes / 1048576.0).round() as i64;
                    }
                }
            }
            return Some(json!({"name": name, "memoryMB": mem, "driver": "", "vendor": "amd"}));
        }
    }
    None
}

#[cfg(not(windows))]
fn detect_amd_linux() -> Option<Value> {
    // Linux：扫 /sys/class/drm 找 AMD 显卡（vendor 0x1002），名字/驱动优先 rocm-smi，兜底 lspci。
    let mut has_amd = false;
    let mut mem = 0i64;
    if let Ok(rd) = std::fs::read_dir("/sys/class/drm") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !n.starts_with("card") || n.contains('-') { continue; }
            let dev = e.path().join("device");
            if let Ok(v) = std::fs::read_to_string(dev.join("vendor")) {
                if v.trim() == "0x1002" {
                    has_amd = true;
                    if let Ok(m) = std::fs::read_to_string(dev.join("mem_info_vram_total")) {
                        if let Ok(b) = m.trim().parse::<f64>() {
                            if b > 0.0 { let mb = (b / 1048576.0).round() as i64; if mb > mem { mem = mb; } }
                        }
                    }
                }
            }
        }
    }
    if !has_amd { return None; }
    let mut name = String::new();
    let mut driver = String::new();
    if let Some(out) = run_cmd("rocm-smi", &["--showproductname", "--showmeminfo", "vram", "--showdriverversion"]) {
        for line in out.lines() {
            if name.is_empty() {
                if let Some(i) = line.find("Card series:") { name = line[i + "Card series:".len()..].trim().to_string(); }
            }
            if driver.is_empty() {
                if let Some(i) = line.find("Driver version:") { driver = line[i + "Driver version:".len()..].trim().to_string(); }
            }
            if mem == 0 {
                if let Some(i) = line.find("VRAM Total Memory (B):") {
                    if let Ok(b) = line[i + "VRAM Total Memory (B):".len()..].trim().parse::<f64>() {
                        if b > 0.0 { mem = (b / 1048576.0).round() as i64; }
                    }
                }
            }
        }
    }
    if name.is_empty() {
        if let Some(out) = run_cmd("lspci", &["-nn"]) {
            for line in out.lines() {
                if (line.contains("VGA compatible controller") || line.contains("Display controller") || line.contains("3D controller")) && line.contains("[1002:") {
                    if let Some(p) = line.find("Radeon") { let rest = &line[p..]; name = rest.split(']').next().unwrap_or(rest).trim().to_string(); } else if let Some(i) = line.find(": ") { name = line[i + 2..].split('[').next().unwrap_or("").trim().to_string(); }
                    break;
                }
            }
        }
    }
    if name.is_empty() { name = "AMD Radeon".to_string(); }
    Some(json!({"name": name, "memoryMB": num_value(mem as f64), "driver": driver, "vendor": "amd"}))
}

// ---------- pathDefaults / asrRoute ----------

fn pick(v: Option<&str>, d: &str) -> String {
    match v {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => d.to_string(),
    }
}

pub fn path_defaults(settings: &Value, data_dir: &str, setup_python: &str, shelf: &str) -> Value {
    let p = settings.get("paths");
    let getp = |k: &str| p.and_then(|x| x.get(k)).and_then(|v| v.as_str());
    let msst_home = getp("msstHome").unwrap_or("").trim().to_string();
    let install_dir = getp("installDir").unwrap_or("").trim().to_string();
    let msst = if !msst_home.is_empty() && msst_complete(&msst_home) {
        msst_home
    } else if !install_dir.is_empty() && msst_complete(&j(&install_dir, &["msst"])) {
        j(&install_dir, &["msst"])
    } else {
        j(data_dir, &["msst"])
    };
    // 2026-12-23 Batch 46：默认拆主唱路径固定成推荐配方用的 becruily（Mel-RoFormer）。之前只要装过 frazer 就把 defaults 指向 frazer，
    // 路径页保存后固化进 settings.paths.karaCkpt/karaCfg → 切回推荐（kara-becruily）时拿 Mel 架构加载 BS-RoFormer 权重失败。
    let kara_ckpt_default = j(&msst, &["pretrain", "mel_band_roformer_karaoke_becruily.ckpt"]);
    let kara_cfg_default = j(&msst, &["configs", "config_karaoke_becruily.yaml"]);
    let asr_base_default = if !install_dir.is_empty() { j(&install_dir, &["asr"]) } else { j(data_dir, &["asr"]) };
    let uvr5_cands = [j(shelf, &["uvr5", "app", "models"]), r"C:\UVR5\app\models".to_string()];
    let uvr_models = uvr5_cands.iter().find(|x| exists(x)).cloned().unwrap_or_default();
    let uvr_managed = j(shelf, &["uvr6"]);
    let uvr_managed_ready = ["MDX_Net_Models/Kim_Vocal_2.onnx", "MDX_Net_Models/UVR_MDXNET_KARA.onnx", "VR_Models/UVR-DeEcho-DeReverb.pth"]
        .iter()
        .all(|rel| Path::new(&uvr_managed).join(rel).exists());
    let uvr_models_dir = if uvr_managed_ready {
        uvr_managed.clone()
    } else if !uvr_models.is_empty() {
        uvr_models
    } else if exists(&uvr_managed) {
        uvr_managed.clone()
    } else {
        String::new()
    };
    json!({
        "msstPython": pick(getp("msstPython"), setup_python),
        "msstHome": msst,
        "logicCfg": pick(getp("logicCfg"), &j(&msst, &["configs", "logic_pro_config_v1.yaml"])),
        "logicCkpt": pick(getp("logicCkpt"), &j(&msst, &["pretrain", "logic_roformer.pt"])),
        "karaCkpt": pick(getp("karaCkpt"), &kara_ckpt_default),
        "karaCfg": pick(getp("karaCfg"), &kara_cfg_default),
        "dereverbCkpt": pick(getp("dereverbCkpt"), &j(&msst, &["pretrain", "dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt"])),
        "dereverbCfg": pick(getp("dereverbCfg"), &j(&msst, &["configs", "dereverb_mel_band_roformer_anvuew.yaml"])),
        "msstEntry": pick(getp("msstEntry"), ""),
        "svcUrl": pick(getp("svcUrl"), "http://127.0.0.1:9881"),
        "asrCli": pick(getp("asrCli"), &j(&asr_base_default, &[crate::setup_svc::ASR_CLI_NAME])),
        "asrModel": pick(getp("asrModel"), &j(&asr_base_default, &["qwen3-asr-1.7b-q8_0.gguf"])),
        "asrAligner": pick(getp("asrAligner"), &j(&asr_base_default, &["qwen3-forced-aligner-0.6b-q8_0.gguf"])),
        "whisperCli": pick(getp("whisperCli"), &j(data_dir, &["asr", if cfg!(windows) { "whisper-cli.exe" } else { "whisper-cli" }])),
        "whisperGgml": pick(getp("whisperGgml"), &j(data_dir, &["asr", "ggml-large-v3.bin"])),
        "modelsDir": shelf,
        "uvr6Cli": pick(getp("uvr6Cli"), ""),
        "uvr6ModelsDir": pick(getp("uvr6ModelsDir"), &uvr_models_dir),
    })
}

pub fn asr_route(settings: &Value, setup_root: &str) -> Value {
    let p = settings.get("paths");
    let getp = |k: &str| p.and_then(|x| x.get(k)).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let install_dir = getp("installDir");
    let asr_base = if !install_dir.is_empty() {
        j(&install_dir, &["asr"])
    } else {
        // join(setupRoot, '..', 'asr') → dataDir/asr
        let up = Path::new(setup_root).parent().map(|x| x.to_path_buf()).unwrap_or_else(|| PathBuf::from(setup_root));
        norm_path(&up.join("asr"))
    };
    let cli = pick(Some(&getp("asrCli")), &j(&asr_base, &[crate::setup_svc::ASR_CLI_NAME]));
    let model = pick(Some(&getp("asrModel")), &j(&asr_base, &["qwen3-asr-1.7b-q8_0.gguf"]));
    let aligner = pick(Some(&getp("asrAligner")), &j(&asr_base, &["qwen3-forced-aligner-0.6b-q8_0.gguf"]));
    let missing: Vec<Value> = [&cli, &model, &aligner].iter().filter(|f| !exists(f)).map(|f| Value::String((*f).clone())).collect();
    if missing.is_empty() {
        return json!({"route": "qwen", "cli": cli, "model": model, "aligner": aligner, "missing": []});
    }
    let wcli = getp("whisperCli");
    let wggml = getp("whisperGgml");
    if !wcli.is_empty() && !wggml.is_empty() && exists(&wcli) && exists(&wggml) {
        return json!({"route": "whisper-cpp", "missing": missing});
    }
    json!({"route": "faster-whisper", "missing": missing})
}

// ---------- voices（只读 list + voiceState） ----------

pub fn voices_list(data_dir: &str) -> Vec<Value> {
    let dir = Path::new(data_dir).join("voices");
    let mut out: Vec<Value> = Vec::new();
    let Ok(rd) = fs::read_dir(&dir) else { return out };
    for e in rd.flatten() {
        let id = e.file_name().to_string_lossy().to_string();
        let vdir = dir.join(&id);
        let Some(meta) = read_json_file(&vdir.join("voice.json")) else { continue };
        if !meta.is_object() {
            continue;
        }
        let model = vdir.join("model.pth");
        if fs::metadata(&model).is_err() {
            continue;
        }
        let mut m = Map::new();
        m.insert("id".into(), Value::String(id.clone()));
        m.insert("name".into(), match meta.get("name") {
            Some(Value::Null) | None => Value::String(id.clone()),
            Some(v) => v.clone(),
        });
        m.insert("model".into(), Value::String(norm_path(&model)));
        let index = vdir.join("model.index");
        if fs::metadata(&index).is_ok() {
            m.insert("index".into(), Value::String(norm_path(&index)));
        }
        if let Some(ir) = meta.get("indexRate") {
            if !ir.is_null() {
                m.insert("indexRate".into(), ir.clone());
            }
        }
        m.insert("addedAt".into(), match meta.get("addedAt") {
            Some(Value::Null) | None => json!(0),
            Some(v) => v.clone(),
        });
        out.push(Value::Object(m));
    }
    out.sort_by(|a, b| {
        let an = a.get("addedAt").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let bn = b.get("addedAt").and_then(|v| v.as_f64()).unwrap_or(0.0);
        bn.partial_cmp(&an).unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

pub fn resolved_svc_url(settings: &Value, data_dir: &str) -> String {
    let explicit = settings.pointer("/paths/svcUrl").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if !explicit.is_empty() {
        return explicit.trim_end_matches('/').to_string();
    }
    if let Ok(port) = fs::read_to_string(Path::new(data_dir).join("bridge").join("port")) {
        let port = port.trim().to_string();
        if !port.is_empty() {
            return format!("http://127.0.0.1:{}", port);
        }
    }
    "http://127.0.0.1:9881".to_string()
}

fn http_get_json(url: &str, timeout_ms: u64) -> Option<Value> {
    let rest = url.strip_prefix("http://")?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let addr = if hostport.contains(':') { hostport.to_string() } else { format!("{}:80", hostport) };
    let sa: SocketAddr = addr.parse().ok()?;
    let mut s = TcpStream::connect_timeout(&sa, Duration::from_millis(timeout_ms)).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_millis(timeout_ms)));
    let _ = s.set_write_timeout(Some(Duration::from_millis(timeout_ms)));
    let req = format!("GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", path, hostport);
    s.write_all(req.as_bytes()).ok()?;
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).ok()?;
    let pos = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&buf[..pos]).to_ascii_lowercase();
    let body = &buf[pos + 4..];
    if head.contains("transfer-encoding: chunked") {
        let mut out = Vec::new();
        let mut i = 0usize;
        loop {
            let Some(crlf) = body[i..].windows(2).position(|w| w == b"\r\n") else { break };
            let line = String::from_utf8_lossy(&body[i..i + crlf]);
            let hex = line.split(';').next().unwrap_or("").trim();
            let Ok(n) = usize::from_str_radix(hex, 16) else { break };
            i += crlf + 2;
            if n == 0 { break; }
            if i + n > body.len() { break; }
            out.extend_from_slice(&body[i..i + n]);
            i += n + 2;
        }
        serde_json::from_slice(&out).ok()
    } else {
        serde_json::from_slice(body).ok()
    }
}

#[cfg(windows)]
fn file_ino_size(p: &Path) -> Option<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    #[derive(Default)]
    struct ByHandleFileInformation {
        file_attributes: u32,
        creation_time: [u32; 2],
        access_time: [u32; 2],
        write_time: [u32; 2],
        volume_serial: u32,
        size_high: u32,
        size_low: u32,
        number_of_links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(h: isize, info: *mut ByHandleFileInformation) -> i32;
    }
    let f = fs::File::open(p).ok()?;
    let mut info = ByHandleFileInformation::default();
    let ok = unsafe { GetFileInformationByHandle(f.as_raw_handle() as isize, &mut info) };
    if ok == 0 {
        return None;
    }
    let ino = ((info.index_high as u64) << 32) | info.index_low as u64;
    let size = ((info.size_high as u64) << 32) | info.size_low as u64;
    Some((ino, size))
}

#[cfg(not(windows))]
fn file_ino_size(p: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = fs::metadata(p).ok()?;
    Some((m.ino(), m.size()))
}

fn voice_state(settings: &Value, data_dir: &str) -> Value {
    let voices = voices_list(data_dir);
    let chosen = settings.get("voice").and_then(|v| v.as_str()).map(|s| s.to_string());
    let bridge = Path::new(data_dir).join("bridge");
    // Batch 8：不再依赖旧 Node 桥的 server.mjs（已不随包分发）；以端口文件、Rust 桥的 Python 引擎脚本、或旧 home 残留 server.mjs 判定
    let own_bridge = bridge.join("port").exists() || bridge.join("server.mjs").exists() || bridge.join("ddsp63_server.py").exists();
    let id_of = |v: &Value| v.get("id").and_then(|x| x.as_str()).map(|s| s.to_string());
    if !own_bridge {
        let voice = chosen.and_then(|c| voices.iter().find(|v| id_of(v).as_deref() == Some(c.as_str())).and_then(id_of)).map(Value::String).unwrap_or(Value::Null);
        return json!({"voices": voices, "voice": voice, "bridgeCkpt": "", "bridgeVoice": Value::Null});
    }
    let mut bridge_ckpt = String::new();
    let base = resolved_svc_url(settings, data_dir);
    // 2026-12-31：桥没起时 Windows 连一个关闭的本地端口要 ~2s 才失败；旧 1200ms 超时让每次 /studio
    // （学歌配置页轮询）都固定卡 1.2s。本地 /health 正常几毫秒就回，超时压到 200ms；桥没起最多等 0.2s。
    if let Some(h) = http_get_json(&format!("{}/health", base), 200) {
        if let Some(c) = h.get("ckpt").and_then(|v| v.as_str()) {
            bridge_ckpt = c.to_string();
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    let voices: Vec<Value> = voices
        .into_iter()
        .filter(|v| {
            let p = v.get("model").and_then(|x| x.as_str()).unwrap_or("");
            match file_ino_size(Path::new(p)) {
                Some((ino, size)) => {
                    let k = format!("{}:{}", ino, size);
                    if seen.contains(&k) {
                        false
                    } else {
                        seen.insert(k);
                        true
                    }
                }
                None => true,
            }
        })
        .collect();
    let mut picked: Option<String> = None;
    if let Some(c) = &chosen {
        if voices.iter().any(|v| id_of(v).as_deref() == Some(c.as_str())) {
            picked = Some(c.clone());
        }
    }
    if picked.is_none() && !bridge_ckpt.is_empty() {
        // 2026-12-23 Batch 47：桥里加载的 model.pth 文件名恒为 model.pth，不能拿它去比 voice.name；改用 inode/size 匹配 voice.model。
        if let Some((ino0, size0)) = file_ino_size(Path::new(&bridge_ckpt)) {
            picked = voices
                .iter()
                .find(|v| {
                    let p = v.get("model").and_then(|x| x.as_str()).unwrap_or("");
                    matches!(file_ino_size(Path::new(p)), Some((i, s)) if i == ino0 && s == size0)
                })
                .and_then(id_of);
        }
    }
    if picked.is_none() {
        // 2027-01-01：与 plan / ensure_voice_ckpt 同一回退顺序——settings.voice 为空时先回退当前默认音色（小满），再第一个
        picked = voices
            .iter()
            .find(|v| id_of(v).as_deref() == Some(crate::setup_svc::DEFAULT_VOICE_ID))
            .and_then(id_of);
    }
    if picked.is_none() {
        picked = voices.first().and_then(id_of);
    }
    let mut bridge_voice: Option<String> = None;
    if !bridge_ckpt.is_empty() {
        if let Some((ino0, size0)) = file_ino_size(Path::new(&bridge_ckpt)) {
            bridge_voice = voices
                .iter()
                .find(|v| {
                    let p = v.get("model").and_then(|x| x.as_str()).unwrap_or("");
                    matches!(file_ino_size(Path::new(p)), Some((i, s)) if i == ino0 && s == size0)
                })
                .and_then(id_of);
        }
    }
    json!({
        "voices": voices,
        "voice": picked.map(Value::String).unwrap_or(Value::Null),
        "bridgeCkpt": bridge_ckpt,
        "bridgeVoice": bridge_voice.map(Value::String).unwrap_or(Value::Null),
    })
}

// ---------- studio 状态（status / check / needs） ----------

fn msst_missing(settings: &Value, data_dir: &str) -> bool {
    let p = settings.get("paths");
    let user = p.and_then(|x| x.get("msstHome")).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if !user.is_empty() && msst_complete(&user) {
        return false;
    }
    let inst = p.and_then(|x| x.get("installDir")).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if !inst.is_empty() && msst_complete(&j(&inst, &["msst"])) {
        return false;
    }
    !msst_complete(&j(data_dir, &["msst"]))
}

fn model_name(catalog: &Value, id: &str) -> String {
    catalog
        .get("models")
        .and_then(|v| v.as_array())
        .and_then(|a| a.iter().find(|m| m.get("id").and_then(|v| v.as_str()) == Some(id)))
        .and_then(|m| m.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or(id)
        .to_string()
}

fn model_exists(catalog: &Value, id: &str) -> bool {
    catalog.get("models").and_then(|v| v.as_array()).map(|a| a.iter().any(|m| m.get("id").and_then(|v| v.as_str()) == Some(id))).unwrap_or(false)
}

fn model_bytes_by_id(catalog: &Value, id: &str) -> u64 {
    catalog
        .get("models")
        .and_then(|v| v.as_array())
        .and_then(|a| a.iter().find(|m| m.get("id").and_then(|v| v.as_str()) == Some(id)))
        .map(model_bytes)
        .unwrap_or(0)
}

struct Env {
    catalog: Value,
    settings: Value,
    data_dir: PathBuf,
    data_dir_str: String,
    shelf: String,
    pre: String,
    runtime_dir: PathBuf,
}

#[derive(Default)]
struct VoiceRequirements {
    /// 需要官方默认女声 opencpop-专业女声（没装、且没有任何可用音色，或当前/女声轨明确指向它）
    default_voice: bool,
    /// 需要官方男声 nansheng-tenor2（对唱「两个声部一起换 / 只换男声」且男声轨用它、但没装）
    male_voice: bool,
}

/// 2026-12-31：官方音色按需判断 —— 主默认女声不用重复下；男声只在真的要用到第二个声部时才算缺件。
fn voice_requirements(env: &Env) -> VoiceRequirements {
    let s = &env.settings;
    let duet_on = s.get("duetMode").and_then(|v| v.as_str()).unwrap_or("auto") != "off";
    let duet_target = s.get("duetTarget").and_then(|v| v.as_str()).unwrap_or("female");
    let female_set = s.get("duetVoiceFemale").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let male_set = s.get("duetVoiceMale").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let male_eff = if male_set.is_empty() { crate::setup_svc::MALE_VOICE_ID.to_string() } else { male_set };
    let cur = s.get("voice").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let default_ready = crate::setup_svc::default_voice_ready(&env.data_dir);
    let male_ready = crate::setup_svc::male_voice_ready(&env.data_dir);
    let any_voice = crate::setup_svc::any_voice_ready(&env.data_dir);
    let cur_is_default = cur == crate::setup_svc::DEFAULT_VOICE_ID;
    let female_uses_default = duet_on && duet_target != "male" && female_set == crate::setup_svc::DEFAULT_VOICE_ID;
    let default_voice = !default_ready && (!any_voice || cur_is_default || female_uses_default);
    let male_needed_by_target = duet_on && duet_target != "female";
    let male_voice = male_needed_by_target && male_eff == crate::setup_svc::MALE_VOICE_ID && !male_ready;
    VoiceRequirements { default_voice, male_voice }
}

fn studio_needs(env: &Env, recipe_id: &str, usev: &Value) -> Vec<Value> {
    let _ = recipe_id;
    let mut out: Vec<Value> = Vec::new();
    let manual = {
        let py = env.settings.get("python").and_then(|v| v.as_str()).unwrap_or("");
        let cfg = env.settings.get("config").and_then(|v| v.as_str()).unwrap_or("");
        !py.is_empty() && !cfg.is_empty()
    };
    if manual {
        return out;
    }
    let env_ok = setup_ready(&env.data_dir, &env.settings);
    if !env_ok {
        out.push(json!({"kind": "env", "name": "学歌环境（Python + PyTorch，约 5 GB）", "bytes": 5e9}));
    }
    let uvr = env.settings.get("separatorEngine").and_then(|v| v.as_str()).unwrap_or("msst") == "uvr6";
    let s_str = |k: &str| usev.get(k).and_then(|v| v.as_str()).map(|s| s.to_string());
    if !uvr {
        if let Some(dm_id) = s_str("dereverb") {
            let dm_exists = model_exists(&env.catalog, &dm_id);
            if dm_exists && !shelf_installed(&env.catalog, &env.shelf, &env.pre, &dm_id) {
                out.push(json!({"kind": "model", "id": dm_id, "name": model_name(&env.catalog, &dm_id), "bytes": model_bytes_by_id(&env.catalog, &dm_id)}));
            } else if !dm_exists && msst_missing(&env.settings, &env.data_dir_str) {
                out.push(json!({"kind": "msst", "name": "去混响模型（anvuew，约 0.9 GB）", "bytes": 913e6}));
            }
        }
    }
    if !uvr {
        if s_str("separate").as_deref() == Some("logic-roformer") {
            let logic_w = env.data_dir.join("msst").join("pretrain").join("logic_roformer.pt");
            if msst_missing(&env.settings, &env.data_dir_str) || !logic_w.exists() {
                out.push(json!({"kind": "msst", "name": "六轨分离模型（logic，约 0.7 GB）", "bytes": 7e8}));
            }
        } else if let Some(sep) = s_str("separate") {
            if !shelf_installed(&env.catalog, &env.shelf, &env.pre, &sep) {
                out.push(json!({"kind": "model", "id": sep, "name": model_name(&env.catalog, &sep), "bytes": model_bytes_by_id(&env.catalog, &sep)}));
            }
        }
    }
    // 2026-12-23 Batch 40：推荐（KIM）也要听词组件（Qwen3 ASR 三件套，约 3.6 GB）——12-13 换成 KIM 后 asr 只绑给六轨配方，
    // 新用户一键准备就不装听词了 → 学完歌 lyrics 为空（"听不出人声里的词"）。这里让推荐配方重新要求它。
    // 2026-12-23 Batch 46：按配方 id/分离模型判断（不再是中文名「推荐」；自定义 KIM 也要求听词）。UVR6 与 MSST 同口径。
    if wants_asr(recipe_id, usev) {
        let asr = asr_route(&env.settings, &norm_path(&env.data_dir.join("engine")));
        if asr.get("route").and_then(|v| v.as_str()) != Some("qwen") {
            out.push(json!({"kind": "asr", "name": "听词组件（Qwen3 ASR + 对齐，约 3.6 GB）", "bytes": 3.6e9}));
        }
    }
    if !uvr {
        if let Some(kara) = s_str("karaoke") {
            if !shelf_installed(&env.catalog, &env.shelf, &env.pre, &kara) {
                out.push(json!({"kind": "model", "id": kara, "name": model_name(&env.catalog, &kara), "bytes": model_bytes_by_id(&env.catalog, &kara)}));
            }
        }
    }
    // Batch 10g：UVR6 也要查缺件（运行时小依赖 + 计划要用的权重/合奏；只读探测，装的东西留给 prepare）
    if uvr && env_ok {
        if let Some(plan) = crate::uvr6::uvr6_plan(&env.settings, &env.data_dir, &env.runtime_dir) {
            let md = plan.get("modelsDir").and_then(|v| v.as_str()).unwrap_or("");
            let installed = crate::uvr6::list_uvr6_models(&env.runtime_dir, &env.data_dir, md);
            let runtime_ok = !installed.is_empty() || crate::uvr6::probe_uvr6_runtime(&env.data_dir);
            if !runtime_ok {
                out.push(json!({"kind": "uvr6", "id": "runtime", "name": "UVR6 运行环境（natsort / onnx / torchvision 等小依赖）"}));
            } else {
                let use_k = usev.get("karaoke").map(|v| !v.is_null() && v.as_str().map(|x| !x.is_empty()).unwrap_or(true)).unwrap_or(false);
                let use_d = usev.get("dereverb").map(|v| !v.is_null() && v.as_str().map(|x| !x.is_empty()).unwrap_or(true)).unwrap_or(false);
                for req in crate::uvr6::uvr6_requirements(&plan, use_k, use_d) {
                    if crate::uvr6::is_uvr6_installed(&req, &installed) {
                        continue;
                    }
                    let name = req.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let label = req.get("label").and_then(|v| v.as_str()).unwrap_or("");
                    let cm = crate::uvr6::find_uvr6_catalog_model(&env.catalog, name);
                    let disp = cm.as_ref().and_then(|m| m.get("uvr6Model")).and_then(|v| v.as_str()).unwrap_or(name);
                    let mut item = Map::new();
                    item.insert("kind".into(), json!("uvr6"));
                    if let Some(idv) = cm.as_ref().and_then(|m| m.get("id")) {
                        item.insert("id".into(), idv.clone());
                    }
                    item.insert("name".into(), json!(format!("UVR6 {}「{}」", label, disp)));
                    if let Some(cm) = &cm {
                        item.insert("bytes".into(), json!(model_bytes(cm)));
                    }
                    out.push(Value::Object(item));
                }
            }
        }
    }
    for id in models_for(usev) {
        if id == "whisper-large-v3" {
            continue;
        }
        if uvr && (Some(id.as_str()) == s_str("separate").as_deref() || Some(id.as_str()) == s_str("karaoke").as_deref() || Some(id.as_str()) == s_str("dereverb").as_deref()) {
            continue;
        }
        if !shelf_installed(&env.catalog, &env.shelf, &env.pre, &id) {
            out.push(json!({"kind": "model", "id": id, "name": model_name(&env.catalog, &id), "bytes": model_bytes_by_id(&env.catalog, &id)}));
        }
    }
    // 2026-12-25：对唱「拆男女声」默认开启（duetMode=auto）——一键准备 / 缺件清单默认带上 aufr33 模型（527MB）。
    // 关掉对唱（duetMode=off）或走 UVR6 时不要求；货架里没有这个模型（旧 catalog）也不要求。手动模式已在上面提前返回。
    let duet_mode = env.settings.get("duetMode").and_then(|v| v.as_str()).unwrap_or("auto");
    if !uvr && duet_mode != "off" && model_exists(&env.catalog, "duet-mf-aufr33") && !shelf_installed(&env.catalog, &env.shelf, &env.pre, "duet-mf-aufr33") {
        out.push(json!({"kind": "model", "id": "duet-mf-aufr33", "name": model_name(&env.catalog, "duet-mf-aufr33"), "bytes": model_bytes_by_id(&env.catalog, "duet-mf-aufr33")}));
    }
    // 2026-12-31：默认女声换成 opencpop-专业女声（1500步）；男声 nansheng-tenor2 只在「两个声部一起换 / 只换男声」且缺它时才算缺件。
    let vr = voice_requirements(env);
    if vr.default_voice {
        out.push(json!({"kind": "voice", "id": crate::setup_svc::DEFAULT_VOICE_ID, "name": format!("默认音色 {}（约 1.0 GB）", crate::setup_svc::DEFAULT_VOICE_NAME), "bytes": 1.05e9}));
    }
    if vr.male_voice {
        out.push(json!({"kind": "voice", "id": crate::setup_svc::MALE_VOICE_ID, "name": format!("男声音色 {}（约 1.0 GB）", crate::setup_svc::MALE_VOICE_NAME), "bytes": 1.05e9}));
    }
    let _ = duet_mode;
    out
}

fn recipe_compat(env: &Env, recipe: &Value) -> Option<String> {
    let sep = recipe.pointer("/use/separate").and_then(|v| v.as_str())?;
    if sep.is_empty() {
        return None;
    }
    let m = env.catalog.get("models").and_then(|v| v.as_array()).and_then(|a| a.iter().find(|m| m.get("id").and_then(|v| v.as_str()) == Some(sep)));
    let m = m?;
    if m.get("requires").and_then(|v| v.as_str()) != Some("flash-attn") {
        return None;
    }
    let gpu = ensure_gpu();
    if gpu.as_ref().and_then(|g| g.get("vendor")).and_then(|v| v.as_str()) == Some("nvidia") {
        return None;
    }
    let gname = gpu.as_ref().and_then(|g| g.get("name")).and_then(|v| v.as_str()).unwrap_or("没有独显");
    let mname = m.get("name").and_then(|v| v.as_str()).unwrap_or(sep);
    let rname = recipe.get("name").and_then(|v| v.as_str()).unwrap_or("");
    Some(format!(
        "「{}」配方要用 {} 分离人声，它依赖 flash-attn，只有 NVIDIA 显卡跑得动；这台是 {}，硬跑几秒就会吃光内存。到「配方」里换成「推荐」（Resurrection 分离，质量更好）。",
        rname, mname, gname
    ))
}

fn check_message(env: &Env, recipe: &Value, usev: &Value) -> Value {
    if let Some(c) = recipe_compat(env, recipe) {
        return Value::String(c);
    }
    let needs = studio_needs(env, recipe.get("name").and_then(|v| v.as_str()).unwrap_or(""), usev);
    if needs.is_empty() {
        return Value::Null;
    }
    let names: Vec<String> = needs.iter().filter_map(|n| n.get("name").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
    Value::String(format!("学歌还没准备好：还缺{}。在「学歌设置」点「一键准备」就行", names.join("、")))
}

/// Batch 9b：POST /recipe 的响应数据：`recipe = resolveRecipe(catalog, settings.recipe)`，`needs = studio.needs()`（都基于磁盘上最新的 settings.json）。
pub fn recipe_and_needs(runtime_dir: &Path, data_dir: &Path) -> Option<(Value, Vec<Value>)> {
    let env = make_env(runtime_dir, data_dir)?;
    let recipe = resolve_recipe(&env.catalog, env.settings.get("recipe"));
    let usev = recipe.get("use").cloned().unwrap_or(json!({}));
    let needs = studio_needs(&env, recipe.get("name").and_then(|v| v.as_str()).unwrap_or(""), &usev);
    Some((recipe, needs))
}

/// Batch 8k：studio.prepare 需要的决策（配方兼容检查 / 装哪些 / 目标目录 / 听词路径是否已配好 / 还需补齐的货架模型）。
pub struct PreparePlan {
    pub compat: Option<String>,
    pub sep: bool,
    pub asr: bool,
    /// 2026-12-23 Batch 36：当前配方要装的货架模型（推荐=KIM 分离 / becruily 拆主唱 / anvuew 去混响）；六轨或 UVR6 时为 None
    pub sep_model: Option<String>,
    pub kara_model: Option<String>,
    pub derev_model: Option<String>,
    /// 2026-12-25：对唱拆男女声模型（duetMode≠off 且货架里有 duet-mf-aufr33 时默认带上，一键准备单独一步）
    pub duet_model: Option<String>,
    pub dir: Option<String>,
    pub pretrain: bool,
    pub opentune: bool,
    pub default_voice: bool,
    /// 2026-12-31：男声音色只在「两个声部一起换 / 只换男声」且缺它时需要（按需下载，不默认下）
    pub voice_male: bool,
    pub msst_home: Option<String>,
    pub asr_configured: bool,
    pub model_ids: Vec<String>,
}

pub fn prepare_plan(runtime_dir: &Path, data_dir: &Path) -> Option<PreparePlan> {
    let env = make_env(runtime_dir, data_dir)?;
    let recipe = resolve_recipe(&env.catalog, env.settings.get("recipe"));
    let usev = recipe.get("use").cloned().unwrap_or(json!({}));
    let compat = recipe_compat(&env, &recipe);
    let six_stem = usev.get("separate").and_then(|v| v.as_str()) == Some("logic-roformer");
    let recipe_id = recipe.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let recommended = recipe_id == "recommended";
    let p = env.settings.get("paths");
    let getp = |k: &str| p.and_then(|x| x.get(k)).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let install_dir = getp("installDir");
    let dir = if install_dir.is_empty() { None } else { Some(install_dir) };
    let msst_home = getp("msstHome");
    let msst_home = if msst_home.is_empty() { None } else { Some(msst_home) };
    // 2026-12-23 Batch 46：asr 是否「已配好」直接用 asr_route（installDir/asr > dataDir/asr > 显式 paths）判断，与 studio_needs/build_process_env 同口径。
    let asr_configured = asr_route(&env.settings, &norm_path(&data_dir.join("engine"))).get("route").and_then(|v| v.as_str()) == Some("qwen");
    let needs = studio_needs(&env, &recipe_id, &usev);
    let model_ids: Vec<String> = needs
        .iter()
        .filter(|n| n.get("kind").and_then(|v| v.as_str()) == Some("model"))
        .filter_map(|n| n.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .filter(|id| id != "whisper-large-v3")
        .collect();
    // 2026-12-23 Batch 36：按配方决定「装分离/拆主唱/去混响」各下哪个模型（与 needs/推荐卡一致）
    let uvr = env.settings.get("separatorEngine").and_then(|v| v.as_str()).unwrap_or("msst") == "uvr6";
    let s_str = |k: &str| usev.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string());
    let sep_model = if uvr || six_stem { None } else { s_str("separate") };
    let kara_model = if uvr { None } else { s_str("karaoke") };
    let derev_model = if uvr { None } else { s_str("dereverb") };
    let duet_mode = env.settings.get("duetMode").and_then(|v| v.as_str()).unwrap_or("auto");
    let duet_model = if uvr || duet_mode == "off" || !model_exists(&env.catalog, "duet-mf-aufr33") { None } else { Some("duet-mf-aufr33".to_string()) };
    Some(PreparePlan {
        compat,
        sep: six_stem,
        asr: wants_asr(&recipe_id, &usev),
        sep_model,
        kara_model,
        derev_model,
        duet_model,
        dir,
        pretrain: recommended,
        opentune: recommended,
        default_voice: crate::setup_svc::default_voice_ready(&env.data_dir) || voice_requirements(&env).default_voice,
        voice_male: voice_requirements(&env).male_voice,
        msst_home,
        asr_configured,
        model_ids,
    })
}

fn make_env(runtime_dir: &Path, data_dir: &Path) -> Option<Env> {
    let catalog = load_catalog(runtime_dir)?;
    let settings = load_settings(data_dir, runtime_dir);
    let data_dir_str = norm_path(data_dir);
    let shelf = shelf_dir(&settings, &data_dir_str);
    let pre = pretrain_dir(&settings, &data_dir_str);
    Some(Env { catalog, settings, data_dir: data_dir.to_path_buf(), data_dir_str, shelf, pre, runtime_dir: runtime_dir.to_path_buf() })
}

fn setup_python(data_dir: &Path) -> String {
    let engine = data_dir.join("engine");
    if cfg!(windows) {
        norm_path(&engine.join("venv").join("Scripts").join("python.exe"))
    } else {
        norm_path(&engine.join("venv").join("bin").join("python"))
    }
}


/// GET /api/dsh-xiaoman-cover/settings 的直答 body（ok + settings + dataDir + missing）
pub fn settings_body(runtime_dir: &Path, data_dir: &Path) -> Option<Value> {
    let env = make_env(runtime_dir, data_dir)?;
    let choice = env.settings.get("recipe");
    let recipe = resolve_recipe(&env.catalog, choice);
    let usev = recipe.get("use").cloned().unwrap_or(json!({}));
    let missing = check_message(&env, &recipe, &usev);
    Some(json!({"ok": true, "settings": env.settings, "dataDir": env.data_dir_str, "missing": missing}))
}

/// GET /api/dsh-xiaoman-cover/studio 的直答 body（ok + Studio.status()）
pub fn studio_body(runtime_dir: &Path, data_dir: &Path) -> Option<Value> {
    let env = make_env(runtime_dir, data_dir)?;
    let step_schemas = load_step_schemas(runtime_dir)?;
    let recipe = resolve_recipe(&env.catalog, env.settings.get("recipe"));
    let usev = recipe.get("use").cloned().unwrap_or(json!({}));
    let status_models = shelf_status(&env.catalog, &env.shelf, &env.pre);
    let needs = studio_needs(&env, recipe.get("name").and_then(|v| v.as_str()).unwrap_or(""), &usev);
    let env_ok = setup_ready(&env.data_dir, &env.settings);
    let gpu = ensure_gpu().unwrap_or(Value::Null);
    let py = setup_python(&env.data_dir);

    // models: catalog 模型去掉 files/msst/place + shared + 安装态；末尾追加 opentune-control
    let mut models: Vec<Value> = Vec::new();
    if let Some(arr) = env.catalog.get("models").and_then(|v| v.as_array()) {
        for m in arr {
            let Some(obj) = m.as_object() else { continue };
            let id = obj.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let mut out = obj.clone();
            out.remove("files");
            out.remove("msst");
            out.remove("place");
            let shared = truthy(obj.get("msst")) && obj.get("uvrDir").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false);
            out.insert("shared".into(), Value::Bool(shared));
            if let Some(st) = status_models.iter().find(|s| s.get("id").and_then(|v| v.as_str()) == Some(id)) {
                if let Some(so) = st.as_object() {
                    for (k, v) in so {
                        out.insert(k.clone(), v.clone());
                    }
                }
            }
            models.push(Value::Object(out));
        }
    }
    models.push(json!({
        "id": "opentune-control",
        "step": "opentune",
        "name": "OpenTune 修音准",
        "note": "把跑调的音拉回准星（真改干声）；「一键准备」会跟着装，约 200 MB。想加它进链路就在高级设置里勾上。",
        "license": "MIT",
        "installed": env.data_dir.join("opentune").join("OpenTune.exe").exists(),
        "bytes": 175152639u64,
    }));

    let vs = voice_state(&env.settings, &env.studio_data_dir_string());
    let path_defaults_val = path_defaults(&env.settings, &env.data_dir_str, &py, &env.shelf);
    let asr = asr_route(&env.settings, &norm_path(&env.data_dir.join("engine")));
    let last_corpus = {
        let tr = env.data_dir.join("voices").join("train");
        let mut dirs: Vec<String> = fs::read_dir(&tr)
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("corpus-")).collect())
            .unwrap_or_default();
        dirs.sort();
        match dirs.last() {
            Some(d) => norm_path(&tr.join(d)),
            None => String::new(),
        }
    };
    // 2026-12-23 Batch 36：步骤按当前配方动态生成；如果某个模型正在步骤里下载，把进度写进该步骤 detail，并告诉前端别在步骤列表下面再重复一行「下载 xxx」
    let mut steps_val = crate::setup_run::steps_for(runtime_dir, data_dir);
    let mut inline_ids: Vec<String> = Vec::new();
    if let Some((step_id, model_id)) = crate::setup_run::active_download() {
        if let Some(m) = models.iter().find(|m| m.get("id").and_then(|v| v.as_str()) == Some(model_id.as_str())) {
            if let Some(done) = m.get("downloading").and_then(|p| p.get("done")).and_then(|v| v.as_f64()) {
                let total = m.get("downloading").and_then(|p| p.get("total")).and_then(|v| v.as_f64()).unwrap_or(1.0).max(1.0);
                if let Some(st) = steps_val.iter_mut().find(|s| s.get("id").and_then(|v| v.as_str()) == Some(step_id.as_str())) {
                    if let Some(o) = st.as_object_mut() {
                        o.insert("detail".into(), json!(format!("{:.0} MB / {:.0} MB", done / 1e6, total / 1e6)));
                    }
                }
                inline_ids.push(model_id.clone());
            }
        }
    }
    let s = &env.settings;
    // Batch 10g：separatorEngine=uvr6 时列出 UVR6 list-models 能读到的模型（10s 缓存）；否则 []
    let uvr_models: Vec<Value> = if s.get("separatorEngine").and_then(|v| v.as_str()) == Some("uvr6") {
        let md = path_defaults_val.get("uvr6ModelsDir").and_then(|v| v.as_str()).unwrap_or("");
        crate::uvr6::list_uvr6_models(runtime_dir, data_dir, md)
    } else {
        Vec::new()
    };
    let mirror_setting = s.get("mirror").and_then(|v| v.as_str()).unwrap_or("");
    let mirror_cat = env.catalog.get("mirror").and_then(|v| v.as_str()).unwrap_or("");
    let str_field = |k: &str, d: &str| s.get(k).and_then(|v| v.as_str()).map(|x| x.to_string()).unwrap_or_else(|| d.to_string());
    let body = json!({
        "ok": true,
        "mode": if { let py = s.get("python").and_then(|v| v.as_str()).unwrap_or(""); let cfg = s.get("config").and_then(|v| v.as_str()).unwrap_or(""); !py.is_empty() && !cfg.is_empty() } { "manual" } else { "recipe" },
        "ready": needs.is_empty(),
        "needs": needs,
        "preparing": crate::setup_run::running(),
        "prepareError": crate::setup_run::prepare_error(),
        "env": { "ready": env_ok, "steps": steps_val, "gpu": gpu },
        "inlineDownloads": inline_ids,
        "recipe": recipe,
        "recipes": env.catalog.get("recipes").cloned().unwrap_or(json!([])),
        "steps": env.catalog.get("steps").cloned().unwrap_or(json!([])),
        "stepSchema": step_schemas,
        "models": models,
        "voices": vs["voices"],
        "voice": vs["voice"],
        "bridgeCkpt": vs["bridgeCkpt"],
        "bridgeVoice": vs["bridgeVoice"],
        "paths": s.get("paths").cloned().unwrap_or(json!({})),
        "pathDefaults": path_defaults_val,
        "asr": asr,
        "tourSeen": s.get("tourSeen").cloned().unwrap_or(json!(false)),
        "mirror": !mirror_setting.is_empty() || !mirror_cat.is_empty(),
        "pitchEngine": str_field("pitchEngine", "judge"),
        "lyricsEngine": str_field("lyricsEngine", "auto"),
        "duetMode": str_field("duetMode", "auto"),
        "duetTarget": str_field("duetTarget", "female"),
        "separatorEngine": str_field("separatorEngine", "msst"),
        "uvr6Model": str_field("uvr6Model", "MB-Roformer-Kim"),
        "uvr6Method": str_field("uvr6Method", "mdx"),
        "uvr6KaraokeModel": str_field("uvr6KaraokeModel", "mel_band_roformer_karaoke_becruily.ckpt"),
        "uvr6KaraokeMethod": str_field("uvr6KaraokeMethod", "mdx"),
        "uvr6DereverbModel": str_field("uvr6DereverbModel", "dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt"),
        "uvr6DereverbMethod": str_field("uvr6DereverbMethod", "mdx"),
        "uvr6EnsembleModels": s.get("uvr6EnsembleModels").cloned().unwrap_or(json!([])),
        "uvr6EnsembleAlgorithm": str_field("uvr6EnsembleAlgorithm", "Max Spec/Min Spec"),
        "uvrModels": uvr_models,
        "harmonyMix": s.get("harmonyMix").cloned().unwrap_or(json!(0.4)),
        "accompanimentMix": s.get("accompanimentMix").cloned().unwrap_or(json!(0.8)),
        "pretrainModel": str_field("pretrainModel", "ddsp6.3_6x512_10x2048"),
        "pretrain": pretrain_state(&env.data_dir),
        "lastCorpus": last_corpus,
    });
    // 2026-12-25 对唱双音色（独立 insert，避免往 json! 宏里继续塞键触发 recursion_limit）
    let mut body = body;
    if let Some(o) = body.as_object_mut() {
        o.insert("duetVoiceFemale".into(), Value::String(str_field("duetVoiceFemale", "")));
        o.insert("duetVoiceMale".into(), Value::String(str_field("duetVoiceMale", crate::setup_svc::MALE_VOICE_ID)));
        // 2026-12-31：官方音色的安装/下载状态（拆男女声页下载按钮 & 缺件提示用）
        // 2027-01-01：货架「人声模型」清单（默认小满 / 专业女声 / 男声 / 社区 DDSP-SVC 6.3 音色）+ 下载状态
        let mut voice_items: Vec<Value> = Vec::new();
        for def in crate::setup_svc::VOICE_SHELF.iter() {
            let installed = crate::setup_svc::voice_def_ready(&env.data_dir, def);
            let mut v = json!({
                "id": def.id, "name": def.name, "desc": def.desc, "license": def.license, "source": def.source,
                "official": def.official, "installed": installed, "bytes": def.model_size + def.config_size,
                "default": def.id == crate::setup_svc::DEFAULT_VOICE_ID,
                "male": def.id == crate::setup_svc::MALE_VOICE_ID,
            });
            let key = crate::setup_svc::voice_dl_key(def.id);
            if let Some(p) = crate::shelf_svc::busy_progress(&key) { v["downloading"] = p; }
            if let Some(e) = crate::shelf_svc::error_of(&key) { v["error"] = Value::String(e); }
            voice_items.push(v);
        }
        let official = |vid: &str| -> Value {
            let def = crate::setup_svc::voice_def(vid);
            let name = def.map(|d| d.name).unwrap_or("");
            let installed = def.map(|d| crate::setup_svc::voice_def_ready(&env.data_dir, d)).unwrap_or(false);
            let mut o = json!({"id": vid, "name": name, "installed": installed});
            let key = crate::setup_svc::voice_dl_key(vid);
            if let Some(p) = crate::shelf_svc::busy_progress(&key) { o["downloading"] = p; }
            if let Some(e) = crate::shelf_svc::error_of(&key) { o["error"] = Value::String(e); }
            o
        };
        o.insert("officialVoices".into(), json!({
            "default": official(crate::setup_svc::DEFAULT_VOICE_ID),
            "male": official(crate::setup_svc::MALE_VOICE_ID),
            "female": official(crate::setup_svc::FEMALE_VOICE_ID),
            "voices": voice_items,
        }));
        // 2026-12-30 0.4.8：设置页「AI 访问（MCP）」开关 + 本进程 exe 路径（MCP 配置里的 command）
        o.insert("aiAccess".into(), s.get("aiAccess").cloned().unwrap_or(json!(false)));
        o.insert("updateSource".into(), Value::String(str_field("updateSource", "auto")));
        o.insert("mcpExe".into(), Value::String(std::env::current_exe().map(|p| norm_path(&p)).unwrap_or_default()));
    }
    Some(body)
}

impl Env {
    fn studio_data_dir_string(&self) -> String {
        self.data_dir_str.clone()
    }
}


#[cfg(test)]
mod review_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(tag: &str) -> PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-studio-review-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// 2027-01-01 审查补测：setup_ready 新布局（data/msst 或 settings.paths.msstHome/installDir）与旧布局兜底
    #[test]
    fn setup_ready_new_layout_and_old_fallback() {
        let d = tmp("ready");
        let eng = d.join("engine");
        fs::create_dir_all(&eng).unwrap();
        fs::write(eng.join("ready.json"), "{}").unwrap();
        assert!(!setup_ready(&d, &json!({})), "没有 python 不算就绪");
        #[cfg(windows)]
        let py = eng.join("venv").join("Scripts").join("python.exe");
        #[cfg(not(windows))]
        let py = eng.join("venv").join("bin").join("python");
        fs::create_dir_all(py.parent().unwrap()).unwrap();
        fs::write(&py, b"py").unwrap();
        assert!(!setup_ready(&d, &json!({})), "只有 python、没有 msst 代码不算就绪");
        // 新布局：<data>/msst/inference.py
        let msst = d.join("msst");
        fs::create_dir_all(&msst).unwrap();
        fs::write(msst.join("inference.py"), b"# code").unwrap();
        assert!(setup_ready(&d, &json!({})), "新布局 msst/inference.py 在 → 就绪");
        // settings.paths.msstHome 也可以
        fs::remove_file(msst.join("inference.py")).unwrap();
        let user = tmp("mssthome");
        fs::write(user.join("inference.py"), b"# code").unwrap();
        assert!(setup_ready(&d, &json!({"paths": {"msstHome": norm_path(&user)}})), "用户自配 msstHome → 就绪");
        assert!(!setup_ready(&d, &json!({})), "移除后回到未就绪");
        // 旧布局兜底：engine/code/msst 存在
        fs::create_dir_all(eng.join("code").join("msst")).unwrap();
        assert!(setup_ready(&d, &json!({})), "旧布局 engine/code/msst 仍兼容");
        // ready.json 坏了不算就绪
        fs::write(eng.join("ready.json"), "not json").unwrap();
        assert!(!setup_ready(&d, &json!({})));
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&user);
    }

    fn env_for(dd: &Path, settings: Value) -> Env {
        Env {
            catalog: Value::Null,
            settings,
            data_dir: dd.to_path_buf(),
            data_dir_str: norm_path(dd),
            shelf: norm_path(&dd.join("models")),
            pre: norm_path(&dd.join("msst").join("pretrain")),
            runtime_dir: dd.to_path_buf(),
        }
    }

    /// 2027-01-01 审查补测：voice_requirements —— 新用户默认要装小满；有自己的音色就不强求默认；对唱「两边都换」才缺男声
    #[test]
    fn voice_requirements_fresh_custom_and_duet() {
        let d = tmp("voicereq");
        let vr = voice_requirements(&env_for(&d, json!({})));
        assert!(vr.default_voice, "全新空目录必须要求默认音色（小满）");
        assert!(!vr.male_voice, "默认只换女声，不要求男声");
        // 导入/训练了自己的音色，并且当前设置就选它 → 不再要求默认音色
        let vd = d.join("voices").join("custom");
        fs::create_dir_all(&vd).unwrap();
        fs::write(vd.join("model.pth"), b"x").unwrap();
        fs::write(vd.join("voice.json"), "{}").unwrap();
        let vr = voice_requirements(&env_for(&d, json!({"voice": "custom"})));
        assert!(!vr.default_voice, "已有可用音色且当前选的是它 → 不要求默认音色");
        assert!(!vr.male_voice);
        // 对唱「两个声部一起换」且没装男声 → 要求男声
        let vr = voice_requirements(&env_for(&d, json!({"voice": "custom", "duetMode": "on", "duetTarget": "both"})));
        assert!(vr.male_voice, "duetTarget=both 且男声没装 → 要求男声");
        // 只换男声同理；只换女声不要求
        let vr = voice_requirements(&env_for(&d, json!({"voice": "custom", "duetMode": "on", "duetTarget": "male"})));
        assert!(vr.male_voice);
        let vr = voice_requirements(&env_for(&d, json!({"voice": "custom", "duetMode": "auto", "duetTarget": "female"})));
        assert!(!vr.male_voice);
        // 对唱关闭 → 不要求男声
        let vr = voice_requirements(&env_for(&d, json!({"voice": "custom", "duetMode": "off", "duetTarget": "both"})));
        assert!(!vr.male_voice);
        let _ = fs::remove_dir_all(&d);
    }
}
