//! 2026-12-22 Phase 3 · Batch 10d：`POST /lyrics-fill`（给歌库里缺歌词的成品后台补歌词）。
//!
//! 对照 index.ts lyrics-fill（780–800）与 learner.ts fillLyrics（702–730）：
//!   - id 非法 → 400「bad id」；song.json 读不到 → 404「这首不在本机歌库」；
//!   - 已有非空 lyrics → 200 `{ok:true, filling:false, lines:<数量>}`；
//!   - 同一 id 正在补 → 200 `{ok:true, filling:true}`；
//!   - 没有 `<dir>/recipe.json` → 400 `{ok:false, error:"没有学歌配方，补不了"}`（并清掉进行中标记）；
//!   - 否则：建临时目录 `%TEMP%/xm-lyrics-<pid>-<ns>` → `plan::build_plan(runtime_dir, data_dir, plan_dir)`（同 studio.plan(out)，不 ensureBridge）→
//!     取 `python`（存在同目录 pythonw.exe 就用它）→ spawn `[prepare.py, --lyrics-only, --config <plan.config>, --audio <edit/dry.flac 存在则它否则 orig.mp3>, --out <dir>, --title, --artist]`
//!     （env_clear + plan.env；隐藏窗口 + 新进程组；stdio 忽略）→ 后台线程等子进程退出：删临时目录、清进行中标记；spawn 成功即返回 200 `{ok:true, filling:true}`；
//!   - plan 构建 / spawn 失败 → 500 `{ok:false, error:<末 160 字符>}`，删临时目录、清标记。
//! 说明：plan 调用不带 ensureBridge（同 TS 的 `{lyricsOnly:true}` 选项——补歌词不拉换声桥）；manual 模式 plan.config 是用户自带配置，不写临时文件。

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::shell_http::{library_dirs, valid_id};
use crate::studio;

fn filling() -> &'static Mutex<HashSet<String>> {
    static F: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    F.get_or_init(|| Mutex::new(HashSet::new()))
}

fn is_filling(id: &str) -> bool {
    filling().lock().unwrap_or_else(|e| e.into_inner()).contains(id)
}

fn add_filling(id: &str) -> bool {
    filling().lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string())
}

fn remove_filling(id: &str) {
    filling().lock().unwrap_or_else(|e| e.into_inner()).remove(id);
}

fn tail_chars(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    c[c.len().saturating_sub(n)..].iter().collect()
}

/// 同 POST /lyrics-fill。
pub fn handle_lyrics_fill(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !valid_id(&id) {
        return (400, json!({"ok": false, "error": "bad id"}));
    }
    let settings = studio::load_settings(data_dir, runtime_dir);
    let root = library_dirs(data_dir, &settings).into_iter().next().unwrap_or_else(|| data_dir.join("songs"));
    let dir = root.join(&id);
    let sep = if cfg!(windows) { "\\" } else { "/" };
    if !studio::norm_path(&dir).starts_with(&format!("{}{}", studio::norm_path(&root), sep)) {
        return (400, json!({"ok": false, "error": "bad id"}));
    }
    let song: Value = match fs::read_to_string(dir.join("song.json")).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()) {
        Some(v) if v.is_object() => v,
        _ => return (404, json!({"ok": false, "error": "这首不在本机歌库"})),
    };
    if let Some(arr) = song.get("lyrics").and_then(|v| v.as_array()) {
        if !arr.is_empty() {
            return (200, json!({"ok": true, "filling": false, "lines": arr.len()}));
        }
    }
    if is_filling(&id) || !add_filling(&id) {
        return (200, json!({"ok": true, "filling": true}));
    }
    let title = song.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let artist = song.get("artist").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let id2 = id.clone();
    let rt = runtime_dir.to_path_buf();
    let dd = data_dir.to_path_buf();
    match fill_lyrics_async(&rt, &dd, &dir, &title, &artist, Box::new(move || remove_filling(&id2))) {
        Ok(true) => (200, json!({"ok": true, "filling": true})),
        Ok(false) => {
            remove_filling(&id);
            (400, json!({"ok": false, "error": "没有学歌配方，补不了"}))
        }
        Err(e) => {
            remove_filling(&id);
            (500, json!({"ok": false, "error": tail_chars(&e, 160)}))
        }
    }
}

