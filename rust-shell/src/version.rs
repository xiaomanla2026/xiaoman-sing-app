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


// ====================== 2026-12-25（0.4.5）：桌面版「检查更新」恢复 ======================
// 对照旧 Node 壳 shell.mjs 的 checkVersion：四路更新源（ModelScope 国内 / ModelScope 国际站 /
// GitHub Releases / Hugging Face）并行查最新正式版，找出比本地新的版本；有新版时再从 CHANGELOG.json
// （四源依次试）取这个版本的更新说明与安装包 sha256；结果缓存 6 小时（force=1 跳过，本地版本变了不算命中）。
// 与旧壳的区别：安装包文件名同时认新旧两种——xiaoman-sing-<版本>-setup.exe（旧）和
// xiaoman-sing-<版本>-windows-x64-setup.exe（0.4.4 改名后的按平台命名）。
// 这里只做「检测」并给出下载直链；Rust 壳的安装包是 NSIS，旧 Node 壳那套 Inno 静默安装助手不适用，不做自动下载安装。

pub fn current_version(runtime_dir: &Path) -> String {
    pkg_version(runtime_dir)
}

/// 从 Windows 安装包文件名取版本号（只认 x.y.z 三段数字）。
fn desktop_exe_version(name: &str) -> Option<String> {
    let rest = name.strip_prefix("xiaoman-sing-")?;
    for suf in ["-windows-x64-setup.exe", "-setup.exe"] {
        if let Some(ver) = rest.strip_suffix(suf) {
            let parts: Vec<&str> = ver.split('.').collect();
            if parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
                return Some(ver.to_string());
            }
        }
    }
    None
}

/// 从 Linux 安装包文件名取版本号（只认 x.y.z 三段数字）：
/// `XiaomanSing_<版本>_linux-x64.AppImage` / `.deb`；另兼容旧命名 `XiaomanSing_<版本>_amd64.AppImage` / `.deb`。
fn desktop_linux_version(name: &str) -> Option<String> {
    let rest = name.strip_prefix("XiaomanSing_")?;
    for suf in ["_linux-x64.AppImage", "_linux-x64.deb", "_amd64.AppImage", "_amd64.deb"] {
        if let Some(ver) = rest.strip_suffix(suf) {
            let parts: Vec<&str> = ver.split('.').collect();
            if parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
                return Some(ver.to_string());
            }
        }
    }
    None
}

/// 桌面安装包文件名 → 版本号（按当前平台：Windows 认 setup.exe，Linux 认 AppImage/.deb）。
fn desktop_pkg_version(name: &str) -> Option<String> {
    if cfg!(windows) {
        desktop_exe_version(name)
    } else {
        desktop_linux_version(name)
    }
}

struct AppFound {
    source: &'static str,
    version: String,
    url: String,
    ms: u64,
}

/// 从文件列表里挑出「当前平台最高版本」的安装包文件（同版本的多个文件都返回，AppImage 排前）。
fn app_pick_files(files: &[String]) -> Vec<(String, String)> {
    let mut best_ver: Option<String> = None;
    let mut best: Vec<(String, String)> = Vec::new();
    for f in files {
        if let Some(v) = desktop_pkg_version(f) {
            let cmp = best_ver.as_ref().map(|bv| cmp_ver(&v, bv)).unwrap_or(1);
            if cmp > 0 {
                best_ver = Some(v.clone());
                best.clear();
                best.push((v, f.clone()));
            } else if cmp == 0 {
                best.push((v, f.clone()));
            }
        }
    }
    best.sort_by_key(|(_, f)| if f.ends_with(".AppImage") { 0 } else { 1 });
    best
}

fn source_modelscope(host: &str, label: &'static str) -> Vec<AppFound> {
    let t = std::time::Instant::now();
    let api = format!("https://{host}/api/v1/models/xiaomanla2026/xiaoman-sing-app/repo/files?Revision=master&Recursive=true");
    let Some(j) = curl_json(&api, 8) else { return Vec::new() };
    let files: Vec<String> = j
        .pointer("/Data/Files")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|f| f.get("Path").or_else(|| f.get("Name")).map(js_string))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let picked = app_pick_files(&files);
    let ms = t.elapsed().as_millis() as u64;
    picked
        .into_iter()
        .map(|(ver, file)| AppFound {
            source: label,
            version: ver,
            url: format!("https://www.{host}/models/xiaomanla2026/xiaoman-sing-app/resolve/master/{file}"),
            ms,
        })
        .collect()
}

fn source_github() -> Vec<AppFound> {
    let t = std::time::Instant::now();
    let Some(j) = curl_json("https://api.github.com/repos/xiaomanla2026/xiaoman-sing-app/releases/latest", 8) else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(arr) = j.get("assets").and_then(|v| v.as_array()) {
        for a in arr {
            let name = a.get("name").map(js_string).unwrap_or_default();
            if let Some(ver) = desktop_pkg_version(&name) {
                if let Some(url) = a.get("browser_download_url").map(js_string).filter(|s| !s.is_empty()) {
                    out.push(AppFound { source: "GitHub", version: ver, url, ms: t.elapsed().as_millis() as u64 });
                }
            }
        }
    }
    out
}

