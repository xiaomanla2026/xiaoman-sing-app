//! 2026-12-22 Phase 3 · Batch 4b-2：GET /api/dsh-xiaoman-cover/update（Rust 直答）。
//!
//! 对照 TS 正本：plugin/dsh-sing-xiaoman/src/version.ts `cmpVer` 与 index.ts `fetchChangelogNotes` / GET update：
//!   - 本地版本读 <runtime>/plugin/package.json 的 version；
//!   - 国内镜像 registry.npmmirror.com + 官方 registry.npmjs.org 都问，取版本更高者（各自 5s 超时）；
//!   - 有新版才抓 CHANGELOG.json（ModelScope .cn/.ai、HuggingFace、GitHub raw 四源，各自 5s），取 [version] 数组或 {notes:[]}；
//!   - 内存缓存 6 小时（local 变了不算命中）；?force=1 强制重查；
//!   - 返回 { ok, at, local, latest, notes, update }（时间戳为毫秒）。
//!
//! 网络请求用系统自带 curl.exe 子进程（无新 crate；Windows 10+ 自带 C:\Windows\System32\curl.exe），
//! `-sS -L --fail --max-time N` 对齐 Node fetch 的自动重定向、非 2xx 视为失败、超时 5s。

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// 同 version.ts cmpVer：理解 `0.4.4-dev.2` 这类预发布标签；同核版本正式版更新；预发布按段比较（数字段按数值）。
pub fn cmp_ver(a: &str, b: &str) -> i32 {
    fn parse(v: &str) -> (Vec<i64>, Vec<String>) {
        let clean = v.trim().trim_start_matches(|c| c == 'v' || c == 'V');
        let clean = clean.split('+').next().unwrap_or("");
        let (core, pre) = match clean.split_once('-') {
            Some((c, p)) => (c, p.to_string()),
            None => (clean, String::new()),
        };
        let nums: Vec<i64> = core
            .split('.')
            .filter(|x| !x.is_empty())
            .map(|x| {
                // JS parseInt：读开头连续数字，读不到 NaN → 0（这里只保留常见情况：数字开头取前缀）
                let digits: String = x.chars().take_while(|c| c.is_ascii_digit()).collect();
                digits.parse::<i64>().unwrap_or(0)
            })
            .collect();
        let pre_ids: Vec<String> = if pre.is_empty() { Vec::new() } else { pre.split('.').map(|s| s.to_string()).collect() };
        (nums, pre_ids)
    }
    let (an, ap) = parse(a);
    let (bn, bp) = parse(b);
    let n = an.len().max(bn.len()).max(3);
    for i in 0..n {
        let d = *an.get(i).unwrap_or(&0) - *bn.get(i).unwrap_or(&0);
        if d != 0 {
            return if d > 0 { 1 } else { -1 };
        }
    }
    if ap.is_empty() && bp.is_empty() {
        return 0;
    }
    if ap.is_empty() {
        return 1;
    }
    if bp.is_empty() {
        return -1;
    }
    let m = ap.len().max(bp.len());
    for i in 0..m {
        if i >= ap.len() {
            return -1;
        }
        if i >= bp.len() {
            return 1;
        }
        let x = &ap[i];
        let y = &bp[i];
        let xn = !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
        let yn = !y.is_empty() && y.chars().all(|c| c.is_ascii_digit());
        if xn && yn {
            let d = x.parse::<i64>().unwrap_or(0) - y.parse::<i64>().unwrap_or(0);
            if d != 0 {
                return if d > 0 { 1 } else { -1 };
            }
        } else if xn != yn {
            return if xn { -1 } else { 1 };
        } else if x != y {
            return if x > y { 1 } else { -1 };
        }
    }
    0
}

fn curl_get(url: &str, timeout_secs: u64) -> Option<Vec<u8>> {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    c.args(["-sS", "-L", "--fail", "--max-time", &timeout_secs.to_string(), url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(out.stdout)
}

fn curl_json(url: &str, timeout_secs: u64) -> Option<Value> {
    let b = curl_get(url, timeout_secs)?;
    serde_json::from_slice(b.trim_ascii_start()).ok()
}

fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        Value::Array(a) => a
            .iter()
            .map(|x| match x {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                Value::Null => String::new(),
                _ => "[object Object]".to_string(),
            })
            .collect::<Vec<_>>()
            .join(","),
        _ => "[object Object]".to_string(),
    }
}