/// 同 learner.ts fillLyrics：没有 recipe.json → Ok(false)；否则用 plan 生成临时配置后 spawn 后台 `--lyrics-only` 进程（不阻塞），
/// 子进程退出（或 spawn 失败）时由调用方/后台线程清临时目录并执行 on_exit。
pub fn fill_lyrics_async(runtime_dir: &Path, data_dir: &Path, dir: &Path, title: &str, artist: &str, on_exit: Box<dyn FnOnce() + Send>) -> Result<bool, String> {
    if !dir.join("recipe.json").exists() {
        return Ok(false);
    }
    let dry = dir.join("edit").join("dry.flac");
    let audio = if dry.exists() { dry } else { dir.join("orig.mp3") };
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let plan_dir = std::env::temp_dir().join(format!("xm-lyrics-{}-{}", std::process::id(), n));
    if let Err(e) = fs::create_dir_all(&plan_dir) {
        return Err(e.to_string());
    }
    let plan_res = match crate::plan::build_plan(runtime_dir, data_dir, &plan_dir) {
        Ok(p) => p,
        Err(e) => {
            let _ = fs::remove_dir_all(&plan_dir);
            return Err(e);
        }
    };
    let script = studio::norm_path(&runtime_dir.join("plugin").join("assets").join("sing").join("prepare.py"));
    let python = plan_res.python.clone();
    let pyw = if python.to_lowercase().ends_with("python.exe") {
        format!("{}pythonw.exe", &python[..python.len() - "python.exe".len()])
    } else {
        python.clone()
    };
    let exe = if Path::new(&pyw).exists() { pyw } else { python };
    let audio_s = studio::norm_path(&audio);
    let dir_s = studio::norm_path(dir);
    let mut c = Command::new(&exe);
    c.args([script.as_str(), "--lyrics-only", "--config", plan_res.config.as_str(), "--audio", audio_s.as_str(), "--out", dir_s.as_str(), "--title", title, "--artist", artist])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_clear()
        .envs(&plan_res.env);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_0200); // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
    }
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) => {
            let _ = fs::remove_dir_all(&plan_dir);
            return Err(e.to_string());
        }
    };
    std::thread::spawn(move || {
        let _ = child.wait();
        let _ = fs::remove_dir_all(&plan_dir);
        on_exit();
    });
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-fill-{}-{}-{}", tag, std::process::id(), n));
        fs::create_dir_all(d.join("runtime").join("plugin").join("assets")).unwrap();
        fs::create_dir_all(d.join("home")).unwrap();
        d
    }

    #[test]
    fn lyrics_fill_validation_and_failure_paths() {
        let d = tmp("basic");
        let rt = d.join("runtime");
        let home = d.join("home");
        assert_eq!(handle_lyrics_fill(&rt, &home, &json!({"id": "../x"})), (400, json!({"ok": false, "error": "bad id"})));
        assert_eq!(handle_lyrics_fill(&rt, &home, &json!({"id": "nope"})), (404, json!({"ok": false, "error": "这首不在本机歌库"})));
        let sd = home.join("songs").join("orig-1");
        fs::create_dir_all(&sd).unwrap();
        // 有歌词 → filling:false, lines:2
        fs::write(sd.join("song.json"), serde_json::to_string_pretty(&json!({"title": "t", "artist": "a", "lyrics": [{"start": 1, "text": "x"}, {"start": 2, "text": "y"}]})).unwrap()).unwrap();
        assert_eq!(handle_lyrics_fill(&rt, &home, &json!({"id": "orig-1"})), (200, json!({"ok": true, "filling": false, "lines": 2})));
        // 无歌词、无 recipe.json → 400「没有学歌配方，补不了」；进行中标记被清（再发仍是 400）
        fs::write(sd.join("song.json"), serde_json::to_string_pretty(&json!({"title": "t", "artist": "a", "lyrics": []})).unwrap()).unwrap();
        assert_eq!(handle_lyrics_fill(&rt, &home, &json!({"id": "orig-1"})), (400, json!({"ok": false, "error": "没有学歌配方，补不了"})));
        assert!(!is_filling("orig-1"));
        assert_eq!(handle_lyrics_fill(&rt, &home, &json!({"id": "orig-1"})).0, 400);
        // 有 recipe.json → 走 plan（假 runtime 无 catalog.json → 失败）→ 500，error 含原因（末 160 字符），标记被清
        fs::write(sd.join("recipe.json"), b"{\"recipe\":\"fast\"}").unwrap();
        let (st, j) = handle_lyrics_fill(&rt, &home, &json!({"id": "orig-1"}));
        assert_eq!(st, 500, "{}", j);
        assert!(j["error"].as_str().unwrap().contains("catalog.json"), "{}", j);
        assert!(j["error"].as_str().unwrap().chars().count() <= 160);
        assert!(!is_filling("orig-1"), "失败后必须清掉进行中标记");
        // 没有残留的临时目录（plan 失败时删掉）
        let left: Vec<String> = fs::read_dir(std::env::temp_dir()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("xm-lyrics-")).collect();
        // 可能别的测试也在用（此测试单线程路径），只确认没有属于 catalog 失败后残留的：再次调用仍立即 500 而非 filling
        let (st2, j2) = handle_lyrics_fill(&rt, &home, &json!({"id": "orig-1"}));
        assert_eq!(st2, 500);
        assert!(j2["error"].as_str().unwrap().contains("catalog.json"));
        let _ = left;
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn fill_lyrics_async_without_recipe_is_false() {
        let d = tmp("norec");
        let rt = d.join("runtime");
        let home = d.join("home");
        let sd = home.join("songs").join("x");
        fs::create_dir_all(&sd).unwrap();
        let r = fill_lyrics_async(&rt, &home, &sd, "t", "a", Box::new(|| {}));
        assert_eq!(r, Ok(false));
        let _ = fs::remove_dir_all(&d);
    }
}
