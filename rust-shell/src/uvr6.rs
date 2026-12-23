//! 2026-12-22 Phase 3 · Batch 10g：UVR6 分离后端支持（Rust 侧完整实现）。
//!
//! 对照：`setup/uvr6.ts`（ensureUvr6RuntimeCtx / probeUvr6RuntimeCtx / listUvr6ModelsCtx / parseUvr6ModelList）、
//! `studio/uvr6check.ts`（normUvr6Name / parseEnsemble / uvr6Requirements / isUvr6Installed / findUvr6CatalogModel）、
//! `studio.ts`（uvr6Plan / needs 的 uvr6 部分 / prepare 的 uvr6 部分）、`recipe.ts`（buildConfig 的 uvr6 参数 / normalizeUvr6Ensemble）。
//!
//! - `ensure_uvr6_runtime(home)`：python 探测缺的模块（natsort / samplerate / onnx / onnx2pytorch / torchvision）→ 小依赖 `uv pip install --python <py> … --index-url 清华`；
//!   缺 torchvision → AMD：`torchvision==0.25.0+rocm7.13.0 torch==2.10.0+rocm7.13.0 torchaudio==2.10.0+rocm7.13.0`，先 NJU 镜像（gfx 通道）再 AMD 官方源（都带 `--extra-index-url 清华 --index-strategy unsafe-best-match`）；
//!   其它：`torchvision torch==2.11.0+<cu128|cu126|cpu> torchaudio==… --index-url https://download.pytorch.org/whl/<flavor>`（N 卡驱动主版本 ≥570 → cu128 否则 cu126；非 N 卡 → cpu）。
//! - `probe_uvr6_runtime(home)`：只探测（python -c importlib.util），不安装。
//! - `list_uvr6_models(runtime_dir, home, models_dir)`：`<plugin>/assets/uvr6/uvr6/cli.py` 与 python 都在时跑 `python -m uvr6.cli [--models-dir <dir>] list-models`（PYTHONPATH=assets/uvr6），解析 10 秒缓存（ensure 成功后清缓存）。
//! - `uvr6_plan(settings, data_dir, runtime_dir)`：separatorEngine != uvr6 → None；否则与 `Studio.uvr6Plan()` 相同结构的对象。
//! - 纯逻辑：norm / parse_ensemble / uvr6_requirements / is_uvr6_installed / find_uvr6_catalog_model / parse_uvr6_model_list / normalize_uvr6_ensemble。
//! 差异：http 无关；`uv` 路径 `<home>/engine/uv.exe`（非 Win `uv`）；不设 cwd（TS 把 cwd 放在 env 对象里实际未生效，同）。

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{json, Value};

use crate::setup_base;
use crate::setup_run;
use crate::setup_svc;
use crate::studio;

const MODULES: [&str; 5] = ["natsort", "samplerate", "onnx", "onnx2pytorch", "torchvision"];
const PROBE_CODE: &str = "import importlib.util as u, json; print(json.dumps([m for m in ['natsort','samplerate','onnx','onnx2pytorch','torchvision'] if u.find_spec(m) is None]))";
const UVR_ARCHES: [&str; 4] = ["VR Arc", "MDX-Net", "Demucs", "Apollo"];
const UVR_ALGS: [&str; 8] = ["Max Spec", "Min Spec", "Median Spec", "Average Spec", "Max Wave", "Min Wave", "Median Wave", "Average"];

fn re(slot: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    slot.get_or_init(|| Regex::new(pat).unwrap())
}

fn js_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        _ => "[object Object]".to_string(),
    }
}

fn trim_default(v: Option<&Value>, d: &str) -> String {
    let t = v.and_then(|x| x.as_str()).unwrap_or("").trim();
    if t.is_empty() { d.to_string() } else { t.to_string() }
}

/// 同 uvr6check.ts normUvr6Name：trim/小写、去尾部扩展名（.ckpt|.pth|.pt|.onnx|.safetensors|.bin，忽略大小写）、只留 a-z0-9。
pub fn norm_uvr6_name(name: &str) -> String {
    static EXT: OnceLock<Regex> = OnceLock::new();
    static NON: OnceLock<Regex> = OnceLock::new();
    let s = re(&EXT, r"(?i)\.(ckpt|pth|pt|onnx|safetensors|bin)$").replace(name.trim(), "");
    re(&NON, r"[^a-z0-9]+").replace_all(&s.to_lowercase(), "").to_string()
}

