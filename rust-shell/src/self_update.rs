//! 2026-12-30 0.4.9：桌面软件「立即更新」——在软件里按更新源下载新版安装包（SHA-256 校验），
//! 校验通过后静默安装并自动重新打开（Windows）。Linux 暂不做一键更新（提示去 Releases / ModelScope 手动下载）。
//!
//! 接口：
//!   GET  /api/version/install-status            → 当前下载/安装进度
//!   POST /api/version/install {source?}         → 开始下载；下好校验通过后自动拉起安装并退出重启
//! source ∈ auto（官方镜像 → GitHub → 加速代理）| mirror（仅 ModelScope 官方镜像）| github（仅 GitHub）| hf（仅 Hugging Face）| proxy（仅加速代理 gh-proxy）

use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Clone)]
struct St {
    state: String, // idle | downloading | verifying | ready | installing | error
    version: String,
    source: String,
    url: String,
    downloaded: u64,
    total: u64,
    error: String,
    file: String,
}

fn st_new() -> St {
    St { state: "idle".into(), version: String::new(), source: String::new(), url: String::new(), downloaded: 0, total: 0, error: String::new(), file: String::new() }
}
fn glob() -> &'static Mutex<St> {
    static G: OnceLock<Mutex<St>> = OnceLock::new();
    G.get_or_init(|| Mutex::new(st_new()))
}
fn set(st: St) {
    if let Ok(mut g) = glob().lock() {
        *g = st;
    }
}
fn patch<F: FnOnce(&mut St)>(f: F) {
    if let Ok(mut g) = glob().lock() {
        f(&mut g);
    }
}
fn snapshot() -> St {
    glob().lock().map(|g| g.clone()).unwrap_or_else(|_| st_new())
}

pub fn status_json() -> Value {
    let s = snapshot();
    json!({
        "ok": true, "state": s.state, "version": s.version, "source": s.source, "url": s.url,
        "downloaded": s.downloaded, "total": s.total, "error": s.error, "file": s.file,
    })
}

/// 把更新源偏好应用到候选列表：返回 [(source_label, url)]。
/// auto：官方镜像（ModelScope 国内 → 国际站 → Hugging Face）→ GitHub → 加速代理（gh-proxy）。
/// 2027-01-01 ⑤：新增 "hf" 仅使用 Hugging Face（2026-12-30 0.4.10 起下拉单列）。
pub fn candidates(urls: &[Value], mode: &str) -> Vec<(String, String)> {
    let mut mirror: Vec<(String, String)> = Vec::new();
    let mut hf: Vec<(String, String)> = Vec::new();
    let mut github: Vec<(String, String)> = Vec::new();
    let mut proxy: Vec<(String, String)> = Vec::new();
    for u in urls {
        let src = u.get("source").and_then(|v| v.as_str()).unwrap_or("");
        let url = u.get("url").and_then(|v| v.as_str()).unwrap_or("");
        if url.is_empty() {
            continue;
        }
        if src == "GitHub" {
            github.push((src.to_string(), url.to_string()));
            proxy.push(("加速代理".to_string(), format!("https://gh-proxy.com/{}", url)));
        } else {
            if src.starts_with("Hugging") {
                hf.push((src.to_string(), url.to_string()));
            }
            mirror.push((src.to_string(), url.to_string()));
        }
    }
    mirror.sort_by_key(|(s, _)| if s == "ModelScope" { 0 } else if s == "ModelScope 国际站" { 1 } else { 2 });
    let mut out = Vec::new();
    match mode {
        "github" => out.extend(github),
        "mirror" => out.extend(mirror),
        "hf" => out.extend(hf),
        "proxy" => out.extend(proxy),
        _ => {
            out.extend(mirror);
            out.extend(github);
            out.extend(proxy);
        }
    }
    out
}

fn is_busy() -> bool {
    let s = snapshot();
    matches!(s.state.as_str(), "downloading" | "verifying" | "installing")
}

fn url_basename(url: &str) -> String {
    let b = url.split('?').next().unwrap_or(url).rsplit('/').next().unwrap_or("").to_string();
    if b.is_empty() { "xiaoman-sing-setup.exe".to_string() } else { b }
}

