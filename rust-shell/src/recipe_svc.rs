//! 2026-12-22 Phase 3 · Batch 9b：`POST /api/dsh-xiaoman-cover/recipe`（选配方：内置 / 自定义）直答。
//!
//! 对照 index.ts POST /recipe 与 recipe.ts `normalizeUse` / `chainOf` / `validateStepParams` / `coerceParam`：
//!   - `body.id` 非字符串 → 400「要哪个配方？」；
//!   - `validRecipeChoice(body)` 不合法 → 400（custom →「自定义配方结构不对」，其他 →「没有这个配方」）；
//!   - 内置配方不在 catalog.recipes → 400「没有这个配方」；
//!   - custom：`normalizeUse(custom)`（有 steps 时按 assets/steps.json 的 schema 校验：已知步骤 / 必选 load·separate·pitch·convert·mix /
//!     karaoke 与 dereverb 的模型前提 / 参数白名单+类型+范围 clamp（number）/ 后端白名单；错误 → 400 + 中文消息）；
//!   - `normalize({...settings, recipe: body})` 写 settings.json（先 .tmp 再 rename）；返回 `{ok:true, recipe: resolveRecipe(...), needs: studio.needs()}`。
//! 键序：serde_json 默认 Map 按对象键排序；params 内部键序可能与 Node 的插入顺序不同（JSON 语义一致）。

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::studio;

const KNOWN_STEPS: [&str; 14] = ["load", "separate", "karaoke", "dereverb", "opentune", "lyrics", "pitch", "convert", "analyze", "mix", "denoise", "deess", "enhance", "loudnorm"];
const REQUIRED_STEPS: [&str; 5] = ["load", "separate", "pitch", "convert", "mix"];
const LEGACY_LIFT_KEYS: [&str; 4] = ["separator", "karaoke", "dereverb", "whisperModel"];