/// 同 uvr6check.ts normalizeUvr6Ensemble：去重 trim 非空；<2 个 → {models:[], algorithm:""}；每个 tag 必须是 `Arch: 名称`（Arch ∈ VR Arc/MDX-Net/Demucs/Apollo，冒号后一个空格）；
/// 算法默认 "Max Spec/Min Spec"，必须是 "/" 分隔的两段合法算法之一；返回 {models, algorithm}。
pub fn normalize_uvr6_ensemble(models: &[Value], algorithm: &str) -> Result<Value, String> {
    static TAG: OnceLock<Regex> = OnceLock::new();
    let tag_re = re(&TAG, r"^([^:]+): (.+)$");
    let mut clean: Vec<String> = Vec::new();
    for x in models {
        let s = js_text(x).trim().to_string();
        if s.is_empty() {
            continue;
        }
        if !clean.contains(&s) {
            clean.push(s);
        }
    }
    if clean.len() < 2 {
        return Ok(json!({"models": [], "algorithm": ""}));
    }
    for tag in &clean {
        let ok = tag_re.captures(tag).map(|c| {
            let arch = c.get(1).map(|m| m.as_str()).unwrap_or("");
            let name = c.get(2).map(|m| m.as_str().trim()).unwrap_or("");
            UVR_ARCHES.contains(&arch) && !name.is_empty()
        }).unwrap_or(false);
        if !ok {
            return Err(format!("UVR6 合奏模型格式不对：{}（应像 \"MDX-Net: MB-Roformer-Kim\"）", tag));
        }
    }
    let alg_in = algorithm.trim();
    let alg = if alg_in.is_empty() { "Max Spec/Min Spec" } else { alg_in };
    let parts: Vec<&str> = alg.split('/').map(|x| x.trim()).collect();
    if parts.len() != 2 || !parts.iter().all(|p| UVR_ALGS.contains(p)) {
        return Err(format!("UVR6 合奏算法不认识：{}（应像 \"Max Spec/Min Spec\"）", alg));
    }
    Ok(json!({"models": clean, "algorithm": parts.join("/")}))
}

/// 同 uvr6check.ts parseEnsemble：解析 `Arch: 模型名` 标签为「合奏分离」需求（无效的跳过），按 method|norm(name) 去重。
pub fn parse_ensemble(tags: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let arch_method = |arch: &str| -> Option<&'static str> {
        match arch {
            "MDX-Net" => Some("mdx"),
            "VR Arc" => Some("vr"),
            "Demucs" => Some("demucs"),
            "Apollo" => Some("mdx"),
            _ => None,
        }
    };
    for raw in tags {
        let s = js_text(raw).trim().to_string();
        let Some(i) = s.find(':') else { continue };
        if i == 0 {
            continue;
        }
        let arch = s[..i].trim();
        let name = s[i + 1..].trim();
        let Some(method) = arch_method(arch) else { continue };
        if name.is_empty() {
            continue;
        }
        out.push(json!({"key": "ensemble", "label": "合奏分离", "name": name, "method": method}));
    }
    let mut seen: Vec<String> = Vec::new();
    out.into_iter()
        .filter(|r| {
            let k = format!("{}|{}", r["method"].as_str().unwrap_or(""), norm_uvr6_name(r["name"].as_str().unwrap_or("")));
            if seen.contains(&k) {
                false
            } else {
                seen.push(k);
                true
            }
        })
        .collect()
}

/// 同 uvr6check.ts uvr6Requirements：合奏 ≥2 个有效 → 用合奏项代替主分离；否则主分离；配方用拆主唱/去混响时再加对应模型；名称归一化后为空的剔除。
pub fn uvr6_requirements(plan: &Value, use_karaoke: bool, use_dereverb: bool) -> Vec<Value> {
    let tags: Vec<Value> = plan.get("ensembleModels").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let ens = parse_ensemble(&tags);
    let mut out: Vec<Value> = Vec::new();
    if ens.len() >= 2 {
        out.extend(ens);
    } else {
        out.push(json!({"key": "separate", "label": "人声/伴奏分离", "name": plan.get("model").cloned().unwrap_or(json!("")), "method": plan.get("method").cloned().unwrap_or(json!("mdx"))}));
    }
    if use_karaoke {
        out.push(json!({"key": "karaoke", "label": "拆主唱", "name": plan.get("karaokeModel").cloned().unwrap_or(json!("")), "method": plan.get("karaokeMethod").cloned().unwrap_or(json!("mdx"))}));
    }
    if use_dereverb {
        out.push(json!({"key": "dereverb", "label": "去混响", "name": plan.get("dereverbModel").cloned().unwrap_or(json!("")), "method": plan.get("dereverbMethod").cloned().unwrap_or(json!("vr"))}));
    }
    out.into_iter().filter(|r| !norm_uvr6_name(r["name"].as_str().unwrap_or("")).is_empty()).collect()
}

