//! 2026-12-24：接入审核与调用记录（dataDir/access.json）。
//!
//! 背景：17890 是本机回环服务，以前所有会「让软件干活」的入口（主要是 POST /learn）没有接入审查——
//! 任何本机程序、任何插件发个请求就能让软件开始学歌。这里补上：
//!  - 每个接入方（桌面界面 / QQ 点歌 / AstrBot / Coopanion / DSH 插件）有一个接入 id、随机 token、状态（approved / pending / blocked）；
//!  - /learn 必须带 `x-xiaoman-client` + `x-xiaoman-token` 头；token 对得上且状态 approved 才放行；
//!  - 被拒的尝试也留痕（原因：未带凭据 / 未知接入 / 密钥不对 / 待批准 / 已停用），页面上能看见；
//!  - 放行的任务记 jobId / 歌曲 / 来源（via + 群名 QQ 号等 origin）。
//!
//! 边界说明：access.json 就在本机数据目录里，同用户的本机程序能读到它——它管的是「各个接入插件有没有被批准」，
//! 不防同机恶意程序（同机能读文件本来就能做更多）。页面上的「允许/停用」是真实生效的服务端闸门。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

static LOCK: Mutex<()> = Mutex::new(());

const FILE: &str = "access.json";
const LOG_MAX: usize = 300;
pub const HEADER_CLIENT: &str = "x-xiaoman-client";
pub const HEADER_TOKEN: &str = "x-xiaoman-token";

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// 只用标准库的轻量随机串（本机防误用够用；不是密码学级随机数）。
fn new_token(seed: &str, n: u64) -> String {
    let mut x = (now_ms() as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (std::process::id() as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ n.wrapping_mul(0x94D0_49BB_1331_11EB)
        ^ (seed.as_ptr() as u64);
    let mut out = String::new();
    for _ in 0..4 {
        x ^= x >> 30;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        out.push_str(&format!("{:016x}", x));
    }
    out
}

fn default_clients() -> Value {
    let t = now_ms();
    json!([
        {"id":"desktop","name":"小满的歌 · 桌面界面","via":"desktop","token":new_token("desktop",1),"status":"approved","note":"本机窗口自己的操作，始终允许","createdAt":t,"approvedAt":t,"lastSeenAt":0},
        {"id":"qq","name":"QQ 点歌","via":"qq","token":new_token("qq",2),"status":"pending","note":"DSH 的 QQ 点歌插件转发过来的任务","createdAt":t,"approvedAt":0,"lastSeenAt":0},
        {"id":"astrbot","name":"AstrBot 插件","via":"astrbot","token":new_token("astrbot",3),"status":"pending","note":"AstrBot 的点歌插件（本机 HTTP）","createdAt":t,"approvedAt":0,"lastSeenAt":0},
        {"id":"coopanion","name":"Coopanion 扩展","via":"coopanion","token":new_token("coopanion",4),"status":"approved","note":"本机软件里的唱歌扩展，始终允许","createdAt":t,"approvedAt":t,"lastSeenAt":0},
        {"id":"dsh","name":"DSH「小满的歌」插件","via":"dsh","token":new_token("dsh",5),"status":"approved","note":"本机 DSH 界面里的操作，始终允许","createdAt":t,"approvedAt":t,"lastSeenAt":0}
    ])
}

/// 2027-01-01：本机接入默认放行——桌面界面 / DSH 界面 / Coopanion 本机软件都是本人操作，不需要接入审核；
/// 只有会被人从远程（QQ 群、AstrBot 等）触发的接入才要「允许」（qq / astrbot）。
pub fn is_local_client(id: &str) -> bool {
    matches!(id, "desktop" | "dsh" | "coopanion")
}

/// 旧 access.json 迁移：本机接入如果还是 pending/blocked（以前默认待批准），直接置为 approved 并落盘。
fn ensure_local_approved(data_dir: &Path, v: &mut Value) {
    let mut changed = false;
    if let Some(arr) = v["clients"].as_array_mut() {
        for c in arr.iter_mut() {
            let id = c["id"].as_str().unwrap_or("").to_string();
            if is_local_client(&id) && c["status"].as_str() != Some("approved") {
                c["status"] = json!("approved");
                if c["approvedAt"].as_i64().unwrap_or(0) == 0 {
                    c["approvedAt"] = json!(now_ms());
                }
                changed = true;
            }
        }
    }
    if changed {
        let _ = save(data_dir, v);
    }
}

fn path_of(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE)
}

/// 读 access.json；不存在或坏了就按默认种子重建并落盘。
fn load_or_init(data_dir: &Path) -> Value {
    if let Ok(s) = fs::read_to_string(path_of(data_dir)) {
        if let Ok(mut v) = serde_json::from_str::<Value>(&s) {
            if v.get("clients").map(|c| c.is_array()).unwrap_or(false) {
                ensure_local_approved(data_dir, &mut v);
                return v;
            }
        }
    }
    let v = json!({"schema": 1, "clients": default_clients(), "log": []});
    save(data_dir, &v);
    v
}

fn save(data_dir: &Path, v: &Value) -> bool {
    let _ = fs::create_dir_all(data_dir);
    let p = path_of(data_dir);
    let tmp = p.with_extension("json.tmp");
    let text = match serde_json::to_string_pretty(v) {
        Ok(t) => t,
        Err(_) => return false,
    };
    if fs::write(&tmp, text).is_err() {
        return false;
    }
    fs::rename(&tmp, &p).is_ok()
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// 给页面看的接入列表（不含 token）。
pub fn public_clients(data_dir: &Path) -> Value {
    let _g = lock();
    let v = load_or_init(data_dir);
    let arr: Vec<Value> = v["clients"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|c| {
            json!({
                "id": c["id"], "name": c["name"], "via": c["via"], "status": c["status"], "note": c["note"],
                "createdAt": c["createdAt"], "approvedAt": c["approvedAt"], "lastSeenAt": c["lastSeenAt"]
            })
        })
        .collect();
    json!({"ok": true, "clients": arr})
}

/// 桌面界面自己的凭据（只由同源页面读取）。
pub fn ui_credential(data_dir: &Path) -> Value {
    let _g = lock();
    let v = load_or_init(data_dir);
    let c = v["clients"]
        .as_array()
        .and_then(|a| a.iter().find(|c| c["id"] == "desktop"))
        .cloned()
        .unwrap_or(Value::Null);
    json!({"ok": true, "clientId": "desktop", "token": c["token"].as_str().unwrap_or("")})
}

/// 允许 / 停用 / 退回待批准。
pub fn set_status(data_dir: &Path, id: &str, status: &str) -> Value {
    if !matches!(status, "approved" | "blocked" | "pending") {
        return json!({"ok": false, "error": "状态只能是 approved / blocked / pending"});
    }
    if is_local_client(id) && status != "approved" {
        return json!({"ok": false, "error": "本机接入默认放行，不能停用或退回待批准"});
    }
    let _g = lock();
    let mut v = load_or_init(data_dir);
    let mut found = false;
    if let Some(arr) = v["clients"].as_array_mut() {
        for c in arr.iter_mut() {
            if c["id"] == id {
                c["status"] = json!(status);
                if status == "approved" {
                    c["approvedAt"] = json!(now_ms());
                }
                found = true;
            }
        }
    }
    if !found {
        return json!({"ok": false, "error": "没有这个接入"});
    }
    save(data_dir, &v);
    json!({"ok": true})
}

fn header_get<'a>(headers: &'a [(String, String)], name: &str) -> &'a str {
    headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim()).unwrap_or("")
}

