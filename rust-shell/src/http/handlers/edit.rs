//! 2026-12-27 · 06 壳模块拆分（Step 3）：`shell_http.rs` 的 handler 按域拆到这里。
//!
//! 从 `shell_http.rs` 原样搬出（纯移动 + 可见性）；URL / 状态码 / 响应体 / 逻辑一律不变。
//! 由 `crate::http::handlers::*` 重导出（routes.rs 用）；门面仍在 `shell_http.rs`。

#![allow(unused_imports)]
//! 修音与声音：voice-profile/voice-range/edit*/edit-audio/edit-phrase/edit-save/edit-auto 及 npy/f0 小件

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use serde_json::json;
use crate::http::protocol::{json_body, write_json, write_json_ns, write_raw};
use crate::shell_http::{bound_port, edit_worker, is_headless, Ctx};
use super::*;



// ====================== 2026-12-22 Phase 3 · Batch 3：修音只读数据（GET edit / edit-audio） ======================
// 迁入：GET edit（edit.json + raw.npy + plan.npy + song detail + layers；不调 worker 的 warm）
//       GET edit-audio（name=orig/inst/vocals/lead/back/dry/phrase 由 Rust 流式 Range 直给；name=accomp 仍代理 Node worker）
// 仍留 Node：GET edit-spec（worker spec 频谱）、POST edit-phrase / edit-save / edit-auto /（edit.json 写）与换声桥（Batch 6）。
// 修音进程 edit_worker.py 的常驻管理与 studio.editRuntime 留到后面批次；这里只读文件，不启动任何 python 进程。

/// 2026-12-22 Batch 25：手写 base64 解码（只用于 f0 校验/容错）。
pub(crate) fn b64_decode(s: &str) -> Option<Vec<u8>> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut val = [255u8; 256];
    for (i, c) in T.iter().enumerate() { val[*c as usize] = i as u8; }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut buf = 0u32; let mut bits = 0u32;
    for ch in s.bytes() {
        if ch == b'=' || ch == b'\r' || ch == b'\n' || ch == b' ' { continue; }
        let v = val[ch as usize];
        if v == 255 { return None; }
        buf = (buf << 6) | v as u32; bits += 6;
        if bits >= 8 { bits -= 8; out.push(((buf >> bits) & 0xff) as u8); }
    }
    Some(out)
}

/// 2026-12-22 Batch 25：把 f0 统一成「裸 float32 小端数组」的 base64 并校验帧数：
/// - 前端传的裸 f32 数组（正常）；
/// - 兼容整个 .npy 文件（\x93NUMPY 头）的 base64：解析成裸 f32（以前会把 128 字节头当成 32 个垃圾帧 → 人声音高整体错位 0.32 s）；
/// - 帧数必须等于 edit/plan.npy 的帧数，否则 400 拒绝（不让人声在错位的音高上重唱）。
pub(crate) fn normalize_f0_b64(b64: &str, edit: &Path) -> Result<String, String> {
    let raw = b64_decode(b64.trim()).ok_or_else(|| "f0 base64 解不开".to_string())?;
    let data: Vec<u8>;
    if raw.starts_with(b"\x93NUMPY") {
        let major = raw.get(6).copied().unwrap_or(0);
        let (hs, hl) = if major == 1 {
            if raw.len() < 10 { return Err("f0 .npy 头坏了".into()); }
            (10usize, u16::from_le_bytes([raw[8], raw[9]]) as usize)
        } else {
            if raw.len() < 12 { return Err("f0 .npy 头坏了".into()); }
            (12usize, u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize)
        };
        let start = hs.checked_add(hl).ok_or("f0 .npy 头坏了")?;
        if start > raw.len() { return Err("f0 .npy 头坏了".into()); }
        let header = String::from_utf8_lossy(&raw[hs..start]);
        let body = &raw[start..];
        if header.contains("f4") {
            let n = body.len() / 4 * 4;
            data = body[..n].to_vec();
        } else if header.contains("f8") {
            let mut out = Vec::with_capacity(body.len() / 2);
            for ch in body.chunks_exact(8) {
                let v = f64::from_le_bytes([ch[0], ch[1], ch[2], ch[3], ch[4], ch[5], ch[6], ch[7]]);
                out.extend_from_slice(&(v as f32).to_le_bytes());
            }
            data = out;
        } else {
            return Err("f0 .npy 不是 f4/f8 格式".into());
        }
    } else {
        data = raw;
    }
    let frames = data.len() / 4;
    if frames == 0 { return Err("f0 是空的".into()); }
    if let Some((_, n)) = read_npy_f32(&edit.join("plan.npy")) {
        if n > 0 && frames != n {
            return Err(format!("f0 帧数不对：应为 {} 帧，收到 {} 帧（人声音高会错位，已拒绝）", n, frames));
        }
    }
    Ok(b64_encode(&data[..frames * 4]))
}