/// 同 uvr6check.ts isUvr6Installed：名字归一化后相等，且 method 双方都知道时必须一致。
pub fn is_uvr6_installed(req: &Value, installed: &[Value]) -> bool {
    let n = norm_uvr6_name(req["name"].as_str().unwrap_or(""));
    let m = req["method"].as_str().unwrap_or("").to_lowercase();
    installed.iter().any(|x| {
        let xn = norm_uvr6_name(x.get("name").and_then(|v| v.as_str()).unwrap_or(""));
        let xm = x.get("method").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
        xn == n && (m.is_empty() || xm.is_empty() || xm == m)
    })
}

/// 同 uvr6check.ts findUvr6CatalogModel：catalog.models 里 `uvr6Model` 归一化等于 name 的条目。
pub fn find_uvr6_catalog_model(catalog: &Value, name: &str) -> Option<Value> {
    let n = norm_uvr6_name(name);
    if n.is_empty() {
        return None;
    }
    catalog.get("models").and_then(|v| v.as_array()).and_then(|a| {
        a.iter().find(|m| m.get("uvr6Model").and_then(|v| v.as_str()).map(|u| !u.is_empty() && norm_uvr6_name(u) == n).unwrap_or(false)).cloned()
    })
}

/// 同 uvr6.ts parseUvr6ModelList：段头 `VR Arc (n):` / `MDX-Net (n):` / `Demucs (n):` / `Apollo (n):` 定 method；
/// 之后缩进+非空白的行是模型名（去掉尾部 ` [known]` / ` [needs setup]`）；use：dereverb|de-?echo|reverb → dereverb；karaoke|kara → karaoke；denoise|de-noise → other；否则 separate。
pub fn parse_uvr6_model_list(out: &str) -> Vec<Value> {
    static HEAD: OnceLock<Regex> = OnceLock::new();
    static INDENT: OnceLock<Regex> = OnceLock::new();
    static WELL: OnceLock<Regex> = OnceLock::new();
    static DE: OnceLock<Regex> = OnceLock::new();
    static KA: OnceLock<Regex> = OnceLock::new();
    static DN: OnceLock<Regex> = OnceLock::new();
    let head = re(&HEAD, r"^(VR Arc|MDX-Net|Demucs|Apollo)\s*\(\d+\):");
    let indent = re(&INDENT, r"^\s+\S");
    let well = re(&WELL, r"\s+\[(known|needs setup)\]$");
    let mut method = String::new();
    let mut list: Vec<Value> = Vec::new();
    for line in out.split('\n') {
        let line = line.trim_end_matches('\r');
        if let Some(c) = head.captures(line.trim()) {
            let arch = c.get(1).map(|m| m.as_str()).unwrap_or("");
            method = match arch {
                "VR Arc" => "vr",
                "MDX-Net" => "mdx",
                "Demucs" => "demucs",
                "Apollo" => "mdx",
                _ => "",
            }
            .to_string();
            continue;
        }
        if method.is_empty() || !indent.is_match(line) {
            continue;
        }
        let name = well.replace(line.trim(), "").to_string();
        if name.is_empty() {
            continue;
        }
        let low = name.to_lowercase();
        let use_ = if re(&DE, r"dereverb|de-?echo|reverb").is_match(&low) {
            "dereverb"
        } else if re(&KA, r"karaoke|kara").is_match(&low) {
            "karaoke"
        } else if re(&DN, r"denoise|de-noise").is_match(&low) {
            "other"
        } else {
            "separate"
        };
        list.push(json!({"name": name, "method": method, "use": use_}));
    }
    list
}

// ---------- 运行时（python / uv） ----------

fn python_of(home: &Path) -> std::path::PathBuf {
    setup_base::setup_python(&home.join("engine"))
}