fn brief_title(b: &Value, origin: Option<&Value>) -> String {
    let s = b.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if !s.is_empty() {
        return s.chars().take(80).collect();
    }
    if let Some(f) = b.get("file").and_then(|v| v.as_str()) {
        let base = f.rsplit(['/', '\\']).next().unwrap_or(f);
        if !base.is_empty() {
            return base.chars().take(80).collect();
        }
    }
    if let Some(o) = origin {
        if let Some(g) = o.get("groupName").and_then(|v| v.as_str()) {
            if !g.is_empty() {
                return format!("（{} 的任务）", g);
            }
        }
    }
    String::new()
}

fn source_of(b: &Value) -> &'static str {
    let has = |k: &str| b.get(k).and_then(|v| v.as_str()).map(|s| !s.trim().is_empty()).unwrap_or(false);
    if has("file") {
        "local"
    } else if has("ytId") {
        "youtube"
    } else if has("bvid") {
        "bilibili"
    } else {
        ""
    }
}

fn push_log(data_dir: &Path, entry: Value) {
    let _g = lock();
    let mut v = load_or_init(data_dir);
    let mut log = v["log"].as_array().cloned().unwrap_or_default();
    log.insert(0, entry);
    log.truncate(LOG_MAX);
    if let Some(m) = v.as_object_mut() {
        m.insert("log".into(), Value::Array(log));
    }
    save(data_dir, &v);
}