/// 当前声音模型档案（settings.voice → voices/<id>/voice.json）→ 精简的 range（音域）；没设过 → null。
pub(crate) fn current_voice_range(ctx: &Ctx) -> (String, String, serde_json::Value) {
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let vid = settings.get("voice").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let mut name = String::new();
    let mut range = serde_json::Value::Null;
    if !vid.is_empty() && !vid.contains("..") && !vid.contains('/') && !vid.contains('\\') {
        let p = dd.join("voices").join(&vid).join("voice.json");
        if let Ok(t) = fs::read_to_string(&p) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')) {
                name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                if let Some(rg) = v.get("range") {
                    if rg.get("lowMidi").is_some() && rg.get("highMidi").is_some() {
                        range = json!({
                            "lowMidi": rg.get("lowMidi"), "highMidi": rg.get("highMidi"),
                            "hasHoarse": rg.get("hoarse").map(|h| h.is_array()).unwrap_or(false),
                            "hoarseFrom": rg.get("hoarseFrom"),
                        });
                    }
                }
            }
        }
    }
    (vid, name, range)
}

/// GET /api/dsh-xiaoman-cover/voice-profile：当前声音模型的音域档案（修音页显示用）。
pub(crate) fn handle_voice_profile(stream: &mut TcpStream, ctx: &Ctx, head_only: bool) -> std::io::Result<()> {
    let (vid, name, range) = current_voice_range(ctx);
    write_json_ns(stream, 200, "OK", &json!({"ok": true, "voice": vid, "name": name, "range": range}), head_only)
}

/// POST /api/dsh-xiaoman-cover/voice-range {lowMidi, highMidi} 或 {clear:true}：给当前声音模型设置/清除舒适音域（MIDI：C4=60）。
/// 只改 lowMidi/highMidi（保留已有 hoarse 沙哑表）；没有沙哑表的声音模型不会自动移调（按哥哥要求）。返回更新后的 range。
pub(crate) fn handle_voice_range(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let vid = settings.get("voice").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if vid.is_empty() || vid.contains("..") || vid.contains('/') || vid.contains('\\') {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "还没选声音模型"}), head_only);
    }
    let p = dd.join("voices").join(&vid).join("voice.json");
    let Some(mut v) = fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok()) else {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "当前声音模型没有 voice.json 档案"}), head_only);
    };
    if b.get("clear") == Some(&json!(true)) {
        if let Some(o) = v.as_object_mut() { o.remove("range"); }
    } else {
        let lo = b.get("lowMidi").and_then(|x| x.as_f64());
        let hi = b.get("highMidi").and_then(|x| x.as_f64());
        let (Some(lo), Some(hi)) = (lo, hi) else {
            return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "要 lowMidi 和 highMidi（MIDI 音高，C4=60）"}), head_only);
        };
        if !(lo >= 30.0 && hi <= 96.0 && hi > lo) {
            return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "音域范围不对：lowMidi < highMidi，且在 30–96（F#1–C7）之间"}), head_only);
        }
        let mut rg = v.get("range").cloned().filter(|x| x.is_object()).unwrap_or_else(|| json!({}));
        if let Some(o) = rg.as_object_mut() {
            o.insert("lowMidi".into(), json!(lo)); o.insert("highMidi".into(), json!(hi));
        }
        if let Some(o) = v.as_object_mut() { o.insert("range".into(), rg); }
    }
    let txt = serde_json::to_string_pretty(&v).unwrap_or_default();
    if let Err(e) = fs::write(&p, txt) {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": format!("写 voice.json 失败：{}", e)}), head_only);
    }
    let rg = v.get("range").cloned().unwrap_or(serde_json::Value::Null);
    let mut out = json!({"ok": true, "voice": vid, "range": rg});
    if let Some(o) = rg.as_object() {
        out["range"] = json!({"lowMidi": o.get("lowMidi"), "highMidi": o.get("highMidi"), "hasHoarse": o.get("hoarse").map(|h| h.is_array()).unwrap_or(false)});
    }
    write_json_ns(stream, 200, "OK", &out, head_only)
}

pub(crate) fn b64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// 同 editor.ts readNpy：解析 .npy（1-D f4/f8）→ float32 小端字节（f8 先转 f32）+ 帧数。
/// Node 对 f4 直接 new Float32Array(body)（按本机小端解释原字节）；f8 → Float32Array.from(Float64Array) 转 f32。这里同样处理。
pub(crate) fn read_npy_f32(file: &Path) -> Option<(Vec<u8>, usize)> {
    let buf = fs::read(file).ok()?;
    if buf.len() < 10 || &buf[1..6] != b"NUMPY" {
        return None;
    }
    let major = buf[6];
    let (hdr_start, header_len) = if major == 1 {
        (10usize, u16::from_le_bytes([buf[8], buf[9]]) as usize)
    } else {
        if buf.len() < 12 {
            return None;
        }
        (12usize, u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]) as usize)
    };
    let start = hdr_start.checked_add(header_len)?;
    if start > buf.len() {
        return None;
    }
    let header = String::from_utf8_lossy(&buf[hdr_start..start]);
    // descr: 找 "'descr'" 后面第一个单引号串（如 '<f4' / '<f8'）
    let mut descr: Option<&str> = None;
    if let Some(i) = header.find("'descr'") {
        let rest = &header[i + 7..];
        if let Some(q1) = rest.find('\'') {
            let rest2 = &rest[q1 + 1..];
            if let Some(q2) = rest2.find('\'') {
                let s = &rest2[..q2];
                if s.contains("f4") {
                    descr = Some("f4");
                } else if s.contains("f8") {
                    descr = Some("f8");
                }
            }
        }
    }
    let body = &buf[start..];
    match descr {
        Some("f4") => {
            let frames = body.len() / 4;
            Some((body[..frames * 4].to_vec(), frames))
        }
        Some("f8") => {
            let n = body.len() / 8;
            let mut out: Vec<u8> = Vec::with_capacity(n * 4);
            for i in 0..n {
                let mut b = [0u8; 8];
                b.copy_from_slice(&body[i * 8..i * 8 + 8]);
                let f = f64::from_le_bytes(b) as f32;
                out.extend_from_slice(&f.to_le_bytes());
            }
            Some((out, n))
        }
        _ => None,
    }
}