/// POST /api/version/install {source?: "auto|mirror|github|hf|proxy"}
pub fn start_install(runtime_dir: &std::path::Path, data_dir: &std::path::Path, body: &Value, headless: bool) -> Value {
    if headless {
        return json!({"ok": false, "error": "DSH 插件版请在 DSH 插件页更新；一键更新只在桌面软件里"});
    }
    #[cfg(not(windows))]
    {
        let _ = (runtime_dir, data_dir, body);
        return json!({"ok": false, "error": "Linux 版暂不支持一键更新，请在 GitHub Releases / ModelScope 手动下载新版 AppImage / deb 覆盖安装"});
    }
    #[cfg(windows)]
    {
        if is_busy() {
            return json!({"ok": false, "error": "正在更新，请稍等…"});
        }
        let cur = snapshot();
        if cur.state == "ready" && !cur.file.is_empty() && std::fs::metadata(&cur.file).map(|m| m.len() > 0).unwrap_or(false) {
            return apply_ready(data_dir);
        }
        let settings = crate::studio::load_settings(data_dir, runtime_dir);
        let mut mode = body
            .get("source")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| settings.get("updateSource").and_then(|v| v.as_str()).map(|s| s.to_string()))
            .unwrap_or_else(|| "auto".to_string());
        if !matches!(mode.as_str(), "auto" | "mirror" | "github" | "hf" | "proxy") {
            mode = "auto".into();
        }
        let info = crate::version::app_update_response(runtime_dir, true);
        if info.get("update").and_then(|v| v.as_bool()) != Some(true) {
            let local = info.get("local").and_then(|v| v.as_str()).unwrap_or("").to_string();
            return json!({"ok": false, "error": format!("已经是最新版本（v{}）", local)});
        }
        let latest = info.get("latest").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let want_sha = info.get("sha256").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let urls = info.get("urls").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let cands = candidates(&urls, &mode);
        if cands.is_empty() {
            return json!({"ok": false, "error": "这个更新源没有可用的下载地址，换个更新源再试"});
        }
        let dir = data_dir.join("updates");
        let _ = std::fs::create_dir_all(&dir);
        let fname = url_basename(&cands[0].1);
        let file = dir.join(fname);
        set(St {
            state: "downloading".into(),
            version: latest.clone(),
            source: cands[0].0.clone(),
            url: cands[0].1.clone(),
            downloaded: 0,
            total: 0,
            error: String::new(),
            file: file.to_string_lossy().into_owned(),
        });
        let dd = data_dir.to_path_buf();
        let first_src = cands[0].0.clone();
        let first_url = cands[0].1.clone();
        let latest_c = latest.clone();
        std::thread::spawn(move || {
            download_worker(dd, latest_c, want_sha, cands);
        });
        json!({"ok": true, "started": true, "version": latest, "source": first_src, "url": first_url})
    }
}

#[cfg(windows)]
fn head_total(url: &str) -> u64 {
    use std::process::{Command, Stdio};
    let out = Command::new("curl.exe")
        .args(["-sSI", "-L", "--fail", "--max-time", "10", url])
        .stdin(Stdio::null())
        .output()
        .ok();
    let Some(o) = out else { return 0 };
    let txt = String::from_utf8_lossy(&o.stdout);
    let mut total = 0u64;
    for line in txt.lines() {
        let l = line.to_ascii_lowercase();
        if let Some(v) = l.strip_prefix("content-length:") {
            if let Ok(n) = v.trim().parse::<u64>() {
                total = n;
            }
        }
    }
    total
}

#[cfg(windows)]
fn download_worker(data_dir: std::path::PathBuf, version: String, want_sha: String, cands: Vec<(String, String)>) {
    use std::process::{Command, Stdio};
    let mut last_err = String::new();
    for (src, url) in cands {
        let fname = url_basename(&url);
        let file = data_dir.join("updates").join(&fname);
        patch(|s| {
            s.state = "downloading".into();
            s.source = src.clone();
            s.url = url.clone();
            s.downloaded = 0;
            s.total = 0;
            s.error.clear();
            s.file = file.to_string_lossy().into_owned();
        });
        let total = head_total(&url);
        patch(|s| s.total = total);
        let part = data_dir.join("updates").join(format!("{}.part", fname));
        let _ = std::fs::remove_file(&part);
        let mut child = match Command::new("curl.exe")
            .args(["-sS", "-L", "--fail", "--retry", "2", "--max-time", "1800", "-o"])
            .arg(&part)
            .arg(&url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                last_err = format!("{} 下载启动失败：{}", src, e);
                continue;
            }
        };
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if let Ok(m) = std::fs::metadata(&part) {
                        let n = m.len();
                        patch(|s| s.downloaded = n);
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(_) => break,
            }
        }
        let out = child.wait_with_output().ok();
        let ok = out.as_ref().map(|o| o.status.success()).unwrap_or(false);
        if !ok {
            let err = out
                .as_ref()
                .map(|o| {
                    let s = String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("").to_string();
                    s.chars().take(120).collect::<String>()
                })
                .unwrap_or_default();
            last_err = format!("{} 下载失败{}", src, if err.is_empty() { String::new() } else { format!("：{}", err) });
            let _ = std::fs::remove_file(&part);
            continue;
        }
        patch(|s| {
            s.state = "verifying".into();
            s.error.clear();
        });
        if !want_sha.is_empty() {
            let got = crate::setup_base::sha256_file(&part).unwrap_or_default();
            if !got.eq_ignore_ascii_case(&want_sha) {
                last_err = format!("{} 下到的安装包校验没通过（SHA-256 不一致），已删除", src);
                let _ = std::fs::remove_file(&part);
                continue;
            }
        }
        if std::fs::rename(&part, &file).is_err() {
            let _ = std::fs::copy(&part, &file);
            let _ = std::fs::remove_file(&part);
        }
        let size = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
        patch(|s| {
            s.state = "ready".into();
            s.version = version.clone();
            s.downloaded = size;
            s.total = size;
            s.source = src.clone();
            s.url = url.clone();
            s.error.clear();
            s.file = file.to_string_lossy().into_owned();
        });
        if std::env::var("XIAOMAN_UPDATE_DRYRUN").as_deref() == Ok("1") {
            return;
        }
        let _ = apply_ready(&data_dir);
        return;
    }
    patch(|s| {
        s.state = "error".into();
        s.error = if last_err.is_empty() { "下载没成功，换个更新源再试".into() } else { last_err };
    });
}