/// 同 JS `String(v)`（只用于错误文案/select 比较；对象 → "[object Object]"，数组 → 元素逗号连接，null → "null"）。
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        Value::Array(a) => a.iter().map(|x| match x { Value::Null => String::new(), _ => js_string(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

fn coerce_number(def: &Value, value: &Value, where_: &str) -> Result<Value, String> {
    if value.is_boolean() {
        return Err(format!("{}要是数字", where_));
    }
    let mut v: f64 = match value {
        Value::Number(n) => n.as_f64().ok_or_else(|| format!("{}要是数字", where_))?,
        Value::String(s) if !s.trim().is_empty() => s.trim().parse::<f64>().map_err(|_| format!("{}要是有限数字", where_))?,
        _ => return Err(format!("{}要是数字", where_)),
    };
    if !v.is_finite() {
        return Err(format!("{}要是有限数字", where_));
    }
    if let Some(mn) = def.get("min").and_then(|x| x.as_f64()) {
        if v < mn {
            v = mn;
        }
    }
    if let Some(mx) = def.get("max").and_then(|x| x.as_f64()) {
        if v > mx {
            v = mx;
        }
    }
    // 同 JSON.stringify：整数不带小数点（12.0 → 12）
    if v.fract() == 0.0 && v.abs() < 9.0e15 {
        Ok(Value::from(v as i64))
    } else {
        serde_json::Number::from_f64(v).map(Value::Number).ok_or_else(|| format!("{}要是有限数字", where_))
    }
}

fn coerce_param(schema_name: &str, def: &Value, value: &Value) -> Result<Value, String> {
    let key = def.get("key").and_then(|v| v.as_str()).unwrap_or("");
    let label = def.get("label").and_then(|v| v.as_str()).unwrap_or(key);
    let where_ = format!("步骤「{}」的参数「{}」（{}）", schema_name, label, key);
    match def.get("type").and_then(|v| v.as_str()).unwrap_or("text") {
        "number" => coerce_number(def, value, &where_),
        "switch" => match value {
            Value::Bool(b) => Ok(Value::Bool(*b)),
            _ => Err(format!("{}要是 true/false", where_)),
        },
        "select" => {
            let opts: Vec<String> = def.get("options").and_then(|v| v.as_array()).map(|a| a.iter().map(|o| js_string(o.get("value").unwrap_or(&Value::Null))).collect()).unwrap_or_default();
            let sv = js_string(value);
            if !opts.iter().any(|o| o == &sv) {
                return Err(format!("{}只能是：{}", where_, opts.join("、")));
            }
            Ok(Value::String(sv))
        }
        _ => Ok(Value::String(js_string(value))),
    }
}

/// 同 recipe.ts validateStepParams：按 steps.json 的 schema 白名单 + 类型 + 范围钳制，只返回显式设置的合法参数；未知键/类型错抛中文错误。
pub fn validate_step_params(steps: &[Value], step_id: &str, raw: Option<&Value>) -> Result<Map<String, Value>, String> {
    let Some(schema) = steps.iter().find(|s| s.get("id").and_then(|v| v.as_str()) == Some(step_id)) else {
        return Err(format!("链路里有不认识的步骤：{}", step_id));
    };
    let schema_name = schema.get("name").and_then(|v| v.as_str()).unwrap_or(step_id);
    let mut out = Map::new();
    let obj = match raw {
        None | Some(Value::Null) => return Ok(out),
        Some(Value::Object(o)) => o,
        Some(_) => return Err(format!("步骤「{}」的参数要是对象", schema_name)),
    };
    let defs = schema.get("params").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    for (key, value) in obj {
        if LEGACY_LIFT_KEYS.contains(&key.as_str()) {
            continue;
        }
        let Some(def) = defs.iter().find(|d| d.get("key").and_then(|v| v.as_str()) == Some(key.as_str())) else {
            return Err(format!("步骤「{}」没有参数「{}」", schema_name, key));
        };
        out.insert(key.clone(), coerce_param(schema_name, def, value)?);
    }
    Ok(out)
}

/// 同 recipe.ts chainOf（只处理 use.steps 非空的情况）：未知步骤 → 缺必选 → karaoke/dereverb 模型前提 → 逐项 params/backend 校验。
/// 返回规范化后的 steps 数组（空 params 去掉）。
pub fn chain_of(steps_schema: &[Value], usev: &Value) -> Result<Vec<Value>, String> {
    let Some(steps) = usev.get("steps").and_then(|v| v.as_array()) else { return Ok(Vec::new()) };
    let bad: Vec<String> = steps.iter().map(|s| s.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string()).filter(|id| !KNOWN_STEPS.contains(&id.as_str())).collect();
    if !bad.is_empty() {
        return Err(format!("链路里有不认识的步骤：{}（可用的见 assets/steps.json）", bad.join("、")));
    }
    let has = |id: &str| steps.iter().any(|s| s.get("id").and_then(|v| v.as_str()) == Some(id));
    let truthy = |k: &str| usev.get(k).map(|v| !v.is_null() && v != &Value::Bool(false) && v.as_str().map(|s| !s.is_empty()).unwrap_or(true)).unwrap_or(false);
    for need in REQUIRED_STEPS {
        if !has(need) {
            return Err(format!("链路缺少必选步骤「{}」——后面的步骤要用它的结果", need));
        }
    }
    if has("karaoke") && !truthy("karaoke") {
        return Err("链路里有「拆主唱」，但配方没选拆主唱模型".to_string());
    }
    if has("dereverb") && !truthy("dereverb") {
        return Err("链路里有「去混响」，但配方没选去混响模型".to_string());
    }
    let mut out_steps: Vec<Value> = Vec::new();
    for s in steps {
        let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let params = validate_step_params(steps_schema, id, s.get("params"))?;
        let mut out = Map::new();
        out.insert("id".to_string(), Value::String(id.to_string()));
        if !params.is_empty() {
            out.insert("params".to_string(), Value::Object(params));
        }
        if let Some(backend_v) = s.get("backend") {
            let schema = steps_schema.iter().find(|x| x.get("id").and_then(|v| v.as_str()) == Some(id));
            if let Some(schema) = schema {
                let name = schema.get("name").and_then(|v| v.as_str()).unwrap_or(id);
                let ok = schema.get("backends").and_then(|v| v.as_array()).map(|a| a.iter().any(|b| b.as_str() == backend_v.as_str() && backend_v.is_string())).unwrap_or(false);
                if !ok {
                    return Err(format!("步骤「{}」不支持后端「{}」", name, js_string(backend_v)));
                }
            }
            out.insert("backend".to_string(), backend_v.clone());
        }
        out_steps.push(Value::Object(out));
    }
    Ok(out_steps)
}

/// 同 recipe.ts normalizeUse：`steps` 非空数组 → `{...use, steps: chainOf(use)}`；否则原样返回（浅拷贝）。
pub fn normalize_use(runtime_dir: &Path, usev: &Value) -> Result<Value, String> {
    let non_empty = usev.get("steps").and_then(|v| v.as_array()).map(|a| !a.is_empty()).unwrap_or(false);
    if !non_empty {
        return Ok(usev.clone());
    }
    let Some(steps_schema) = studio::load_step_schemas(runtime_dir) else {
        return Err("读不到插件步骤清单（steps.json）".to_string());
    };
    let steps = chain_of(&steps_schema, usev)?;
    let mut out = usev.as_object().cloned().unwrap_or_default();
    out.insert("steps".to_string(), Value::Array(steps));
    Ok(Value::Object(out))
}

/// 同 index.ts POST /recipe：校验 → normalizeUse(custom) → settings = normalize({...settings, recipe}) 落盘（.tmp → rename）→
/// 返回 `{ok:true, recipe: resolveRecipe(...), needs: studio.needs()}`；失败分别 400/500 + 中文 error。
pub fn handle_recipe_post(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let Some(id) = body.get("id").and_then(|v| v.as_str()) else {
        return (400, json!({"ok": false, "error": "要哪个配方？"}));
    };
    if !studio::valid_recipe_choice(body) {
        let msg = if id == "custom" { "自定义配方结构不对" } else { "没有这个配方" };
        return (400, json!({"ok": false, "error": msg}));
    }
    let Some(catalog) = studio::load_catalog(runtime_dir) else {
        return (500, json!({"ok": false, "error": "读不到插件模型清单（catalog.json）"}));
    };
    if id != "custom" {
        let exists = catalog.get("recipes").and_then(|v| v.as_array()).map(|a| a.iter().any(|r| r.get("id").and_then(|x| x.as_str()) == Some(id))).unwrap_or(false);
        if !exists {
            return (400, json!({"ok": false, "error": "没有这个配方"}));
        }
    }
    let mut choice = body.clone();
    if id == "custom" {
        if let Some(custom) = body.get("custom") {
            match normalize_use(runtime_dir, custom) {
                Ok(n) => {
                    if let Some(o) = choice.as_object_mut() {
                        o.insert("custom".to_string(), n);
                    }
                }
                Err(e) => {
                    let msg = if e.is_empty() { "自定义配方参数不对".to_string() } else { e };
                    return (400, json!({"ok": false, "error": msg}));
                }
            }
        }
    }
    let cur = studio::load_settings(data_dir, runtime_dir);
    let mut merged = cur.clone();
    match merged.as_object_mut() {
        Some(o) => {
            o.insert("recipe".to_string(), choice);
        }
        None => return (500, json!({"ok": false, "error": "settings 坏了"})),
    }
    let normed = studio::normalize_settings(&merged, runtime_dir);
    // 2026-12-23 Batch 46：统一走 settings_svc 的原子写（互斥+唯一 tmp+重试），不再与其它保存共用一个固定 tmp。
    if let Err(e) = crate::settings_svc::atomic_write_settings(data_dir, &normed) {
        return (500, json!({"ok": false, "error": e}));
    }
    match studio::recipe_and_needs(runtime_dir, data_dir) {
        Some((recipe, needs)) => (200, json!({"ok": true, "recipe": recipe, "needs": needs})),
        None => (500, json!({"ok": false, "error": "读不到插件模型清单（catalog.json）"})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(tag: &str) -> PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-recipe-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(d.join("runtime").join("plugin").join("assets")).unwrap();
        fs::create_dir_all(d.join("home")).unwrap();
        d
    }

    fn setup(runtime: &Path) {
        let steps = json!({"steps": [
            {"id": "load", "name": "读取", "desc": "", "group": "input", "params": [{"key": "maxSec", "label": "最长秒数", "type": "number", "min": 10, "max": 7200, "default": 0}]},
            {"id": "separate", "name": "分离", "desc": "", "backends": ["msst", "uvr6"], "params": []},
            {"id": "karaoke", "name": "拆主唱", "desc": "", "params": []},
            {"id": "dereverb", "name": "去混响", "desc": "", "params": []},
            {"id": "pitch", "name": "音高", "desc": "", "params": [
                {"key": "toleranceCents", "label": "容忍度", "type": "number", "min": 0, "max": 100, "default": 10},
                {"key": "strength", "label": "力度", "type": "number", "min": 0, "max": 1, "default": 0.5},
                {"key": "preserveVibrato", "label": "保留颤音", "type": "switch", "default": true},
                {"key": "mode", "label": "模式", "type": "select", "options": [{"value": "a", "label": "A"}, {"value": "b", "label": "B"}], "default": "a"},
                {"key": "note", "label": "备注", "type": "text", "default": ""}
            ]},
            {"id": "convert", "name": "换声", "desc": "", "params": [{"key": "step", "label": "步数", "type": "number", "min": 10, "max": 100, "default": 50}]},
            {"id": "mix", "name": "混音", "desc": "", "params": []},
            {"id": "lyrics", "name": "歌词", "desc": "", "params": []},
            {"id": "enhance", "name": "增强", "desc": "", "params": [{"key": "highpassHz", "label": "高通", "type": "number", "min": 20, "max": 400, "default": 80}]}
        ]});
        fs::write(runtime.join("plugin").join("assets").join("steps.json"), steps.to_string()).unwrap();
        let catalog = json!({
            "mirror": "",
            "steps": [],
            "models": [{"id": "kara-x", "name": "Kara X", "files": [{"name": "k.bin", "size": 3, "sources": []}]}],
            "recipes": [
                {"id": "recommended", "name": "推荐", "use": {"separate": "logic-roformer", "karaoke": "kara-becruily", "dereverb": "derev-anvuew", "lyrics": "whisper-large-v3", "pitch": true}},
                {"id": "fast", "name": "快速", "use": {"separate": "sep-deux", "karaoke": null, "dereverb": null, "lyrics": null, "pitch": true}}
            ]
        });
        fs::write(runtime.join("plugin").join("assets").join("catalog.json"), catalog.to_string()).unwrap();
    }

    fn read_settings(home: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(home.join("settings.json")).unwrap()).unwrap()
    }

    #[test]
    fn recipe_validation_and_builtin_switch() {
        let d = tmp("basic");
        let rt = d.join("runtime");
        let home = d.join("home");
        setup(&rt);
        // 初始没有 settings.json；load_settings 给默认（recommended），落盘后归一化
        assert_eq!(handle_recipe_post(&rt, &home, &json!({})), (400, json!({"ok": false, "error": "要哪个配方？"})));
        assert_eq!(handle_recipe_post(&rt, &home, &json!({"id": 123})).0, 400);
        assert_eq!(handle_recipe_post(&rt, &home, &json!({"id": "nope"})), (400, json!({"ok": false, "error": "没有这个配方"})));
        assert_eq!(handle_recipe_post(&rt, &home, &json!({"id": "custom"})), (400, json!({"ok": false, "error": "自定义配方结构不对"})));
        assert_eq!(handle_recipe_post(&rt, &home, &json!({"id": "recommended", "custom": 5})).0, 200); // validRecipeChoice 对内置配方不看 custom；normalize 后只保留 id
    }

    #[test]
    fn recipe_builtin_and_custom_steps() {
        let d = tmp("steps");
        let rt = d.join("runtime");
        let home = d.join("home");
        setup(&rt);
        // 切内置 fast
        let (st, j) = handle_recipe_post(&rt, &home, &json!({"id": "fast", "extra": "ignored"}));
        assert_eq!(st, 200, "{}", j);
        assert_eq!(j["ok"], true);
        assert_eq!(j["recipe"]["id"], "fast");
        assert_eq!(j["recipe"]["name"], "快速");
        assert_eq!(j["recipe"]["use"]["separate"], "sep-deux");
        assert!(j["needs"].is_array());
        assert_eq!(read_settings(&home)["recipe"], json!({"id": "fast"}));
        // 未知内置（validRecipeChoice 通过但 catalog 没有）
        fs::write(rt.join("plugin").join("assets").join("catalog.json"), {
            let c = json!({"mirror": "", "steps": [], "models": [], "recipes": [{"id": "recommended", "name": "推荐", "use": {"separate": "logic-roformer", "lyrics": null, "pitch": true}}]});
            c.to_string()
        }).unwrap();
        assert_eq!(handle_recipe_post(&rt, &home, &json!({"id": "light"})), (400, json!({"ok": false, "error": "没有这个配方"})));
        assert_eq!(read_settings(&home)["recipe"], json!({"id": "fast"})); // 失败的请求不改盘
        // 自定义：没有 steps → 原样保留
        let custom = json!({"separate": "sep-deux", "karaoke": null, "dereverb": null, "lyrics": null, "pitch": true});
        let (st, j) = handle_recipe_post(&rt, &home, &json!({"id": "custom", "custom": custom}));
        assert_eq!(st, 200, "{}", j);
        assert_eq!(j["recipe"]["id"], "custom");
        assert_eq!(j["recipe"]["name"], "自定义");
        assert_eq!(j["recipe"]["use"], custom);
        assert_eq!(read_settings(&home)["recipe"], json!({"id": "custom", "custom": custom}));
        // 自定义：带 steps → 校验 + clamp + 去空 params + 保留 backend
        let custom2 = json!({
            "separate": "sep-deux", "karaoke": "kara-x", "dereverb": null, "lyrics": null, "pitch": true,
            "steps": [
                {"id": "load", "params": {"maxSec": "3600"}},
                {"id": "separate", "backend": "msst"},
                {"id": "karaoke"},
                {"id": "pitch", "params": {"toleranceCents": 150, "strength": 0.25, "preserveVibrato": false, "mode": "b", "note": 7, "separator": "ignored"}},
                {"id": "convert", "params": {"step": 60.0}},
                {"id": "mix", "params": {}},
                {"id": "enhance", "params": {"highpassHz": 5}}
            ]
        });
        let (st, j) = handle_recipe_post(&rt, &home, &json!({"id": "custom", "custom": custom2}));
        assert_eq!(st, 200, "{}", j);
        let steps = j["recipe"]["use"]["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 7);
        assert_eq!(steps[0]["params"]["maxSec"], json!(3600));
        assert_eq!(steps[1]["backend"], json!("msst"));
        assert!(steps[2].get("params").is_none());
        assert_eq!(steps[3]["params"]["toleranceCents"], json!(100)); // clamp 到 max
        assert_eq!(steps[3]["params"]["strength"], json!(0.25));
        assert_eq!(steps[3]["params"]["preserveVibrato"], json!(false));
        assert_eq!(steps[3]["params"]["mode"], json!("b"));
        assert_eq!(steps[3]["params"]["note"], json!("7")); // text → String(value)
        assert!(steps[3]["params"].get("separator").is_none()); // LEGACY_LIFT_KEYS 忽略
        assert_eq!(steps[4]["params"]["step"], json!(60));
        assert!(steps[5].get("params").is_none()); // 空 params 去掉
        assert_eq!(steps[6]["params"]["highpassHz"], json!(20)); // clamp 到 min
        let saved = read_settings(&home);
        assert_eq!(saved["recipe"]["id"], "custom");
        assert_eq!(saved["recipe"]["custom"]["steps"].as_array().unwrap().len(), 7);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn recipe_custom_step_errors() {
        let d = tmp("errs");
        let rt = d.join("runtime");
        let home = d.join("home");
        setup(&rt);
        let base = json!([{"id": "load"}, {"id": "separate"}, {"id": "pitch"}, {"id": "convert"}, {"id": "mix"}]);
        let call = |steps: Value, karaoke: Value, dereverb: Value| -> (u16, String) {
            let custom = json!({"separate": "sep-deux", "karaoke": karaoke, "dereverb": dereverb, "pitch": true, "steps": steps});
            let (st, j) = handle_recipe_post(&rt, &home, &json!({"id": "custom", "custom": custom}));
            (st, j["error"].as_str().unwrap_or("").to_string())
        };
        // 未知步骤
        let mut s = base.clone(); s.as_array_mut().unwrap().push(json!({"id": "warp"}));
        let (st, e) = call(s, Value::Null, Value::Null);
        assert_eq!(st, 400);
        assert_eq!(e, "链路里有不认识的步骤：warp（可用的见 assets/steps.json）");
        // 缺必选步骤（按 load,separate,pitch,convert,mix 顺序报第一个缺的）
        let s = json!([{"id": "load"}, {"id": "separate"}, {"id": "convert"}, {"id": "mix"}]);
        let (st, e) = call(s, Value::Null, Value::Null);
        assert_eq!(st, 400);
        assert_eq!(e, "链路缺少必选步骤「pitch」——后面的步骤要用它的结果");
        let s = json!([{"id": "separate"}, {"id": "pitch"}, {"id": "convert"}, {"id": "mix"}]);
        assert_eq!(call(s, Value::Null, Value::Null).1, "链路缺少必选步骤「load」——后面的步骤要用它的结果");
        // karaoke / dereverb 前提
        let mut s = base.clone(); s.as_array_mut().unwrap().insert(2, json!({"id": "karaoke"}));
        let (st, e) = call(s.clone(), Value::Null, Value::Null);
        assert_eq!((st, e.as_str()), (400, "链路里有「拆主唱」，但配方没选拆主唱模型"));
        assert!(!home.join("settings.json").exists()); // 到这里的失败都还没写过盘
        assert_eq!(call(s, json!("kara-x"), Value::Null).0, 200);
        let s = json!([{"id": "load"}, {"id": "separate"}, {"id": "dereverb"}, {"id": "pitch"}, {"id": "convert"}, {"id": "mix"}]);
        assert_eq!(call(s.clone(), Value::Null, Value::Null).1, "链路里有「去混响」，但配方没选去混响模型");
        assert_eq!(call(s, Value::Null, json!("derev-anvuew")).0, 200);
        let snapshot = fs::read_to_string(home.join("settings.json")).unwrap();
        // 参数：未知键 / 类型错 / 范围字符串 / select / switch / 参数非对象
        let with_pitch = |params: Value| -> (u16, String) {
            let steps = json!([{"id": "load"}, {"id": "separate"}, {"id": "pitch", "params": params}, {"id": "convert"}, {"id": "mix"}]);
            call(steps, Value::Null, Value::Null)
        };
        assert_eq!(with_pitch(json!({"junk": 1})).1, "步骤「音高」没有参数「junk」");
        assert_eq!(with_pitch(json!({"toleranceCents": "abc"})).1, "步骤「音高」的参数「容忍度」（toleranceCents）要是有限数字");
        assert_eq!(with_pitch(json!({"toleranceCents": "  "})).1, "步骤「音高」的参数「容忍度」（toleranceCents）要是数字");
        assert_eq!(with_pitch(json!({"toleranceCents": true})).1, "步骤「音高」的参数「容忍度」（toleranceCents）要是数字");
        assert_eq!(with_pitch(json!({"toleranceCents": null})).1, "步骤「音高」的参数「容忍度」（toleranceCents）要是数字");
        assert_eq!(with_pitch(json!({"toleranceCents": "Infinity"})).1, "步骤「音高」的参数「容忍度」（toleranceCents）要是有限数字");
        assert_eq!(with_pitch(json!({"preserveVibrato": "yes"})).1, "步骤「音高」的参数「保留颤音」（preserveVibrato）要是 true/false");
        assert_eq!(with_pitch(json!({"mode": "z"})).1, "步骤「音高」的参数「模式」（mode）只能是：a、b");
        assert_eq!(with_pitch(json!([])).1, "步骤「音高」的参数要是对象");
        assert_eq!(with_pitch(json!("x")).1, "步骤「音高」的参数要是对象");
        // backend 不在 schema.backends
        let steps = json!([{"id": "load"}, {"id": "separate", "backend": "magic"}, {"id": "pitch"}, {"id": "convert"}, {"id": "mix"}]);
        let (st, e) = call(steps, Value::Null, Value::Null);
        assert_eq!((st, e.as_str()), (400, "步骤「分离」不支持后端「magic」"));
        // 这些失败都没改盘（仍是上次成功调用的内容）
        assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), snapshot);
        let _ = fs::remove_dir_all(&d);
    }
}