/// 从任意 edit 目录读 edit.json（主轨 = <歌>/edit；第二声部轨 = <歌>/edit/duet2）。
fn read_edit_state_at(edit_dir: &Path) -> Option<serde_json::Value> {
    let raw = fs::read_to_string(edit_dir.join("edit.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let auto_key = num_or_zero(v.get("autoKey"));
    let key_val = match v.get("key") {
        None | Some(serde_json::Value::Null) => auto_key,
        Some(k) => num_or_zero(Some(k)),
    };
    let mut map = serde_json::Map::new();
    map.insert("format".into(), serde_json::Value::from(1));
    map.insert("autoKey".into(), num_value(auto_key));
    map.insert("key".into(), num_value(key_val));
    if let Some(ks) = v.get("keyScores") {
        map.insert("keyScores".into(), ks.clone());
    }
    let ops = match v.get("ops") {
        Some(serde_json::Value::Array(a)) => serde_json::Value::Array(a.clone()),
        _ => serde_json::Value::Array(Vec::new()),
    };
    map.insert("ops".into(), ops);
    Some(serde_json::Value::Object(map))
}

/// 同 editor.ts readEditState（edit.json → {format:1, autoKey, key, keyScores?, ops}）
pub(crate) fn read_edit_state(dir: &Path) -> Option<serde_json::Value> {
    read_edit_state_at(&dir.join("edit"))
}

/// 2026-01-01 对唱「两边都换」：第二声部（男声）的修音素材在 edit/duet2/{dry.flac,raw.npy,plan.npy,edit.json}
pub(crate) fn has_second_track(edit: &Path) -> bool {
    let d = edit.join("duet2");
    d.join("dry.flac").is_file() && d.join("plan.npy").is_file() && d.join("edit.json").is_file()
}

fn norm_track(track: &str) -> &'static str {
    match track.trim() {
        "second" | "2" | "duet2" => "second",
        _ => "main",
    }
}

fn edit_track_dir(edit: &Path, track: &str) -> Option<PathBuf> {
    match track {
        "second" => {
            if has_second_track(edit) { Some(edit.join("duet2")) } else { None }
        }
        _ => Some(edit.to_path_buf()),
    }
}

pub(crate) const EDIT_STEMS: [(&str, &str, &str); 6] = [
    ("orig", "orig.mp3", "audio/mpeg"),
    ("inst", "inst.mp3", "audio/mpeg"),
    ("vocals", "vocals.mp3", "audio/mpeg"),
    ("lead", "lead.mp3", "audio/mpeg"),
    ("back", "back.mp3", "audio/mpeg"),
    ("dry", "dry.flac", "audio/flac"),
];

/// 同 index.ts stemsIn(edit)：按固定顺序列出存在的分轨 key
pub(crate) fn stems_in(edit: &Path) -> Vec<String> {
    EDIT_STEMS.iter().filter(|(_, f, _)| edit.join(f).is_file()).map(|(k, _, _)| k.to_string()).collect()
}

/// 同 index.ts editable(id) 的校验部分（不取 studio.editRuntime）：错误 → (409, {ok:false,error,relearn})
pub(crate) fn editable_gate(ctx: &Ctx, id: &str) -> Result<(PathBuf, PathBuf), (u16, serde_json::Value)> {
    if !valid_id(id) {
        return Err((409, json!({"ok": false, "error": "bad id", "relearn": false})));
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let dirs = library_dirs(&dd, &settings);
    let Some(dir) = locate_dir(&dirs, id) else {
        return Err((409, json!({"ok": false, "error": "歌库里没有这首", "relearn": false})));
    };
    if !dir.starts_with(&dirs[0]) {
        return Err((409, json!({"ok": false, "error": "这首在只读的歌库目录里，修不了", "relearn": false})));
    }
    let edit = dir.join("edit");
    // 同 editor.ts hasEdit（2026-12-22）：dry.flac + edit.json 都要在
    if !(edit.join("dry.flac").is_file() && edit.join("edit.json").is_file()) {
        return Err((409, json!({"ok": false, "error": "这首是以前学的，没留下修音要用的分轨：重学一遍就能修", "relearn": true})));
    }
    Ok((dir, edit))
}

pub(crate) fn edit_runtime(ctx: &Ctx, dir: &Path, settings: &serde_json::Value) -> Result<crate::editor::WorkerRuntime, String> {
    use crate::editor::WorkerRuntime;
    let dd = data_dir(ctx);
    let dd_str = crate::studio::norm_path(&dd);
    let own = dir.join("recipe.json");
    let managed = own.is_file();
    let cfg_path: PathBuf = if managed {
        own
    } else {
        PathBuf::from(settings.get("config").and_then(|v| v.as_str()).unwrap_or("").trim())
    };
    let raw = fs::read_to_string(&cfg_path).map_err(|_| "找不到学这首歌时用的配置，修不了".to_string())?;
    let cfg: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|e| format!("配置读不了：{}", e))?;
    let py_cfg = |k: &str| cfg.get(k).and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty());
    let python = py_cfg("python").or_else(|| py_cfg("rvcPython")).unwrap_or_else(|| {
        if managed {
            crate::studio::norm_path(&crate::setup_base::setup_python(&dd.join("engine")))
        } else {
            settings.get("python").and_then(|v| v.as_str()).unwrap_or("").to_string()
        }
    });
    if python.is_empty() {
        return Err("找不到学这首歌时用的配置，修不了".to_string());
    }
    let env = crate::plan::process_env(settings, &dd_str, managed);
    Ok(WorkerRuntime { python, env, cfg: crate::studio::norm_path(&cfg_path) })
}

