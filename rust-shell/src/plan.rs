//! 2026-12-22 Phase 3 · Batch 5b-2：学歌配置生成（studio.plan / recipe.buildConfig / studio.env 的纯配置部分）。
//!
//! 对照 TS 正本：
//!   - studio.ts plan()：manual 模式直接返回设置里的 python/sing.json；recipe 模式选声音（settings.voice → 缺省当前默认 opencpop-1500 → 旧默认 xiaoman-dsvc 兼容 → voices 第一个）、
//!     svcCkpt 空时补 <dataDir>/svc/exp/opencpop-1500/model.pth、buildConfig、混音比例缺失才跟设置、lyricsEngine、keepWork=true、
//!     写 <out>/recipe.json = { recipe: id, voice?: name, ...config }
//!   - recipe.ts：resolveRecipe / modelsFor / msstComplete / chainOf（含 validateStepParams 白名单+类型+范围 clamp+backend 校验）/
//!     applyStepParamsToConfig（STEP_PARAM_MAP）/ svcFor（fast→25 步，推荐 50；<12GB 显存分块 45/75s）/
//!     buildConfig（MSST 路径选择、货架小模型 fromShelf、各步配置对象、缺文件/缺模型中文报错）
//!   - studio/env.ts buildProcessEnv：PYTHONUTF8/PYTHONIOENCODING、DSH_SING_SVC(_TOKEN)、whisper/asr env、managed 追加
//!     XIAOMAN_SING_HOME / KMP_DUPLICATE_LIB_OK / HF_HUB_OFFLINE / PATH=<dataDir>/engine/bin;<原 PATH>
//!
//! 本模块只做纯配置生成（不联网、不起桥、不改 settings、不写歌库）；ensureBridge / ensureVoiceCkpt / restSvc / syncSvcModel
//! 这些副作用等 Learner 状态机接入时再做（见 shell_http.rs / studio.rs 的既有 HTTP 小工具）。
//! uvr6 分离后端配置本批未迁：settings.separatorEngine=uvr6 时返回 Err，调用方届时回退。

#![allow(dead_code)]

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::studio;

pub struct PlanResult {
    pub python: String,
    pub config: String,
    pub key: Option<i64>,
    pub remote: String,
    pub env: HashMap<String, String>,
    pub recipe: String,
}

fn trim_or_empty(v: Option<&Value>) -> String {
    v.and_then(|x| x.as_str()).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn path_str(p: &Path) -> String {
    studio::norm_path(p)
}

fn j(base: &str, parts: &[&str]) -> String {
    path_str(&{
        let mut p = std::path::PathBuf::from(base);
        for x in parts {
            p.push(x);
        }
        p
    })
}

fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

fn pick(v: Option<&str>, d: &str) -> String {
    match v {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => d.to_string(),
    }
}

fn setup_python(data_dir: &str) -> String {
    let engine = Path::new(data_dir).join("engine");
    if cfg!(windows) {
        path_str(&engine.join("venv").join("Scripts").join("python.exe"))
    } else {
        path_str(&engine.join("venv").join("bin").join("python"))
    }
}

// ---------- 进度/参数校验（同 recipe.ts chainOf / validateStepParams / coerceParam） ----------

const KNOWN_STEPS: [&str; 16] = ["load", "separate", "duet", "duet2", "karaoke", "dereverb", "opentune", "lyrics", "pitch", "convert", "analyze", "mix", "denoise", "deess", "enhance", "loudnorm"];
const LEGACY_LIFT_KEYS: [&str; 4] = ["separator", "karaoke", "dereverb", "whisperModel"];

fn step_param_map(step_id: &str, key: &str) -> Option<&'static str> {
    match (step_id, key) {
        ("load", "maxSec") => Some("maxSec"),
        ("pitch", "toleranceCents") => Some("pitchParams.tuning.toleranceCents"),
        ("pitch", "strength") => Some("pitchParams.tuning.strength"),
        ("pitch", "maxCorrectionCents") => Some("pitchParams.tuning.maxCorrectionCents"),
        ("pitch", "preserveVibrato") => Some("pitchParams.tuning.preserveVibrato"),
        ("convert", "step") => Some("svc.step"),
        ("convert", "chunkSec") => Some("svc.chunkSec"),
        ("convert", "method") => Some("svc.method"),
        ("convert", "tStart") => Some("svc.tStart"),
        ("mix", "harmonyMix") => Some("harmonyMix"),
        ("mix", "accompanimentMix") => Some("accompanimentMix"),
        ("denoise", "nf") => Some("denoiseNf"),
        ("deess", "intensity") => Some("deessIntensity"),
        ("enhance", "highpassHz") => Some("enhanceParams.highpassHz"),
        ("enhance", "presenceGainDb") => Some("enhanceParams.presenceGainDb"),
        ("enhance", "compressorRatio") => Some("enhanceParams.compressorRatio"),
        ("loudnorm", "I") => Some("loudnormParams.I"),
        ("loudnorm", "TP") => Some("loudnormParams.TP"),
        ("loudnorm", "LRA") => Some("loudnormParams.LRA"),
        _ => None,
    }
}

fn set_path(obj: &mut Map<String, Value>, path: &str, value: Value) {
    let keys: Vec<&str> = path.split('.').collect();
    let mut cur: &mut Map<String, Value> = obj;
    for k in &keys[..keys.len() - 1] {
        let needs_obj = !cur.get(*k).map(|v| v.is_object()).unwrap_or(false);
        if needs_obj {
            cur.insert((*k).to_string(), Value::Object(Map::new()));
        }
        cur = cur.get_mut(*k).unwrap().as_object_mut().unwrap();
    }
    cur.insert(keys[keys.len() - 1].to_string(), value);
}

fn coerce_param(schema: &Value, def: &Value, value: &Value) -> Result<Value, String> {
    let name = schema.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let key = def.get("key").and_then(|v| v.as_str()).unwrap_or("");
    let label = def.get("label").and_then(|v| v.as_str()).unwrap_or("");
    let ty = def.get("type").and_then(|v| v.as_str()).unwrap_or("text");
    let where_ = format!("步骤「{}」的参数「{}」（{}）", name, label, key);
    match ty {
        "number" => {
            if value.is_boolean() {
                return Err(format!("{}要是数字", where_));
            }
            let mut v: f64 = match value {
                Value::Number(n) => n.as_f64().ok_or_else(|| format!("{}要是数字", where_))?,
                Value::String(s) if !s.trim().is_empty() => s.parse::<f64>().map_err(|_| format!("{}要是数字", where_))?,
                _ => return Err(format!("{}要是数字", where_)),
            };
            if !v.is_finite() {
                return Err(format!("{}要是有限数字", where_));
            }
            if let Some(mn) = def.get("min").and_then(|x| x.as_f64()) {
                v = v.max(mn);
            }
            if let Some(mx) = def.get("max").and_then(|x| x.as_f64()) {
                v = v.min(mx);
            }
            Ok(if v.fract() == 0.0 && v.abs() < 9.0e15 { Value::from(v as i64) } else { serde_json::Number::from_f64(v).map(Value::Number).unwrap_or(Value::from(0)) })
        }
        "switch" => match value {
            Value::Bool(b) => Ok(Value::Bool(*b)),
            _ => Err(format!("{}要是 true/false", where_)),
        },
        "select" => {
            let opts: Vec<String> = def.get("options").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|o| o.get("value").and_then(|x| x.as_str()).map(|s| s.to_string())).collect()).unwrap_or_default();
            let sv = js_string(value);
            if !opts.contains(&sv) {
                return Err(format!("{}只能是：{}", where_, opts.join("、")));
            }
            Ok(Value::String(sv))
        }
        _ => Ok(Value::String(js_string(value))),
    }
}

fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        Value::Array(a) => a.iter().map(js_string).collect::<Vec<_>>().join(","),
        _ => "[object Object]".to_string(),
    }
}

