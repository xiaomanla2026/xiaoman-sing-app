//! 2026-12-22 Phase 3 · Batch 7g：声音列表相关路由切到 Rust（voice-sync / voice-check / voice-import / voice-use / voice-remove / voice-rename / svc-model）。
//! 对照 voices.ts + index.ts 对应路由；沿用 training_svc 里已迁的 import_voice / to_bridge_exp。

#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::studio;
use crate::training_svc::{import_voice, to_bridge_exp};

fn voices_root(data_dir: &Path) -> PathBuf {
    data_dir.join("voices")
}

/// 同 voices.ts voicePath：id 形如 ^[\w.-]{1,60}$，非 . / ..，非保留名 train（大小写不敏感）。
fn voice_path(root: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || id.chars().count() > 60 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-') {
        return None;
    }
    if id == "." || id == ".." || id.eq_ignore_ascii_case("train") {
        return None;
    }
    Some(root.join(id))
}

fn is_voice_dir(p: &Path) -> bool {
    p.join("voice.json").is_file() && p.join("model.pth").is_file()
}

fn voices(data_dir: &Path) -> Vec<Value> {
    studio::voices_list(&studio::norm_path(data_dir))
}

fn save_settings(runtime_dir: &Path, data_dir: &Path, settings: &Value) -> Result<Value, String> {
    let normed = studio::normalize_settings(settings, runtime_dir);
    let text = serde_json::to_string_pretty(&normed).map_err(|e| e.to_string())?;
    fs::write(data_dir.join("settings.json"), text).map_err(|e| e.to_string())?;
    Ok(normed)
}

fn base_port(base: &str) -> Option<u16> {
    let rest = base.trim().trim_start_matches("http://");
    let hostport = rest.split('/').next()?;
    hostport.rsplit(':').next()?.parse::<u16>().ok()
}

fn http_call(base: &str, method: &str, path: &str, token: &str, body: Option<&str>, timeout: Duration) -> Result<(u16, String), String> {
    let port = base_port(base).ok_or_else(|| format!("bad base {}", base))?;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, timeout.min(Duration::from_secs(3))).map_err(|e| e.to_string())?;
    let _ = s.set_read_timeout(Some(timeout));
    let _ = s.set_write_timeout(Some(timeout));
    let b = body.unwrap_or("");
    let mut head = format!("{} {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nContent-Length: {}\r\n", method, path, port, b.len());
    if !token.is_empty() { head.push_str(&format!("x-svc-token: {}\r\n", token)); }
    if body.is_some() { head.push_str("content-type: application/json\r\n"); }
    head.push_str("\r\n");
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(b.as_bytes())).and_then(|_| s.flush()).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") else { return Err("bad response".to_string()); };
    let hs = String::from_utf8_lossy(&buf[..pos]).to_string();
    let status = hs.split_whitespace().nth(1).and_then(|x| x.parse::<u16>().ok()).ok_or_else(|| "bad status".to_string())?;
    Ok((status, String::from_utf8_lossy(&buf[pos + 4..]).to_string()))
}

fn bridge_base_and_token(runtime_dir: &Path, data_dir: &Path, settings: &Value) -> (String, String) {
    let _ = runtime_dir;
    let base = studio::resolved_svc_url(settings, &studio::norm_path(data_dir));
    let token = crate::bridge::read_bridge_token(data_dir);
    (base, token)
}

/// 同 inspectCkpt：跑 <dataDir>/engine/venv/Scripts/python.exe -u <runtime>/plugin/assets/inspect_ckpt.py <file>，取 stdout 最后一行 JSON 的 kind，否则 unknown；90 秒超时。
fn inspect_ckpt(runtime_dir: &Path, data_dir: &Path, file: &str) -> String {
    let py = studio::norm_path(&crate::setup_base::setup_python(&data_dir.join("engine")));
    let script = studio::norm_path(&runtime_dir.join("plugin").join("assets").join("inspect_ckpt.py"));
    if !Path::new(&py).exists() || !Path::new(&script).exists() {
        return "unknown".to_string();
    }
    let mut c = Command::new(&py);
    c.args(["-u", &script, file]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = c.spawn() else { return "unknown".to_string() };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() >= Duration::from_secs(90) {
                    let _ = child.kill();
                    return "unknown".to_string();
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(_) => return "unknown".to_string(),
        }
    }
    let mut out = String::new();
    if let Some(mut o) = child.stdout.take() {
        let mut b = Vec::new();
        let _ = o.read_to_end(&mut b);
        out = String::from_utf8_lossy(&b).to_string();
    }
    let last = out.trim().split('\n').last().unwrap_or("{}").trim_end_matches('\r');
    serde_json::from_str::<Value>(last).ok().and_then(|v| v.get("kind").and_then(|k| k.as_str()).map(|s| s.to_string())).unwrap_or_else(|| "unknown".to_string())
}