pub(crate) fn pitch_engine_script(ctx: &Ctx) -> String {
    crate::studio::norm_path(&ctx.runtime_dir.join("plugin").join("assets").join("sing").join("pitch_engine.py"))
}

pub(crate) fn ensure_bridge_for_edit(ctx: &Ctx, dd: &Path, settings: &serde_json::Value) {
    let _ = crate::bridge::ensure_bridge(&ctx.runtime_dir, dd, settings);
    // 2026-12-23 Batch 47：与学歌/重跑一致——ensure_voice_ckpt 拿不到时回退 settings.paths.svcCkpt（之前修音/重唱缺这个回退，settings.voice 失效时不切桥）。
    let ck = crate::bridge::ensure_voice_ckpt(dd, settings).or_else(|| {
        settings.pointer("/paths/svcCkpt").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    });
    if let Some(ck) = ck {
        let base = crate::studio::resolved_svc_url(settings, &crate::studio::norm_path(dd));
        let token = crate::bridge::read_bridge_token(dd);
        crate::bridge::sync_svc_model(&base, &token, &ck);
    }
}

pub(crate) fn measuring_set() -> &'static std::sync::Mutex<HashSet<String>> {
    static M: std::sync::OnceLock<std::sync::Mutex<HashSet<String>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

pub(crate) fn handle_edit(stream: &mut TcpStream, ctx: &Ctx, target: &str, headers: &[(String, String)], head_only: bool) -> std::io::Result<()> {
    let _ = headers;
    let id = query_param(target, "id").unwrap_or_default();
    let (dir, edit) = match editable_gate(ctx, &id) {
        Ok(v) => v,
        Err((st, j)) => return write_json(stream, st, "Conflict", &j, head_only),
    };
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let rt = match edit_runtime(ctx, &dir, &settings) {
        Ok(r) => r,
        Err(e) => return write_json(stream, 409, "Conflict", &json!({"ok": false, "error": e, "relearn": false}), head_only),
    };
    let track = norm_track(&query_param(target, "track").unwrap_or_default());
    let Some(tdir) = edit_track_dir(&edit, track) else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "这首没有这个声部轨"}), head_only);
    };
    let Some((raw_bytes, frames)) = read_npy_f32(&tdir.join("raw.npy")) else {
        // 没有 raw.npy：同 index.ts —— 后台起修音进程 info 现场测音高（同一个 id 不重复测），立即 202
        // 2027-01-02：edit_worker 的 info 要调换声桥的 /f0（原曲参考裁判）；这条 GET 路径以前没先起桥，
        // 桥没在跑时测量必失败/卡住，measuring 标记也永远不清（修音页/音高报告一直「正在测」）。
        // 测之前先和试听/保存一样把桥拉起来（已起到就复用）。
        ensure_bridge_for_edit(ctx, &dd, &settings);
        let mut to_spawn = false;
        if let Ok(mut g) = measuring_set().lock() {
            if g.insert(id.clone()) {
                to_spawn = true;
            }
        }
        if to_spawn {
            if let Some(w) = edit_worker() {
                let edit_s = crate::studio::norm_path(&tdir);
                let id2 = id.clone();
                let dir_s = edit_s.clone();
                let cfg_s = rt.cfg.clone();
                std::thread::spawn(move || {
                    let _ = w.call(&rt, &json!({"cmd": "info", "dir": dir_s, "cfg": cfg_s}));
                    if let Ok(mut g) = measuring_set().lock() {
                        g.remove(&id2);
                    }
                });
            }
        }
        return write_json_ns(stream, 202, "Accepted", &json!({"ok": false, "measuring": true, "error": "正在测这首歌的音高，第一次要一两分钟"}), head_only);
    };
    let plan = read_npy_f32(&tdir.join("plan.npy"));
    let Some(state) = read_edit_state_at(&tdir) else {
        return write_json(stream, 409, "Conflict", &json!({"ok": false, "error": "修音状态读不到（edit.json）", "relearn": false}), head_only);
    };
    let song = load_detail(&dir, &id).map(|(d, _)| d);
    let title = song.as_ref().and_then(|s| s.get("title")).and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| id.clone());
    let artist = song.as_ref().and_then(|s| s.get("artist")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let lyrics = song.as_ref().and_then(|s| s.get("lyrics")).cloned().unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
    let dur = ((frames as f64) / 100.0 * 10.0).round() / 10.0;
    let layers_val: Vec<serde_json::Value> = stems_in(&tdir).into_iter().map(serde_json::Value::String).collect();
    let second_ok = has_second_track(&edit);
    let mut tracks_val: Vec<serde_json::Value> = vec![json!({
        "id": "main",
        "label": if second_ok { "女声轨" } else { "人声轨" },
    })];
    if second_ok {
        tracks_val.push(json!({"id": "second", "label": "男声轨"}));
    }
    let body = json!({
        "ok": true, "id": id, "title": title, "artist": artist, "durationSec": num_value(dur), "frames": frames,
        "raw": b64_encode(&raw_bytes), "plan": plan.as_ref().map(|(b, _)| b64_encode(b)), "state": state,
        "lyrics": lyrics, "layers": layers_val,
        "track": track, "tracks": tracks_val,
    });
    // 同 index.ts：后台排 warm（准备声音模型与移调伴奏；首次试听要等它）—— 不阻塞响应
    if let Some(w) = edit_worker() {
        let edit_s = crate::studio::norm_path(&edit);
        let cfg_s = rt.cfg.clone();
        let key = state.get("key").cloned().unwrap_or(json!(0));
        std::thread::spawn(move || {
            let _ = w.call(&rt, &json!({"cmd": "warm", "dir": edit_s, "cfg": cfg_s, "key": key}));
        });
    }
    let s = body.to_string();
    write_raw(stream, 200, "OK", &[("Content-Type".to_string(), "application/json".to_string()), ("Cache-Control".to_string(), "no-store".to_string())], s.as_bytes(), head_only)
}