fn validate_step_params(schemas: &Value, step_id: &str, raw: Option<&Value>) -> Result<Map<String, Value>, String> {
    let schema = schemas.get(step_id).ok_or_else(|| format!("链路里有不认识的步骤：{}", step_id))?;
    let name = schema.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let Some(raw) = raw else { return Ok(Map::new()) };
    if raw.is_null() {
        return Ok(Map::new());
    }
    let Some(robj) = raw.as_object() else {
        return Err(format!("步骤「{}」的参数要是对象", name));
    };
    let defs: Vec<Value> = schema.get("params").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut out = Map::new();
    for (key, value) in robj {
        if LEGACY_LIFT_KEYS.contains(&key.as_str()) {
            continue;
        }
        if value.is_null() {
            // JS JSON 里没有 undefined；null 会被 coerce 拒绝（number/switch/select）或 text → "null"？TS: String(null)="null"；实测仅显式键
            // TS Object.entries 中 null 值存在，会进 coerceParam。保留按类型处理（text → "null"）。
        }
        let Some(def) = defs.iter().find(|d| d.get("key").and_then(|x| x.as_str()) == Some(key.as_str())) else {
            return Err(format!("步骤「{}」没有参数「{}」", name, key));
        };
        let v = coerce_param(schema, def, value)?;
        out.insert(key.clone(), v);
    }
    Ok(out)
}

fn chain_of(schemas: &Value, usev: &Value) -> Result<Vec<Value>, String> {
    if let Some(steps) = usev.get("steps").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
        let bad: Vec<String> = steps.iter().filter_map(|s| s.get("id").and_then(|v| v.as_str())).filter(|id| !KNOWN_STEPS.contains(id)).map(|s| s.to_string()).collect();
        if !bad.is_empty() {
            return Err(format!("链路里有不认识的步骤：{}（可用的见 assets/steps.json）", bad.join("、")));
        }
        for need in ["load", "separate", "pitch", "convert", "mix"] {
            if !steps.iter().any(|s| s.get("id").and_then(|v| v.as_str()) == Some(need)) {
                return Err(format!("链路缺少必选步骤「{}」——后面的步骤要用它的结果", need));
            }
        }
        if steps.iter().any(|s| s.get("id").and_then(|v| v.as_str()) == Some("karaoke")) && !truthy(usev.get("karaoke")) {
            return Err("链路里有「拆主唱」，但配方没选拆主唱模型".to_string());
        }
        if steps.iter().any(|s| s.get("id").and_then(|v| v.as_str()) == Some("dereverb")) && !truthy(usev.get("dereverb")) {
            return Err("链路里有「去混响」，但配方没选去混响模型".to_string());
        }
        let mut out = Vec::new();
        for s in steps {
            let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let params = validate_step_params(schemas, id, s.get("params"))?;
            let mut o = Map::new();
            o.insert("id".into(), json!(id));
            if !params.is_empty() {
                o.insert("params".into(), Value::Object(params));
            }
            if let Some(b) = s.get("backend") {
                if !b.is_null() {
                    let schema = schemas.get(id);
                    let ok = schema.and_then(|sc| sc.get("backends")).and_then(|v| v.as_array()).map(|a| a.iter().any(|x| x.as_str() == b.as_str())).unwrap_or(false);
                    if schema.is_some() && !ok {
                        return Err(format!("步骤「{}」不支持后端「{}」", schema.and_then(|sc| sc.get("name")).and_then(|v| v.as_str()).unwrap_or(""), b.as_str().unwrap_or("")));
                    }
                    o.insert("backend".into(), b.clone());
                }
            }
            out.push(Value::Object(o));
        }
        return Ok(out);
    }
    let mut out = vec![json!({"id": "load"}), json!({"id": "separate"})];
    if truthy(usev.get("karaoke")) {
        out.push(json!({"id": "karaoke"}));
    }
    if truthy(usev.get("dereverb")) {
        out.push(json!({"id": "dereverb"}));
    }
    if usev.get("opentune").map(|v| v == &Value::Bool(true)).unwrap_or(false) {
        out.push(json!({"id": "opentune"}));
    }
    out.push(json!({"id": "pitch"}));
    out.push(json!({"id": "convert"}));
    out.push(json!({"id": "analyze"}));
    out.push(json!({"id": "mix"}));
    out.push(json!({"id": "lyrics"}));
    Ok(out)
}

fn apply_step_params_to_config(config: &mut Map<String, Value>, steps: &[Value]) {
    for step in steps {
        let id = step.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let Some(params) = step.get("params").and_then(|v| v.as_object()) else { continue };
        for (key, value) in params {
            if let Some(path) = step_param_map(id, key) {
                set_path(config, path, value.clone());
            }
        }
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|x| x != 0.0).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

// ---------- buildConfig ----------

struct BuildCtx<'a> {
    runtime_dir: &'a Path,
    catalog: &'a Value,
    shelf: &'a str,
    pre: &'a str,
    data_dir: &'a str,
    setup_python: &'a str,
    schemas: &'a Value,
    usev: &'a Value,
    voice_model: Option<&'a str>,
    uvr6: Option<Value>,
}

fn catalog_model<'a>(catalog: &'a Value, id: &str) -> Option<&'a Value> {
    catalog.get("models").and_then(|v| v.as_array()).and_then(|a| a.iter().find(|m| m.get("id").and_then(|v| v.as_str()) == Some(id)))
}

fn mget<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(|x| x.as_str())
}