fn source_huggingface() -> Vec<AppFound> {
    let t = std::time::Instant::now();
    let Some(j) = curl_json("https://huggingface.co/api/datasets/mmsljy/xiaoman-sing-app/tree/main?recursive=true", 8) else { return Vec::new() };
    let files: Vec<String> = j
        .as_array()
        .map(|a| a.iter().filter_map(|f| f.get("path").map(js_string)).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let picked = app_pick_files(&files);
    let ms = t.elapsed().as_millis() as u64;
    picked
        .into_iter()
        .map(|(ver, file)| AppFound {
            source: "Hugging Face",
            version: ver,
            url: format!("https://huggingface.co/datasets/mmsljy/xiaoman-sing-app/resolve/main/{file}"),
            ms,
        })
        .collect()
}

/// 测试钩子（2026-12-30）：XIAOMAN_UPDATE_FEED 指向本地 JSON（{version,url,sha256,notes}）时，更新检查只看这一条，
/// 用于真机 GUI 自动更新 E2E（不设则完全走原网络源）。
fn mock_feed() -> Option<Value> {
    let p = std::env::var("XIAOMAN_UPDATE_FEED").ok()?;
    if p.trim().is_empty() { return None; }
    let s = fs::read_to_string(p.trim()).ok()?;
    serde_json::from_str(&s).ok()
}

fn app_sources() -> Vec<AppFound> {
    if let Some(js) = mock_feed() {
        let ver = js.get("version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let url = js.get("url").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if !ver.is_empty() && !url.is_empty() {
            return vec![AppFound { source: "ModelScope", version: ver, url, ms: 0 }];
        }
    }
    let hs = [
        std::thread::spawn(|| source_modelscope("modelscope.cn", "ModelScope")),
        std::thread::spawn(|| source_modelscope("modelscope.ai", "ModelScope 国际站")),
        std::thread::spawn(source_github),
        std::thread::spawn(source_huggingface),
    ];
    let mut out = Vec::new();
    for h in hs {
        if let Ok(v) = h.join() {
            out.extend(v);
        }
    }
    out
}

fn normalize_sha256(v: &Value) -> Option<String> {
    let s = js_string(v).trim().trim_start_matches("sha256:").trim().to_ascii_lowercase();
    if s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()) { Some(s) } else { None }
}

fn app_update_meta(version: &str) -> (Vec<String>, Option<String>) {
    if let Some(js) = mock_feed() {
        let mv = js.get("version").and_then(|v| v.as_str()).unwrap_or("").trim();
        if mv == version {
            let notes: Vec<String> = js.get("notes").and_then(|v| v.as_array()).map(|a| a.iter().map(js_string).collect()).unwrap_or_default();
            let sha = js.get("sha256").and_then(normalize_sha256);
            if !notes.is_empty() || sha.is_some() { return (notes, sha); }
        }
    }
    const URLS: [&str; 4] = [
        "https://www.modelscope.cn/models/xiaomanla2026/xiaoman-sing-app/resolve/master/CHANGELOG.json",
        "https://www.modelscope.ai/models/xiaomanla2026/xiaoman-sing-app/resolve/master/CHANGELOG.json",
        "https://huggingface.co/datasets/mmsljy/xiaoman-sing-app/resolve/main/CHANGELOG.json",
        "https://raw.githubusercontent.com/xiaomanla2026/xiaoman-sing-app/refs/heads/main/CHANGELOG.json",
    ];
    for url in URLS {
        let Some(j) = curl_json(url, 5) else { continue };
        let Some(entry) = j.get(version) else { continue };
        let mut notes: Vec<String> = Vec::new();
        let mut sha: Option<String> = None;
        if let Some(a) = entry.as_array() {
            notes = a.iter().map(js_string).collect();
        } else if entry.is_object() {
            if let Some(a) = entry.get("notes").and_then(|n| n.as_array()) {
                notes = a.iter().map(js_string).collect();
            }
            sha = entry.get("sha256").and_then(normalize_sha256);
        }
        if !notes.is_empty() || sha.is_some() {
            return (notes, sha);
        }
    }
    (Vec::new(), None)
}

static APP_CACHE: Mutex<Option<(i64, String, Value)>> = Mutex::new(None);