fn str_field(body: &Value, k: &str) -> Option<String> {
    match body.get(k) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

/// POST /voice-check → (status, json)
pub fn voice_check(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let path = match body.get("path") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => String::new(),
    };
    if path.is_empty() {
        return (400, json!({"ok": false, "error": "模型文件在哪？"}));
    }
    let kind = inspect_ckpt(runtime_dir, data_dir, &path);
    (200, json!({"ok": true, "kind": kind}))
}

/// POST /voice-sync → (200, {ok: bool})（同 Studio.syncBridgeVoice）
pub fn voice_sync(runtime_dir: &Path, data_dir: &Path) -> (u16, Value) {
    let ok = (|| -> Result<bool, String> {
        let bridge = data_dir.join("bridge");
        if !bridge.join("port").exists() && !bridge.join("server.mjs").exists() {
            return Ok(false);
        }
        let settings = studio::load_settings(data_dir, runtime_dir);
        let (base, _token) = bridge_base_and_token(runtime_dir, data_dir, &settings);
        let Ok((st, b)) = http_call(&base, "GET", "/health", "", None, Duration::from_millis(1500)) else { return Ok(false) };
        if st != 200 { return Ok(false); }
        let h: Value = serde_json::from_str(&b).unwrap_or(json!({}));
        let ckpt = h.get("ckpt").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if ckpt.is_empty() { return Ok(false); }
        let name = Path::new(&ckpt).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let list = voices(data_dir);
        if list.iter().any(|v| v.get("name").and_then(|x| x.as_str()) == Some(name.as_str())) {
            return Ok(true);
        }
        if let Ok(sz) = fs::metadata(&ckpt).map(|m| m.len()) {
            if list.iter().any(|v| v.get("model").and_then(|x| x.as_str()).and_then(|m| fs::metadata(m).ok()).map(|m| m.len() == sz).unwrap_or(false)) {
                return Ok(true);
            }
        }
        import_voice(data_dir, Path::new(&ckpt), &name)?;
        Ok(true)
    })().unwrap_or(false);
    (200, json!({"ok": ok}))
}

/// POST /voice-import：{path,name?} → 导入到 voices/<id>、切桥（toBridgeExp + syncSvcModel）、inspectCkpt → {ok:true,id,kind}
pub fn voice_import(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let path = match body.get("path") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => String::new(),
    };
    if path.is_empty() {
        return (400, json!({"ok": false, "error": "模型文件在哪？"}));
    }
    let p = Path::new(&path);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let name = str_field(body, "name").filter(|s| !s.is_empty()).unwrap_or(stem);
    let id = match import_voice(data_dir, p, &name) {
        Ok(id) => id,
        Err(e) => return (500, json!({"ok": false, "error": e})),
    };
    let mut settings = studio::load_settings(data_dir, runtime_dir);
    let v = voices(data_dir).into_iter().find(|v| v.get("id").and_then(|x| x.as_str()) == Some(id.as_str()));
    let mut ckpt = settings.pointer("/paths/svcCkpt").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if let Some(model) = v.as_ref().and_then(|v| v.get("model").and_then(|m| m.as_str())).filter(|m| !m.is_empty()) {
        if let Ok(safe) = to_bridge_exp(data_dir, Path::new(model), &id) {
            ckpt = safe;
        }
    }
    if let Some(o) = settings.as_object_mut() {
        o.insert("voice".into(), json!(id));
        let mut paths = o.get("paths").cloned().unwrap_or_else(|| json!({}));
        if let Some(po) = paths.as_object_mut() { po.insert("svcCkpt".into(), json!(ckpt)); }
        o.insert("paths".into(), paths);
    }
    let normed = match save_settings(runtime_dir, data_dir, &settings) {
        Ok(v) => v,
        Err(e) => return (500, json!({"ok": false, "error": e})),
    };
    if !ckpt.is_empty() {
        let (base, token) = bridge_base_and_token(runtime_dir, data_dir, &normed);
        crate::bridge::sync_svc_model(&base, &token, &ckpt);
    }
    let kind = inspect_ckpt(runtime_dir, data_dir, &path);
    (200, json!({"ok": true, "id": id, "kind": kind}))
}