fn build_config(ctx: &BuildCtx, paths: Option<&Value>) -> Result<(Map<String, Value>, i64), String> {
    let usev = ctx.usev;
    let catalog = ctx.catalog;
    let shelf = ctx.shelf;
    let pre = ctx.pre;
    let dd = ctx.data_dir;
    let getp = |k: &str| paths.and_then(|p| p.get(k)).and_then(|v| v.as_str());

    for id in studio::models_for(usev) {
        if id == "whisper-large-v3" {
            continue;
        }
        if !studio::shelf_installed(catalog, shelf, pre, &id) {
            let name = catalog_model(catalog, &id).and_then(|m| m.get("name")).and_then(|v| v.as_str()).unwrap_or(&id).to_string();
            return Err(format!("还缺模型「{}」，先在学歌设置里下载", name));
        }
    }

    let msst_home = getp("msstHome").unwrap_or("").trim().to_string();
    let install_dir = getp("installDir").unwrap_or("").trim().to_string();
    let msst = if !msst_home.is_empty() && studio::msst_complete(&msst_home) {
        msst_home.clone()
    } else if !install_dir.is_empty() && studio::msst_complete(&j(&install_dir, &["msst"])) {
        j(&install_dir, &["msst"])
    } else {
        j(dd, &["msst"])
    };
    let run_msst = path_str(&ctx.runtime_dir.join("plugin").join("assets").join("sing").join("run_msst.py"));
    let gpu_py = pick(getp("msstPython"), ctx.setup_python);
    let gpu_home = msst.clone();
    let gpu_entry = pick(getp("msstEntry"), if exists(&run_msst) { &run_msst } else { "" });
    let logic_cfg = pick(getp("logicCfg"), &format!("{}/configs/logic_pro_config_v1.yaml", msst));
    let logic_ckpt = pick(getp("logicCkpt"), &format!("{}/pretrain/logic_roformer.pt", msst));
    // 2026-12-23 Batch 46：kara-becruily 是 Mel-RoFormer；如果 settings.paths（之前路径页把 pathDefaults 存下来了）里是 frazer 的配置/权重，
    // 配 Mel 架构会加载 BS-RoFormer 权重失败 → 这里对不上架构的旧值忽略，用默认的 becruily 成对路径。
    let stale_frazer = |v: &str| v.to_ascii_lowercase().contains("frazer");
    let kara_cfg = match getp("karaCfg") {
        Some(v) if !v.trim().is_empty() && !stale_frazer(v) => v.trim().to_string(),
        _ => format!("{}/configs/config_karaoke_becruily.yaml", msst),
    };
    let kara_ckpt = match getp("karaCkpt") {
        Some(v) if !v.trim().is_empty() && !stale_frazer(v) && !v.to_ascii_lowercase().contains("bs_roformer_karaoke") => v.trim().to_string(),
        _ => format!("{}/pretrain/mel_band_roformer_karaoke_becruily.ckpt", msst),
    };
    let derev_cfg = pick(getp("dereverbCfg"), &format!("{}/configs/dereverb_mel_band_roformer_anvuew.yaml", msst));
    let derev_ckpt = pick(getp("dereverbCkpt"), &format!("{}/pretrain/dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt", msst));

    let from_shelf = |id: &str| -> Option<Value> {
        let m = catalog_model(catalog, id)?;
        let ms = m.get("msst")?;
        if !truthy(Some(ms)) {
            return None;
        }
        let cfg_name = mget(ms, "config")?;
        let ckpt_name = mget(ms, "checkpoint")?;
        // 2026-12-30：插件自带的配置（assets/msst/configs，例如 kara-anvuew 的 ov2 加速 yaml，货架里不再单独下载）
        // 以及 install_sep 复制到 <home>/msst/configs 的那份，也要作为配置候选；权重仍认 pretrain / 旧 models/<id>/。
        let assets_cfg = j(&path_str(&ctx.runtime_dir.join("plugin").join("assets").join("msst").join("configs")), &[cfg_name]);
        let cands = [
            (j(pre, &[cfg_name]), j(pre, &[ckpt_name])),
            (j(shelf, &[id, cfg_name]), j(shelf, &[id, ckpt_name])),
            (j(&msst, &["configs", cfg_name]), j(pre, &[ckpt_name])),
            (j(&msst, &["configs", cfg_name]), j(shelf, &[id, ckpt_name])),
            (assets_cfg.clone(), j(pre, &[ckpt_name])),
            (assets_cfg, j(shelf, &[id, ckpt_name])),
        ];
        for (cfg, ckpt) in cands {
            if exists(&cfg) && exists(&ckpt) {
                return Some(json!({"type": mget(ms, "type").unwrap_or(""), "config": cfg, "checkpoint": ckpt}));
            }
        }
        None
    };
    let need_model = |id: &str, name: &str| -> Result<Value, String> {
        from_shelf(id).ok_or_else(|| format!("这个配方要用小模型「{}」，但还没下载。去「学歌设置 → 模型货架」下载它，或者换回推荐配方", name))
    };

    // ---- Batch 10g：UVR6 分离后端（同 recipe.ts buildConfig 的 uvr6 参数） ----
    let uvr6 = ctx.uvr6.as_ref();
    if let Some(u) = uvr6 {
        let cli_raw = u.get("cli").and_then(|v| v.as_str()).unwrap_or("");
        let cli_t = cli_raw.trim();
        if !cli_t.is_empty() && !exists(cli_t) {
            return Err(format!("UVR_CLI.exe 不存在：{}（留空则用插件内置 UVR6 推理代码）", cli_raw));
        }
        let md_raw = u.get("modelsDir").and_then(|v| v.as_str()).unwrap_or("");
        if !md_raw.trim().is_empty() && !exists(md_raw.trim()) {
            return Err(format!("UVR6 模型目录不存在：{}", md_raw));
        }
        if u.get("model").and_then(|v| v.as_str()).unwrap_or("").trim().is_empty() {
            return Err("UVR6 分离模型名为空".to_string());
        }
        if truthy(usev.get("karaoke")) && u.get("karaokeModel").and_then(|v| v.as_str()).unwrap_or("").trim().is_empty() {
            return Err("UVR6 拆主唱模型名为空".to_string());
        }
        if truthy(usev.get("dereverb")) && u.get("dereverbModel").and_then(|v| v.as_str()).unwrap_or("").trim().is_empty() {
            return Err("UVR6 去混响模型名为空".to_string());
        }
    }
    let uvr_base: Option<Map<String, Value>> = uvr6.map(|u| {
        let mut o = Map::new();
        o.insert("engine".into(), json!("uvr6"));
        o.insert("cli".into(), json!(u.get("cli").and_then(|v| v.as_str()).unwrap_or("").trim()));
        o.insert("modelsDir".into(), json!(u.get("modelsDir").and_then(|v| v.as_str()).unwrap_or("").trim()));
        o
    });
    let uvr_ens: Value = match uvr6 {
        Some(u) => crate::uvr6::normalize_uvr6_ensemble(&u.get("ensembleModels").and_then(|v| v.as_array()).cloned().unwrap_or_default(), u.get("ensembleAlgorithm").and_then(|v| v.as_str()).unwrap_or(""))?,
        None => json!({"models": [], "algorithm": ""}),
    };
    let ens_models: Vec<Value> = uvr_ens.get("models").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let uvr_method = |key: &str, def: &str| -> String {
        let s = uvr6.and_then(|u| u.get(key)).and_then(|v| v.as_str()).unwrap_or("");
        if s.is_empty() { def.to_string() } else { s.to_string() }
    };
    let uvr_model = |key: &str| -> String {
        uvr6.and_then(|u| u.get(key)).and_then(|v| v.as_str()).unwrap_or("").trim().to_string()
    };
    let sep_id = mget(usev, "separate").unwrap_or("");
    let sep = if let Some(base) = &uvr_base {
        let mut o = base.clone();
        o.insert("model".into(), json!(uvr_model("model")));
        o.insert("method".into(), json!(uvr_method("method", "mdx")));
        o.insert("msst".into(), json!(false));
        if ens_models.len() >= 2 {
            o.insert("ensembleModels".into(), json!(ens_models));
            o.insert("ensembleAlgorithm".into(), json!(uvr_ens["algorithm"]));
        }
        Value::Object(o)
    } else if sep_id == "logic-roformer" {
        json!({"type": "bs_roformer", "config": logic_cfg, "checkpoint": logic_ckpt, "msst": true})
    } else if sep_id == "sep-deux" {
        json!({"type": "mel_band_roformer", "config": format!("{}/configs/config_deux_becruily.yaml", msst), "checkpoint": format!("{}/pretrain/becruily_deux.ckpt", msst), "msst": true})
    } else {
        let mut m = need_model(sep_id, "PolarFormer 分离")?;
        if let Some(o) = m.as_object_mut() {
            o.insert("msst".into(), json!(false));
        }
        m
    };
    let kara: Option<Value> = if truthy(usev.get("karaoke")) {
        let k = mget(usev, "karaoke").unwrap_or("");
        Some(if let Some(base) = &uvr_base {
            let mut o = base.clone();
            o.insert("model".into(), json!(uvr_model("karaokeModel")));
            o.insert("method".into(), json!(uvr_method("karaokeMethod", "mdx")));
            o.insert("leadStem".into(), json!("vocals"));
            o.insert("backStem".into(), json!("instrumental"));
            Value::Object(o)
        } else if k == "kara-becruily" {
            json!({"type": "mel_band_roformer", "config": kara_cfg, "checkpoint": kara_ckpt})
        } else if k == "kara-frazer" {
            json!({"type": "bs_roformer", "config": format!("{}/configs/config_karaoke_frazer_becruily.yaml", msst), "checkpoint": format!("{}/pretrain/bs_roformer_karaoke_frazer_becruily.ckpt", msst)})
        } else {
            need_model(k, "拆主唱")?
        })
    } else {
        None
    };
    let derev: Option<Value> = if truthy(usev.get("dereverb")) {
        let d = mget(usev, "dereverb").unwrap_or("");
        Some(if let Some(base) = &uvr_base {
            let mut o = base.clone();
            o.insert("model".into(), json!(uvr_model("dereverbModel")));
            o.insert("method".into(), json!(uvr_method("dereverbMethod", "vr")));
            o.insert("dryStem".into(), json!("no reverb"));
            Value::Object(o)
        } else if d == "derev-anvuew" {
            json!({"type": "mel_band_roformer", "config": derev_cfg, "checkpoint": derev_ckpt})
        } else {
            need_model(d, "去混响")?
        })
    } else {
        None
    };

    if uvr6.is_none() && !exists(&gpu_py) {
        return Err(format!("还没装分离模型：找不到 {}。去学歌页点一次「一键准备」", gpu_py));
    }
    if uvr6.is_none() && !exists(&gpu_home) {
        return Err(format!("还没装分离模型：{} 不存在。去学歌页点一次「一键准备」，它会自动装当前配方的模型", gpu_home));
    }
    let kara_checks: Vec<(&str, String)> = if kara.as_ref().and_then(|k| k.get("type")).and_then(|v| v.as_str()) == Some("bs_roformer") {
        let k = kara.as_ref().unwrap();
        vec![("拆主唱的配置（frazer）", mget(k, "config").unwrap_or("").to_string()), ("拆主唱的权重（frazer）", mget(k, "checkpoint").unwrap_or("").to_string())]
    } else {
        vec![("拆主唱的配置（karaCfg）", kara_cfg.clone()), ("拆主唱的权重（karaCkpt）", kara_ckpt.clone())]
    };
    // 2026-12-23 Batch 46：kara/derev 的文件检查不能只在 sep.msst==true 时做（推荐 KIM 的 sep.msst=false → 之前全部跳过，缺文件到运行期才炸）。
    // 分离自身（六轨/deux）只在走 MSST 时查；拆主唱/去混响只要配方用了就查实际写进 recipe.json 的路径。
    if uvr6.is_none() {
        let mut checks: Vec<(&str, String)> = Vec::new();
        if sep.get("msst").and_then(|v| v.as_bool()).unwrap_or(false) {
            if sep_id == "logic-roformer" {
                checks.push(("分离的六轨配置（logicCfg）", logic_cfg.clone()));
                checks.push(("六轨权重（logicCkpt）", logic_ckpt.clone()));
            } else if sep_id == "sep-deux" {
                checks.push(("deux 的配置", format!("{}/configs/config_deux_becruily.yaml", msst)));
                checks.push(("deux 的权重", format!("{}/pretrain/becruily_deux.ckpt", msst)));
            }
        }
        if kara.is_some() {
            checks.extend(kara_checks);
        }
        if derev.is_some() {
            checks.push(("去混响的配置（dereverbCfg）", derev_cfg.clone()));
            checks.push(("去混响的权重（dereverbCkpt）", derev_ckpt.clone()));
        }
        for (label, v) in checks {
            if !exists(&v) {
                return Err(format!("还缺「{}」：{} 不存在。留空用插件装的那套，或去「学歌设置 → 路径」填对", label, v));
            }
        }
    }

    let mut steps = chain_of(ctx.schemas, usev)?;
    // 对唱拆男女声（2026-12-24；2026-12-25 归一化）：duetMode 是三态总开关——
    //   off → 链里不要 duet/duet2；auto/on 且模型已装 → 保证链里有 duet（有「拆主唱」就替换、没有就插在 separate 后），
    //   target=both 时保证 convert 后有 duet2；auto 但模型没装 → 去掉链里手写的 duet/duet2 回退老链路；on 但模型没装 → 报错。
    // 先把 steps 里已有的 duet/duet2 摘掉再按规则放回：自定义链里已写了 duet/duet2 时不会重复插（12-25 修：之前会插两遍）。
    let duet_mode = mget(usev, "duetMode").unwrap_or("auto").trim().to_string();
    let duet_target = mget(usev, "duetTarget").unwrap_or("female").trim().to_string();
    steps.retain(|s| !matches!(s.get("id").and_then(|v| v.as_str()), Some("duet") | Some("duet2")));
    let mut duet_cfg: Option<Value> = None;
    if duet_mode != "off" {
        if let Some(m) = from_shelf("duet-mf-aufr33") {
            let mut o = m.as_object().cloned().unwrap_or_default();
            o.insert("mode".into(), json!(duet_mode));
            o.insert("target".into(), json!(duet_target));
            duet_cfg = Some(Value::Object(o));
            let mut ns: Vec<Value> = Vec::new();
            let mut placed = false;
            for s in steps.drain(..) {
                if !placed && s.get("id").and_then(|v| v.as_str()) == Some("karaoke") {
                    ns.push(json!({"id": "duet"}));
                    placed = true;
                } else {
                    ns.push(s);
                }
            }
            if !placed {
                if let Some(i) = ns.iter().position(|s| s.get("id").and_then(|v| v.as_str()) == Some("separate")) {
                    ns.insert(i + 1, json!({"id": "duet"}));
                } else {
                    ns.push(json!({"id": "duet"}));
                }
            }
            if duet_target == "both" {
                if let Some(i) = ns.iter().position(|s| s.get("id").and_then(|v| v.as_str()) == Some("convert")) {
                    ns.insert(i + 1, json!({"id": "duet2"}));
                } else {
                    ns.push(json!({"id": "duet2"}));
                }
            }
            steps = ns;
        } else if duet_mode == "on" {
            return Err("对唱拆男女声设为「开」，但还没下载「男/女声分离（aufr33）」模型：去「学歌设置 → 模型货架」下载它，或把「对唱歌曲 · 拆男女声」改回「自动/关」".to_string());
        }
    }
    let fast = sep_id != "logic-roformer";
    let mut svc = Map::new();
    svc.insert("chunkSec".into(), json!(0));
    svc.insert("step".into(), json!(if fast { 25 } else { 50 }));
    if let Some(usvc) = usev.get("svc").and_then(|v| v.as_object()) {
        for (k, v) in usvc {
            svc.insert(k.clone(), v.clone());
        }
    }
    let mem_mb = studio::ensure_gpu().and_then(|g| g.get("memoryMB").and_then(|v| v.as_f64())).unwrap_or(0.0);
    if mem_mb > 0.0 && mem_mb < 12000.0 {
        svc.insert("chunkSec".into(), json!(if mem_mb < 9000.0 { 45 } else { 75 }));
    }

    let mut config = Map::new();
    config.insert("msstPython".into(), json!(gpu_py));
    config.insert("msstDir".into(), json!(gpu_home));
    config.insert("msstEntry".into(), json!(gpu_entry));
    if let Some(base) = &uvr_base {
        let mut o = base.clone();
        o.insert("model".into(), json!(uvr_model("model")));
        o.insert("method".into(), json!(uvr_method("method", "mdx")));
        if ens_models.len() >= 2 {
            o.insert("ensembleModels".into(), json!(ens_models));
            o.insert("ensembleAlgorithm".into(), json!(uvr_ens["algorithm"]));
        }
        config.insert("separator".into(), Value::Object(o));
    } else {
        config.insert("separator".into(), json!({"type": sep.get("type").cloned().unwrap_or(json!("")), "config": sep.get("config").cloned().unwrap_or(json!("")), "checkpoint": sep.get("checkpoint").cloned().unwrap_or(json!(""))}));
    }
    config.insert("separateInstrumental".into(), json!(uvr6.is_none() && sep_id == "sep-deux"));
    if let Some(dc) = &duet_cfg {
        config.insert("duet".into(), dc.clone());
    }
    if let Some(k) = kara {
        config.insert("karaoke".into(), k);
    }
    if let Some(d) = derev {
        config.insert("dereverb".into(), d);
    }
    config.insert("python".into(), json!(ctx.setup_python));
    config.insert("home".into(), json!(dd));
    config.insert("opentune".into(), json!(usev.get("opentune").map(|v| v == &Value::Bool(true)).unwrap_or(false)));
    config.insert("model".into(), json!(ctx.voice_model.unwrap_or("")));
    if let Some(ly) = usev.get("lyrics").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        // shelf.path(use.lyrics) = <shelf>/<lyrics>
        config.insert("whisperModel".into(), json!(j(shelf, &[ly])));
    }
    config.insert("pitch".into(), json!(truthy(usev.get("pitch"))));
    config.insert("svc".into(), Value::Object(svc));
    config.insert("steps".into(), Value::Array(steps.clone()));
    apply_step_params_to_config(&mut config, &steps);
    Ok((config, 0))
}