#[cfg(windows)]
fn apply_ready(data_dir: &std::path::Path) -> Value {
    use std::process::{Command, Stdio};
    let s = snapshot();
    if s.state != "ready" || s.file.is_empty() {
        return json!({"ok": false, "error": "还没下载好，请先点立即更新"});
    }
    let app = std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    if app.is_empty() {
        return json!({"ok": false, "error": "读不到当前程序位置"});
    }
    let dir = data_dir.join("updates");
    let _ = std::fs::create_dir_all(&dir);
    let ps = dir.join("apply-update.ps1");
    let script = "$ErrorActionPreference='SilentlyContinue'\r\nStart-Sleep -Seconds 2\r\nStart-Process -FilePath $env:XM_UPDATE_SETUP -ArgumentList '/S' -Wait\r\nStart-Sleep -Milliseconds 800\r\nStart-Process -FilePath $env:XM_UPDATE_APP\r\n";
    if std::fs::write(&ps, script).is_err() {
        return json!({"ok": false, "error": "写更新脚本失败，请手动运行安装包"});
    }
    let spawned = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
        .arg(&ps)
        .env("XM_UPDATE_SETUP", &s.file)
        .env("XM_UPDATE_APP", &app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match spawned {
        Ok(_) => {
            patch(|s| {
                s.state = "installing".into();
                s.error.clear();
            });
            crate::log("[self-update] installer spawned, exiting shortly");
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(1300));
                std::process::exit(0);
            });
            json!({"ok": true, "installing": true})
        }
        Err(e) => json!({"ok": false, "error": format!("拉起安装程序失败：{}", e)}),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn candidates_prefer_mirror_and_proxy() {
        let urls = vec![
            json!({"source":"GitHub","url":"https://github.com/x/a/setup.exe"}),
            json!({"source":"ModelScope 国际站","url":"https://www.modelscope.ai/x/setup.exe"}),
            json!({"source":"ModelScope","url":"https://www.modelscope.cn/x/setup.exe"}),
            json!({"source":"Hugging Face","url":"https://huggingface.co/x/setup.exe"}),
        ];
        let a = super::candidates(&urls, "auto");
        assert_eq!(a[0].1, "https://www.modelscope.cn/x/setup.exe");
        assert_eq!(a[1].1, "https://www.modelscope.ai/x/setup.exe");
        assert_eq!(a[2].1, "https://huggingface.co/x/setup.exe");
        assert_eq!(a[3].0, "GitHub");
        assert!(a[4].1.starts_with("https://gh-proxy.com/https://github.com/"));
        let g = super::candidates(&urls, "github");
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].0, "GitHub");
        let m = super::candidates(&urls, "mirror");
        assert_eq!(m.len(), 3);
        assert!(m.iter().all(|x| x.0 != "GitHub"));
        let p = super::candidates(&urls, "proxy");
        assert_eq!(p.len(), 1);
        assert!(p[0].1.starts_with("https://gh-proxy.com/https://github.com/"));
        let h = super::candidates(&urls, "hf");
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].0, "Hugging Face");
        assert_eq!(h[0].1, "https://huggingface.co/x/setup.exe");
        assert!(super::url_basename("https://x/a/b-setup.exe?t=1").eq("b-setup.exe"));
    }
}