/// POST /voice-use：{id?} → voice=id 或 null、svcCkpt= 对应 toBridgeExp（无 id 则空）→ save + syncSvcModel → {ok:true,ckpt}
pub fn voice_use(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let id_val = match body.get("id") {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::String(_)) | Some(Value::Null) | None => None,
        Some(v) => Some(v.to_string()),
    };
    let mut settings = studio::load_settings(data_dir, runtime_dir);
    let mut ckpt = if id_val.is_some() { settings.pointer("/paths/svcCkpt").and_then(|v| v.as_str()).unwrap_or("").to_string() } else { String::new() };
    if let Some(id) = &id_val {
        if let Some(model) = voices(data_dir).into_iter().find(|v| v.get("id").and_then(|x| x.as_str()) == Some(id.as_str())).and_then(|v| v.get("model").and_then(|m| m.as_str()).map(|s| s.to_string())) {
            match to_bridge_exp(data_dir, Path::new(&model), id) {
                Ok(s) => ckpt = s,
                Err(e) => return (500, json!({"ok": false, "error": e})),
            }
        }
    }
    if let Some(o) = settings.as_object_mut() {
        o.insert("voice".into(), match &id_val { Some(id) => json!(id), None => Value::Null });
        let mut paths = o.get("paths").cloned().unwrap_or_else(|| json!({}));
        if let Some(po) = paths.as_object_mut() { po.insert("svcCkpt".into(), json!(ckpt)); }
        o.insert("paths".into(), paths);
    }
    let normed = match save_settings(runtime_dir, data_dir, &settings) {
        Ok(v) => v,
        Err(e) => return (500, json!({"ok": false, "error": e})),
    };
    if !ckpt.is_empty() {
        let (base, token) = bridge_base_and_token(runtime_dir, data_dir, &normed);
        crate::bridge::sync_svc_model(&base, &token, &ckpt);
    }
    (200, json!({"ok": true, "ckpt": ckpt}))
}

/// POST /voice-remove：{id?} → 只删带 voice.json+model.pth 的真正音色目录；若是当前选中则清空 voice/svcCkpt。
pub fn voice_remove(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let id_opt = match body.get("id") {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    };
    let root = voices_root(data_dir);
    if let Some(id) = &id_opt {
        let Some(p) = voice_path(&root, id) else {
            return (400, json!({"ok": false, "error": "声音 id 不合法"}));
        };
        if !is_voice_dir(&p) {
            return (400, json!({"ok": false, "error": "这个目录不是音色"}));
        }
        if let Err(e) = fs::remove_dir_all(&p) {
            return (400, json!({"ok": false, "error": e.to_string()}));
        }
    }
    let settings = studio::load_settings(data_dir, runtime_dir);
    let cur = settings.get("voice").and_then(|v| v.as_str());
    if let (Some(id), Some(cur)) = (&id_opt, cur) {
        if cur == id {
            let mut updated = settings.clone();
            if let Some(o) = updated.as_object_mut() {
                o.insert("voice".into(), Value::Null);
                let mut paths = o.get("paths").cloned().unwrap_or_else(|| json!({}));
                if let Some(po) = paths.as_object_mut() { po.insert("svcCkpt".into(), json!("")); }
                o.insert("paths".into(), paths);
            }
            if let Err(e) = save_settings(runtime_dir, data_dir, &updated) {
                return (400, json!({"ok": false, "error": e}));
            }
        }
    }
    (200, json!({"ok": true}))
}