fn fetch_changelog_notes(version: &str) -> Vec<String> {
    const URLS: [&str; 4] = [
        "https://www.modelscope.cn/models/xiaomanla2026/xiaoman-sing-app/resolve/master/CHANGELOG.json",
        "https://www.modelscope.ai/models/xiaomanla2026/xiaoman-sing-app/resolve/master/CHANGELOG.json",
        "https://huggingface.co/datasets/mmsljy/xiaoman-sing-app/resolve/main/CHANGELOG.json",
        "https://raw.githubusercontent.com/xiaomanla2026/xiaoman-sing-app/refs/heads/main/CHANGELOG.json",
    ];
    for url in URLS {
        let Some(j) = curl_json(url, 5) else { continue };
        let Some(entry) = j.get(version) else { continue };
        if let Some(a) = entry.as_array() {
            return a.iter().map(js_string).collect();
        }
        if entry.is_object() {
            if let Some(a) = entry.get("notes").and_then(|n| n.as_array()) {
                return a.iter().map(js_string).collect();
            }
        }
    }
    Vec::new()
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

struct Cache {
    at: i64,
    local: String,
    latest: Option<String>,
    notes: Vec<String>,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn pkg_version(runtime_dir: &Path) -> String {
    let p = runtime_dir.join("plugin").join("package.json");
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.get("version").cloned())
        .map(|v| if v.is_null() { String::new() } else { js_string(&v) })
        .unwrap_or_default()
}

/// 同 index.ts GET /update：返回完整响应对象（含 ok）。
pub fn update_response(runtime_dir: &Path, force: bool) -> Value {
    let local = pkg_version(runtime_dir);
    if !force {
        if let Ok(guard) = CACHE.lock() {
            if let Some(c) = guard.as_ref() {
                if now_ms() - c.at < 6 * 3600_000 && c.local == local {
                    let is_newer = !force && c.latest.as_ref().map(|l| cmp_ver(l, &local) > 0).unwrap_or(false);
                    return json!({"ok": true, "at": c.at, "local": c.local, "latest": c.latest, "notes": c.notes, "update": is_newer});
                }
            }
        }
    }
    let mut latest: Option<String> = None;
    for url in ["https://registry.npmmirror.com/dsh-xiaoman-cover/latest", "https://registry.npmjs.org/dsh-xiaoman-cover/latest"] {
        if let Some(j) = curl_json(url, 5) {
            if let Some(v) = j.get("version") {
                let s = js_string(v);
                if !s.is_empty() && latest.as_ref().map(|cur| cmp_ver(&s, cur) > 0).unwrap_or(true) {
                    latest = Some(s);
                }
            }
        }
    }
    let is_newer = latest.as_ref().map(|l| !l.is_empty() && cmp_ver(l, &local) > 0).unwrap_or(false);
    let notes = if is_newer { fetch_changelog_notes(latest.as_deref().unwrap_or("")) } else { Vec::new() };
    let at = now_ms();
    let latest_for_resp = latest.clone();
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some(Cache { at, local: local.clone(), latest, notes: notes.clone() });
    }
    json!({"ok": true, "at": at, "local": local, "latest": latest_for_resp, "notes": notes, "update": is_newer})
}

#[cfg(test)]
mod tests {
    use super::cmp_ver;

    #[test]
    fn cmp_ver_core_and_prerelease() {
        assert_eq!(cmp_ver("0.4.3", "0.4.2"), 1);
        assert_eq!(cmp_ver("0.4.2", "0.4.3"), -1);
        assert_eq!(cmp_ver("0.4.3", "0.4.3"), 0);
        assert_eq!(cmp_ver("v0.4.3", "0.4.3+build"), 0);
        assert_eq!(cmp_ver("0.4.4", "0.4.4-dev.2"), 1);
        assert_eq!(cmp_ver("0.4.4-dev.2", "0.4.4"), -1);
        assert_eq!(cmp_ver("0.4.4-dev.10", "0.4.4-dev.2"), 1);
        assert_eq!(cmp_ver("0.4.4-dev.2", "0.4.4-dev.2"), 0);
        assert_eq!(cmp_ver("0.4.4-dev", "0.4.4-dev.1"), -1);
        assert_eq!(cmp_ver("0.4.4-alpha", "0.4.4-beta"), -1);
        assert_eq!(cmp_ver("0.4.4-1", "0.4.4-alpha"), -1);
        assert_eq!(cmp_ver("1.0", "1.0.0"), 0);
        assert_eq!(cmp_ver("0.10.0", "0.9.9"), 1);
        assert_eq!(cmp_ver("1.0.0-alpha.1", "1.0.0-alpha.beta"), -1);
        assert_eq!(cmp_ver("1.0.0-beta.11", "1.0.0-beta.2"), 1);
        assert_eq!(cmp_ver("1.0.0-rc.1", "1.0.0-beta.11"), 1);
        assert_eq!(cmp_ver("", "0.0.0"), 0);
        assert_eq!(cmp_ver("abc", "0.0.0"), 0);
    }
}
