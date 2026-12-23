//! 2026-12-22 Phase 3 · Batch 9c：`POST /api/dsh-xiaoman-cover/settings` 与 `POST /api/dsh-xiaoman-cover/tour` 直答。
//!
//! 对照 index.ts settings POST（1390–1436）与 tour（1367–1370）：
//!   - body.recipe 给了但不合法 → 400「配方不对（id 或自定义结构不合法）」；custom 带 custom → `recipe_svc::normalize_use` 失败 → 400（具体中文消息）；
//!   - `merge = normalize({...settings, ...body, paths: {...settings.paths, ...bodyPaths}})`（bodyPaths 只在 body.paths 是对象时取）；
//!   - body.pitchEngine 存在且 preview.pitchEngine != 原值 → 目标为 pitchy-sing/judge 时先同步下载货架 pitchy-sing，再 `ensure_pitch_backend`
//!     （swiftf0→swift_f0/swift-f0；pesto→pesto/pesto-pitch；pitchy-sing→onnxruntime；judge→三者；逐个 python -c import，缺的 uv pip install --index-url 清华）；
//!     失败 → 500「这个音高提取器没准备成：<末 240 字符>」；
//!   - body.separatorEngine 存在且 preview.separatorEngine == "uvr6" → `uvr6::ensure_uvr6_runtime(data_dir)`（缺什么装什么）；失败 → 500「UVR6 推理环境没准备成：<末 240 字符>」；
//!   - next = merge()；body.uvr6Model 给出而 body.uvr6EnsembleModels 没给 → next.uvr6EnsembleModels = []；原子写 settings.json（.tmp → rename）；
//!   - settings.pitchEngine 变了 → 向桥 POST /stop-engine（失败忽略）；返回 `{ok:true, settings, dataDir, missing}`（同 GET settings，从磁盘重新读）。
//!   - libray.setDirs：Rust 侧曲库按 settings 每次动态算（shell_http::library_dirs），无需内存同步。
//! tour：tourSeen 不是 true 时置 true 并原子写 settings.json（只改这一个字段），返回 `{ok:true}`；已是 true 不写。

use std::fs;
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::bridge;
use crate::recipe_svc;
use crate::setup_base;
use crate::setup_svc;
use crate::studio;

fn tail_chars(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    c[c.len().saturating_sub(n)..].iter().collect()
}

/// 同 `{...settings, ...body, paths: {...settings.paths, ...bodyPaths}}`（未 normalize）。
fn merged_settings(cur: &Value, body: &Value) -> Value {
    let mut m: Map<String, Value> = cur.as_object().cloned().unwrap_or_default();
    if let Some(bo) = body.as_object() {
        for (k, v) in bo {
            m.insert(k.clone(), v.clone());
        }
    }
    let body_paths = body.get("paths").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
    let mut paths: Map<String, Value> = cur.get("paths").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    if let Some(bp) = body_paths.as_object() {
        for (k, v) in bp {
            paths.insert(k.clone(), v.clone());
        }
    }
    m.insert("paths".to_string(), Value::Object(paths));
    Value::Object(m)
}