/// GET edit-spec?id=&layer= ：修音进程 spec 出频谱 PNG（edit_worker.py 缓存文件读出）。
pub(crate) fn handle_edit_spec(stream: &mut TcpStream, ctx: &Ctx, target: &str, head_only: bool) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    let layer = query_param(target, "layer").unwrap_or_else(|| "vocals".to_string());
    let track = norm_track(&query_param(target, "track").unwrap_or_default());
    let Some(layer_file) = EDIT_STEMS.iter().find(|(k, _, _)| *k == layer).map(|(_, f, _)| *f) else {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad layer"}), head_only);
    };
    let (dir, edit) = match editable_gate(ctx, &id) {
        Ok(v) => v,
        Err((_st, j)) => return write_json_ns(stream, 500, "Internal Server Error", &j, head_only),
    };
    let Some(tdir) = edit_track_dir(&edit, track) else {
        return write_json_ns(stream, 404, "Not Found", &json!({"ok": false, "error": "这首没有这个声部轨"}), head_only);
    };
    if !tdir.join(layer_file).is_file() {
        return write_json_ns(stream, 404, "Not Found", &json!({"ok": false, "error": "没有这个分轨"}), head_only);
    }
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let rt = match edit_runtime(ctx, &dir, &settings) {
        Ok(r) => r,
        Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    };
    let Some(w) = edit_worker() else {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "修音进程还没起"}), head_only);
    };
    match w.call(&rt, &json!({"cmd": "spec", "dir": crate::studio::norm_path(&tdir), "layer": layer})) {
        Ok(out) => {
            let file = out.get("file").and_then(|v| v.as_str()).unwrap_or("");
            match fs::read(file) {
                Ok(data) => write_raw(stream, 200, "OK", &[("Content-Type".to_string(), "image/png".to_string()), ("Cache-Control".to_string(), "private, max-age=600".to_string())], &data, head_only),
                Err(_) => write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "频谱文件没有生成"}), head_only),
            }
        }
        Err(e) => write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    }
}

/// GET edit-audio?id=&name= ：分轨音频（orig/inst/vocals/lead/back/dry/phrase/accomp）全部 Rust 直给（Range 流式）。
pub(crate) fn handle_edit_audio(stream: &mut TcpStream, ctx: &Ctx, target: &str, headers: &[(String, String)], head_only: bool) -> std::io::Result<()> {
    let id = query_param(target, "id").unwrap_or_default();
    let (dir, edit) = match editable_gate(ctx, &id) {
        Ok(v) => v,
        Err((st, j)) => return write_json(stream, st, "Conflict", &j, head_only),
    };
    let name = query_param(target, "name").unwrap_or_default();
    let track = norm_track(&query_param(target, "track").unwrap_or_default());
    let Some(tdir) = edit_track_dir(&edit, track) else {
        return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "这首没有这个声部轨"}), head_only);
    };
    if let Some((_, file, ctype)) = EDIT_STEMS.iter().find(|(k, _, _)| *k == name) {
        let p = tdir.join(file);
        if !p.is_file() {
            return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有这个分轨"}), head_only);
        }
        let range = headers.iter().find(|(k, _)| k == "range").map(|(_, v)| v.clone());
        return serve_file_range(stream, &p, range.as_deref(), ctype, "private, max-age=3600");
    }
    if name == "phrase" {
        let p = edit.join("phrase.wav");
        if !p.is_file() {
            return write_json(stream, 404, "Not Found", &json!({"ok": false, "error": "没有这个分轨"}), head_only);
        }
        let range = headers.iter().find(|(k, _)| k == "range").map(|(_, v)| v.clone());
        return serve_file_range(stream, &p, range.as_deref(), "audio/wav", "no-store");
    }
    if name == "accomp" {
        let dd = data_dir(ctx);
        let settings = read_settings(&dd);
        let rt = match edit_runtime(ctx, &dir, &settings) {
            Ok(r) => r,
            Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
        };
        let Some(w) = edit_worker() else {
            return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "修音进程还没起"}), head_only);
        };
        let key: f64 = query_param(target, "key").and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0);
        let keyv = if key.is_finite() && key != 0.0 { num_value(key) } else { json!(0) };
        match w.call(&rt, &json!({"cmd": "accomp", "dir": crate::studio::norm_path(&edit), "key": keyv})) {
            Ok(out) => {
                let file = out.get("file").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if !Path::new(&file).is_file() {
                    return write_json_ns(stream, 404, "Not Found", &json!({"ok": false, "error": "没有这个分轨"}), head_only);
                }
                let range = headers.iter().find(|(k, _)| k == "range").map(|(_, v)| v.clone());
                return serve_file_range(stream, Path::new(&file), range.as_deref(), "audio/mpeg", "private, max-age=3600");
            }
            Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
        }
    }
    write_json(stream, 400, "Bad Request", &json!({"ok": false, "error": "bad name"}), head_only)
}