/// 校验一次学歌请求的接入凭据。
/// 通过：更新 lastSeenAt、返回该接入的登记信息（调用方再用 finalize_origin 整理来源并落任务 + 记 allowed）。
/// 拒绝：自己把这次尝试写进记录，返回给调用方的 403 JSON。
pub fn authorize_learn(data_dir: &Path, headers: &[(String, String)], body: &Value) -> Result<Value, Value> {
    let cid = header_get(headers, HEADER_CLIENT).to_string();
    let tok = header_get(headers, HEADER_TOKEN).to_string();
    let origin_body = body.get("origin").filter(|v| v.is_object()).cloned();
    let self_via = origin_body.as_ref().and_then(|o| o.get("via")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let title = brief_title(body, origin_body.as_ref());
    let source = source_of(body);

    let mut guard = lock();
    let mut v = load_or_init(data_dir);
    let clients = v["clients"].as_array().cloned().unwrap_or_default();
    let found = if cid.is_empty() { None } else { clients.iter().find(|c| c["id"].as_str() == Some(cid.as_str())).cloned() };

    let mut deny = |reason: &str, code: &str, msg: String, name: String, via: String, log_cid: String| -> Value {
        let entry = json!({
            "ts": now_ms(), "outcome": "denied", "reason": reason,
            "clientId": log_cid, "name": name, "via": via,
            "title": title, "source": source, "origin": origin_body, "jobId": ""
        });
        // push_log 会再拿锁，这里先手动写，避免死锁
        let mut lg = v["log"].as_array().cloned().unwrap_or_default();
        lg.insert(0, entry);
        lg.truncate(LOG_MAX);
        if let Some(m) = v.as_object_mut() {
            m.insert("log".into(), Value::Array(lg));
        }
        save(data_dir, &v);
        let _ = &mut guard;
        json!({"ok": false, "code": code, "error": msg, "clientId": cid, "denied": true})
    };

    let Some(mut c) = found else {
        let label = if cid.is_empty() { "未登记的调用方".to_string() } else { format!("未登记的接入「{}」", cid) };
        let msg = format!(
            "{}没有携带有效的接入密钥，已被拦截。只有在小满的歌「更多 → 接入记录」里获批准的接入（如 QQ 点歌、AstrBot、DSH 插件）才能让软件学歌。",
            label
        );
        return Err(deny(if cid.is_empty() { "missing-credentials" } else { "unknown-client" }, "access-denied", msg, label, self_via.clone(), cid.clone()));
    };

    let expected = c["token"].as_str().unwrap_or("").to_string();
    if tok.is_empty() || expected.is_empty() || tok != expected {
        let name = c["name"].as_str().unwrap_or("").to_string();
        let via = c["via"].as_str().unwrap_or("").to_string();
        let msg = format!("接入「{}」的密钥不对或没带，已被拦截。请检查这个接入端的配置。", name);
        return Err(deny("bad-token", "access-denied", msg, name, via, cid.clone()));
    }

    let status = c["status"].as_str().unwrap_or("pending").to_string();
    let name = c["name"].as_str().unwrap_or("").to_string();
    let via = c["via"].as_str().unwrap_or("").to_string();
    if status != "approved" {
        let (reason, msg) = if status == "blocked" {
            ("blocked", format!("接入「{}」已被停用，任务被拦下。要恢复请到小满的歌「更多 → 接入记录」里重新允许。", name))
        } else {
            ("pending", format!("接入「{}」还没获批准。请到小满的歌「更多 → 接入记录」里查看并允许后，再点一次。", name))
        };
        return Err(deny(reason, "access-denied", msg, name, via, cid.clone()));
    }

    // 已批准：刷新最近使用时间
    let now = now_ms();
    if let Some(arr) = v["clients"].as_array_mut() {
        for it in arr.iter_mut() {
            if it["id"] == c["id"] {
                it["lastSeenAt"] = json!(now);
                c["lastSeenAt"] = json!(now);
            }
        }
    }
    save(data_dir, &v);
    Ok(c)
}

/// 以登记信息为准整理 origin：via 强制为接入登记的 via（调用方不能靠自称 qq 冒充 QQ 点歌）；
/// 桌面界面自己学歌且没带来源时保持没有 origin（普通学歌）。
pub fn finalize_origin(client: &Value, body: &Value) -> Option<Value> {
    let via = client["via"].as_str().unwrap_or("desktop");
    if let Some(o) = body.get("origin").filter(|v| v.is_object()) {
        let mut oo = o.clone();
        if let Some(m) = oo.as_object_mut() {
            m.insert("via".into(), json!(via));
        }
        return Some(oo);
    }
    if via == "desktop" {
        None
    } else {
        Some(json!({"via": via}))
    }
}

/// 放行后的任务记一条（jobId / 歌名 / 来源）。
pub fn record_allowed(data_dir: &Path, client: &Value, origin: Option<&Value>, job_id: &str, title: &str, source: &str) {
    let entry = json!({
        "ts": now_ms(), "outcome": "allowed", "reason": "",
        "clientId": client["id"], "name": client["name"], "via": client["via"],
        "title": title, "source": source, "origin": origin.cloned().unwrap_or(Value::Null), "jobId": job_id
    });
    push_log(data_dir, entry);
}

/// 2026-12-24：非学歌类的接入动作（典型是「歌库已有，直接播放成品」）——同一套凭据 + 批准状态检查，拒绝也留痕。
pub fn authorize_action(data_dir: &Path, headers: &[(String, String)], title: &str, source: &str, action: &str) -> Result<Value, Value> {
    let cid = header_get(headers, HEADER_CLIENT).to_string();
    let tok = header_get(headers, HEADER_TOKEN).to_string();
    let mut guard = lock();
    let mut v = load_or_init(data_dir);
    let clients = v["clients"].as_array().cloned().unwrap_or_default();
    let found = if cid.is_empty() { None } else { clients.iter().find(|c| c["id"].as_str() == Some(cid.as_str())).cloned() };
    let mut deny = |reason: &str, msg: String, name: String, via: String, log_cid: String| -> Value {
        let entry = json!({
            "ts": now_ms(), "outcome": "denied", "reason": reason,
            "clientId": log_cid, "name": name, "via": via,
            "title": title, "source": source, "origin": Value::Null, "jobId": "", "action": action
        });
        let mut lg = v["log"].as_array().cloned().unwrap_or_default();
        lg.insert(0, entry);
        lg.truncate(LOG_MAX);
        if let Some(m) = v.as_object_mut() {
            m.insert("log".into(), Value::Array(lg));
        }
        save(data_dir, &v);
        let _ = &mut guard;
        json!({"ok": false, "code": "access-denied", "error": msg, "clientId": cid, "denied": true})
    };
    let Some(mut c) = found else {
        let label = if cid.is_empty() { "未登记的调用方".to_string() } else { format!("未登记的接入「{}」", cid) };
        let msg = format!("{}没有携带有效的接入密钥，已被拦截。只有在小满的歌「更多 → 接入记录」里获批准的接入才能直接播放成品。", label);
        return Err(deny(if cid.is_empty() { "missing-credentials" } else { "unknown-client" }, msg, label, String::new(), cid.clone()));
    };
    let expected = c["token"].as_str().unwrap_or("").to_string();
    if tok.is_empty() || expected.is_empty() || tok != expected {
        let name = c["name"].as_str().unwrap_or("").to_string();
        let via = c["via"].as_str().unwrap_or("").to_string();
        let msg = format!("接入「{}」的密钥不对或没带，已被拦截。请检查这个接入端的配置。", name);
        return Err(deny("bad-token", msg, name, via, cid.clone()));
    }
    let status = c["status"].as_str().unwrap_or("pending").to_string();
    let name = c["name"].as_str().unwrap_or("").to_string();
    let via = c["via"].as_str().unwrap_or("").to_string();
    if status != "approved" {
        let (reason, msg) = if status == "blocked" {
            ("blocked", format!("接入「{}」已被停用，成品被拦下。要恢复请到小满的歌「更多 → 接入记录」里重新允许。", name))
        } else {
            ("pending", format!("接入「{}」还没获批准。请到小满的歌「更多 → 接入记录」里查看并允许后，再点一次。", name))
        };
        return Err(deny(reason, msg, name, via, cid.clone()));
    }
    let now = now_ms();
    if let Some(arr) = v["clients"].as_array_mut() {
        for it in arr.iter_mut() {
            if it["id"] == c["id"] {
                it["lastSeenAt"] = json!(now);
                c["lastSeenAt"] = json!(now);
            }
        }
    }
    save(data_dir, &v);
    Ok(c)
}

/// 放行后的非学歌动作记一条（action='serve'：歌库已有，直接播放成品）。
pub fn record_action(data_dir: &Path, client: &Value, title: &str, source: &str, action: &str) {
    let entry = json!({
        "ts": now_ms(), "outcome": "allowed", "reason": "",
        "clientId": client["id"], "name": client["name"], "via": client["via"],
        "title": title, "source": source, "origin": Value::Null, "jobId": "", "action": action
    });
    push_log(data_dir, entry);
}

/// 最近的调用记录（新的在前），附上任务当前状态。
pub fn log_with_jobs(data_dir: &Path, jobs: &[Value]) -> Value {
    let v = {
        let _g = lock();
        load_or_init(data_dir)
    };
    let arr = v["log"].as_array().cloned().unwrap_or_default();
    let out: Vec<Value> = arr
        .iter()
        .take(120)
        .map(|e| {
            let mut e = e.clone();
            let jid = e["jobId"].as_str().unwrap_or("").to_string();
            if !jid.is_empty() {
                if let Some(j) = jobs.iter().find(|j| j["id"].as_str() == Some(jid.as_str())) {
                    if let Some(m) = e.as_object_mut() {
                        m.insert("state".into(), j["state"].clone());
                        m.insert("label".into(), j["label"].clone());
                        m.insert("reason".into(), j["reason"].clone());
                        m.insert("progress".into(), j["progress"].clone());
                        m.insert("songTitle".into(), j["title"].clone());
                    }
                }
            }
            e
        })
        .collect();
    json!({"ok": true, "records": out})
}

/// 给测试与调试用：重置一个测试数据目录的种子。
#[cfg(test)]
fn read_status(data_dir: &Path, id: &str) -> String {
    let _g = lock();
    let v = load_or_init(data_dir);
    v["clients"].as_array().and_then(|a| a.iter().find(|c| c["id"] == id)).and_then(|c| c["status"].as_str()).unwrap_or("").to_string()
}

#[cfg(test)]
fn token_of(data_dir: &Path, id: &str) -> String {
    let _g = lock();
    let v = load_or_init(data_dir);
    v["clients"].as_array().and_then(|a| a.iter().find(|c| c["id"] == id)).and_then(|c| c["token"].as_str()).unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serve_action_is_gated_and_logged() {
        let d = tmpdir("serve");
        let tok = token_of(&d, "qq");
        let h = vec![(HEADER_CLIENT.to_string(), "qq".to_string()), (HEADER_TOKEN.to_string(), tok.clone())];
        // 待批准 → 拒，并记一条 denied（action=serve）
        let err = authorize_action(&d, &h, "爱就爱", "library", "serve").unwrap_err();
        assert!(err["error"].as_str().unwrap().contains("还没获批准"));
        set_status(&d, "qq", "approved");
        let c = authorize_action(&d, &h, "爱就爱", "library", "serve").unwrap();
        record_action(&d, &c, "爱就爱", "library", "serve");
        let log = log_with_jobs(&d, &[]);
        assert_eq!(log["records"][0]["outcome"], "allowed");
        assert_eq!(log["records"][0]["action"], "serve");
        assert_eq!(log["records"][0]["title"], "爱就爱");
        assert_eq!(log["records"][0]["clientId"], "qq");
        assert_eq!(log["records"][1]["reason"], "pending");
        assert_eq!(log["records"][1]["action"], "serve");
        // 错密钥也拦
        let bad = vec![(HEADER_CLIENT.to_string(), "qq".to_string()), (HEADER_TOKEN.to_string(), "x".to_string())];
        assert!(authorize_action(&d, &bad, "爱就爱", "library", "serve").unwrap_err()["error"].as_str().unwrap().contains("密钥不对"));
    }

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("xm-access-test-{}-{}-{}", name, std::process::id(), now_ms()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn seeded_clients_and_desktop_allowed() {
        let d = tmpdir("seed");
        let v = public_clients(&d);
        let arr = v["clients"].as_array().unwrap();
        assert_eq!(arr.len(), 5);
        // 2027-01-01：本机接入（桌面界面 / DSH 界面 / Coopanion 本机软件）默认放行；只有远程接入（QQ / AstrBot）待审核
        for id in ["desktop", "coopanion", "dsh"] {
            assert_eq!(arr.iter().find(|c| c["id"] == id).unwrap()["status"], "approved", "{}", id);
        }
        for id in ["qq", "astrbot"] {
            assert_eq!(arr.iter().find(|c| c["id"] == id).unwrap()["status"], "pending");
        }
        // 对外列表不带 token
        assert!(arr.iter().all(|c| c.get("token").is_none()));
        let ui = ui_credential(&d);
        assert_eq!(ui["clientId"], "desktop");
        assert!(ui["token"].as_str().unwrap().len() >= 32);
    }

    #[test]
    fn local_clients_always_allowed_and_old_pending_migrates() {
        let d = tmpdir("local");
        // 本机接入不能停用/退回待批准
        for id in ["dsh", "coopanion", "desktop"] {
            assert_eq!(set_status(&d, id, "blocked")["ok"], false, "{}", id);
            assert_eq!(set_status(&d, id, "pending")["ok"], false, "{}", id);
        }
        // DSH 插件带凭据直接可用（本机界面操作不再被接入审核拦）
        let tok = token_of(&d, "dsh");
        let h = vec![(HEADER_CLIENT.to_string(), "dsh".to_string()), (HEADER_TOKEN.to_string(), tok)];
        let body = json!({"file":"F:/x/flac/a.flac","title":"t"});
        let c = authorize_learn(&d, &h, &body).unwrap();
        assert_eq!(c["id"], "dsh");
        // 旧 access.json 里 dsh / coopanion 还是 pending → 读一次就迁移成 approved 并落盘
        let p = path_of(&d);
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
        for c in v["clients"].as_array_mut().unwrap() {
            if c["id"] == "dsh" || c["id"] == "coopanion" { c["status"] = json!("pending"); c["approvedAt"] = json!(0); }
        }
        fs::write(&p, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        let after = public_clients(&d);
        for id in ["dsh", "coopanion"] {
            assert_eq!(after["clients"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap()["status"], "approved", "{}", id);
        }
        // 远程接入仍旧待批准
        let qtok = token_of(&d, "qq");
        let qh = vec![(HEADER_CLIENT.to_string(), "qq".to_string()), (HEADER_TOKEN.to_string(), qtok)];
        assert!(authorize_learn(&d, &qh, &body).unwrap_err()["error"].as_str().unwrap().contains("还没获批准"));
    }

    #[test]
    fn no_credentials_are_denied_and_logged() {
        let d = tmpdir("nocred");
        let body = json!({"bvid":"BV1x","title":"晴天","origin":{"via":"qq","groupName":"群"}});
        let err = authorize_learn(&d, &[], &body).unwrap_err();
        assert_eq!(err["code"], "access-denied");
        assert_eq!(err["denied"], true);
        let log = log_with_jobs(&d, &[]);
        let r = &log["records"][0];
        assert_eq!(r["outcome"], "denied");
        assert_eq!(r["reason"], "missing-credentials");
        assert_eq!(r["title"], "晴天");
        assert_eq!(r["via"], "qq");
    }

    #[test]
    fn pending_then_approved_then_blocked() {
        let d = tmpdir("flow");
        let tok = token_of(&d, "qq");
        let h = |t: &str| vec![(HEADER_CLIENT.to_string(), "qq".to_string()), (HEADER_TOKEN.to_string(), t.to_string())];
        let body = json!({"file":"F:/x/flac/张靓颖-出境入境.flac","title":"出境入境","origin":{"via":"dsh","groupName":"满满的唱歌学习","groupId":"485576999","nick":"爱玩游戏","userId":"81420226"}});
        // 待批准 → 拒
        let err = authorize_learn(&d, &h(&tok), &body).unwrap_err();
        assert_eq!(err["code"], "access-denied");
        assert!(err["error"].as_str().unwrap().contains("还没获批准"));
        // 批准后 → 通过；via 以登记为准（被强制成 qq），其它字段保留
        assert_eq!(set_status(&d, "qq", "approved")["ok"], true);
        let c = authorize_learn(&d, &h(&tok), &body).unwrap();
        assert_eq!(c["id"], "qq");
        let o = finalize_origin(&c, &body).unwrap();
        assert_eq!(o["via"], "qq");
        assert_eq!(o["groupName"], "满满的唱歌学习");
        assert_eq!(o["nick"], "爱玩游戏");
        record_allowed(&d, &c, Some(&o), "local-张靓颖-出境入境", "出境入境", "local");
        let log = log_with_jobs(&d, &[json!({"id":"local-张靓颖-出境入境","state":"running","label":"在学","reason":"","progress":0.5,"title":"出境入境"})]);
        assert_eq!(log["records"][0]["outcome"], "allowed");
        assert_eq!(log["records"][0]["state"], "running");
        assert_eq!(log["records"][0]["progress"], 0.5);
        // 停用 → 拒，record 里是 blocked
        set_status(&d, "qq", "blocked");
        let err = authorize_learn(&d, &h(&tok), &body).unwrap_err();
        assert!(err["error"].as_str().unwrap().contains("已被停用"));
        assert_eq!(log_with_jobs(&d, &[])["records"][0]["reason"], "blocked");
        assert_eq!(read_status(&d, "qq"), "blocked");
    }

    #[test]
    fn wrong_token_unknown_client_and_desktop_protected() {
        let d = tmpdir("bad");
        let tok = token_of(&d, "astrbot");
        set_status(&d, "astrbot", "approved");
        let body = json!({"ytId":"abc","title":"t"});
        let bad = vec![(HEADER_CLIENT.to_string(), "astrbot".to_string()), (HEADER_TOKEN.to_string(), "nope".to_string())];
        assert_eq!(authorize_learn(&d, &bad, &body).unwrap_err()["error"].as_str().unwrap().contains("密钥不对"), true);
        let unknown = vec![(HEADER_CLIENT.to_string(), "hacker".to_string()), (HEADER_TOKEN.to_string(), tok.clone())];
        assert_eq!(authorize_learn(&d, &unknown, &body).unwrap_err()["error"].as_str().unwrap().contains("未登记"), true);
        assert_eq!(set_status(&d, "desktop", "blocked")["ok"], false);
        // 桌面界面：带对的凭据、没 origin → 无 origin（普通学歌）
        let dt = token_of(&d, "desktop");
        let dh = vec![(HEADER_CLIENT.to_string(), "desktop".to_string()), (HEADER_TOKEN.to_string(), dt)];
        let c = authorize_learn(&d, &dh, &body).unwrap();
        assert!(finalize_origin(&c, &body).is_none());
        // 非桌面接入没带 origin → 补上 via
        let ok = vec![(HEADER_CLIENT.to_string(), "astrbot".to_string()), (HEADER_TOKEN.to_string(), tok)];
        let c2 = authorize_learn(&d, &ok, &body).unwrap();
        assert_eq!(finalize_origin(&c2, &body).unwrap(), json!({"via":"astrbot"}));
    }
}