/// 2026-12-23 Batch 46：settings.json 唯一原子写入口——进程内互斥 + 唯一临时文件名（pid+纳秒）+ rename 重试（Windows 上被杀软/读进程短暂占用会失败）。
/// 之前 settings_svc / recipe_svc / setup_run 三处共用固定 settings.json.tmp、无锁，并发保存会互相覆盖或写坏。
static SETTINGS_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub fn atomic_write_settings(data_dir: &Path, value: &Value) -> Result<(), String> {
    let _g = SETTINGS_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    fs::create_dir_all(data_dir).map_err(|e| format!("保存 settings 失败：{}", e))?;
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = data_dir.join(format!("settings.json.tmp-{}-{}", std::process::id(), n));
    fs::write(&tmp, text).map_err(|e| format!("保存 settings 失败：{}", e))?;
    let target = data_dir.join("settings.json");
    let mut last = String::new();
    for _ in 0..5 {
        match fs::rename(&tmp, &target) {
            Ok(()) => return Ok(()),
            Err(e) => { last = e.to_string(); std::thread::sleep(std::time::Duration::from_millis(60)); }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(format!("保存 settings 失败：{}", last))
}

fn atomic_save(runtime_dir: &Path, data_dir: &Path, settings: &Value) -> Result<Value, String> {
    let normed = studio::normalize_settings(settings, runtime_dir);
    atomic_write_settings(data_dir, &normed)?;
    Ok(normed)
}

/// 同 setup/uvr6.ts ensurePitchBackendCtx：按音高提取器准备小依赖（缺才 uv pip install --index-url 清华）；不需要额外依赖的（rmvpe/fcpe）直接 Ok。
pub fn ensure_pitch_backend(home: &Path, name: &str) -> Result<(), String> {
    let needs: Vec<(&str, &str)> = match name {
        "swiftf0" => vec![("swift_f0", "swift-f0")],
        "pesto" => vec![("pesto", "pesto-pitch")],
        "pitchy-sing" => vec![("onnxruntime", "onnxruntime")],
        "judge" => vec![("swift_f0", "swift-f0"), ("pesto", "pesto-pitch"), ("onnxruntime", "onnxruntime")],
        _ => Vec::new(),
    };
    if needs.is_empty() {
        return Ok(());
    }
    let engine = home.join("engine");
    let python = setup_base::setup_python(&engine);
    let uv = engine.join(if cfg!(windows) { "uv.exe" } else { "uv" });
    let py_s = studio::norm_path(&python);
    let mut missing: Vec<&str> = Vec::new();
    for (m, pkg) in &needs {
        let code = format!("import {}", m);
        if setup_svc::run_command(&py_s, &["-c".to_string(), code], &[], None).is_err() {
            missing.push(pkg);
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    if !uv.exists() || !python.exists() {
        return Err("换声引擎还没装好：先在设置页点「一键准备」".to_string());
    }
    let mut args: Vec<String> = vec!["pip".into(), "install".into(), "--python".into(), py_s];
    args.extend(missing.iter().map(|s| s.to_string()));
    args.push("--index-url".into());
    args.push(setup_svc::TSINGHUA.to_string());
    setup_svc::run_command(&studio::norm_path(&uv), &args, &[], None).map(|_| ())
}

/// 2026-12-23 Batch 54：确保某音高提取器可用——judge/pitchy-sing 先下三裁判模型（pitchy-sing，~20MB），再按需装依赖（swift-f0/pesto-pitch/onnxruntime）。
pub fn ensure_pitch_ready(runtime_dir: &Path, data_dir: &Path, settings: &Value, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name == "pitchy-sing" || name == "judge" {
        crate::shelf_svc::download_sync(runtime_dir, data_dir, settings, "pitchy-sing")?;
    }
    ensure_pitch_backend(data_dir, name)
}

/// 同 index.ts POST /settings（uvr6 切换由路由层先 `must_proxy_node` 拦走）。
pub fn handle_settings_post(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let mut body = if body.is_object() { body.clone() } else { json!({}) };
    // 1) recipe 校验（body.recipe !== undefined）
    if let Some(r) = body.get("recipe") {
        if !studio::valid_recipe_choice(r) {
            return (400, json!({"ok": false, "error": "配方不对（id 或自定义结构不合法）"}));
        }
        if r.get("id").and_then(|v| v.as_str()) == Some("custom") {
            if let Some(custom) = r.get("custom").filter(|c| c.is_object()) {
                match recipe_svc::normalize_use(runtime_dir, custom) {
                    Ok(n) => {
                        if let Some(o) = body.as_object_mut() {
                            o.insert("recipe".to_string(), json!({"id": "custom", "custom": n}));
                        }
                    }
                    Err(e) => {
                        let msg = if e.is_empty() { "自定义配方参数不对".to_string() } else { e };
                        return (400, json!({"ok": false, "error": msg}));
                    }
                }
            }
        }
    }
    let cur = studio::load_settings(data_dir, runtime_dir);
    let prev_pitch = cur.get("pitchEngine").and_then(|v| v.as_str()).unwrap_or("judge").to_string();
    // bodyPaths 只在对象时取（TS merge）
    if body.get("paths").map(|p| !p.is_object()).unwrap_or(false) {
        if let Some(o) = body.as_object_mut() {
            o.remove("paths");
        }
    }
    let preview = studio::normalize_settings(&merged_settings(&cur, &body), runtime_dir);
    // 2) 音高提取器切换：按 preview 判断要不要准备
    if body.get("pitchEngine").is_some() {
        let target = preview.get("pitchEngine").and_then(|v| v.as_str()).unwrap_or("judge").to_string();
        if target != prev_pitch {
            if target == "pitchy-sing" || target == "judge" {
                if let Err(e) = crate::shelf_svc::download_sync(runtime_dir, data_dir, &cur, "pitchy-sing") {
                    return (500, json!({"ok": false, "error": format!("这个音高提取器没准备成：{}", tail_chars(&e, 240))}));
                }
            }
            if let Err(e) = ensure_pitch_backend(data_dir, &target) {
                return (500, json!({"ok": false, "error": format!("这个音高提取器没准备成：{}", tail_chars(&e, 240))}));
            }
        }
    }
    // 3) separatorEngine 切到 uvr6：确保 UVR6 推理环境（缺什么装什么）；失败 → 500（同 TS）
    if body.get("separatorEngine").is_some() && preview.get("separatorEngine").and_then(|v| v.as_str()) == Some("uvr6") {
        if let Err(e) = crate::uvr6::ensure_uvr6_runtime(data_dir) {
            return (500, json!({"ok": false, "error": format!("UVR6 推理环境没准备成：{}", tail_chars(&e, 240))}));
        }
    }
    // 4) next = merge()；uvr6Model 单选时退出合奏
    let mut next = studio::normalize_settings(&merged_settings(&cur, &body), runtime_dir);
    if body.get("uvr6Model").is_some() && body.get("uvr6EnsembleModels").is_none() {
        if let Some(o) = next.as_object_mut() {
            o.insert("uvr6EnsembleModels".to_string(), json!([]));
        }
    }
    if let Err(e) = atomic_save(runtime_dir, data_dir, &next) {
        return (500, json!({"ok": false, "error": e}));
    }
    // 5) 音高提取器变了 → 让桥把当前引擎停掉（下一次换声按新设置重启）；桥不在/失败忽略
    if next.get("pitchEngine").and_then(|v| v.as_str()).unwrap_or("judge") != prev_pitch {
        let base = studio::resolved_svc_url(&next, &studio::norm_path(data_dir));
        let token = bridge::read_bridge_token(data_dir);
        bridge::rest_svc(&base, &token);
    }
    // 6) 返回同 GET settings：{ok, settings, dataDir, missing}（从磁盘重新读，已含本次修改）
    match studio::settings_body(runtime_dir, data_dir) {
        Some(j) => (200, j),
        None => (500, json!({"ok": false, "error": "读不到插件模型清单（catalog.json）"})),
    }
}

/// 同 index.ts POST /tour：第一次（tourSeen 不是 true）把 tourSeen 置 true 并保存，返回 `{ok:true}`。
pub fn handle_tour(runtime_dir: &Path, data_dir: &Path) -> (u16, Value) {
    let cur = studio::load_settings(data_dir, runtime_dir);
    if cur.get("tourSeen").and_then(|v| v.as_bool()) != Some(true) {
        let mut next = cur.clone();
        if let Some(o) = next.as_object_mut() {
            o.insert("tourSeen".to_string(), json!(true));
        }
        if let Err(e) = atomic_save(runtime_dir, data_dir, &next) {
            return (500, json!({"ok": false, "error": e}));
        }
    }
    (200, json!({"ok": true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(tag: &str) -> PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-settings-{}-{}-{}", tag, std::process::id(), n));
        let rt = d.join("runtime");
        fs::create_dir_all(rt.join("plugin").join("assets")).unwrap();
        fs::create_dir_all(d.join("home")).unwrap();
        let catalog = json!({
            "mirror": "", "steps": [],
            "models": [],
            "recipes": [
                {"id": "recommended", "name": "推荐", "use": {"separate": "logic-roformer", "karaoke": "kara-becruily", "dereverb": "derev-anvuew", "lyrics": "whisper-large-v3", "pitch": true}},
                {"id": "fast", "name": "快速", "use": {"separate": "sep-deux", "karaoke": null, "dereverb": null, "lyrics": null, "pitch": true}}
            ]
        });
        fs::write(rt.join("plugin").join("assets").join("catalog.json"), catalog.to_string()).unwrap();
        let steps = json!({"steps": [
            {"id": "load", "name": "读取", "params": []}, {"id": "separate", "name": "分离", "params": []},
            {"id": "pitch", "name": "音高", "params": [{"key": "toleranceCents", "label": "容忍度", "type": "number", "min": 0, "max": 100, "default": 10}]},
            {"id": "convert", "name": "换声", "params": []}, {"id": "mix", "name": "混音", "params": []}
        ]});
        fs::write(rt.join("plugin").join("assets").join("steps.json"), steps.to_string()).unwrap();
        d
    }

    fn read_settings(home: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(home.join("settings.json")).unwrap()).unwrap()
    }

        #[test]
    fn settings_merge_paths_validation_and_ensemble() {
        let d = tmp("merge");
        let rt = d.join("runtime");
        let home = d.join("home");
        // 先写一个带各字段的初始 settings（含 svcUrl 指向 1 号端口，避免动到真实桥）
        let init = json!({
            "libraries": ["F:/a"], "maxSec": 600, "recipe": {"id": "fast"}, "tourSeen": false,
            "uvr6EnsembleModels": ["MDX-Net: A", "MDX-Net: B"], "uvr6EnsembleAlgorithm": "Max Spec/Min Spec",
            "pitchEngine": "rmvpe",
            "paths": {"modelsDir": "F:/old-models", "svcUrl": "http://127.0.0.1:1", "msstHome": "F:/old-msst"}
        });
        fs::write(home.join("settings.json"), serde_json::to_string_pretty(&init).unwrap()).unwrap();
        // 非法 recipe → 400 不改盘
        let before = fs::read_to_string(home.join("settings.json")).unwrap();
        assert_eq!(handle_settings_post(&rt, &home, &json!({"recipe": {"id": "nope"}, "maxSec": 100})), (400, json!({"ok": false, "error": "配方不对（id 或自定义结构不合法）"})));
        assert_eq!(handle_settings_post(&rt, &home, &json!({"recipe": null})).0, 400);
        let bad_custom = json!({"recipe": {"id": "custom", "custom": {"separate": "sep-deux", "pitch": true, "steps": [{"id": "load"}]}}});
        let (st, j) = handle_settings_post(&rt, &home, &bad_custom);
        assert_eq!(st, 400, "{}", j);
        assert_eq!(j["error"], "链路缺少必选步骤「separate」——后面的步骤要用它的结果");
        assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), before);
        // 合法修改：libraries 过滤空白、paths 合并保留旧键、uvr6Model 单选清空合奏、recipe custom 归一化
        let body = json!({
            "libraries": ["F:/x", "", "  ", "F:/y"], "maxSec": 1234.4, "recipe": {"id": "custom", "custom": {"separate": "sep-deux", "karaoke": null, "dereverb": null, "lyrics": null, "pitch": true}},
            "uvr6Model": "Kim Vocal 2", "paths": {"modelsDir": "F:/new-models", "msstHome": "  "}
        });
        let (st, j) = handle_settings_post(&rt, &home, &body);
        assert_eq!(st, 200, "{}", j);
        assert_eq!(j["ok"], true);
        assert!(j["dataDir"].as_str().unwrap().ends_with("home"));
        assert!(j.get("missing").is_some());
        let s = read_settings(&home);
        assert_eq!(s["libraries"], json!(["F:/x", "F:/y"]));
        assert_eq!(s["maxSec"], json!(1234));
        assert_eq!(s["recipe"]["id"], "custom");
        assert_eq!(s["recipe"]["custom"]["separate"], "sep-deux");
        assert_eq!(s["paths"]["modelsDir"], "F:/new-models");
        assert_eq!(s["paths"]["msstHome"], ""); // body 里 "  " 覆盖旧的 F:/old-msst，normalize trim 后为空（= 默认空串，不保留旧值：同 TS {...paths} 展开覆盖）
        assert_eq!(s["paths"]["svcUrl"], "http://127.0.0.1:1"); // 没在 body.paths 里给的旧键保留
        assert_eq!(s["uvr6EnsembleModels"], json!([]));
        assert_eq!(s["uvr6Model"], "Kim Vocal 2");
        assert_eq!(j["settings"], s);
        // uvr6Model 与 uvr6EnsembleModels 一起给 → 不清空
        let (st, _) = handle_settings_post(&rt, &home, &json!({"uvr6Model": "X", "uvr6EnsembleModels": ["MDX-Net: A", "MDX-Net: B"], "separatorEngine": "msst"}));
        assert_eq!(st, 200);
        assert_eq!(read_settings(&home)["uvr6EnsembleModels"], json!(["MDX-Net: A", "MDX-Net: B"]));
        // 空 body → 200，settings 不变
        let (st, j) = handle_settings_post(&rt, &home, &json!({}));
        assert_eq!(st, 200);
        assert_eq!(j["settings"]["libraries"], json!(["F:/x", "F:/y"]));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn pitch_engine_switch_errors_and_fcpe_ok() {
        let d = tmp("pitch");
        let rt = d.join("runtime");
        let home = d.join("home");
        fs::write(home.join("settings.json"), serde_json::to_string_pretty(&json!({"pitchEngine": "rmvpe", "paths": {"svcUrl": "http://127.0.0.1:1"}})).unwrap()).unwrap();
        let before = fs::read_to_string(home.join("settings.json")).unwrap();
        // swiftf0：需要 python + uv，假 home 没有 → 500 错误（同 TS ensurePitchBackend 的提示），且不写盘
        let (st, j) = handle_settings_post(&rt, &home, &json!({"pitchEngine": "swiftf0"}));
        assert_eq!(st, 500, "{}", j);
        assert_eq!(j["ok"], false);
        let err = j["error"].as_str().unwrap();
        assert!(err.starts_with("这个音高提取器没准备成："), "{}", err);
        assert!(err.contains("换声引擎还没装好：先在设置页点「一键准备」"), "{}", err);
        assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), before);
        // fcpe：不需要额外依赖 → 成功保存；桥不在（端口 1）忽略
        let (st, j) = handle_settings_post(&rt, &home, &json!({"pitchEngine": "fcpe"}));
        assert_eq!(st, 200, "{}", j);
        assert_eq!(read_settings(&home)["pitchEngine"], "fcpe");
        // 同样的值再发 → 200，不报错
        let (st, _) = handle_settings_post(&rt, &home, &json!({"pitchEngine": "fcpe"}));
        assert_eq!(st, 200);
        // 未知值 → normalize 成新默认 judge（Batch 54，与当前 fcpe 不同）→ 要先备三裁判模型（假 runtime 无货架）→ 500，不改盘
        let (st, j) = handle_settings_post(&rt, &home, &json!({"pitchEngine": "whatever"}));
        assert_eq!(st, 500, "{}", j);
        assert_eq!(j["ok"], false);
        assert_eq!(read_settings(&home)["pitchEngine"], "fcpe");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn tour_sets_once_and_preserves_other_settings() {
        let d = tmp("tour");
        let rt = d.join("runtime");
        let home = d.join("home");
        fs::write(home.join("settings.json"), serde_json::to_string_pretty(&json!({"tourSeen": false, "libraries": ["F:/keep"], "maxSec": 321})).unwrap()).unwrap();
        assert_eq!(handle_tour(&rt, &home), (200, json!({"ok": true})));
        let s = read_settings(&home);
        assert_eq!(s["tourSeen"], true);
        assert_eq!(s["libraries"], json!(["F:/keep"]));
        assert_eq!(s["maxSec"], json!(321));
        let text1 = fs::read_to_string(home.join("settings.json")).unwrap();
        assert_eq!(handle_tour(&rt, &home), (200, json!({"ok": true})));
        assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), text1); // 已是 true → 不重写
        let _ = fs::remove_dir_all(&d);
    }

    }