/// 同 index.ts edit-phrase：确保桥 → editable → f0（body.f0 或 ops 经 pitch_engine apply-ops）→ edit_worker phrase → {ok,start,end,renderSec}。
pub(crate) fn handle_edit_phrase(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let (dir, edit) = match editable_gate(ctx, id) {
        Ok(v) => v,
        Err((st, j)) => return write_json_ns(stream, st, "Conflict", &j, head_only),
    };
    let track = norm_track(b.get("track").and_then(|v| v.as_str()).unwrap_or("main"));
    let Some(tdir) = edit_track_dir(&edit, track) else {
        return write_json_ns(stream, 404, "Not Found", &json!({"ok": false, "error": "这首没有这个声部轨"}), head_only);
    };
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    ensure_bridge_for_edit(ctx, &dd, &settings);
    let rt = match edit_runtime(ctx, &dir, &settings) {
        Ok(r) => r,
        Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    };
    let mut f0: Option<String> = b.get("f0").and_then(|v| v.as_str()).filter(|s| s.len() < 4_000_000).map(|s| s.to_string());
    if let Some(ops) = b.get("ops").and_then(|v| v.as_array()) {
        let Some((raw, _)) = read_npy_f32(&tdir.join("raw.npy")) else {
            return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "这首的音高读不到"}), head_only);
        };
        let plan = read_npy_f32(&tdir.join("plan.npy")).map(|(p, _)| p);
        let ops_slice = serde_json::Value::Array(ops.iter().take(2000).cloned().collect());
        match crate::editor::apply_ops_with_engine(&rt.python, &pitch_engine_script(ctx), &rt.env, &raw, plan.as_deref(), &ops_slice, None) {
            Ok((bytes, _)) => f0 = Some(b64_encode(&bytes)),
            Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
        }
    }
    let start = js_number(b.get("start"));
    let end = js_number(b.get("end"));
    let Some(f0) = f0 else {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "要渲染哪一段？"}), head_only);
    };
    let f0 = match normalize_f0_b64(&f0, &tdir) {
        Ok(v) => v,
        Err(e) => return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
    };
    if !(end > start) {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "要渲染哪一段？"}), head_only);
    }
    let end2 = end.min(start + 60.0);
    let key = js_number(b.get("key"));
    let keyv = if key.is_finite() && key != 0.0 { num_value(key) } else { json!(0) };
    let Some(w) = edit_worker() else {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "修音进程还没起"}), head_only);
    };
    let msg = json!({"cmd": "phrase", "dir": crate::studio::norm_path(&edit), "cfg": rt.cfg.clone(), "start": num_value(start), "end": num_value(end2), "f0": f0, "key": keyv, "track": track});
    match w.call(&rt, &msg) {
        Ok(out) => write_json_ns(stream, 200, "OK", &json!({"ok": true, "start": out.get("start").cloned().unwrap_or(json!(0)), "end": out.get("end").cloned().unwrap_or(json!(0)), "renderSec": out.get("renderSec").cloned().unwrap_or(json!(0))}), head_only),
        Err(e) => write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    }
}