/// GET /api/version（同旧 Node 壳）：返回 {ok, shell, platform, local, latest, update, url, urls, notes, sha256}。
pub fn app_update_response(runtime_dir: &Path, force: bool) -> Value {
    let local = pkg_version(runtime_dir);
    if !force {
        if let Ok(g) = APP_CACHE.lock() {
            if let Some((at, cl, body)) = g.as_ref() {
                if now_ms() - *at < 6 * 3600_000 && *cl == local {
                    return body.clone();
                }
            }
        }
    }
    let found = app_sources();
    let mut latest = local.clone();
    for e in &found {
        if cmp_ver(&e.version, &latest) > 0 {
            latest = e.version.clone();
        }
    }
    let newer = cmp_ver(&latest, &local) > 0;
    let mut urls: Vec<Value> = Vec::new();
    if newer {
        for e in &found {
            if e.version == latest && !urls.iter().any(|u| u.get("url").and_then(|v| v.as_str()) == Some(e.url.as_str())) {
                urls.push(json!({"source": e.source, "version": e.version, "url": e.url}));
            }
        }
        // 同版本优先把 AppImage 放第一条（deb 作为备选；url 取第一条）
        urls.sort_by_key(|u| {
            let is_appimage = u
                .get("url")
                .and_then(|v| v.as_str())
                .map(|s| s.ends_with(".AppImage"))
                .unwrap_or(false);
            if is_appimage { 0 } else { 1 }
        });
    }
    let url = urls.first().and_then(|u| u.get("url")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let update = newer && !url.is_empty();
    let (notes, sha256) = if update { app_update_meta(&latest) } else { (Vec::new(), None) };
    let body = json!({
        "ok": true,
        "shell": true,
        "platform": if cfg!(windows) { "win32" } else { "linux" },
        "local": local,
        "latest": latest,
        "update": update,
        "url": url,
        "urls": urls,
        "notes": notes,
        "sha256": sha256,
        "checkedAt": now_ms(),
    });
    if let Ok(mut g) = APP_CACHE.lock() {
        *g = Some((now_ms(), local, body.clone()));
    }
    body
}

#[cfg(test)]
mod tests {
    use super::{app_pick_files, cmp_ver, desktop_exe_version, desktop_linux_version, desktop_pkg_version};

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

    #[test]
    fn desktop_exe_version_accepts_old_and_new_names() {
        assert_eq!(desktop_exe_version("xiaoman-sing-0.4.5-setup.exe").as_deref(), Some("0.4.5"));
        assert_eq!(desktop_exe_version("xiaoman-sing-0.4.5-windows-x64-setup.exe").as_deref(), Some("0.4.5"));
        assert_eq!(desktop_exe_version("xiaoman-sing-0.4.5-linux-x64-setup.exe"), None);
        assert_eq!(desktop_exe_version("XiaomanSing_0.4.5_x64-setup.exe"), None);
        assert_eq!(desktop_exe_version("xiaoman-sing-0.4.5-dev.1-setup.exe"), None);
        assert_eq!(desktop_exe_version("xiaoman-sing--setup.exe"), None);
    }

    #[test]
    fn desktop_linux_version_accepts_current_and_old_names() {
        assert_eq!(desktop_linux_version("XiaomanSing_0.4.6_linux-x64.AppImage").as_deref(), Some("0.4.6"));
        assert_eq!(desktop_linux_version("XiaomanSing_0.4.6_linux-x64.deb").as_deref(), Some("0.4.6"));
        assert_eq!(desktop_linux_version("XiaomanSing_0.4.4_amd64.AppImage").as_deref(), Some("0.4.4"));
        assert_eq!(desktop_linux_version("XiaomanSing_0.4.4_amd64.deb").as_deref(), Some("0.4.4"));
        assert_eq!(desktop_linux_version("xiaoman-sing_0.4.3_amd64.deb").as_deref(), None);
        assert_eq!(desktop_linux_version("xiaoman-sing-0.4.6-windows-x64-setup.exe").as_deref(), None);
        assert_eq!(desktop_linux_version("XiaomanSing_0.4.6_linux-x64.zip").as_deref(), None);
        assert_eq!(desktop_linux_version("XiaomanSing_0.4.6-dev.1_linux-x64.AppImage").as_deref(), None);
    }

    #[test]
    fn platform_pkg_version_picks_by_platform() {
        if cfg!(windows) {
            assert_eq!(desktop_pkg_version("xiaoman-sing-0.4.6-windows-x64-setup.exe").as_deref(), Some("0.4.6"));
            assert_eq!(desktop_pkg_version("XiaomanSing_0.4.6_linux-x64.AppImage").as_deref(), None);
        } else {
            assert_eq!(desktop_pkg_version("XiaomanSing_0.4.6_linux-x64.AppImage").as_deref(), Some("0.4.6"));
            assert_eq!(desktop_pkg_version("xiaoman-sing-0.4.6-windows-x64-setup.exe").as_deref(), None);
        }
    }

    #[test]
    fn app_pick_files_prefers_newest_and_appimage() {
        let files = vec![
            "xiaoman-sing-0.4.5-windows-x64-setup.exe".to_string(),
            "XiaomanSing_0.4.6_linux-x64.deb".to_string(),
            "XiaomanSing_0.4.6_linux-x64.AppImage".to_string(),
            "XiaomanSing_0.4.5_linux-x64.AppImage".to_string(),
        ];
        let picked = app_pick_files(&files);
        if cfg!(windows) {
            assert_eq!(picked, vec![("0.4.5".to_string(), "xiaoman-sing-0.4.5-windows-x64-setup.exe".to_string())]);
        } else {
            assert_eq!(picked.len(), 2);
            assert!(picked[0].1.ends_with(".AppImage"));
            assert!(picked.iter().all(|(v, _)| v == "0.4.6"));
        }
    }
}