fn uv_of(home: &Path) -> std::path::PathBuf {
    home.join("engine").join(if cfg!(windows) { "uv.exe" } else { "uv" })
}

fn py_run(py: &str, code: &str) -> Result<String, String> {
    setup_svc::run_command(py, &["-c".to_string(), code.to_string()], &[], None)
}

/// 同 probeUvr6RuntimeCtx：python 存在且 `importlib.util.find_spec` 对 5 个模块都没缺 → true；任何失败 → false。只探测，不安装。
pub fn probe_uvr6_runtime(home: &Path) -> bool {
    let python = python_of(home);
    if !python.exists() {
        return false;
    }
    match py_run(&studio::norm_path(&python), PROBE_CODE) {
        Ok(out) => out
            .trim()
            .lines()
            .last()
            .and_then(|l| serde_json::from_str::<Vec<String>>(l.trim()).ok())
            .map(|v| v.is_empty())
            .unwrap_or(false),
        Err(_) => false,
    }
}

/// 同 ensureUvr6RuntimeCtx：缺什么装什么（见文件头）。任何一步失败返回 Err（调用方决定文案：settings 500 / prepare 记 prepareError）。
pub fn ensure_uvr6_runtime(home: &Path) -> Result<(), String> {
    let python = python_of(home);
    let uv = uv_of(home);
    if !uv.exists() || !python.exists() {
        return Err("学歌环境还没装好：先在设置页点「一键准备」".to_string());
    }
    let py_s = studio::norm_path(&python);
    let uv_s = studio::norm_path(&uv);
    let probed: Option<Vec<String>> = py_run(&py_s, PROBE_CODE).ok().and_then(|o| o.trim().lines().last().and_then(|l| serde_json::from_str::<Vec<String>>(l.trim()).ok()));
    let missing: Vec<String> = match probed {
        Some(v) => v,
        None => MODULES
            .iter()
            .filter(|m| py_run(&py_s, &format!("import {}", m)).is_err())
            .map(|s| s.to_string())
            .collect(),
    };
    let small: Vec<String> = missing.iter().filter(|m| m.as_str() != "torchvision").cloned().collect();
    if !small.is_empty() {
        let mut args: Vec<String> = vec!["pip".into(), "install".into(), "--python".into(), py_s.clone()];
        args.extend(small);
        args.push("--index-url".into());
        args.push(setup_svc::TSINGHUA.to_string());
        setup_svc::run_command(&uv_s, &args, &[], None)?;
    }
    if !missing.iter().any(|m| m == "torchvision") {
        clear_uvr6_cache();
        return Ok(());
    }
    let gpu = studio::ensure_gpu();
    let vendor = gpu.as_ref().and_then(|g| g.get("vendor")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let name = gpu.as_ref().and_then(|g| g.get("name")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let driver = gpu.as_ref().and_then(|g| g.get("driver")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    if vendor == "amd" {
        let base: Vec<String> = vec![
            "pip".into(), "install".into(), "--python".into(), py_s,
            format!("torchvision==0.25.0+{}", setup_run::AMD_FLAVOR),
            format!("torch=={}+{}", setup_run::TORCH_AMD, setup_run::AMD_FLAVOR),
            format!("torchaudio=={}+{}", setup_run::TORCH_AMD, setup_run::AMD_FLAVOR),
        ];
        let chan = setup_run::amd_channel(&name);
        let mut a1 = base.clone();
        a1.extend([
            "--index-url".into(), format!("{}/{}/", setup_run::AMD_MIRROR, chan),
            "--extra-index-url".into(), setup_svc::TSINGHUA.into(),
            "--index-strategy".into(), "unsafe-best-match".into(),
        ]);
        if setup_svc::run_command(&uv_s, &a1, &[], None).is_err() {
            let mut a2 = base.clone();
            a2.extend([
                "--index-url".into(), setup_run::AMD_INDEX.into(),
                "--extra-index-url".into(), setup_svc::TSINGHUA.into(),
                "--index-strategy".into(), "unsafe-best-match".into(),
            ]);
            setup_svc::run_command(&uv_s, &a2, &[], None)?;
        }
    } else {
        let flavor = if vendor == "nvidia" {
            if driver.split('.').next().and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) >= 570 { "cu128" } else { "cu126" }
        } else {
            "cpu"
        };
        let args: Vec<String> = vec![
            "pip".into(), "install".into(), "--python".into(), py_s,
            "torchvision".into(),
            format!("torch=={}+{}", setup_run::TORCH, flavor),
            format!("torchaudio=={}+{}", setup_run::TORCH, flavor),
            "--index-url".into(), format!("https://download.pytorch.org/whl/{}", flavor),
        ];
        setup_svc::run_command(&uv_s, &args, &[], None)?;
    }
    clear_uvr6_cache();
    Ok(())
}

// ---------- list-models（10 秒缓存） ----------

fn cache() -> &'static Mutex<HashMap<String, (Instant, Vec<Value>)>> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, Vec<Value>)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn clear_uvr6_cache() {
    cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// 同 listUvr6ModelsCtx + Setup.listUvr6Models：`<plugin>/assets/uvr6/uvr6/cli.py` 与 python 都在时跑 `python -m uvr6.cli [--models-dir <dir>] list-models`（PYTHONPATH=assets/uvr6），解析成 [{name,method,use}]；10 秒缓存（key 含 runtime/home/models_dir）；失败或前置不满足返回空列表（也进缓存，ensure 成功后清缓存）。
pub fn list_uvr6_models(runtime_dir: &Path, home: &Path, models_dir: &str) -> Vec<Value> {
    let key = format!("{}|{}|{}", studio::norm_path(runtime_dir), studio::norm_path(home), models_dir.trim());
    {
        let g = cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some((t, list)) = g.get(&key) {
            if t.elapsed() < Duration::from_secs(10) {
                return list.clone();
            }
        }
    }
    let root = runtime_dir.join("plugin").join("assets").join("uvr6");
    let python = python_of(home);
    let mut list: Vec<Value> = Vec::new();
    if root.join("uvr6").join("cli.py").exists() && python.exists() {
        let mut args: Vec<String> = vec!["-m".into(), "uvr6.cli".into()];
        if !models_dir.trim().is_empty() {
            args.push("--models-dir".into());
            args.push(models_dir.trim().to_string());
        }
        args.push("list-models".into());
        let env = vec![("PYTHONPATH".to_string(), studio::norm_path(&root))];
        if let Ok(out) = setup_svc::run_command(&studio::norm_path(&python), &args, &env, None) {
            list = parse_uvr6_model_list(&out);
        }
    }
    let mut g = cache().lock().unwrap_or_else(|e| e.into_inner());
    g.insert(key, (Instant::now(), list.clone()));
    list
}

// ---------- uvr6Plan ----------

/// 同 Studio.uvr6Plan()：separatorEngine != "uvr6" → None；否则 {cli, modelsDir, model, method, karaokeModel, karaokeMethod, dereverbModel, dereverbMethod, ensembleModels, ensembleAlgorithm}。
/// modelsDir：settings.paths.uvr6ModelsDir（trim）否则 pathDefaults().uvr6ModelsDir；各模型名 trim 后为空回退默认值。
pub fn uvr6_plan(settings: &Value, data_dir: &Path, _runtime_dir: &Path) -> Option<Value> {
    if settings.get("separatorEngine").and_then(|v| v.as_str()).unwrap_or("msst") != "uvr6" {
        return None;
    }
    let dd = studio::norm_path(data_dir);
    let py = studio::norm_path(&python_of(data_dir));
    let shelf = studio::shelf_dir(settings, &dd);
    let defaults = studio::path_defaults(settings, &dd, &py, &shelf);
    let getp = |k: &str| settings.pointer(&format!("/paths/{}", k)).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let models_dir = {
        let v = getp("uvr6ModelsDir");
        if !v.is_empty() {
            v
        } else {
            defaults.get("uvr6ModelsDir").and_then(|v| v.as_str()).unwrap_or("").trim().to_string()
        }
    };
    let ensemble = settings.get("uvr6EnsembleModels").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    Some(json!({
        "cli": getp("uvr6Cli"),
        "modelsDir": models_dir,
        "model": trim_default(settings.get("uvr6Model"), "MB-Roformer-Kim"),
        "method": settings.get("uvr6Method").and_then(|v| v.as_str()).unwrap_or("mdx"),
        "karaokeModel": trim_default(settings.get("uvr6KaraokeModel"), "mel_band_roformer_karaoke_becruily.ckpt"),
        "karaokeMethod": settings.get("uvr6KaraokeMethod").and_then(|v| v.as_str()).unwrap_or("mdx"),
        "dereverbModel": trim_default(settings.get("uvr6DereverbModel"), "dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt"),
        "dereverbMethod": settings.get("uvr6DereverbMethod").and_then(|v| v.as_str()).unwrap_or("mdx"),
        "ensembleModels": ensemble,
        "ensembleAlgorithm": trim_default(settings.get("uvr6EnsembleAlgorithm"), "Max Spec/Min Spec"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn norm_and_ensemble_rules() {
        assert_eq!(norm_uvr6_name("voc_fv7.ckpt"), "vocfv7");
        assert_eq!(norm_uvr6_name("MB-Roformer-Kim.pth"), "mbroformerkim");
        assert_eq!(norm_uvr6_name("Kim Vocal 2"), "kimvocal2");
        assert_eq!(norm_uvr6_name("  Model.ONNX "), "model");
        assert_eq!(norm_uvr6_name("   "), "");
        // normalize_uvr6_ensemble
        let r = normalize_uvr6_ensemble(&[json!("MDX-Net: A"), json!("MDX-Net: A"), json!("VR Arc: B.pth")], "  ").unwrap();
        assert_eq!(r, json!({"models": ["MDX-Net: A", "VR Arc: B.pth"], "algorithm": "Max Spec/Min Spec"}));
        let r2 = normalize_uvr6_ensemble(&[json!("MDX-Net: A"), json!(""), json!("  ")], "").unwrap();
        assert_eq!(r2, json!({"models": [], "algorithm": ""})); // 不足 2 个有效 → 空
        assert_eq!(normalize_uvr6_ensemble(&[], "x").unwrap(), json!({"models": [], "algorithm": ""}));
        let r3 = normalize_uvr6_ensemble(&[json!("MDX-Net: A"), json!("Demucs: B")], " Max Wave / Min Wave ").unwrap();
        assert_eq!(r3["algorithm"], "Max Wave/Min Wave");
        let e = normalize_uvr6_ensemble(&[json!("MDX-Net: A"), json!("Bad: B")], "").unwrap_err();
        assert_eq!(e, "UVR6 合奏模型格式不对：Bad: B（应像 \"MDX-Net: MB-Roformer-Kim\"）");
        assert!(normalize_uvr6_ensemble(&[json!("MDX-Net:A"), json!("MDX-Net: B")], "").unwrap_err().starts_with("UVR6 合奏模型格式不对：MDX-Net:A"));
        assert!(normalize_uvr6_ensemble(&[json!("MDX-Net: "), json!("MDX-Net: B")], "").is_err());
        let e2 = normalize_uvr6_ensemble(&[json!("MDX-Net: A"), json!("MDX-Net: B")], "Foo/Bar").unwrap_err();
        assert_eq!(e2, "UVR6 合奏算法不认识：Foo/Bar（应像 \"Max Spec/Min Spec\"）");
        assert!(normalize_uvr6_ensemble(&[json!("MDX-Net: A"), json!("MDX-Net: B")], "Max Spec").is_err());
    }

    #[test]
    fn requirements_and_installed() {
        let plan = json!({"model": "Kim Vocal 2", "method": "mdx", "karaokeModel": "UVR-MDX-NET Karaoke", "karaokeMethod": "mdx", "dereverbModel": "UVR-DeEcho-DeReverb", "dereverbMethod": "vr", "ensembleModels": [], "ensembleAlgorithm": "Max Spec/Min Spec"});
        let r = uvr6_requirements(&plan, true, true);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0], json!({"key": "separate", "label": "人声/伴奏分离", "name": "Kim Vocal 2", "method": "mdx"}));
        assert_eq!(r[1]["key"], "karaoke");
        assert_eq!(r[1]["label"], "拆主唱");
        assert_eq!(r[2]["key"], "dereverb");
        assert_eq!(r[2]["method"], "vr");
        let r2 = uvr6_requirements(&plan, false, false);
        assert_eq!(r2.len(), 1);
        // 合奏 ≥2 → 合奏项取代主分离，拆主唱/去混响仍单模型
        let plan2 = json!({"model": "Kim Vocal 2", "method": "mdx", "karaokeModel": "Kara", "karaokeMethod": "mdx", "dereverbModel": "Der", "dereverbMethod": "vr", "ensembleModels": ["MDX-Net: A", "VR Arc: Voc_FV7.ckpt", "MDX-Net: a "], "ensembleAlgorithm": "Max Spec/Min Spec"});
        let r3 = uvr6_requirements(&plan2, true, false);
        let keys: Vec<&str> = r3.iter().map(|x| x["key"].as_str().unwrap()).collect();
        assert_eq!(keys, vec!["ensemble", "ensemble", "karaoke"]); // 第 3 个 "MDX-Net: a " 归一化去重（a vs A）？见下
        assert_eq!(r3[0]["name"], "A");
        assert_eq!(r3[1]["name"], "Voc_FV7.ckpt");
        assert_eq!(r3[1]["method"], "vr");
        assert_eq!(r3[1]["label"], "合奏分离");
        // 只有 1 个有效合奏 → 当作普通主分离
        let plan3 = json!({"model": "Kim Vocal 2", "method": "mdx", "karaokeModel": "K", "karaokeMethod": "mdx", "dereverbModel": "D", "dereverbMethod": "vr", "ensembleModels": ["MDX-Net: A", "Bad: B"], "ensembleAlgorithm": ""});
        let r4 = uvr6_requirements(&plan3, false, false);
        assert_eq!(r4.len(), 1);
        assert_eq!(r4[0]["key"], "separate");
        // 名称归一化为空的需求被剔除（如模型名全为标点）
        let plan4 = json!({"model": "...", "method": "mdx", "karaokeModel": "K", "karaokeMethod": "mdx", "dereverbModel": "D", "dereverbMethod": "vr", "ensembleModels": [], "ensembleAlgorithm": ""});
        assert!(uvr6_requirements(&plan4, false, false).is_empty());
        // is_uvr6_installed
        let installed = vec![json!({"name": "voc_fv7.ckpt", "method": "vr", "use": "separate"}), json!({"name": "Kim Vocal 2", "method": "mdx", "use": "separate"}), json!({"name": "NoMethod", "method": "", "use": "other"})];
        assert!(is_uvr6_installed(&json!({"name": "KimVocal2", "method": "mdx"}), &installed));
        assert!(is_uvr6_installed(&json!({"name": "Voc_FV7", "method": ""}), &installed));
        assert!(!is_uvr6_installed(&json!({"name": "Kim Vocal 2", "method": "vr"}), &installed)); // 双方都知 method 且不一致
        assert!(is_uvr6_installed(&json!({"name": "nomethod", "method": "mdx"}), &installed)); // 安装项 method 未知 → 只比名
        assert!(!is_uvr6_installed(&json!({"name": "other", "method": ""}), &installed));
        assert!(is_uvr6_installed(&json!({"name": "Kim Vocal 2.ckpt", "method": "mdx"}), &installed)); // 扩展名不同也认
    }

    #[test]
    fn parse_model_list_and_catalog_lookup() {
        let out = "VR Arc (1):\n    Voc_FV7 [known]\n    Some Model [needs setup]\nMDX-Net (2):\n    Kim Vocal 2 [known]\n\n    UVR-MDX-NET Karaoke [known]\n    UVR-DeEcho-DeReverb [known]\n    MDX_denoise_X [needs setup]\nApollo (0):\n    Apollo Great [known]\nStrayLineNoIndent\n";
        let list = parse_uvr6_model_list(out);
        let got: Vec<(String, String, String)> = list.iter().map(|x| (x["name"].as_str().unwrap().to_string(), x["method"].as_str().unwrap().to_string(), x["use"].as_str().unwrap().to_string())).collect();
        assert_eq!(got, vec![
            ("Voc_FV7".into(), "vr".into(), "separate".into()),
            ("Some Model".into(), "vr".into(), "separate".into()),
            ("Kim Vocal 2".into(), "mdx".into(), "separate".into()),
            ("UVR-MDX-NET Karaoke".into(), "mdx".into(), "karaoke".into()),
            ("UVR-DeEcho-DeReverb".into(), "mdx".into(), "dereverb".into()),
            ("MDX_denoise_X".into(), "mdx".into(), "other".into()),
            ("Apollo Great".into(), "mdx".into(), "separate".into()),
        ]);
        assert!(parse_uvr6_model_list("").is_empty());
        assert!(parse_uvr6_model_list("garbage\n  indented before any section [known]").is_empty());
        // find_uvr6_catalog_model
        let catalog = json!({"models": [
            {"id": "derev-anvuew", "name": "Anvuew", "uvr6Model": "dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt"},
            {"id": "plain", "name": "No uvr field"},
            {"id": "empty", "uvr6Model": ""}
        ]});
        let m = find_uvr6_catalog_model(&catalog, "dereverb_mel_band_roformer_anvuew_sdr_19.1729").unwrap();
        assert_eq!(m["id"], "derev-anvuew");
        assert_eq!(find_uvr6_catalog_model(&catalog, "DEREVERB_MEL_BAND_ROFORMER_ANVUEW_SDR_19.1729.CKPT").unwrap()["id"], "derev-anvuew");
        assert!(find_uvr6_catalog_model(&catalog, "nope").is_none());
        assert!(find_uvr6_catalog_model(&catalog, "...").is_none());
        assert!(find_uvr6_catalog_model(&json!({}), "x").is_none());
    }

    #[test]
    fn uvr6_plan_defaults_and_overrides() {
        let settings = json!({"separatorEngine": "uvr6", "paths": {}});
        let d = std::env::temp_dir().join(format!("xm-uvr6-plan-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let rt = d.join("rt");
        let home = d.join("home");
        std::fs::create_dir_all(&rt).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let p = uvr6_plan(&settings, &home, &rt).unwrap();
        // Batch 55：UVR6 默认模型改成与推荐配方同一套共享三件套
        assert_eq!(p["model"], "MB-Roformer-Kim");
        assert_eq!(p["method"], "mdx");
        assert_eq!(p["karaokeModel"], "mel_band_roformer_karaoke_becruily.ckpt");
        assert_eq!(p["karaokeMethod"], "mdx");
        assert_eq!(p["dereverbModel"], "dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt");
        assert_eq!(p["dereverbMethod"], "mdx");
        assert_eq!(p["ensembleModels"], json!([]));
        assert_eq!(p["ensembleAlgorithm"], "Max Spec/Min Spec");
        assert_eq!(p["cli"], "");
        // modelsDir 默认为 pathDefaults().uvr6ModelsDir
        let dd = studio::norm_path(&home);
        let py = studio::norm_path(&python_of(&home));
        let shelf = studio::shelf_dir(&settings, &dd);
        let defaults = studio::path_defaults(&settings, &dd, &py, &shelf);
        assert_eq!(p["modelsDir"], defaults["uvr6ModelsDir"]);
        // 覆盖与空白回退
        let settings2 = json!({"separatorEngine": "uvr6", "uvr6Model": "  Custom  ", "uvr6Method": "vr", "uvr6KaraokeModel": "  ", "uvr6DereverbMethod": "mdx", "uvr6EnsembleModels": ["MDX-Net: A", "VR Arc: B"], "uvr6EnsembleAlgorithm": " Max Spec / Min Spec ", "paths": {"uvr6Cli": " F:/cli.exe ", "uvr6ModelsDir": " F:/uvr-models "}});
        let p2 = uvr6_plan(&settings2, &home, &rt).unwrap();
        assert_eq!(p2["model"], "Custom");
        assert_eq!(p2["method"], "vr");
        assert_eq!(p2["karaokeModel"], "mel_band_roformer_karaoke_becruily.ckpt");
        assert_eq!(p2["dereverbMethod"], "mdx");
        assert_eq!(p2["ensembleModels"], json!(["MDX-Net: A", "VR Arc: B"]));
        assert_eq!(p2["ensembleAlgorithm"], "Max Spec / Min Spec");
        assert_eq!(p2["cli"], "F:/cli.exe");
        assert_eq!(p2["modelsDir"], "F:/uvr-models");
        assert!(uvr6_plan(&json!({"separatorEngine": "msst"}), &home, &rt).is_none());
        assert!(uvr6_plan(&json!({}), &home, &rt).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn runtime_helpers_without_environment_fail_cleanly() {
        let d = std::env::temp_dir().join(format!("xm-uvr6-env-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let home = d.join("home");
        let rt = d.join("rt");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&rt).unwrap();
        assert_eq!(ensure_uvr6_runtime(&home).unwrap_err(), "学歌环境还没装好：先在设置页点「一键准备」");
        assert!(!probe_uvr6_runtime(&home));
        assert!(list_uvr6_models(&rt, &home, "").is_empty());
        // 清缓存后再查仍是空
        clear_uvr6_cache();
        assert!(list_uvr6_models(&rt, &home, "F:/nope").is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