/// 同 index.ts edit-save：确保桥 → editable → f0（body.f0 或 ops 算）→ 写 edit.json（key 截 ±24 整数、ops 最多 2000）→ edit_worker save → 异步 stopBridge。
pub(crate) fn handle_edit_save(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let (dir, edit) = match editable_gate(ctx, id) {
        Ok(v) => v,
        Err((st, j)) => return write_json(stream, st, "Conflict", &j, head_only),
    };
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    // 2026-12-22 Batch 13：起桥/sync 模型（几秒）挪到后台重唱线程里（见下），路由先秒回 started；有手动 ops 时后面 apply-ops 自己不需要桥
    let rt = match edit_runtime(ctx, &dir, &settings) {
        Ok(r) => r,
        Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    };
    let mut f0: Option<String> = b.get("f0").and_then(|v| v.as_str()).filter(|s| s.len() < 4_000_000).map(|s| s.to_string());
    // 2026-12-22 Batch 13：ops 是空数组时不用再调 pitch 引擎 apply-ops（省 ~6 秒，点击后立刻进重唱任务）；有手动改动才重算 f0
    if let Some(ops) = b.get("ops").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
        let Some((raw, _)) = read_npy_f32(&edit.join("raw.npy")) else {
            return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "这首的音高读不到"}), head_only);
        };
        let plan = read_npy_f32(&edit.join("plan.npy")).map(|(p, _)| p);
        let ops_slice = serde_json::Value::Array(ops.iter().take(2000).cloned().collect());
        match crate::editor::apply_ops_with_engine(&rt.python, &pitch_engine_script(ctx), &rt.env, &raw, plan.as_deref(), &ops_slice, None) {
            Ok((bytes, _)) => f0 = Some(b64_encode(&bytes)),
            Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
        }
    }
    let Some(f0) = f0 else {
        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "没有音高"}), head_only);
    };
    // 2026-12-22 Batch 25：f0 统一成裸 f32（兼容 .npy 文件 base64）并校验帧数 == edit/plan.npy 帧数，不对 → 400
    let f0 = match normalize_f0_b64(&f0, &edit) {
        Ok(v) => v,
        Err(e) => return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
    };
    // 2026-01-01 对唱「两边都换」第二声部：f0/ops 与主轨同样处理（独立 raw/plan），保存时交给 worker 一起重新修音换声
    let mut second_f0: Option<String> = None;
    let mut second_ops: Option<Vec<serde_json::Value>> = None;
    if let Some(so) = b.get("second").filter(|v| v.is_object()) {
        if has_second_track(&edit) {
            let sdir = edit.join("duet2");
            let mut sf0: Option<String> = so.get("f0").and_then(|v| v.as_str()).filter(|s| s.len() < 4_000_000).map(|s| s.to_string());
            if let Some(ops) = so.get("ops").and_then(|v| v.as_array()) {
                second_ops = Some(ops.iter().take(2000).cloned().collect());
                if !ops.is_empty() {
                    let Some((raw2, _)) = read_npy_f32(&sdir.join("raw.npy")) else {
                        return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "第二声部的音高读不到"}), head_only);
                    };
                    let plan2 = read_npy_f32(&sdir.join("plan.npy")).map(|(p, _)| p);
                    let ops_slice = serde_json::Value::Array(ops.iter().take(2000).cloned().collect());
                    match crate::editor::apply_ops_with_engine(&rt.python, &pitch_engine_script(ctx), &rt.env, &raw2, plan2.as_deref(), &ops_slice, None) {
                        Ok((bytes, _)) => sf0 = Some(b64_encode(&bytes)),
                        Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
                    }
                }
            }
            let Some(sf0) = sf0 else {
                return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": "第二声部没有音高"}), head_only);
            };
            match normalize_f0_b64(&sf0, &sdir) {
                Ok(v) => second_f0 = Some(v),
                Err(e) => return write_json_ns(stream, 400, "Bad Request", &json!({"ok": false, "error": e}), head_only),
            }
        }
    }
    let kn = js_number(b.get("key"));
    let key = if kn.is_finite() { kn.round().clamp(-24.0, 24.0) } else { 0.0 };
    let state = read_edit_state(&dir).unwrap_or_else(|| json!({"format": 1, "autoKey": 0, "key": 0, "ops": []}));
    let mut new_state = state.clone();
    if let Some(o) = new_state.as_object_mut() {
        o.insert("key".into(), num_value(key));
        if let Some(ops) = b.get("ops").and_then(|v| v.as_array()) {
            o.insert("ops".into(), serde_json::Value::Array(ops.iter().take(2000).cloned().collect()));
        }
    }
    // 2026-12-23 Batch 45（P2-8）：先做前置检查再落盘 edit.json —— 正在学/重唱或修音进程没起时返回失败，用户的音高改动不写盘（之前先写盘后检查，提示失败但改动已生效）。
    if let Some(pre) = crate::learner_svc::global() {
        if pre.any_active() {
            return write_json_ns(stream, 409, "Conflict", &json!({"ok": false, "error": "有歌正在学/重跑/重唱，等它完成再点保存重唱"}), head_only);
        }
    }
    if edit_worker().is_none() {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "修音进程还没起"}), head_only);
    }
    if let Err(e) = crate::editor::write_edit_state(&dir, &new_state) {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": format!("写 edit.json 失败：{}", e)}), head_only);
    }
    if second_f0.is_some() {
        let sdir = edit.join("duet2");
        let st2 = read_edit_state_at(&sdir).unwrap_or_else(|| json!({"format": 1, "autoKey": 0, "key": 0, "ops": []}));
        let mut ns2 = st2.clone();
        if let Some(o) = ns2.as_object_mut() {
            o.insert("key".into(), num_value(key));
            if let Some(ops) = second_ops.clone() {
                o.insert("ops".into(), serde_json::Value::Array(ops));
            }
        }
        if let Err(e) = fs::write(sdir.join("edit.json"), ns2.to_string()) {
            return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": format!("写第二声部 edit.json 失败：{}", e)}), head_only);
        }
    }
    let Some(w) = edit_worker() else {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "修音进程还没起"}), head_only);
    };
    // 2026-12-22 Batch 13：整首重唱改成后台任务——立刻返回 {ok:true, started:true, jobId}，学歌进度页（jobs）能看到 running→done/failed；
    // 换声+伴奏移调+混音约 2–3 分钟，之前同步等待时页面没有任何进度反馈。
    let song_meta: serde_json::Value = fs::read_to_string(dir.join("song.json")).ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_else(|| json!({}));
    let title = song_meta.get("title").and_then(|v| v.as_str()).filter(|t| !t.is_empty()).map(|t| t.to_string()).unwrap_or_else(|| id.to_string());
    let artist = song_meta.get("artist").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let Some(svc) = crate::learner_svc::global() else {
        return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": "学习任务服务还没就绪"}), head_only);
    };
    if !svc.resing_start(&id, &title, &artist) {
        return write_json_ns(stream, 409, "Conflict", &json!({"ok": false, "error": "有歌正在学/重跑/重唱，等它完成再点保存重唱"}), head_only);
    }
    let mut msg = json!({"cmd": "save", "dir": crate::studio::norm_path(&edit), "cfg": rt.cfg.clone(), "f0": f0, "key": num_value(key)});
    if let Some(sf0) = second_f0 {
        msg["second"] = json!({"dir": crate::studio::norm_path(&edit.join("duet2")), "f0": sf0});
    }
    let rt_dir = ctx.runtime_dir.clone();
    let dd2 = dd.clone();
    let settings2 = settings.clone();
    let sid: String = id.to_string();
    std::thread::spawn(move || {
        use std::sync::atomic::{AtomicBool, Ordering};
        let done = Arc::new(AtomicBool::new(false));
        let (d2, s2, sid2) = (done.clone(), svc.clone(), sid.clone());
        // 估算进度：换声约 2 分钟 → 每 4 秒 +0.03，封顶 0.92（真实阶段只有「整首重唱中」和完成/失败两个确定时刻）
        let ticker = std::thread::spawn(move || {
            let mut p = 0.02f64;
            while !d2.load(Ordering::SeqCst) {
                for _ in 0..4 {
                    if d2.load(Ordering::SeqCst) { return; }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
                if d2.load(Ordering::SeqCst) { break; }
                p = (p + 0.03).min(0.92);
                s2.resing_progress(&sid2, p);
            }
        });
        let ctx2 = Ctx { runtime_dir: rt_dir };
        ensure_bridge_for_edit(&ctx2, &dd2, &settings2);
        match w.call(&rt, &msg) {
            Ok(_) => {
                done.store(true, Ordering::SeqCst);
                let _ = ticker.join();
                // 2026-12-23 Batch 32：先停桥再标 done —— 否则外部（薄 DSH 插件/自动重试）看到 done 立刻发起下一次重唱并拉起桥时，
                // 这一次的 stop_bridge 刚好把桥停掉 → 下一次 save 报 URLError 连接被拒（连续两次修音的竞态）。
                // 2026-12-23 Batch 45：只有没有学歌/重跑任务排队或运行时才停桥（互斥；即便有也留着给它用）。
                if !svc.learner_active() { let _ = crate::bridge::stop_bridge(&settings2, &dd2); }
                svc.resing_done(&sid);
            }
            Err(e) => {
                done.store(true, Ordering::SeqCst);
                let _ = ticker.join();
                let tail: String = e.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect();
                if !svc.learner_active() { let _ = crate::bridge::stop_bridge(&settings2, &dd2); }
                svc.resing_failed(&sid, &tail);
            }
        }
    });
    write_json_ns(stream, 200, "OK", &json!({"ok": true, "started": true, "jobId": id, "title": title}), head_only)
}