/// POST /voice-rename：{id?,name?} → 改 voice.json 的 name（截前 40 字）
pub fn voice_rename(data_dir: &Path, body: &Value) -> (u16, Value) {
    let id = str_field(body, "id").unwrap_or_default();
    let name = str_field(body, "name").unwrap_or_default();
    if id.is_empty() || name.is_empty() {
        return (200, json!({"ok": true}));
    }
    let root = voices_root(data_dir);
    let Some(p) = voice_path(&root, &id) else {
        return (500, json!({"ok": false, "error": "声音 id 不合法"}));
    };
    let meta_file = p.join("voice.json");
    let Ok(raw) = fs::read_to_string(&meta_file) else {
        return (500, json!({"ok": false, "error": "voice.json 读不到"}));
    };
    let mut meta: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).unwrap_or_else(|_| json!({}));
    if let Some(o) = meta.as_object_mut() {
        o.insert("name".into(), json!(name.chars().take(40).collect::<String>()));
    }
    let text = serde_json::to_string_pretty(&meta).unwrap_or_else(|_| "{}".to_string());
    if let Err(e) = fs::write(&meta_file, text) {
        return (500, json!({"ok": false, "error": e.to_string()}));
    }
    (200, json!({"ok": true}))
}

/// POST /svc-model：{path} → 尝试认领/导入进声音列表 → toBridgeExp → 改 settings(voice/svcCkpt) → ensureBridge → POST /reload 返回其 JSON（同 TS：HTTP 始终 200，ok 反映 reload 结果）
pub fn svc_model(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let ckpt = str_field(body, "path").map(|s| s.trim().to_string()).unwrap_or_default();
    if ckpt.is_empty() {
        return (400, json!({"ok": false, "error": "要填一个 .pt 文件的绝对路径"}));
    }
    let settings0 = studio::load_settings(data_dir, runtime_dir);
    let mut matched: Option<String> = settings0.get("voice").and_then(|v| v.as_str()).map(|s| s.to_string());
    let list = voices(data_dir);
    if let Ok(md) = fs::metadata(&ckpt) {
        let size = md.len();
        let canon = fs::canonicalize(&ckpt).ok();
        let hit = list.iter().find(|v| {
            let Some(m) = v.get("model").and_then(|x| x.as_str()) else { return false };
            match fs::metadata(m) {
                Ok(mm) if mm.len() == size => match (&canon, fs::canonicalize(m).ok()) {
                    (Some(a), Some(b)) => *a == b,
                    _ => false,
                },
                _ => false,
            }
        });
        if let Some(h) = hit {
            if let Some(id) = h.get("id").and_then(|x| x.as_str()) { matched = Some(id.to_string()); }
        } else {
            let base_name = Path::new(&ckpt).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| ckpt.clone());
            if let Ok(vid) = import_voice(data_dir, Path::new(&ckpt), &base_name) {
                if !vid.is_empty() { matched = Some(vid); }
            }
        }
    }
    let stem = Path::new(&ckpt).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let safe_ckpt = to_bridge_exp(data_dir, Path::new(&ckpt), &stem).unwrap_or_else(|_| ckpt.clone());
    let mut settings = settings0;
    if let Some(o) = settings.as_object_mut() {
        o.insert("voice".into(), match &matched { Some(id) => json!(id), None => Value::Null });
        let mut paths = o.get("paths").cloned().unwrap_or_else(|| json!({}));
        if let Some(po) = paths.as_object_mut() { po.insert("svcCkpt".into(), json!(safe_ckpt)); }
        o.insert("paths".into(), paths);
    }
    let normed = match save_settings(runtime_dir, data_dir, &settings) {
        Ok(v) => v,
        Err(e) => return (200, json!({"ok": false, "error": e})),
    };
    let _ = crate::bridge::ensure_bridge(runtime_dir, data_dir, &normed);
    let (base, token) = bridge_base_and_token(runtime_dir, data_dir, &normed);
    match http_call(&base, "POST", "/reload", &token, Some(&json!({"ckpt": safe_ckpt}).to_string()), Duration::from_secs(20)) {
        Ok((status, b)) => {
            let j: Value = serde_json::from_str(&b).unwrap_or(json!({}));
            let mut out = serde_json::Map::new();
            out.insert("ok".into(), json!((200..300).contains(&status)));
            if let Some(o) = j.as_object() {
                for (k, v) in o { out.insert(k.clone(), v.clone()); }
            }
            (200, Value::Object(out))
        }
        Err(e) => (200, json!({"ok": false, "error": format!("桥没连上（{} → {}）。先把桥起来（见 INSTALL 第 3 节），再点一次「换上」", base, e)})),
    }
}