fn build_process_env(settings: &Value, data_dir: &str, setup_root: &str, svc: &str, token: &str, managed: bool) -> HashMap<String, String> {
    // 2026-12-23 Batch 38（重要）：Windows 环境变量名大小写不敏感——std::env::vars() 在桌面 GUI 进程里往往是 "Path"（不是 "PATH"），
    // 下面再 insert("PATH", …) 就形成 "Path"/"PATH" 两个仅大小写不同的键；Command::envs(HashMap) 迭代顺序随机、后者覆盖前者，
    // 于是子进程有时拿到带 engine\bin 的 PATH、有时拿到原来的 "Path"（没有 engine\bin）→ 学歌 load 阶段 ffmpeg 找不到：
    //   stage load 失败: [WinError 2] 系统找不到指定的文件。
    // 修：先把要覆盖的键按不区分大小写去掉，再统一插入一份（值与 key 都唯一）。
    const OVERRIDE_KEYS: [&str; 12] = [
        "PATH", "PYTHONUTF8", "PYTHONIOENCODING", "KMP_DUPLICATE_LIB_OK", "HF_HUB_OFFLINE", "XIAOMAN_SING_HOME",
        "DSH_SING_SVC", "DSH_SING_SVC_TOKEN", "DSH_SING_WHISPER_CLI", "DSH_SING_WHISPER_GGML", "DSH_SING_ASR_CLI",
        "DSH_SING_ASR_MODEL",
    ];
    let mut env: HashMap<String, String> = std::env::vars()
        .filter(|(k, _)| !OVERRIDE_KEYS.iter().any(|x| k.eq_ignore_ascii_case(x)))
        .filter(|(k, _)| !k.eq_ignore_ascii_case("DSH_SING_ALIGNER"))
        .collect();
    let paths = settings.get("paths");
    let getp = |k: &str| trim_or_empty(paths.and_then(|p| p.get(k)));
    env.insert("PYTHONUTF8".into(), "1".into());
    env.insert("PYTHONIOENCODING".into(), "utf-8".into());
    if !svc.is_empty() {
        env.insert("DSH_SING_SVC".into(), svc.to_string());
    }
    if !token.is_empty() {
        env.insert("DSH_SING_SVC_TOKEN".into(), token.to_string());
    }
    let wcli = getp("whisperCli");
    let wggml = getp("whisperGgml");
    if !wcli.is_empty() && !wggml.is_empty() {
        env.insert("DSH_SING_WHISPER_CLI".into(), wcli);
        env.insert("DSH_SING_WHISPER_GGML".into(), wggml);
    }
    // 2026-12-23 Batch 46：ASR 路径始终解析好传给 Python（installDir/asr > dataDir/asr > 显式 paths）。
    // 之前只在用户显式填 paths.asrCli… 时才传 env；填了「安装目录」时 ASR 装在 installDir/asr，Python 默认找 dataDir/asr → 找不到、歌词静默为空。
    let install_dir = getp("installDir");
    let asr_base = if !install_dir.is_empty() { j(&install_dir, &["asr"]) } else { j(data_dir, &["asr"]) };
    let acli = pick(Some(getp("asrCli").as_str()), &j(&asr_base, &[crate::setup_svc::ASR_CLI_NAME]));
    let amodel = pick(Some(getp("asrModel").as_str()), &j(&asr_base, &["qwen3-asr-1.7b-q8_0.gguf"]));
    let aalign = pick(Some(getp("asrAligner").as_str()), &j(&asr_base, &["qwen3-forced-aligner-0.6b-q8_0.gguf"]));
    env.insert("DSH_SING_ASR_CLI".into(), acli);
    env.insert("DSH_SING_ASR_MODEL".into(), amodel);
    env.insert("DSH_SING_ALIGNER".into(), aalign);
    if managed {
        env.insert("XIAOMAN_SING_HOME".into(), data_dir.to_string());
        env.insert("KMP_DUPLICATE_LIB_OK".into(), "TRUE".into());
        env.insert("HF_HUB_OFFLINE".into(), "1".into());
        let sep = if cfg!(windows) { ";" } else { ":" };
        let old_path = std::env::var("PATH").unwrap_or_default();
        env.insert("PATH".into(), format!("{}{}{}", j(setup_root, &["bin"]), sep, old_path));
    }
    env
}