/// 同 index.ts edit-auto：pitch_engine auto（缺 raw 先 analyze）→ {ok, plan: base64 f32, report}。
pub(crate) fn handle_edit_auto(stream: &mut TcpStream, ctx: &Ctx, body: &[u8], head_only: bool) -> std::io::Result<()> {
    let b = json_body(body);
    let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let (dir, edit) = match editable_gate(ctx, id) {
        Ok(v) => v,
        Err((st, j)) => return write_json_ns(stream, if st == 409 { 500 } else { st }, "Internal Server Error", &json!({"ok": false, "error": j.get("error").cloned().unwrap_or(json!(""))}), head_only),
    };
    let track = norm_track(b.get("track").and_then(|v| v.as_str()).unwrap_or("main"));
    let Some(tdir) = edit_track_dir(&edit, track) else {
        return write_json_ns(stream, 404, "Not Found", &json!({"ok": false, "error": "这首没有这个声部轨"}), head_only);
    };
    let dd = data_dir(ctx);
    let settings = read_settings(&dd);
    let rt = match edit_runtime(ctx, &dir, &settings) {
        Ok(r) => r,
        Err(e) => return write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    };
    let params = b.get("params").filter(|v| v.is_object() || v.is_array()).cloned();
    match crate::editor::auto_tune_with_engine(&rt.python, &pitch_engine_script(ctx), &rt.env, &tdir, params.as_ref(), None) {
        Ok((plan, report)) => write_json_ns(stream, 200, "OK", &json!({"ok": true, "plan": b64_encode(&plan), "report": report}), head_only),
        Err(e) => write_json_ns(stream, 500, "Internal Server Error", &json!({"ok": false, "error": e}), head_only),
    }
}