/// 给 Learner 用：按 settings 构造 managed 子进程环境（同 studio.env(true)）。
pub fn process_env_managed(settings: &Value, data_dir_str: &str) -> HashMap<String, String> {
    process_env(settings, data_dir_str, true)
}

/// 同 studio.env(managed)：managed=true 带 XIAOMAN_SING_HOME/KMP/HF_HUB_OFFLINE/PATH，false 只带基础变量。
pub fn process_env(settings: &Value, data_dir_str: &str, managed: bool) -> HashMap<String, String> {
    let setup_root = j(data_dir_str, &["engine"]);
    let svc = studio::resolved_svc_url(settings, data_dir_str);
    let token = fs::read_to_string(Path::new(data_dir_str).join("bridge").join("token")).map(|s| s.trim().to_string()).unwrap_or_default();
    build_process_env(settings, data_dir_str, &setup_root, &svc, &token, managed)
}

/// 同 studio.plan(out)：manual 模式不写文件；recipe 模式写 <out>/recipe.json 并返回运行参数。
pub fn build_plan(runtime_dir: &Path, data_dir: &Path, out: &Path) -> Result<PlanResult, String> {
    build_plan_with_ckpt(runtime_dir, data_dir, out, None)
}

/// 同 build_plan，可选覆盖 paths.svcCkpt（对应 index.ts ensureVoiceCkpt 先把 settings.paths.svcCkpt 置成桥 exp 里的安全路径）。
pub fn build_plan_with_ckpt(runtime_dir: &Path, data_dir: &Path, out: &Path, ckpt_override: Option<String>) -> Result<PlanResult, String> {
    let catalog = studio::load_catalog(runtime_dir).ok_or_else(|| "catalog.json 读不到".to_string())?;
    let settings = studio::load_settings(data_dir, runtime_dir);
    let data_dir_str = studio::norm_path(data_dir);
    let setup_root = j(&data_dir_str, &["engine"]);
    let svc = studio::resolved_svc_url(&settings, &data_dir_str);
    let token = fs::read_to_string(data_dir.join("bridge").join("token")).map(|s| s.trim().to_string()).unwrap_or_default();
    let py = settings.get("python").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let cfg = settings.get("config").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let remote = settings.get("remote").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !py.is_empty() && !cfg.is_empty() {
        let env = build_process_env(&settings, &data_dir_str, &setup_root, &svc, &token, false);
        return Ok(PlanResult { python: py, config: cfg, key: None, remote, env, recipe: "manual".into() });
    }
    let recipe = studio::resolve_recipe(&catalog, settings.get("recipe"));
    let recipe_id = recipe.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut usev = recipe.get("use").cloned().unwrap_or(json!({}));
    if let Some(o) = usev.as_object_mut() {
        let dm = settings.get("duetMode").and_then(|v| v.as_str()).unwrap_or("auto").trim().to_string();
        let dt = settings.get("duetTarget").and_then(|v| v.as_str()).unwrap_or("female").trim().to_string();
        o.insert("duetMode".into(), json!(dm));
        o.insert("duetTarget".into(), json!(dt));
    }
    let shelf = studio::shelf_dir(&settings, &data_dir_str);
    let pre = studio::pretrain_dir(&settings, &data_dir_str);
    let voices = studio::voices_list(&data_dir_str);
    let want_voice = settings.get("voice").and_then(|v| v.as_str()).unwrap_or("");
    // 2026-12-23 Batch 49：统一音色解析规则：显式存在的 id → 当前默认 DEFAULT_VOICE_ID（opencpop-1500）→ 旧默认 xiaoman-dsvc（老用户兼容）→ voices 第一个
    // （与 ensure_voice_ckpt 一致；之前这里少了 fallback 到第一个）。2027-01-01 ⑥：注释对齐现默认音色。
    let voice = voices.iter().find(|v| v.get("id").and_then(|x| x.as_str()) == Some(want_voice))
        .or_else(|| voices.iter().find(|v| v.get("id").and_then(|x| x.as_str()) == Some(crate::setup_svc::DEFAULT_VOICE_ID)))
        .or_else(|| voices.iter().find(|v| v.get("id").and_then(|x| x.as_str()) == Some("xiaoman-dsvc")))
        .or_else(|| voices.first());
    // 2026-12-23 Batch 46：用户显式 paths 始终生效（之前找不到音色时 paths_val=None → 所有自定义路径被忽略，回到默认）。
    let mut paths_val: Option<Value> = Some(settings.get("paths").cloned().unwrap_or(json!({})));
    let mut voice_model: Option<String> = None;
    let mut voice_name: Option<String> = None;
    if let Some(v) = voice {
        let model = v.get("model").and_then(|x| x.as_str()).unwrap_or("").to_string();
        voice_name = v.get("name").and_then(|x| x.as_str()).map(|s| s.to_string());
        voice_model = Some(model);
        let mut pv = paths_val.take().unwrap_or_else(|| json!({}));
        let ckpt_empty = pv.get("svcCkpt").and_then(|x| x.as_str()).map(|s| s.trim().is_empty()).unwrap_or(true);
        if ckpt_empty {
            if let Some(o) = pv.as_object_mut() {
                o.insert("svcCkpt".into(), json!(j(&data_dir_str, &["svc", "exp", "voice-import", crate::setup_svc::DEFAULT_VOICE_ID, "model.pth"])));
            }
        }
        paths_val = Some(pv);
    }
    if let Some(ck) = ckpt_override {
        let mut pv = paths_val.unwrap_or_else(|| settings.get("paths").cloned().unwrap_or(json!({})));
        if let Some(o) = pv.as_object_mut() {
            o.insert("svcCkpt".into(), json!(ck));
        }
        paths_val = Some(pv);
    }
    let schemas_raw = studio::load_step_schemas(runtime_dir).ok_or_else(|| "steps.json 读不到".to_string())?;
    let mut schemas_map = Map::new();
    for s in schemas_raw {
        if let Some(id) = s.get("id").and_then(|v| v.as_str()) {
            schemas_map.insert(id.to_string(), s.clone());
        }
    }
    let schemas = Value::Object(schemas_map);
    let setup_py = setup_python(&data_dir_str);
    let ctx = BuildCtx {
        runtime_dir,
        catalog: &catalog,
        shelf: &shelf,
        pre: &pre,
        data_dir: &data_dir_str,
        setup_python: &setup_py,
        schemas: &schemas,
        usev: &usev,
        voice_model: voice_model.as_deref(),
        uvr6: crate::uvr6::uvr6_plan(&settings, data_dir, runtime_dir),
    };
    let (mut cfg_map, key) = build_config(&ctx, paths_val.as_ref())?;
    // 2026-12-25 对唱双音色：duet 里写两条轨各自该用的 ckpt（voice-import/<id>/model.pth）；
    // 女声轨音色 duetVoiceFemale / 男声轨音色 duetVoiceMale；没设（或找不到该音色）就跟随当前换声音色。
    if let Some(duet) = cfg_map.get_mut("duet").and_then(|v| v.as_object_mut()) {
        let default_ckpt = paths_val.as_ref().and_then(|p| p.get("svcCkpt")).and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        for (cfg_key, set_key) in [("ckptFemale", "duetVoiceFemale"), ("ckptMale", "duetVoiceMale")] {
            let want_raw = settings.get(set_key).and_then(|v| v.as_str()).unwrap_or("").trim();
            // 2026-12-31：男声轨空/缺省 = 官方男声 nansheng-tenor2（按需下载）；女声轨空 = 跟随当前换声音色
            let want_owned;
            let want = if cfg_key == "ckptMale" && want_raw.is_empty() {
                want_owned = crate::setup_svc::MALE_VOICE_ID.to_string();
                want_owned.as_str()
            } else { want_raw };
            let mut ck = String::new();
            if !want.is_empty() && !want.contains('/') && !want.contains('\\') && !want.contains("..") {
                if let Some(v) = voices.iter().find(|v| v.get("id").and_then(|x| x.as_str()) == Some(want)) {
                    let model_path = v.get("model").and_then(|x| x.as_str()).unwrap_or("");
                    if !model_path.is_empty() && Path::new(model_path).exists() {
                        ck = studio::norm_path(&data_dir.join("svc").join("exp").join("voice-import").join(want).join("model.pth"));
                    }
                }
            }
            if ck.is_empty() {
                if let Some(d) = &default_ckpt { ck = d.clone(); }
            }
            if !ck.is_empty() {
                duet.insert(cfg_key.into(), json!(ck));
            }
        }
    }
    let s_harmony = settings.get("harmonyMix").cloned().unwrap_or(json!(0.4));
    let s_acc = settings.get("accompanimentMix").cloned().unwrap_or(json!(0.8)); // 2026-12-23 Batch 41：默认伴奏比例 0.9→0.8（哥哥听感：原 0.9 时伴奏略压人声）
    if !cfg_map.contains_key("harmonyMix") {
        cfg_map.insert("harmonyMix".into(), s_harmony);
    }
    if !cfg_map.contains_key("accompanimentMix") {
        cfg_map.insert("accompanimentMix".into(), s_acc);
    }
    let lyrics_engine = settings.get("lyricsEngine").and_then(|v| v.as_str()).unwrap_or("auto").to_string();
    cfg_map.insert("lyricsEngine".into(), json!(lyrics_engine));
    cfg_map.insert("keepWork".into(), json!(true));

    let mut wrapper = Map::new();
    wrapper.insert("recipe".into(), json!(recipe_id));
    if let Some(n) = &voice_name {
        wrapper.insert("voice".into(), json!(n));
    }
    for (k, v) in cfg_map {
        wrapper.insert(k, v);
    }
    let _ = fs::create_dir_all(out);
    let file = out.join("recipe.json");
    let text = serde_json::to_string_pretty(&Value::Object(wrapper)).map_err(|e| e.to_string())?;
    fs::write(&file, text).map_err(|e| format!("写 recipe.json 失败：{}", e))?;
    let env = build_process_env(&settings, &data_dir_str, &setup_root, &svc, &token, true);
    Ok(PlanResult { python: setup_py, config: path_str(&file), key: Some(key), remote: String::new(), env, recipe: recipe_id })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_for_recommended_self_contained_fixture() {
        // 2026-12-23 Batch 58：自包含夹具——不再依赖已删除的 xiaoman-regression-home。
        let runtime = std::env::current_dir().unwrap().join("bundle-runtime");
        assert!(runtime.join("plugin").join("assets").join("catalog.json").exists(), "runtime fixture missing: {}", runtime.display());
        let root = std::env::temp_dir().join(format!("xm-rust-plan-test-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let data = root.join("data");
        let out = root.join("out");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&out).unwrap();
        fs::write(data.join("settings.json"), r#"{"recipe":{"id":"recommended"}}"#).unwrap();
        // 最小自包含文件夹具：python.exe、msst 目录、推荐配方用的占位权重/配置（build_plan 只校验存在性，不会加载它们）
        let pyrel = if cfg!(windows) { "engine/venv/Scripts/python.exe" } else { "engine/venv/bin/python" };
        let mut files = vec![pyrel.to_string()];
        for rel in [
            "msst/pretrain/BS-Roformer-Resurrection-Config.yaml",
            "msst/pretrain/BS-Roformer-Resurrection.ckpt",
            "msst/pretrain/karaoke_bs_roformer_anvuew.ckpt",
            "msst/pretrain/dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt",
            "msst/configs/dereverb_mel_band_roformer_anvuew.yaml",
        ] { files.push(rel.to_string()); }
        for rel in files {
            let fp = data.join(&rel);
            if let Some(par) = fp.parent() { fs::create_dir_all(par).unwrap(); }
            fs::write(&fp, b"fixture").unwrap();
        }
        let plan = build_plan(&runtime, &data, &out).expect("build_plan");
        assert_eq!(plan.recipe, "recommended");
        assert_eq!(plan.remote, "");
        assert!(plan.config.ends_with("recipe.json"));
        let got: Value = serde_json::from_str(&fs::read_to_string(&plan.config).unwrap()).unwrap();
        assert_eq!(got["recipe"], "recommended");
        let ids: Vec<&str> = got["steps"].as_array().unwrap().iter().filter_map(|s| s.get("id").and_then(|x| x.as_str())).collect();
        assert_eq!(ids, vec!["load", "separate", "karaoke", "dereverb", "pitch", "convert", "analyze", "mix", "lyrics"]);
        let ck = |v: &Value| v.get("checkpoint").and_then(|x| x.as_str()).unwrap_or("").replace('\\', "/");
        assert!(ck(&got["separator"]).ends_with("msst/pretrain/BS-Roformer-Resurrection.ckpt"), "separator ckpt: {}", ck(&got["separator"]));
        assert!(ck(&got["karaoke"]).ends_with("karaoke_bs_roformer_anvuew.ckpt"), "karaoke ckpt: {}", ck(&got["karaoke"]));
        let kara_cfg = got["karaoke"]["config"].as_str().unwrap_or("").replace('\\', "/");
        assert!(kara_cfg.ends_with("msst/configs/karaoke_bs_roformer_anvuew_ov2.yaml"), "karaoke cfg: {}", kara_cfg);
        assert!(ck(&got["dereverb"]).ends_with("dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt"), "dereverb ckpt: {}", ck(&got["dereverb"]));
        assert_eq!(got["svc"]["step"], 25);
        assert_eq!(got["svc"]["chunkSec"], 60);
        assert_eq!(got["pitch"], true);
        assert_eq!(got["opentune"], false);
        let data_s = studio::norm_path(&data);
        assert_eq!(plan.env.get("XIAOMAN_SING_HOME").map(|s| s.as_str()), Some(data_s.as_str()));
        assert_eq!(plan.env.get("KMP_DUPLICATE_LIB_OK").map(|s| s.as_str()), Some("TRUE"));
        assert_eq!(plan.env.get("HF_HUB_OFFLINE").map(|s| s.as_str()), Some("1"));
        assert_eq!(plan.env.get("PYTHONIOENCODING").map(|s| s.as_str()), Some("utf-8"));
        assert!(plan.env.get("PATH").map(|p| p.starts_with(&j(&j(&data_s, &["engine"]), &["bin"]))).unwrap_or(false));
        assert!(plan.env.contains_key("DSH_SING_SVC"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn plan_duet_modes_control_steps_and_config() {
        // 2026-12-25：对唱拆男女声——Rust build_config 按 duetMode/duetTarget 把 karaoke 换成 duet / 换声后插 duet2，并写 duet 配置
        let runtime = std::env::current_dir().unwrap().join("bundle-runtime");
        assert!(runtime.join("plugin").join("assets").join("catalog.json").exists());
        let root = std::env::temp_dir().join(format!("xm-rust-duet-test-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let data = root.join("data");
        let out = root.join("out");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&out).unwrap();
        let pyrel = if cfg!(windows) { "engine/venv/Scripts/python.exe" } else { "engine/venv/bin/python" };
        let mut files = vec![pyrel.to_string()];
        for rel in [
            "msst/pretrain/BS-Roformer-Resurrection-Config.yaml",
            "msst/pretrain/BS-Roformer-Resurrection.ckpt",
            "msst/pretrain/karaoke_bs_roformer_anvuew.ckpt",
            "msst/pretrain/dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt",
            "msst/pretrain/config_vocals_mel_band_roformer_kj.yaml",
            "msst/pretrain/MelBandRoformer.ckpt",
            "msst/configs/config_karaoke_becruily.yaml",
            "msst/pretrain/mel_band_roformer_karaoke_becruily.ckpt",
            "msst/configs/dereverb_mel_band_roformer_anvuew.yaml",
        ] { files.push(rel.to_string()); }
        for rel in files {
            let fp = data.join(&rel);
            if let Some(par) = fp.parent() { fs::create_dir_all(par).unwrap(); }
            fs::write(&fp, b"fixture").unwrap();
        }
        let read = |p: &PlanResult| -> Value { serde_json::from_str(&fs::read_to_string(&p.config).unwrap()).unwrap() };
        let ids_of = |v: &Value| -> Vec<String> {
            v["steps"].as_array().unwrap().iter().filter_map(|s| s.get("id").and_then(|x| x.as_str()).map(|x| x.to_string())).collect()
        };
        // 模型没装：auto 回退老链路（karaoke），不写 duet
        fs::write(data.join("settings.json"), r#"{"recipe":{"id":"recommended"},"duetMode":"auto","duetTarget":"both"}"#).unwrap();
        let p = build_plan(&runtime, &data, &out).expect("auto without model");
        let got = read(&p);
        assert_eq!(ids_of(&got), vec!["load", "separate", "karaoke", "dereverb", "pitch", "convert", "analyze", "mix", "lyrics"]);
        assert!(got.get("duet").is_none());
        // on 但没模型：报中文错误
        fs::write(data.join("settings.json"), r#"{"recipe":{"id":"recommended"},"duetMode":"on","duetTarget":"female"}"#).unwrap();
        let err = match build_plan(&runtime, &data, &out) { Ok(_) => panic!("on without model should fail"), Err(e) => e };
        assert!(err.contains("还没下载"), "err: {}", err);
        // 装上模型：auto + female → karaoke 换成 duet，不插 duet2
        let duet_dir = data.join("models").join("duet-mf-aufr33");
        fs::create_dir_all(&duet_dir).unwrap();
        fs::write(duet_dir.join("bs_male_female_aufr33_config.yaml"), b"fixture").unwrap();
        fs::write(duet_dir.join("bs_male_female_aufr33.ckpt"), b"fixture").unwrap();
        fs::write(data.join("settings.json"), r#"{"recipe":{"id":"recommended"},"duetMode":"auto","duetTarget":"female"}"#).unwrap();
        let p = build_plan(&runtime, &data, &out).expect("auto+female");
        let got = read(&p);
        assert_eq!(ids_of(&got), vec!["load", "separate", "duet", "dereverb", "pitch", "convert", "analyze", "mix", "lyrics"]);
        assert_eq!(got["duet"]["mode"], "auto");
        assert_eq!(got["duet"]["target"], "female");
        assert_eq!(got["duet"]["type"], "bs_roformer");
        let ck = got["duet"]["checkpoint"].as_str().unwrap().replace('\\', "/");
        assert!(ck.ends_with("models/duet-mf-aufr33/bs_male_female_aufr33.ckpt"), "duet ckpt: {}", ck);
        // both → 换声后插 duet2
        fs::write(data.join("settings.json"), r#"{"recipe":{"id":"recommended"},"duetMode":"auto","duetTarget":"both"}"#).unwrap();
        let p = build_plan(&runtime, &data, &out).expect("auto+both");
        let got = read(&p);
        assert_eq!(ids_of(&got), vec!["load", "separate", "duet", "dereverb", "pitch", "convert", "duet2", "analyze", "mix", "lyrics"]);
        assert_eq!(got["duet"]["target"], "both");
        // off → 有模型也不启用
        fs::write(data.join("settings.json"), r#"{"recipe":{"id":"recommended"},"duetMode":"off","duetTarget":"both"}"#).unwrap();
        let p = build_plan(&runtime, &data, &out).expect("off");
        let got = read(&p);
        assert_eq!(ids_of(&got), vec!["load", "separate", "karaoke", "dereverb", "pitch", "convert", "analyze", "mix", "lyrics"]);
        assert!(got.get("duet").is_none());
        // ---- 2026-12-25 归一化：自定义 steps 里已经手写了 duet / duet2 的情况 ----
        let mk_settings = |mode: &str, target: &str, steps: Value| -> Value {
            json!({
                "duetMode": mode, "duetTarget": target,
                "recipe": {"id": "custom", "custom": {
                    "separate": "sep-kim", "karaoke": "kara-becruily", "dereverb": "derev-anvuew",
                    "lyrics": "whisper-large-v3", "pitch": true, "opentune": false,
                    "svc": {"chunkSec": 60, "step": 25}, "steps": steps
                }}
            })
        };
        let write_settings = |v: &Value| fs::write(data.join("settings.json"), serde_json::to_string(v).unwrap()).unwrap();
        // 1) 自定义链已写 duet（替换了 karaoke）、auto+female → 只留一个 duet，不重复插
        write_settings(&mk_settings("auto", "female", json!([{"id":"load"},{"id":"separate"},{"id":"duet"},{"id":"dereverb"},{"id":"pitch"},{"id":"convert"},{"id":"analyze"},{"id":"mix"},{"id":"lyrics"}])));
        let p = build_plan(&runtime, &data, &out).expect("custom duet auto+female");
        let got = read(&p);
        assert_eq!(ids_of(&got), vec!["load", "separate", "duet", "dereverb", "pitch", "convert", "analyze", "mix", "lyrics"]);
        assert!(got.get("duet").is_some());
        // 2) 旧式误存：链里 duet 和 karaoke 同时在 → 归一成单个 duet
        write_settings(&mk_settings("auto", "female", json!([{"id":"load"},{"id":"separate"},{"id":"duet"},{"id":"karaoke"},{"id":"dereverb"},{"id":"pitch"},{"id":"convert"},{"id":"analyze"},{"id":"mix"},{"id":"lyrics"}])));
        let p = build_plan(&runtime, &data, &out).expect("custom duet+karaoke");
        let got = read(&p);
        assert_eq!(ids_of(&got), vec!["load", "separate", "duet", "dereverb", "pitch", "convert", "analyze", "mix", "lyrics"]);
        // 3) 自定义链已写 duet + duet2，auto+both → duet2 只一个且在换声后
        write_settings(&mk_settings("auto", "both", json!([{"id":"load"},{"id":"separate"},{"id":"duet"},{"id":"dereverb"},{"id":"pitch"},{"id":"convert"},{"id":"duet2"},{"id":"analyze"},{"id":"mix"},{"id":"lyrics"}])));
        let p = build_plan(&runtime, &data, &out).expect("custom duet2 both");
        let got = read(&p);
        assert_eq!(ids_of(&got), vec!["load", "separate", "duet", "dereverb", "pitch", "convert", "duet2", "analyze", "mix", "lyrics"]);
        assert_eq!(got["duet"]["target"], "both");
        // 4) 自定义链写了 duet + duet2，但 mode=off → 两个都摘掉、不写 duet 配置
        write_settings(&mk_settings("off", "both", json!([{"id":"load"},{"id":"separate"},{"id":"duet"},{"id":"dereverb"},{"id":"pitch"},{"id":"convert"},{"id":"duet2"},{"id":"analyze"},{"id":"mix"},{"id":"lyrics"}])));
        let p = build_plan(&runtime, &data, &out).expect("custom duet off");
        let got = read(&p);
        assert_eq!(ids_of(&got), vec!["load", "separate", "dereverb", "pitch", "convert", "analyze", "mix", "lyrics"]);
        assert!(got.get("duet").is_none());
        // 5) 自定义链写了 duet，但 auto 且模型没装 → 摘掉 duet 回退老链路（不报错，也不留没有配置的 duet 步骤）
        fs::remove_dir_all(&duet_dir).unwrap();
        write_settings(&mk_settings("auto", "female", json!([{"id":"load"},{"id":"separate"},{"id":"duet"},{"id":"dereverb"},{"id":"pitch"},{"id":"convert"},{"id":"analyze"},{"id":"mix"},{"id":"lyrics"}])));
        let p = build_plan(&runtime, &data, &out).expect("custom duet auto without model");
        let got = read(&p);
        assert_eq!(ids_of(&got), vec!["load", "separate", "dereverb", "pitch", "convert", "analyze", "mix", "lyrics"]);
        assert!(got.get("duet").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn plan_duet_dual_voice_ckpts() {
        // 2026-12-25 对唱双音色：duet.ckptFemale/ckptMale = 女声轨/男声轨该用的换声音色 ckpt（voice-import/<id>/model.pth）；没设/无效跟随当前
        let runtime = std::env::current_dir().unwrap().join("bundle-runtime");
        assert!(runtime.join("plugin").join("assets").join("catalog.json").exists());
        let root = std::env::temp_dir().join(format!("xm-rust-duet-voice-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let data = root.join("data");
        let out = root.join("out");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&out).unwrap();
        let pyrel = if cfg!(windows) { "engine/venv/Scripts/python.exe" } else { "engine/venv/bin/python" };
        let mut files = vec![pyrel.to_string()];
        for rel in [
            "msst/pretrain/BS-Roformer-Resurrection-Config.yaml",
            "msst/pretrain/BS-Roformer-Resurrection.ckpt",
            "msst/pretrain/karaoke_bs_roformer_anvuew.ckpt",
            "msst/pretrain/dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt",
            "msst/configs/dereverb_mel_band_roformer_anvuew.yaml",
            "models/duet-mf-aufr33/bs_male_female_aufr33_config.yaml",
            "models/duet-mf-aufr33/bs_male_female_aufr33.ckpt",
        ] { files.push(rel.to_string()); }
        for rel in files {
            let fp = data.join(&rel);
            if let Some(par) = fp.parent() { fs::create_dir_all(par).unwrap(); }
            fs::write(&fp, b"fixture").unwrap();
        }
        for vid in ["xiaoman-dsvc", "male-tenor"] {
            let vd = data.join("voices").join(vid);
            fs::create_dir_all(&vd).unwrap();
            fs::write(vd.join("voice.json"), format!(r#"{{"name":"{}","addedAt":1}}"#, vid)).unwrap();
            fs::write(vd.join("model.pth"), b"fixture").unwrap();
        }
        let read = |p: &PlanResult| -> Value { serde_json::from_str(&fs::read_to_string(&p.config).unwrap()).unwrap() };
        let safe = "C:/safe/voice-import/xiaoman-dsvc/model.pth".to_string();
        let write_s = |v: &Value| fs::write(data.join("settings.json"), serde_json::to_string(v).unwrap()).unwrap();
        // 1) 两边都换 + 男声轨音色=male-tenor → ckptFemale 跟随当前（safe），ckptMale 指向 male-tenor 的 voice-import ckpt
        write_s(&json!({"recipe":{"id":"recommended"},"voice":"xiaoman-dsvc","duetMode":"on","duetTarget":"both","duetVoiceMale":"male-tenor"}));
        let p = build_plan_with_ckpt(&runtime, &data, &out, Some(safe.clone())).expect("dual voice plan");
        let got = read(&p);
        let ids: Vec<String> = got["steps"].as_array().unwrap().iter().filter_map(|s| s.get("id").and_then(|x| x.as_str()).map(|x| x.to_string())).collect();
        assert!(ids.contains(&"duet".to_string()) && ids.contains(&"duet2".to_string()), "steps: {:?}", ids);
        assert_eq!(got["duet"]["ckptFemale"], "C:/safe/voice-import/xiaoman-dsvc/model.pth");
        let male = got["duet"]["ckptMale"].as_str().unwrap().replace('\\', "/");
        assert!(male.ends_with("svc/exp/voice-import/male-tenor/model.pth"), "ckptMale: {}", male);
        // 2) 女声轨音色也指定 → ckptFemale 跟着变
        write_s(&json!({"recipe":{"id":"recommended"},"voice":"xiaoman-dsvc","duetMode":"on","duetTarget":"both","duetVoiceFemale":"male-tenor","duetVoiceMale":"male-tenor"}));
        let p = build_plan_with_ckpt(&runtime, &data, &out, Some(safe.clone())).expect("both voices set");
        let got = read(&p);
        let fe = got["duet"]["ckptFemale"].as_str().unwrap().replace('\\', "/");
        assert!(fe.ends_with("svc/exp/voice-import/male-tenor/model.pth"), "ckptFemale: {}", fe);
        // 3) 没设 / 设了不存在的音色 → 跟随当前（safe ckpt）
        write_s(&json!({"recipe":{"id":"recommended"},"voice":"xiaoman-dsvc","duetMode":"on","duetTarget":"male","duetVoiceMale":"no-such-voice"}));
        let p = build_plan_with_ckpt(&runtime, &data, &out, Some(safe.clone())).expect("unknown voice falls back");
        let got = read(&p);
        assert_eq!(got["duet"]["ckptMale"], "C:/safe/voice-import/xiaoman-dsvc/model.pth");
        assert_eq!(got["duet"]["ckptFemale"], "C:/safe/voice-import/xiaoman-dsvc/model.pth");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn process_env_has_single_path_key_with_engine_bin_first() {
        // 2026-12-23 Batch 38：不管本进程环境里原键是 "Path" 还是 "PATH"，结果里只能有一个 PATH（不区分大小写），且 engine/bin 在最前
        let s = json!({});
        let env = build_process_env(&s, "F:/data", "F:/data/engine", "", "", true);
        let path_keys: Vec<&String> = env.keys().filter(|k| k.eq_ignore_ascii_case("PATH")).collect();
        assert_eq!(path_keys.len(), 1, "PATH 键重复（大小写不同）会导致子进程 PATH 随机被旧值覆盖: {:?}", path_keys);
        let v = env[path_keys[0]].replace('\\', "/");
        assert!(v.starts_with("F:/data/engine/bin;") || v.starts_with("F:/data/engine/bin:"), "PATH 前缀不对: {}", &v[..80.min(v.len())]);
        let py_keys: Vec<&String> = env.keys().filter(|k| k.eq_ignore_ascii_case("PYTHONUTF8")).collect();
        assert_eq!(py_keys.len(), 1);
    }
}
