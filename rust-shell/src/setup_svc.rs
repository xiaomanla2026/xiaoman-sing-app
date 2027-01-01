//! 2026-12-22 Phase 3 · Batch 8c：pretrain-download 后台安装（installPretrainOnce 的 Rust 版：curl 逐源下载 → 大小校验 → 学歌环境 torch 解 .sf_dlc → staged 校验 → 原子换入）。
//! 简化点：未迁 downloadAny 的分片多镜像测速（按 pretrainUrls 顺序逐个 curl 重试）；结果写 <home>/setup-pretrain.log。

#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::{setup_base, studio, trainer};

static INFLIGHT: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// 每个音色一把安装锁：/voice-download 与一键准备(含学歌自动补件) 同时装同一个音色时串行，后到的等装完直接复用。
static VOICE_LOCKS: Mutex<Option<HashMap<String, std::sync::Arc<Mutex<()>>>>> = Mutex::new(None);

fn voice_lock(vid: &str) -> std::sync::Arc<Mutex<()>> {
    let mut g = VOICE_LOCKS.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashMap::new).entry(vid.to_string()).or_insert_with(|| std::sync::Arc::new(Mutex::new(()))).clone()
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

fn log(home: &Path, msg: &str) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(home.join("setup-pretrain.log")) {
        let _ = writeln!(f, "{} {}", now_ms(), msg);
    }
}

pub(crate) fn curl_bin() -> &'static str { if cfg!(windows) { "curl.exe" } else { "curl" } }

fn curl_download(url: &str, dest: &Path) -> Result<(), String> {
    let mut c = Command::new(curl_bin());
    // 2027-01-01：以前没有超时/限速——GitHub 代理一抽风（连上但不传数据）就会无限挂着。
    // 现在：连接 15s 超时；45 秒平均低于 30KB/s 或总耗时超 15 分钟就放弃这个源，交给下一个镜像。
    c.args(["-L", "--fail", "--retry", "1", "--retry-delay", "1", "--connect-timeout", "15", "--max-time", "900", "--speed-limit", "30000", "--speed-time", "45", "-sS", "-o"]);
    c.arg(dest).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let st = c.status().map_err(|e| e.to_string())?;
    if st.success() { Ok(()) } else { Err(format!("curl 退出码 {:?}", st.code())) }
}

fn install_pretrain_once(home: &Path, id: &str) {
    let res = (|| -> Result<String, String> {
        let Some(size) = setup_base::pretrain_size_for(id) else {
            return Ok(format!("不认识底模 {}，跳过", id));
        };
        let svc = home.join("svc");
        if !svc.join("ddsp").join("vocoder.py").exists() {
            return Ok("换声引擎没装，底模先跳过".to_string());
        }
        let dir = svc.join("pretrain");
        let dest = dir.join(format!("{}.pt", id));
        if setup_base::pretrain_size_ok(&dest, size) {
            return Ok(format!("{} 已经在了", id));
        }
        let py = setup_base::setup_python(&home.join("engine"));
        if !py.exists() {
            return Err("底模要先装好学歌环境（PyTorch）再装".to_string());
        }
        let _ = fs::remove_file(&dest);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let tag = format!("{}-{}", std::process::id(), now_ms());
        let zip = home.join(format!("{}.{}.sf_dlc", id, tag));
        let staged = PathBuf::from(format!("{}.part-{}", dest.to_string_lossy(), tag));
        let run = || -> Result<(), String> {
            let mut ok = false;
            let mut last = String::new();
            for u in setup_base::pretrain_urls(id) {
                let _ = fs::remove_file(&zip);
                if let Err(e) = curl_download(&u, &zip) { last = e; continue; }
                match fs::metadata(&zip) {
                    Ok(m) if (m.len() as i128 - size as i128).abs() <= 65536 => { ok = true; break; }
                    Ok(m) => last = format!("底模包大小不对（{} / {}）", m.len(), size),
                    Err(e) => last = e.to_string(),
                }
            }
            if !ok { return Err(format!("下载失败：{}", last)); }
            let code = "import sys, torch; d = torch.load(sys.argv[1], map_location=\"cpu\", weights_only=False); torch.save(d[\"files\"][\"model_0.pt\"], sys.argv[2])";
            let mut c = Command::new(&py);
            c.args(["-c", code]).arg(&zip).arg(&staged).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                c.creation_flags(0x0800_0000);
            }
            let st = c.status().map_err(|e| e.to_string())?;
            if !st.success() { return Err("解包失败（torch 提取 model_0.pt）".to_string()); }
            let sz = fs::metadata(&staged).map(|m| m.len()).unwrap_or(0);
            if (sz as i128 - size as i128).abs() > 65536 {
                return Err(format!("底模解包大小不对（{} / {}）", sz, size));
            }
            let _ = fs::remove_file(&dest);
            fs::rename(&staged, &dest).map_err(|e| e.to_string())?;
            Ok(())
        };
        let r = run();
        let _ = fs::remove_file(&staged);
        let _ = fs::remove_file(&zip);
        r.map(|_| format!("底模就位（{}）", id))
    })();
    let msg = match res { Ok(m) => m, Err(e) => format!("底模没下成或校验失败：{}", e.chars().rev().take(240).collect::<String>().chars().rev().collect::<String>()) };
    log(home, &msg);
    if let Ok(mut g) = INFLIGHT.lock() {
        if let Some(s) = g.as_mut() { s.remove(id); }
    }
}

/// POST /pretrain-download {id} → (status, json)。缺 id → 400 缺 id；否则后台起（同 id 在装不重复），立即 {ok:true,started:true}。
pub fn handle_pretrain_download(runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let id = body.get("id").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).unwrap_or_default();
    if id.is_empty() {
        return (400, json!({"ok": false, "error": "缺 id"}));
    }
    let _ = runtime_dir;
    {
        let mut g = INFLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        let setg = g.get_or_insert_with(HashSet::new);
        if setg.contains(&id) {
            return (200, json!({"ok": true, "started": true}));
        }
        setg.insert(id.clone());
    }
    let home = data_dir.to_path_buf();
    let id2 = id.clone();
    std::thread::spawn(move || install_pretrain_once(&home, &id2));
    let _ = studio::norm_path(data_dir);
    let _ = trainer::PRETRAIN_PACKS;
    (200, json!({"ok": true, "started": true}))
}

// ====================== 人声模型 / 换声音色（2027-01-01 货架化） ======================
// 默认音色 = 小满（DDSP-SVC 6.3 · 3000 步）：一键准备装上它，准备完就能直接翻唱（不用再选声音）。
// 货架「人声模型」里另有：opencpop-专业女声（1500步）、nansheng-tenor2（男声），以及社区训练的 DDSP-SVC 6.3 音色（Hugging Face 作者页）。
pub const DEFAULT_VOICE_ID: &str = "xiaoman-dsvc";
pub const DEFAULT_VOICE_NAME: &str = "小满（DDSP-SVC 6.3 · 3000 步）";
pub const FEMALE_VOICE_ID: &str = "opencpop-1500";
pub const FEMALE_VOICE_NAME: &str = "opencpop-专业女声（1500步）";
pub const MALE_VOICE_ID: &str = "nansheng-tenor2";
pub const MALE_VOICE_NAME: &str = "nansheng-tenor2（男声）";
pub const VOICE_REPO_CN: &str = "https://modelscope.cn/api/v1/models/xiaomanla2026/xiaoman-voice/repo?Revision=master&FilePath=";
pub const VOICE_REPO_INTL: &str = "https://modelscope.ai/api/v1/models/xiaomanla2026/xiaoman-voice/repo?Revision=master&FilePath=";

#[derive(Clone, Copy)]
pub enum VoiceRepo {
    /// xiaoman-voice 仓（ModelScope 国内 + 国际站）
    ModelScope,
    /// Hugging Face 的作者仓库（hf-mirror 国内镜像 + huggingface 两个源）
    Hf(&'static str),
}

pub struct VoiceDef {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub license: &'static str,
    pub source: &'static str,
    pub official: bool,
    pub repo: VoiceRepo,
    /// 仓里 checkpoint 的文件名（下载后统一存为 voices/<id>/model.pth）
    pub model_key: &'static str,
    pub model_size: u64,
    pub model_sha: &'static str,
    /// 仓里 config.yaml 的路径（下载后存为 voices/<id>/config.yaml）
    pub config_key: &'static str,
    pub config_size: u64,
    pub config_sha: &'static str,
}

/// 货架「人声模型」清单。前三项是官方/自有音色；后面是社区模型（作者页许可，只做下载指引，不随软件分发）。
/// 社区模型来自 Hugging Face 作者页（hw-mirror 国内镜像）：shape 与本机 DDSP-SVC 6.3 引擎同构（n_chans/n_layers 写在各 config.yaml）。
pub const VOICE_SHELF: &[VoiceDef] = &[
    VoiceDef {
        id: DEFAULT_VOICE_ID,
        name: DEFAULT_VOICE_NAME,
        desc: "默认音色：小满自己的声音（DDSP-SVC 6.3 训练 3000 步）；一键准备会装好它，装完就能直接翻唱。",
        license: "小满的歌自有音色（随软件/插件下载）",
        source: "ModelScope xiaomanla2026/xiaoman-voice",
        official: true,
        repo: VoiceRepo::ModelScope,
        model_key: "model_3000.pt",
        model_size: 1_037_295_771,
        model_sha: "98dc105b0f25c259546b0db2bf68f7b6d490109414da843860eaf83a4586f046",
        config_key: "config.yaml",
        config_size: 1_178,
        config_sha: "1ee17c37223ddc54d339a53f3604f0f35bb023093e1f2930660d90982868c697",
    },
    VoiceDef {
        id: FEMALE_VOICE_ID,
        name: FEMALE_VOICE_NAME,
        desc: "opencpop 专业女声（DDSP-SVC 6.3 训练 1500 步），干净清亮、适合流行歌；想换女声时可以在货架下载后选用。",
        license: "小满的歌自有音色（随软件/插件下载）",
        source: "ModelScope xiaomanla2026/xiaoman-voice",
        official: true,
        repo: VoiceRepo::ModelScope,
        model_key: "opencpop-1500/model.pth",
        model_size: 1_037_295_771,
        model_sha: "064b61fedbf57882b8076b10608aba043e882114e1aadce703d6a36a8622bb79",
        config_key: "opencpop-1500/config.yaml",
        config_size: 1_080,
        config_sha: "26faf78b4e2a6a5cdf0dde48cebd5015e3840c2a0ce781ba6dec3d666fda071a",
    },
    VoiceDef {
        id: MALE_VOICE_ID,
        name: MALE_VOICE_NAME,
        desc: "男声音色 nansheng-tenor2：对唱「两个声部一起换 / 只换男声」时用；平时可以按需下载，货架里也可以直接下。",
        license: "小满的歌自有音色（随软件/插件下载）",
        source: "ModelScope xiaomanla2026/xiaoman-voice",
        official: true,
        repo: VoiceRepo::ModelScope,
        model_key: "nansheng-tenor2/model.pth",
        model_size: 1_037_295_771,
        model_sha: "82aad9fe054c04d558c5c711be2d828fd4f46634a76dddea654bdecd3e6b69d0",
        config_key: "nansheng-tenor2/config.yaml",
        config_size: 1_082,
        config_sha: "7bd3e7cf70e59bf2089cd52e326f18c0fd7732779c14e39500233915bdbdae5f",
    },
    VoiceDef {
        id: "kokkoro",
        name: "可可萝（DDSP-SVC 6.3 社区模型）",
        desc: "公主连结 可可萝 中文音色，作者 yuier0721（推荐 model_600 推理）；中文语音训练，唱中文歌音准较稳、音质稍毛（可配合修音）。约 220 MB。",
        license: "MIT · yuier0721/DDSP-SVC_6.3_pcr-kokkoro_1.0",
        source: "https://huggingface.co/yuier0721/DDSP-SVC_6.3_pcr-kokkoro_1.0",
        official: false,
        repo: VoiceRepo::Hf("yuier0721/DDSP-SVC_6.3_pcr-kokkoro_1.0"),
        model_key: "model_600.pt",
        model_size: 219_737_099,
        model_sha: "849602d00943b24c1b16a3772717ccf3fb6bdaa534e502bcce4fa8416a5bb3ad",
        config_key: "config.yaml",
        config_size: 1_228,
        config_sha: "7cb2f627879e3e96c9895fd1cfca723684b84c0822ef9bd97aa2939679a5c8b3",
    },
    VoiceDef {
        id: "sakiko",
        name: "丰川祥子（DDSP-SVC 6.3 社区模型）",
        desc: "MyGO!!!!! / Ave Mujica 丰川祥子 角色音色，作者 TogetsuDo（社区训练 10 万步，日文为主）。约 220 MB。",
        license: "作者页许可（license: other；非官方社区模型，仅限合法合规范围使用）",
        source: "https://huggingface.co/TogetsuDo/sakiko-ddsp-svc-6.3",
        official: false,
        repo: VoiceRepo::Hf("TogetsuDo/sakiko-ddsp-svc-6.3"),
        model_key: "sakiko.pt",
        model_size: 219_737_603,
        model_sha: "3023012dfe0d0a5034cec8e2394788c16c10bd8d226d81f3b037e3158a3ceadf",
        config_key: "config.yaml",
        config_size: 1_082,
        config_sha: "5663203319aaf208f292ad1ef7506faa7132e5857f38838f2bbfecc61423dd08",
    },
    VoiceDef {
        id: "amiya",
        name: "阿米娅（DDSP-SVC 6.3 社区模型）",
        desc: "明日方舟 阿米娅 角色音色，作者 TogetsuDo（中/日文社区模型）。约 220 MB。",
        license: "作者页许可（license: other；非官方社区模型，仅限合法合规范围使用）",
        source: "https://huggingface.co/TogetsuDo/amiya-ddsp-svc-6.3",
        official: false,
        repo: VoiceRepo::Hf("TogetsuDo/amiya-ddsp-svc-6.3"),
        model_key: "amiya.pt",
        model_size: 219_737_603,
        model_sha: "244d716e6f83928116c8ba141d7c32bff0e588da3edf91475002516e47d9d6de",
        config_key: "config.yaml",
        config_size: 2_041,
        config_sha: "a34660109b7f30c424cda69930e9ad86075094db8901decd40205a0521f4b518",
    },
    VoiceDef {
        id: "teio",
        name: "东海帝皇（DDSP-SVC 6.3 社区模型）",
        desc: "赛马娘 Pretty Derby 东海帝皇 角色音色，作者 TogetsuDo（日/中文社区模型）。约 220 MB。",
        license: "作者页许可（license: other；非官方社区模型，仅限合法合规范围使用）",
        source: "https://huggingface.co/TogetsuDo/teio-ddsp-svc-6.3",
        official: false,
        repo: VoiceRepo::Hf("TogetsuDo/teio-ddsp-svc-6.3"),
        model_key: "teio.pt",
        model_size: 219_737_603,
        model_sha: "2bfdfef81085a489d43de870cd9cc481205e639574db4221393877e1a02132e9",
        config_key: "config.yaml",
        config_size: 2_038,
        config_sha: "22c92dfe1a92cc4a78bee8e6a73174926492be85ac28e82aae552adff48ad1e5",
    },
];

pub fn voice_def(id: &str) -> Option<&'static VoiceDef> {
    VOICE_SHELF.iter().find(|d| d.id == id)
}

/// 某个货架音色是否已就位：voices/<id>/{model.pth（大小对）, config.yaml（大小+SHA 对）, voice.json} 都在。
pub fn voice_def_ready(home: &Path, def: &VoiceDef) -> bool {
    let vd = home.join("voices").join(def.id);
    fs::metadata(vd.join("model.pth")).map(|m| m.is_file() && m.len() == def.model_size).unwrap_or(false)
        && setup_base::verify_file(&vd.join("config.yaml"), def.config_size, Some(def.config_sha))
        && vd.join("voice.json").exists()
}

fn voice_urls(repo: &VoiceRepo, key: &str) -> Vec<String> {
    match repo {
        VoiceRepo::ModelScope => vec![format!("{}{}", VOICE_REPO_CN, key), format!("{}{}", VOICE_REPO_INTL, key)],
        VoiceRepo::Hf(r) => vec![
            format!("https://hf-mirror.com/{}/resolve/main/{}", r, key),
            format!("https://huggingface.co/{}/resolve/main/{}", r, key),
        ],
    }
}

fn download_verified(urls: &[String], dest: &Path, size: u64, sha: &str) -> Result<(), String> {
    let part = PathBuf::from(format!("{}.part-{}", dest.to_string_lossy(), now_ms()));
    let mut last = String::new();
    for u in urls {
        let _ = fs::remove_file(&part);
        if let Err(e) = curl_download(u, &part) { last = e; continue; }
        if setup_base::verify_file(&part, size, Some(sha)) {
            if let Some(parent) = dest.parent() { let _ = fs::create_dir_all(parent); }
            let _ = fs::remove_file(dest);
            if fs::rename(&part, dest).is_ok() { return Ok(()); }
            last = "rename 失败".to_string();
        } else {
            last = format!("校验没过（大小或 sha256 不对，期望 {} 字节）", size);
        }
        let _ = fs::remove_file(&part);
    }
    let _ = fs::remove_file(&part);
    Err(format!("下载/校验失败：{}", last))
}

/// 音色下载进度在 shelf_svc busy 表里的键（studio 的 officialVoices 读取同一键）。
pub fn voice_dl_key(vid: &str) -> String { format!("voice:{}", vid) }

/// 带进度的下载：源顺序试，下到 <dest>.part，校验大小+SHA-256；进度写 busy[pid]（shelf_svc::fetch_file）。
fn download_verified_progress(urls: &[String], dest: &Path, size: u64, sha: &str, pid: &str, base: u64, total: u64, fname: &str) -> Result<(), String> {
    let part = PathBuf::from(format!("{}.part", dest.to_string_lossy()));
    let mut last = String::new();
    for u in urls {
        let _ = fs::remove_file(&part);
        match crate::shelf_svc::fetch_file(pid, u, dest, size, sha, base, total, fname) {
            Ok(()) => return Ok(()),
            Err(e) => { last = e; }
        }
    }
    let _ = fs::remove_file(&part);
    Err(format!("下载/校验失败：{}", last))
}

/// 任意已导入/训练音色是否存在（voices/<id>/model.pth 非空）。
pub fn voice_present(home: &Path, id: &str) -> bool {
    let id = id.trim();
    if id.is_empty() || id.chars().count() > 60 || id.contains('/') || id.contains('\\') || id.contains("..") { return false; }
    fs::metadata(home.join("voices").join(id).join("model.pth")).map(|m| m.is_file() && m.len() > 0).unwrap_or(false)
}

/// 声音库里是否至少有一个可用音色（model.pth + voice.json）。
pub fn any_voice_ready(home: &Path) -> bool {
    fs::read_dir(home.join("voices")).map(|rd| rd.flatten().any(|e| {
        let p = e.path();
        p.is_dir() && p.join("model.pth").is_file() && p.join("voice.json").is_file()
    })).unwrap_or(false)
}

fn ensure_voice_import(home: &Path, vid: &str) {
    let vd = home.join("voices").join(vid);
    let dir = home.join("svc").join("exp").join("voice-import").join(vid);
    if fs::create_dir_all(&dir).is_err() { return; }
    let dst = dir.join("model.pth");
    // 2027-01-01：按大小+mtime 对齐（之前只判 !exists，旧版/半截 copy 不会被刷新）
    let need_model = match (fs::metadata(vd.join("model.pth")).ok(), fs::metadata(&dst).ok()) {
        (Some(a), Some(b)) => a.len() != b.len() || a.modified().ok() != b.modified().ok(),
        (Some(_), None) => true,
        _ => false,
    };
    if need_model {
        let _ = fs::remove_file(&dst);
        if fs::hard_link(vd.join("model.pth"), &dst).is_err() {
            let _ = fs::copy(vd.join("model.pth"), &dst);
        }
    }
    let cfg_src = vd.join("config.yaml");
    let cfg_dst = dir.join("config.yaml");
    if cfg_src.is_file() {
        let same = match (fs::read(&cfg_src).ok(), fs::read(&cfg_dst).ok()) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        };
        if !same { let _ = fs::copy(&cfg_src, &cfg_dst); }
    }
}

/// 默认音色（小满 3000 步）是否已就位。
pub fn default_voice_ready(home: &Path) -> bool {
    voice_def(DEFAULT_VOICE_ID).map(|d| voice_def_ready(home, d)).unwrap_or(false)
}

/// 官方女声 opencpop-专业女声（1500步）是否已就位。
pub fn female_voice_ready(home: &Path) -> bool {
    voice_def(FEMALE_VOICE_ID).map(|d| voice_def_ready(home, d)).unwrap_or(false)
}

/// 男声音色 nansheng-tenor2 是否已就位（元数据大小判断 + config SHA；不再每次对 1GB 模型做 SHA-256）。
pub fn male_voice_ready(home: &Path) -> bool {
    voice_def(MALE_VOICE_ID).map(|d| voice_def_ready(home, d)).unwrap_or(false)
}

/// 通用安装：voices/<id>/{model.pth, config.yaml, voice.json} + svc/exp/voice-import/<id>/ 链接。
/// 严格校验大小+SHA-256，进度写 busy["voice:<id>"]；已就位直接返回不联网。
pub fn install_voice_def(home: &Path, def: &VoiceDef) -> Result<String, String> {
    let lk = voice_lock(def.id);
    let _serial = lk.lock().unwrap_or_else(|e| e.into_inner());
    let pid = voice_dl_key(def.id);
    crate::shelf_svc::finish_task(&pid, None);
    let res = (|| -> Result<String, String> {
        if voice_def_ready(home, def) {
            ensure_voice_import(home, def.id);
            return Ok(format!("音色已经在（{}）", def.name));
        }
        let vd = home.join("voices").join(def.id);
        fs::create_dir_all(&vd).map_err(|e| e.to_string())?;
        let model = vd.join("model.pth");
        let total = def.model_size + def.config_size;
        if !setup_base::verify_file(&model, def.model_size, Some(def.model_sha)) {
            download_verified_progress(&voice_urls(&def.repo, def.model_key), &model, def.model_size, def.model_sha, &pid, 0, total, "model.pth")?;
        }
        let cfg = vd.join("config.yaml");
        if !setup_base::verify_file(&cfg, def.config_size, Some(def.config_sha)) {
            download_verified_progress(&voice_urls(&def.repo, def.config_key), &cfg, def.config_size, def.config_sha, &pid, def.model_size, total, "config.yaml")?;
        }
        let vj = vd.join("voice.json");
        if !vj.is_file() {
            let meta = json!({"name": def.name, "addedAt": now_ms()});
            fs::write(&vj, serde_json::to_string_pretty(&meta).unwrap_or_default()).map_err(|e| e.to_string())?;
        }
        ensure_voice_import(home, def.id);
        Ok(format!("音色装好了（{}）", def.name))
    })();
    crate::shelf_svc::finish_task(&pid, res.as_ref().err().cloned());
    res
}

/// 默认音色（小满 3000 步）：一键准备装上它。
pub fn install_default_voice(home: &Path) -> Result<String, String> {
    let def = voice_def(DEFAULT_VOICE_ID).ok_or_else(|| "默认音色清单缺失".to_string())?;
    install_voice_def(home, def)
}

/// 官方女声 opencpop-专业女声（1500步）。
pub fn install_female_voice(home: &Path) -> Result<String, String> {
    let def = voice_def(FEMALE_VOICE_ID).ok_or_else(|| "官方女声清单缺失".to_string())?;
    install_voice_def(home, def)
}

/// 男声音色 nansheng-tenor2（按需 / 货架下载）。
pub fn install_male_voice(home: &Path) -> Result<String, String> {
    let def = voice_def(MALE_VOICE_ID).ok_or_else(|| "男声音色清单缺失".to_string())?;
    install_voice_def(home, def)
}

/// 按 id 装货架上的任意音色（官方 or 社区模型）。
pub fn install_voice_by_id(home: &Path, vid: &str) -> Result<String, String> {
    let def = voice_def(vid).ok_or_else(|| format!("不认识这个音色：{}", vid))?;
    install_voice_def(home, def)
}

/// POST /voice-download {id}：后台按需下载货架音色（默认小满 / 女声 / 男声 / 社区模型），立即返回。
/// 兼容旧别名：default→默认(小满)、male→男声、female→opencpop 专业女声。
pub fn handle_voice_download(_runtime_dir: &Path, data_dir: &Path, body: &Value) -> (u16, Value) {
    let raw = body.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
    let vid = match raw {
        "default" => DEFAULT_VOICE_ID,
        "male" => MALE_VOICE_ID,
        "female" => FEMALE_VOICE_ID,
        other => other,
    };
    if voice_def(vid).is_none() {
        return (400, json!({"ok": false, "error": "不认识这个音色"}));
    }
    let key = format!("voice-dl:{}", vid);
    {
        let mut g = INFLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        let setg = g.get_or_insert_with(HashSet::new);
        if setg.contains(&key) {
            return (200, json!({"ok": true, "started": true}));
        }
        setg.insert(key.clone());
    }
    let home = data_dir.to_path_buf();
    let vid_s = vid.to_string();
    std::thread::spawn(move || {
        let _ = install_voice_by_id(&home, &vid_s);
        if let Ok(mut g) = INFLIGHT.lock() {
            if let Some(setg) = g.as_mut() { setg.remove(&key); }
        }
    });
    (200, json!({"ok": true, "started": true}))
}



// ====================== Batch 8f：OpenTune 安装基础件（installOpenTune 的 Rust 版；尚未接路由） ======================
pub const OPENTUNE_FILES: [(&str, u64, &str); 5] = [
    ("OpenTune.exe", 39339520, "ad4919ba321d2bb278d41fa8453c83d4958809e9e7f2f0705fc43c9f8f470fc9"),
    ("OpenTuneOnnxRuntime_1_24_4.dll", 17328152, "e7eedec6a6f26dc39dc948276a75ef6d2bee3fff944d874ceed0bbd3b97bff40"),
    ("DirectML.dll", 18527776, "9c9e6d822561c6c41b90e6994b3e8857cf1d66dbfb1e0c4c799c7c89b4e92da1"),
    ("fcpe.onnx", 43340548, "013b507acd406de122b61ee497300ac6be082511101bc2136b886e48d9737e5d"),
    ("hifigan.onnx", 56616643, "b297c0c790dbcfe6b2123d87cc20bf8718969f91ffa3170a198c8fb53686155d"),
];
pub const OPENTUNE_REPO: &str = "https://modelscope.cn/api/v1/models/xiaomanla2026/opentune-control/repo?Revision=master&FilePath=";
pub const OPENTUNE_REPO_INTL: &str = "https://modelscope.ai/api/v1/models/xiaomanla2026/opentune-control/repo?Revision=master&FilePath=";

/// 同 installOpenTune：Windows 专用；`<home>/opentune/OpenTune.exe` 校验通过 → 「已经装好了」；
/// 否则建目录，逐个文件：已校验通过跳过；否则国内源→国际源下载并严格校验大小+SHA-256；返回「装好了 N 个文件：<dir>」。
/// 非 Windows 返回 Err（调用方按 TS 记 skipped「OpenTune 只提供 Windows 版本，这台机器跳过」）。
pub fn install_opentune(home: &Path) -> Result<String, String> {
    if !cfg!(windows) {
        return Err("OpenTune 只提供 Windows 版本，这台机器跳过".to_string());
    }
    let dir = home.join("opentune");
    let exe = dir.join("OpenTune.exe");
    let (_n0, s0, h0) = OPENTUNE_FILES[0];
    if setup_base::verify_file(&exe, s0, Some(h0)) {
        return Ok("已经装好了".to_string());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut done = 0;
    for (name, size, sha) in OPENTUNE_FILES {
        let dest = dir.join(name);
        if setup_base::verify_file(&dest, size, Some(sha)) {
            done += 1;
            continue;
        }
        let urls = [format!("{}{}", OPENTUNE_REPO, name), format!("{}{}", OPENTUNE_REPO_INTL, name)];
        if let Err(e) = download_verified(&urls, &dest, size, sha) {
            return Err(format!("{} 校验没过（大小或 sha256 不对），删掉重下：{}", name, e));
        }
        if !setup_base::verify_file(&dest, size, Some(sha)) {
            return Err(format!("{} 校验没过（大小或 sha256 不对），删掉重下", name));
        }
        done += 1;
    }
    Ok(format!("装好了 {} 个文件：{}", done, studio::norm_path(&dir)))
}

// ====================== Batch 8g：分离模型安装基础件（installSep 的 Rust 版；尚未接 Setup 主控） ======================
pub enum SetupOutcome {
    Done(String),
    Skipped(String),
    Failed(String),
}

pub const SEP_FILES: [(&str, u64, &str, &[&str]); 6] = [
    ("logic_roformer.pt", 699446752, "57c4a987b7e99b4d313018eabf7a8b7b585bfbb64e809657a7e94faede62333a", &[
        "https://hf-mirror.com/ChenTechnology/logic_bsroformer/resolve/main/logic_roformer.pt",
        "https://huggingface.co/ChenTechnology/logic_bsroformer/resolve/main/logic_roformer.pt"]),
    ("dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt", 913107578, "9262877b87e9ebb0fb808a456b0a411fa677f5df31c8383c1254af531c078970", &[
        "https://hf-mirror.com/anvuew/dereverb_mel_band_roformer/resolve/main/dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt",
        "https://huggingface.co/anvuew/dereverb_mel_band_roformer/resolve/main/dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt"]),
    ("MelBandRoformer.ckpt", 913106900, "87201f4d31afb5bc79993230fc49446918425574db48c01c405e44f365c7559e", &[
        "https://hf-mirror.com/KimberleyJSN/melbandroformer/resolve/main/MelBandRoformer.ckpt",
        "https://huggingface.co/KimberleyJSN/melbandroformer/resolve/main/MelBandRoformer.ckpt"]),
    ("config_vocals_mel_band_roformer_kj.yaml", 1721, "f63f38eb1e6e40a7db0dade714a5ae257555dd8748f4e774eae8679275a81926", &[
        "https://gh-proxy.com/https://raw.githubusercontent.com/ZFTurbo/Music-Source-Separation-Training/main/configs/KimberleyJensen/config_vocals_mel_band_roformer_kj.yaml",
        "https://ghfast.top/https://raw.githubusercontent.com/ZFTurbo/Music-Source-Separation-Training/main/configs/KimberleyJensen/config_vocals_mel_band_roformer_kj.yaml",
        "https://raw.githubusercontent.com/ZFTurbo/Music-Source-Separation-Training/main/configs/KimberleyJensen/config_vocals_mel_band_roformer_kj.yaml"]),
    ("mel_band_roformer_karaoke_becruily.ckpt", 1719139254, "d3aa262ac01df870b9fc033e9c7b6cad33fe04fc9c148b6c40841326a515a0e0", &[
        "https://hf-mirror.com/becruily/mel-band-roformer-karaoke/resolve/main/mel_band_roformer_karaoke_becruily.ckpt",
        "https://huggingface.co/becruily/mel-band-roformer-karaoke/resolve/main/mel_band_roformer_karaoke_becruily.ckpt"]),
    ("config_karaoke_becruily.yaml", 1724, "cd37b0dcc285fc22d88090415722ac7127ee1d9ea2f3346c3b8d8fcc61e0c74b", &[
        "https://hf-mirror.com/becruily/mel-band-roformer-karaoke/resolve/main/config_karaoke_becruily.yaml",
        "https://huggingface.co/becruily/mel-band-roformer-karaoke/resolve/main/config_karaoke_becruily.yaml"]),
];

pub(crate) fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let p = e.path();
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir_all(&p, &to)?;
        } else {
            fs::copy(&p, &to)?;
        }
    }
    Ok(())
}

/// 同 installSep：把插件包 assets/msst 的代码与缺失 configs 复制到 <home>/msst；需要权重时逐个下载 SEP_FILES 并严格校验大小+SHA-256。
/// opts: want_weights（默认 true）、picked_dir（用户在一键准备里选的目标父目录 → <picked>/msst）、user_dir（设置里填的 MSST 目录）。
pub fn install_sep(home: &Path, assets_msst: &Path, want_weights: bool, picked_dir: Option<&str>, user_dir: Option<&str>) -> SetupOutcome {
    let picked = picked_dir.unwrap_or("").trim();
    let dir = if picked.is_empty() { home.join("msst") } else { Path::new(picked).join("msst") };
    let user = user_dir.unwrap_or("").trim();
    if picked.is_empty() && !user.is_empty() && Path::new(user) != dir.as_path() && Path::new(user).join("inference.py").exists() && Path::new(user).join("pretrain").exists() {
        return SetupOutcome::Done(format!("用你自己的 MSST 目录（{}），不重复装", user));
    }
    if assets_msst.exists() {
        let cfg_src = assets_msst.join("configs");
        if cfg_src.exists() {
            let cfg_dst = dir.join("configs");
            let _ = fs::create_dir_all(&cfg_dst);
            if let Ok(rd) = fs::read_dir(&cfg_src) {
                for e in rd.flatten() {
                    let to = cfg_dst.join(e.file_name());
                    if !to.exists() {
                        let _ = fs::copy(e.path(), to);
                    }
                }
            }
        }
    }
    let pretrain = dir.join("pretrain");
    let code_ok = dir.join("inference.py").exists() && dir.join("utils").exists() && dir.join("models").exists();
    let models_ok = || SEP_FILES.iter().all(|(name, size, sha, _)| setup_base::verify_file(&pretrain.join(name), *size, Some(sha)));
    if code_ok && (!want_weights || models_ok()) {
        return SetupOutcome::Done(if want_weights { "分离模型已经装好（分离 + 拆主唱 + 去混响）" } else { "分离代码已经放好（权重用配方自带的小模型）" }.to_string());
    }
    if !assets_msst.exists() {
        return SetupOutcome::Skipped("插件包里没带 assets/msst，这个版本装不了分离模型".to_string());
    }
    let _ = fs::create_dir_all(&pretrain);
    if !code_ok {
        if let Err(e) = copy_dir_all(assets_msst, &dir) {
            return SetupOutcome::Failed(format!("分离模型没装成：{}（可以重试一键准备）", e));
        }
    }
    if !want_weights {
        return SetupOutcome::Done("分离代码放好（快速/轻量配方只下载小模型，不装六轨那 1.8 GB）".to_string());
    }
    for (name, size, sha, urls) in SEP_FILES {
        let to = pretrain.join(name);
        if setup_base::verify_file(&to, size, Some(sha)) {
            continue;
        }
        let us: Vec<String> = urls.iter().map(|s| s.to_string()).collect();
        if let Err(e) = download_verified(&us, &to, size, sha) {
            let tail: String = { let c: Vec<char> = e.chars().collect(); c[c.len().saturating_sub(200)..].iter().collect() };
            return SetupOutcome::Failed(format!("分离模型没装成：{}（可以重试一键准备）", tail));
        }
    }
    SetupOutcome::Done("分离（含六轨）+ 拆主唱 + 去混响（约 4.2 GB，装在数据目录）".to_string())
}

// ====================== Batch 8h：听词组件安装基础件（installAsr 的 Windows 版；尚未接 Setup 主控） ======================
#[cfg(windows)]
pub const AUDIOCPP_SIZE: u64 = 87_148_788;
#[cfg(not(windows))]
pub const AUDIOCPP_SIZE: u64 = 91_554_076;
#[cfg(windows)]
pub const AUDIOCPP_SHA256: &str = "94c6e1df6d98176eb5f0e3ad6c16e419f548bce3c65ccd8da97abf4c3966a7aa";
#[cfg(not(windows))]
pub const AUDIOCPP_SHA256: &str = "0c37d0bb525408def9835421974c522d40f0e89c3f19f664e030391b8680d735";
#[cfg(windows)]
pub const AUDIOCPP_URLS: [&str; 5] = [
    "https://modelscope.cn/api/v1/models/xiaomanla2026/xiaoman-sing-app/repo?Revision=master&FilePath=third-party%2Faudio.cpp%2Fv0.9.6%2Faudio-v0.9.6-bin-windows-x64-vulkan.zip",
    "https://modelscope.ai/api/v1/models/xiaomanla2026/xiaoman-sing-app/repo?Revision=master&FilePath=third-party%2Faudio.cpp%2Fv0.9.6%2Faudio-v0.9.6-bin-windows-x64-vulkan.zip",
    "https://ghfast.top/https://github.com/0xShug0/audio.cpp/releases/download/v0.9.6/audio-v0.9.6-bin-windows-x64-vulkan.zip",
    "https://github.com/0xShug0/audio.cpp/releases/download/v0.9.6/audio-v0.9.6-bin-windows-x64-vulkan.zip",
    "https://gh-proxy.com/https://github.com/0xShug0/audio.cpp/releases/download/v0.9.6/audio-v0.9.6-bin-windows-x64-vulkan.zip",
];
#[cfg(not(windows))]
pub const AUDIOCPP_URLS: [&str; 3] = [
    "https://ghfast.top/https://github.com/0xShug0/audio.cpp/releases/download/v0.9.8/audio-v0.9.8-bin-ubuntu-x64-vulkan-portable.tar.gz",
    "https://gh-proxy.com/https://github.com/0xShug0/audio.cpp/releases/download/v0.9.8/audio-v0.9.8-bin-ubuntu-x64-vulkan-portable.tar.gz",
    "https://github.com/0xShug0/audio.cpp/releases/download/v0.9.8/audio-v0.9.8-bin-ubuntu-x64-vulkan-portable.tar.gz",
];
pub const ASR_MODELS: [(&str, u64, &str, &[&str]); 2] = [
    ("qwen3-asr-1.7b-q8_0.gguf", 2473017600, "3bc2462eca3a3a8f56abcd860d0943ffdc0546547dde55a9d08589607d6f3936", &[
        "https://modelscope.cn/models/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ASR-1.7B-GGUF/qwen3-asr-1.7b-q8_0.gguf",
        "https://modelscope.ai/models/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ASR-1.7B-GGUF/qwen3-asr-1.7b-q8_0.gguf",
        "https://hf-mirror.com/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ASR-1.7B-GGUF/qwen3-asr-1.7b-q8_0.gguf",
        "https://huggingface.co/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ASR-1.7B-GGUF/qwen3-asr-1.7b-q8_0.gguf"]),
    ("qwen3-forced-aligner-0.6b-q8_0.gguf", 1142622368, "d37d7be5f34ee71a495fe7f391267f1cab88e91b7b7b257df07061eecdea936e", &[
        "https://modelscope.cn/models/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ForcedAligner-0.6B-GGUF/qwen3-forced-aligner-0.6b-q8_0.gguf",
        "https://modelscope.ai/models/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ForcedAligner-0.6B-GGUF/qwen3-forced-aligner-0.6b-q8_0.gguf",
        "https://hf-mirror.com/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ForcedAligner-0.6B-GGUF/qwen3-forced-aligner-0.6b-q8_0.gguf",
        "https://huggingface.co/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ForcedAligner-0.6B-GGUF/qwen3-forced-aligner-0.6b-q8_0.gguf"]),
];
pub const ASR_CLI_NAME: &str = if cfg!(windows) { "audiocpp_cli.exe" } else { "audiocpp_cli" };

/// 同 installAsr（Windows 版）：设置里已配好三件套并都在 → done；否则 `dir`（opts.dir/trim 非空则 <dir>/asr，否则 <home>/asr）下
/// 检查 `audiocpp_cli.exe` + 两个 gguf 的大小/SHA-256；运行包缺失则严格校验下载 zip 并用 PowerShell Expand-Archive 解到 dir（删 zip，校验可执行文件在）；逐个下载缺的 gguf 严格校验。
/// 任何失败 → Skipped（不影响学歌，会回落 whisper）；成功 → Done。
pub fn install_asr(home: &Path, opts_dir: Option<&str>, asr_paths_configured: bool) -> SetupOutcome {
    let dir = match opts_dir.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(p) => Path::new(p).join("asr"),
        None => home.join("asr"),
    };
    if asr_paths_configured {
        return SetupOutcome::Done("设置里已经配好听词路径，不用再下".to_string());
    }
    let exe = dir.join(ASR_CLI_NAME);
    let models_ok = || ASR_MODELS.iter().all(|(n, sz, sha, _)| setup_base::verify_file(&dir.join(n), *sz, Some(sha)));
    if exe.exists() && models_ok() {
        return SetupOutcome::Done("听词组件已经装好（Qwen3-ASR）".to_string());
    }
    let run = || -> Result<(), String> {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        if !exe.exists() {
            let archive = home.join(if cfg!(windows) { "audiocpp.zip" } else { "audiocpp.tar.gz" });
            let urls: Vec<String> = AUDIOCPP_URLS.iter().map(|s| s.to_string()).collect();
            download_verified(&urls, &archive, AUDIOCPP_SIZE, AUDIOCPP_SHA256)
                .map_err(|_| format!("AudioCPP 运行包校验不通过（大小或 sha256 不对，期望 {} 字节）", AUDIOCPP_SIZE))?;
            if cfg!(windows) {
                let mut c = Command::new("powershell.exe");
                c.args(["-NoProfile", "-NonInteractive", "-Command", "Expand-Archive -LiteralPath $env:XM_ASR_ARCHIVE -DestinationPath $env:XM_ASR_DEST -Force"]);
                c.env("XM_ASR_ARCHIVE", &archive).env("XM_ASR_DEST", &dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    c.creation_flags(0x0800_0000);
                }
                let st = c.status().map_err(|e| e.to_string())?;
                if !st.success() { return Err("解压 audio.cpp 运行包失败".to_string()); }
            } else {
                let st = Command::new("tar").arg("xzf").arg(&archive).arg("-C").arg(&dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| e.to_string())?;
                if !st.success() { return Err("解压 audio.cpp 运行包失败".to_string()); }
            }
            let _ = fs::remove_file(&archive);
            if !exe.exists() { return Err(format!("压缩包里没找到 {}", ASR_CLI_NAME)); }
        }
        for (name, size, sha, urls) in ASR_MODELS {
            let to = dir.join(name);
            if setup_base::verify_file(&to, size, Some(sha)) { continue; }
            let us: Vec<String> = urls.iter().map(|s| s.to_string()).collect();
            download_verified(&us, &to, size, sha)?;
        }
        Ok(())
    };
    match run() {
        Ok(()) => SetupOutcome::Done("Qwen3-ASR 1.7B + ForcedAligner 0.6B + audio.cpp（听词/对时间走 GPU）".to_string()),
        Err(e) => {
            let tail: String = { let c: Vec<char> = e.chars().collect(); c[c.len().saturating_sub(200)..].iter().collect() };
            SetupOutcome::Skipped(format!("没装成：{}（不影响学歌，会回落 whisper）", tail))
        }
    }
}

// ====================== Batch 8i：换声桥/引擎脚本安装基础件（installBridgeCtx 的 Rust 版核心；尚未接 Setup 主控） ======================
fn copy_if_changed(src: &Path, dst: &Path, retries: u32) -> std::io::Result<bool> {
    let want = fs::read(src)?;
    if let Ok(old) = fs::read(dst) {
        if old == want { return Ok(false); }
    }
    let mut last_err = None;
    for i in 0..retries.max(1) {
        match fs::copy(src, dst) {
            Ok(_) => return Ok(true),
            Err(e) => { last_err = Some(e); std::thread::sleep(std::time::Duration::from_millis(80)); if i + 1 == retries.max(1) { break; } }
        }
    }
    Err(last_err.unwrap())
}

/// 同 installBridgeCtx 的文件部分 + Rust 桥启动：
///  - 若 <home>/svc 存在：把插件 bridge/ 的 ddsp63_server.py、f0_server.py 覆盖进 svc/；把插件 assets/pitch/ 递归覆盖到 svc/pitch/（忽略失败）；
///  - 若插件包缺 bridge/server.mjs → Skipped「插件包里没有 bridge/，跳过（不影响学歌，会用原声）」；
///  - 把 bridge/ 下 server.mjs、ddsp63_server.py、f0_server.py、README.md（存在才）复制到 <home>/bridge/，内容相同不重写（EBUSY 重试 8×80ms）；
///  - 文件有变化且之前有自己的桥在跑：先 stop_bridge（防旧代码/旧端口被复用）；
///  - start=false：只放文件，返回 Done「换声桥文件就位（学歌/修音重唱时才启动）」；start=true：调 bridge::ensure_bridge（Rust 桥）并按其返回文案 Done/Failed。
pub fn install_bridge(home: &Path, runtime_dir: &Path, start: bool) -> SetupOutcome {
    let plugin = runtime_dir.join("plugin");
    let src_bridge = plugin.join("bridge");
    let dst = home.join("bridge");
    let svc_dir = home.join("svc");
    if svc_dir.exists() {
        for f in ["ddsp63_server.py", "f0_server.py"] {
            let s = src_bridge.join(f);
            if s.exists() {
                let _ = fs::copy(&s, svc_dir.join(f));
            }
        }
        let pitch = plugin.join("assets").join("pitch");
        if pitch.exists() {
            let _ = copy_dir_all(&pitch, &svc_dir.join("pitch"));
        }
    }
    // 2026-12-22 Batch 8：插件包不再带 Node 桥 server.mjs（换声桥已是同一个 exe 的 --svc-bridge Rust 实现）；只复制桥的 Python 引擎脚本与说明
    if !src_bridge.join("ddsp63_server.py").exists() && !src_bridge.join("f0_server.py").exists() {
        return SetupOutcome::Skipped("插件包里没有 bridge/，跳过（不影响学歌，会用原声）".to_string());
    }
    if let Err(e) = fs::create_dir_all(&dst) {
        return SetupOutcome::Failed(format!("桥起不来：{}", e));
    }
    let mut changed = false;
    for f in ["ddsp63_server.py", "f0_server.py", "README.md"] {
        let s = src_bridge.join(f);
        if !s.exists() { continue; }
        match copy_if_changed(&s, &dst.join(f), 8) {
            Ok(true) => changed = true,
            Ok(false) => {}
            Err(e) => return SetupOutcome::Failed(format!("换声桥文件写不进去：{}", e)),
        }
    }
    let settings = studio::load_settings(home, runtime_dir);
    if changed {
        let _ = crate::bridge::stop_bridge(&settings, home);
    }
    if !start {
        return SetupOutcome::Done("换声桥文件就位（学歌/修音重唱时才启动）".to_string());
    }
    let msg = crate::bridge::ensure_bridge(runtime_dir, home, &settings);
    if msg.contains("没能起来") || msg.contains("起不来") || msg.contains("没找到") {
        SetupOutcome::Failed(msg)
    } else {
        SetupOutcome::Done(msg)
    }
}

// ====================== Batch 8j：uv 安装基础件（installUv 的 Windows 版；尚未接 Setup 主控） ======================
fn find_file_named(root: &Path, name: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(root).ok()?;
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        if p.is_dir() {
            if let Some(hit) = find_file_named(&p, name) { return Some(hit); }
        } else if p.file_name().and_then(|n| n.to_str()) == Some(name) {
            return Some(p);
        }
    }
    None
}

/// 同 Setup.installUv（Windows 版）：<root>/uv.exe 已存在 → 「已经有了」；
/// 否则 curl 取清华源 https://pypi.tuna.tsinghua.edu.cn/simple/uv/ 的 HTML，按 TS 规则找最后一个含 win_amd64 的 uv-<ver>-py3-none-*.whl 链接（href="…"，取 <ver>），
/// 下载 wheel（curl --max-time 180）→ PowerShell Expand-Archive 解压到临时目录 → 找 scripts/uv.exe → 写到 <root>/uv.exe → 清理；返回「uv <ver>」。
pub fn install_uv(root: &Path) -> Result<String, String> {
    let uv_name = if cfg!(windows) { "uv.exe" } else { "uv" };
    let uv = root.join(uv_name);
    if uv.exists() {
        return Ok("已经有了".to_string());
    }
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let index_url = "https://pypi.tuna.tsinghua.edu.cn/simple/uv/";
    let index = root.join("uv-index.tmp.html");
    curl_download(index_url, &index).map_err(|e| format!("清华源索引拉不到：{}", e))?;
    let html = fs::read_to_string(&index).unwrap_or_default();
    let _ = fs::remove_file(&index);
    // 手写等价于 /href="([^"]+\/(uv-([\d.]+)-py3-none-[^"#]*?\.whl))(#[^"]*)?"/g 再 filter 含 win_amd64 取最后一个
    let mut last: Option<(String, String)> = None; // (href, version)
    let bytes = html.as_bytes();
    let mut pos = 0usize;
    while let Some(i) = html[pos..].find("href=\"") {
        let start = pos + i + 6;
        let Some(j) = html[start..].find('"') else { break; };
        let href = &html[start..start + j];
        pos = start + j + 1;
        let _clean = href.split('#').next().unwrap_or(href);
        if let Some(slash) = _clean.rfind('/') {
            let fname = &_clean[slash + 1..];
            if fname.starts_with("uv-") && fname.contains("-py3-none-") && fname.ends_with(".whl") {
                let ver = fname.trim_start_matches("uv-").split("-py3-none-").next().unwrap_or("").to_string();
                let url = if _clean.starts_with("http") { _clean.to_string() } else if _clean.starts_with('/') { format!("https://pypi.tuna.tsinghua.edu.cn{}", _clean) } else { format!("https://pypi.tuna.tsinghua.edu.cn/simple/uv/{}", _clean) };
                let ok_plat = if cfg!(windows) { url.contains("win_amd64") || fname.contains("win_amd64") } else { fname.contains("manylinux") && fname.contains("x86_64") && !fname.contains("musllinux") };
                if ok_plat {
                    last = Some((url, ver));
                }
            }
        }
        let _ = bytes;
    }
    let Some((url, ver)) = last else {
        return Err(format!("清华源上找不到 uv 的安装包（{}）", if cfg!(windows) { "win_amd64" } else { "manylinux x86_64" }));
    };
    let wheel = root.join("uv-wheel.tmp.whl");
    let wheel_zip = root.join("uv-wheel.tmp.zip");
    let extract = root.join("uv-extract.tmp");
    let _ = fs::remove_dir_all(&extract);
    let _ = fs::remove_file(&wheel);
    let _ = fs::remove_file(&wheel_zip);
    let r = (|| -> Result<(), String> {
        curl_download(&url, &wheel)?;
        // PowerShell Expand-Archive 只认 .zip 扩展名（.whl 会直接报「不是支持的存档文件格式」）：复制一份同内容的 .zip 再解压
        fs::copy(&wheel, &wheel_zip).map_err(|e| format!("准备 uv wheel 失败：{}", e))?;
        #[cfg(windows)]
        {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive", "-Command", "Expand-Archive -LiteralPath $env:XM_UV_WHEEL -DestinationPath $env:XM_UV_DEST -Force"]);
            c.env("XM_UV_WHEEL", &wheel_zip).env("XM_UV_DEST", &extract).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
            let st = c.status().map_err(|e| e.to_string())?;
            if !st.success() { return Err("解压 uv wheel 失败".to_string()); }
        }
        #[cfg(not(windows))]
        {
            let st = Command::new("unzip").args(["-q", "-o"]).arg(&wheel).arg("-d").arg(&extract).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| e.to_string())?;
            if !st.success() { return Err("解压 uv wheel 失败".to_string()); }
        }
        let Some(bin) = find_file_named(&extract, uv_name) else { return Err("uv 安装包里没找到 uv".to_string()); };
        fs::copy(&bin, &uv).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&uv, fs::Permissions::from_mode(0o755));
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&extract);
    let _ = fs::remove_file(&wheel);
    let _ = fs::remove_file(&wheel_zip);
    r.map(|_| format!("uv {}", ver))
}

// ====================== Batch 8k：换声引擎安装（installSvcCtx 的 Rust 版） ======================
pub const TSINGHUA: &str = "https://pypi.tuna.tsinghua.edu.cn/simple";
pub const DDSP_SRC_URLS: [&str; 3] = [
    "https://gh-proxy.com/https://github.com/yxlllc/DDSP-SVC/archive/refs/heads/6.3.zip",
    "https://ghfast.top/https://github.com/yxlllc/DDSP-SVC/archive/refs/heads/6.3.zip",
    "https://github.com/yxlllc/DDSP-SVC/archive/refs/heads/6.3.zip",
];
pub const CONTENTVEC_URLS: [&str; 2] = [
    "https://hf-mirror.com/lengyue233/content-vec-best/resolve/main/pytorch_model.bin",
    "https://huggingface.co/lengyue233/content-vec-best/resolve/main/pytorch_model.bin",
];
pub const CONTENTVEC_SIZE: u64 = 378_342_945;
pub const CONTENTVEC_SHA256: &str = "d8dd400e054ddf4e6be75dab5a2549db748cc99e756a097c496c099f65a4854e";
pub const DDSP_VOCODER_SIZE: u64 = 19_228;
pub const DDSP_VOCODER_SHA256: &str = "d213291f1a97c9f3f9cbe1fb7a6b30426f1f78b06653257c6f9930784d526c72";
pub const NSF_URLS: [&str; 5] = [
    // 2027-01-01：NSF-HiFiGAN 解码器放到自家魔搭仓（mirrors/），国内直连；以前第一源 gh-proxy 一慢要拖好几分钟
    "https://modelscope.cn/api/v1/models/xiaomanla2026/xiaoman-sing-app/repo?Revision=master&FilePath=mirrors/pc_nsf_hifigan_44.1k_hop512_128bin_2025.02.zip",
    "https://modelscope.ai/api/v1/models/xiaomanla2026/xiaoman-sing-app/repo?Revision=master&FilePath=mirrors/pc_nsf_hifigan_44.1k_hop512_128bin_2025.02.zip",
    "https://gh-proxy.com/https://github.com/openvpi/vocoders/releases/download/pc-nsf-hifigan-44.1k-hop512-128bin-2025.02/pc_nsf_hifigan_44.1k_hop512_128bin_2025.02.zip",
    "https://ghfast.top/https://github.com/openvpi/vocoders/releases/download/pc-nsf-hifigan-44.1k-hop512-128bin-2025.02/pc_nsf_hifigan_44.1k_hop512_128bin_2025.02.zip",
    "https://github.com/openvpi/vocoders/releases/download/pc-nsf-hifigan-44.1k-hop512-128bin-2025.02/pc_nsf_hifigan_44.1k_hop512_128bin_2025.02.zip",
];
pub const NSF_MODEL_SIZE: u64 = 56_663_267;
pub const NSF_MODEL_SHA256: &str = "d6dd28909d2a1a2dcf74b3e3aa0b82b48695b87979fdf41561940aeecd85c67f";
pub const NSF_ZIP_SIZE: u64 = 52_675_337;
pub const NSF_ZIP_SHA256: &str = "9d98ba73727f2abb75172cf8249d75182237e8472fc3b6ed09c721ae8b0e83c6";
pub const RMVPE_MIRROR: &str = "https://modelscope.cn/api/v1/models/xiaomanla2026/xiaoman-sing-app/repo?Revision=master&FilePath=";
pub const RMVPE_ZIP_URLS: [&str; 3] = [
    "https://github.com/yxlllc/RMVPE/releases/download/230917/rmvpe.zip",
    "https://ghfast.top/https://github.com/yxlllc/RMVPE/releases/download/230917/rmvpe.zip",
    "https://gh-proxy.com/https://github.com/yxlllc/RMVPE/releases/download/230917/rmvpe.zip",
];
pub const RMVPE_SIZE: u64 = 368_492_925;
pub const RMVPE_SHA256: &str = "19dc1809cf4cdb0a18db93441816bc327e14e5644b72eeaae5220560c6736fe2";
pub const SVC_DEPS_CHECK: &str = "import fastapi, uvicorn, multipart, torchcrepe, torchfcpe, pyworld, parselmouth, soundfile, resampy, sklearn, transformers, yaml";
pub const SVC_DEPS_CHECK2: &str = "import fastapi, uvicorn, multipart, torchcrepe, torchfcpe, pyworld, parselmouth, soundfile, resampy, sklearn, transformers, yaml, yt_dlp, natsort, tensorboard";
const SVC_PIP_PKGS: [&str; 16] = ["fastapi", "uvicorn", "python-multipart", "torchcrepe", "torchfcpe", "pyworld", "praat-parselmouth", "soundfile", "resampy", "scikit-learn", "transformers", "PyYAML", "yt-dlp", "natsort", "setuptools<81", "tensorboard"];

/// 同 setup/runtime.ts run(cmd,args,env)：隐藏窗口执行，stdout 成功时返回；失败消息 `<exe> 失败（<code>）：<stderr|stdout 末 6 行，行间 " / ">`。
pub(crate) fn run_command(cmd: &str, args: &[String], envs: &[(String, String)], cwd: Option<&Path>) -> Result<String, String> {
    let mut c = Command::new(cmd);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(d) = cwd { c.current_dir(d); }
    for (k, v) in envs { c.env(k, v); }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let base = cmd.rsplit(['/', '\\']).next().unwrap_or(cmd).to_string();
    let out = c.output().map_err(|e| format!("{} 失败（{}）", base, e))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if out.status.success() {
        return Ok(stdout);
    }
    let code = out.status.code().map(|x| x.to_string()).unwrap_or_else(|| "null".to_string());
    let src = if stderr.trim().is_empty() { stdout } else { stderr };
    let lines: Vec<&str> = src.trim().lines().collect();
    let tail = lines[lines.len().saturating_sub(6)..].join(" / ");
    Err(format!("{} 失败（{}）：{}", base, code, tail))
}

fn expand_zip(zip: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    if cfg!(windows) {
        let cmd = "Expand-Archive -LiteralPath $env:XM_ZIP -DestinationPath $env:XM_DST -Force".to_string();
        run_command(
            "powershell.exe",
            &["-NoProfile".to_string(), "-NonInteractive".into(), "-Command".into(), cmd],
            &[("XM_ZIP".into(), studio::norm_path(zip)), ("XM_DST".into(), studio::norm_path(to))],
            None,
        )
        .map(|_| ())
    } else {
        run_command("unzip", &["-o".into(), "-q".into(), studio::norm_path(zip), "-d".into(), studio::norm_path(to)], &[], None).map(|_| ())
    }
}

/// 逐个镜像 curl 到 `<dest>.part-<ts>`，成功且非空才 rename 到 dest（不校验大小/哈希，调用方自己校验）。
fn download_plain<S: AsRef<str>>(urls: &[S], dest: &Path) -> Result<(), String> {
    let part = PathBuf::from(format!("{}.part-{}", dest.to_string_lossy(), now_ms()));
    let mut last = String::new();
    for u in urls {
        let _ = fs::remove_file(&part);
        match curl_download(u.as_ref(), &part) {
            Ok(()) => {
                if fs::metadata(&part).map(|m| m.len() > 0).unwrap_or(false) {
                    if let Some(p) = dest.parent() { let _ = fs::create_dir_all(p); }
                    let _ = fs::remove_file(dest);
                    if fs::rename(&part, dest).is_ok() { return Ok(()); }
                    last = "rename 失败".to_string();
                } else {
                    last = "下载为空".to_string();
                }
            }
            Err(e) => last = e,
        }
        let _ = fs::remove_file(&part);
    }
    let _ = fs::remove_file(&part);
    Err(format!("下载失败：{}", last))
}

/// 同 ensureRmvpe：`<svc>/pretrain/rmvpe/model.pt` 必须严格是 368,492,925 字节 + SHA-256 19dc…；
/// 不行先删掉从魔搭镜像直下（严格校验），仍不行就试官方 rmvpe.zip（解出 model.pt 复制过去再校验）。返回 Err 带末 160 字符原因。
pub fn ensure_rmvpe(dir: &Path, home: &Path) -> Result<(), String> {
    let pre = dir.join("pretrain");
    let rp = pre.join("rmvpe").join("model.pt");
    let good = || setup_base::verify_file(&rp, RMVPE_SIZE, Some(RMVPE_SHA256));
    if good() { return Ok(()); }
    let _ = fs::remove_file(&rp);
    fs::create_dir_all(pre.join("rmvpe")).map_err(|e| e.to_string())?;
    let mut last: String;
    let _ = fs::remove_file(&rp);
    match curl_download(&format!("{}third-party%2Frmvpe%2Frmvpe-230917.pt", RMVPE_MIRROR), &rp) {
        Ok(()) => { if good() { return Ok(()); } last = "RMVPE 下载完成但大小/sha256 不对".to_string(); }
        Err(e) => last = e,
    }
    for zu in RMVPE_ZIP_URLS {
        let z = home.join("rmvpe-230917.zip");
        let ntmp = home.join("_rmvpe_unzip");
        let try_one = || -> Result<(), String> {
            let _ = fs::remove_file(&z);
            let _ = fs::remove_dir_all(&ntmp);
            curl_download(zu, &z)?;
            expand_zip(&z, &ntmp)?;
            if let Some(hit) = find_file_named(&ntmp, "model.pt") {
                let _ = fs::remove_file(&rp);
                fs::copy(&hit, &rp).map_err(|e| e.to_string())?;
            }
            let _ = fs::remove_dir_all(&ntmp);
            let _ = fs::remove_file(&z);
            if good() { Ok(()) } else { Err("官方 rmvpe.zip 解出的 model.pt 大小/sha256 不对".to_string()) }
        };
        match try_one() {
            Ok(()) => return Ok(()),
            Err(e) => { let _ = fs::remove_dir_all(&ntmp); last = e; }
        }
    }
    let _ = fs::remove_file(&rp);
    let cut: String = last.chars().take(160).collect();
    Err(format!("RMVPE 音高模型下载/校验不通过：{}", cut))
}

fn python_ok(python: &Path, code: &str, cwd: Option<&Path>, extra_env: &[(String, String)]) -> bool {
    run_command(&studio::norm_path(python), &["-c".to_string(), code.to_string()], extra_env, cwd).is_ok()
}

/// installSvc 的可测核心：deps_ok 为第一次依赖探测结果；ensure_rmvpe_fn 默认是 ensure_rmvpe（测试可替换）。
pub fn install_svc_with(home: &Path, runtime_dir: &Path, deps_ok: bool, ensure_rmvpe_fn: &dyn Fn(&Path, &Path) -> Result<(), String>) -> SetupOutcome {
    let plugin = runtime_dir.join("plugin");
    let bridge = plugin.join("bridge");
    let dir = home.join("svc");
    let py = setup_base::setup_python(&home.join("engine"));
    let uv = home.join("engine").join(if cfg!(windows) { "uv.exe" } else { "uv" });
    if deps_ok && dir.join("ddsp").join("vocoder.py").exists() {
        // 旧版装的引擎：补上单进程预处理与起引擎的脚本
        let one = bridge.join("preprocess_one.py");
        if one.exists() && !dir.join("preprocess_one.py").exists() { let _ = fs::copy(&one, dir.join("preprocess_one.py")); }
        for f in ["ddsp63_server.py", "f0_server.py"] {
            let s = bridge.join(f);
            if s.exists() { let _ = fs::copy(&s, dir.join(f)); }
        }
        if let Err(e) = ensure_rmvpe_fn(&dir, home) {
            return SetupOutcome::Failed(e);
        }
        return SetupOutcome::Done(format!("换声引擎源码已经在（{}），模型要你自己训", studio::norm_path(&dir)));
    }
    let run = || -> Result<String, String> {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        // 1) 官方源码 zip（顶层是 DDSP-SVC-6.3/）
        let src_zip = home.join("ddsp-svc-63.zip");
        let tmp = home.join("_svc_unzip");
        let _ = fs::remove_dir_all(&tmp);
        download_plain(&DDSP_SRC_URLS, &src_zip)?;
        expand_zip(&src_zip, &tmp)?;
        let inner = fs::read_dir(&tmp).ok().and_then(|rd| rd.flatten().map(|e| e.path()).find(|p| p.join("ddsp").join("vocoder.py").exists()));
        let Some(inner) = inner else {
            let _ = fs::remove_dir_all(&tmp);
            return Err("源码包里没找到 ddsp/vocoder.py".to_string());
        };
        copy_dir_all(&inner, &dir).map_err(|e| e.to_string())?;
        let _ = fs::remove_dir_all(&tmp);
        if !setup_base::verify_file(&dir.join("ddsp").join("vocoder.py"), DDSP_VOCODER_SIZE, Some(DDSP_VOCODER_SHA256)) {
            let _ = fs::remove_file(&src_zip);
            return Err("DDSP-SVC 源码校验失败（ddsp/vocoder.py 大小或 SHA-256 不对）".to_string());
        }
        for f in ["ddsp63_server.py", "f0_server.py"] {
            let s = bridge.join(f);
            if s.exists() { let _ = fs::copy(&s, dir.join(f)); }
        }
        let _ = fs::remove_file(&src_zip);
        // 2) 官方预训练三件
        let pre = dir.join("pretrain");
        fs::create_dir_all(pre.join("contentvec")).map_err(|e| e.to_string())?;
        let cv = pre.join("contentvec").join("pytorch_model.bin");
        if !setup_base::verify_file(&cv, CONTENTVEC_SIZE, Some(CONTENTVEC_SHA256)) {
            let urls: Vec<String> = CONTENTVEC_URLS.iter().map(|s| s.to_string()).collect();
            // 2027-01-01：改走 fetch_file（≥16MB 自动多段并发），不再单连接 curl
            download_verified_progress(&urls, &cv, CONTENTVEC_SIZE, CONTENTVEC_SHA256, "setup:svc:contentvec", 0, CONTENTVEC_SIZE, "pytorch_model.bin").map_err(|e| format!("ContentVec 语音编码器 {}", e))?;
        }
        // DDSP 6.3 的 config.yaml 里 encoder_ckpt 写的是 checkpoint_best_legacy_500.pt：硬链接（失败复制）一个别名
        let alias = pre.join("contentvec").join("checkpoint_best_legacy_500.pt");
        if cv.exists() && !alias.exists() {
            if fs::hard_link(&cv, &alias).is_err() { let _ = fs::copy(&cv, &alias); }
        }
        ensure_rmvpe_fn(&dir, home)?;
        // NSF-HiFiGAN 解码器
        let nsf_model = pre.join("nsf_hifigan").join("model");
        if !setup_base::verify_file(&nsf_model, NSF_MODEL_SIZE, Some(NSF_MODEL_SHA256)) {
            let _ = fs::remove_dir_all(pre.join("nsf_hifigan"));
            let z = home.join("nsf_hifigan.zip");
            // 2027-01-01：改走 fetch_file（多段并发 + 严格校验 zip 大小/SHA）；第一源是自家魔搭镜像
            let urls: Vec<String> = NSF_URLS.iter().map(|s| s.to_string()).collect();
            download_verified_progress(&urls, &z, NSF_ZIP_SIZE, NSF_ZIP_SHA256, "setup:svc:nsf", 0, NSF_ZIP_SIZE, "nsf_hifigan.zip")?;
            let ntmp = home.join("_nsf_unzip");
            let _ = fs::remove_dir_all(&ntmp);
            expand_zip(&z, &ntmp)?;
            let ndir = fs::read_dir(&ntmp).ok().and_then(|rd| rd.flatten().map(|e| e.path()).find(|p| p.join("model.ckpt").exists()));
            if let Some(ndir) = ndir {
                let dst = pre.join("nsf_hifigan");
                fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
                copy_dir_all(&ndir, &dst).map_err(|e| e.to_string())?;
                let _ = fs::rename(dst.join("model.ckpt"), dst.join("model"));
            }
            let _ = fs::remove_dir_all(&ntmp);
            let _ = fs::remove_file(&z);
            if !setup_base::verify_file(&nsf_model, NSF_MODEL_SIZE, Some(NSF_MODEL_SHA256)) {
                return Err("NSF-HiFiGAN 解码器校验失败（大小或 SHA-256 不对）".to_string());
            }
        }
        // 3) 我们的服务脚本
        let srv = bridge.join("ddsp_server.py");
        if srv.exists() { let _ = fs::copy(&srv, dir.join("ddsp_server.py")); }
        let one = bridge.join("preprocess_one.py");
        if one.exists() { let _ = fs::copy(&one, dir.join("preprocess_one.py")); }
        // 4) 服务依赖（torch/librosa 学歌环境已有，不重装）
        if !python_ok(&py, SVC_DEPS_CHECK2, None, &[]) {
            let mut args: Vec<String> = vec!["pip".into(), "install".into(), "--python".into(), studio::norm_path(&py)];
            args.extend(SVC_PIP_PKGS.iter().map(|s| s.to_string()));
            args.push("--index-url".into());
            args.push(TSINGHUA.to_string());
            run_command(&studio::norm_path(&uv), &args, &[], None)?;
        }
        // 5) 源码能 import（意味着预训练路径正确）
        run_command(&studio::norm_path(&py), &["-c".into(), "import ddsp.vocoder, reflow.vocoder".into()], &[("PYTHONPATH".into(), studio::norm_path(&dir))], Some(&dir))?;
        Ok(format!("DDSP-SVC 6.3 引擎（{}）：源码 + 官方预训练 + 我们的 ddsp_server.py；音色模型要你自己训", studio::norm_path(&dir)))
    };
    match run() {
        Ok(msg) => SetupOutcome::Done(msg),
        Err(e) => {
            let c: Vec<char> = e.chars().collect();
            let tail: String = c[c.len().saturating_sub(220)..].iter().collect();
            SetupOutcome::Skipped(format!("没装成：{}（不影响学歌，只是没换成你唱的音色）", tail))
        }
    }
}

/// 同 installSvcCtx：先探测 `svc` 依赖（python -c import …，cwd=svc）；旧安装（已有源码 + 依赖齐全）→ 刷新脚本 + 校验/修复 RMVPE 后 Done；
/// 否则下载官方 6.3 源码 zip → 校验 ddsp/vocoder.py → ContentVec / RMVPE / NSF 预训练（全部严格校验）→ 服务脚本 → 缺依赖时 uv pip 安装 → import 自检；失败 → Skipped（不影响学歌）。
pub fn install_svc(home: &Path, runtime_dir: &Path) -> SetupOutcome {
    let dir = home.join("svc");
    let py = setup_base::setup_python(&home.join("engine"));
    let deps_ok = python_ok(&py, SVC_DEPS_CHECK, Some(&dir), &[]);
    install_svc_with(home, runtime_dir, deps_ok, &ensure_rmvpe)
}

// ====================== Batch 8k：底模同步安装（installPretrainOnce 的 Rust 版，供 Setup 主控同步等待） ======================
/// 同 installers.ts installPretrainOnce：未知 id / 引擎未装 → Skipped；已就位 → Done「<id> 已经在了」；
/// 缺学歌环境 python → Failed「底模要先装好学歌环境（PyTorch）再装；可以再点一次一键准备」；
/// 否则逐源 curl 下载 .sf_dlc（|大小−期望| ≤ 64 KiB）→ 学歌环境 torch 取出 files["model_0.pt"] → 校验大小 → 原子换入；失败 Failed「底模没下成或校验失败：<末 240 字符>」。
pub fn install_pretrain_sync(home: &Path, id: &str) -> SetupOutcome {
    let Some(size) = setup_base::pretrain_size_for(id) else {
        return SetupOutcome::Skipped(format!("不认识的底模：{}", id));
    };
    let svc = home.join("svc");
    if !svc.join("ddsp").join("vocoder.py").exists() {
        return SetupOutcome::Skipped("换声引擎没装，底模先跳过（学歌不受影响）".to_string());
    }
    let dir = svc.join("pretrain");
    let dest = dir.join(format!("{}.pt", id));
    if setup_base::pretrain_size_ok(&dest, size) {
        return SetupOutcome::Done(format!("{} 已经在了", id));
    }
    let py = setup_base::setup_python(&home.join("engine"));
    if !py.exists() {
        return SetupOutcome::Failed("底模要先装好学歌环境（PyTorch）再装；可以再点一次一键准备".to_string());
    }
    let _ = fs::remove_file(&dest);
    if let Err(e) = fs::create_dir_all(&dir) {
        return SetupOutcome::Failed(format!("底模没下成或校验失败：{}", e));
    }
    let tag = format!("{}-{}", std::process::id(), now_ms());
    let zip = home.join(format!("{}.{}.sf_dlc", id, tag));
    let staged = PathBuf::from(format!("{}.part-{}", dest.to_string_lossy(), tag));
    let run = || -> Result<(), String> {
        let mut last = String::new();
        for u in setup_base::pretrain_urls(id) {
            let _ = fs::remove_file(&zip);
            if let Err(e) = curl_download(&u, &zip) {
                last = e;
                continue;
            }
            match fs::metadata(&zip) {
                Ok(m) if (m.len() as i128 - size as i128).abs() <= 65536 => {
                    last.clear();
                    break;
                }
                Ok(m) => last = format!("底模包大小不对（{} / {}），可能下载不完整", m.len(), size),
                Err(e) => last = e.to_string(),
            }
        }
        if !last.is_empty() {
            return Err(last);
        }
        let code = "import sys, torch; d = torch.load(sys.argv[1], map_location=\"cpu\", weights_only=False); torch.save(d[\"files\"][\"model_0.pt\"], sys.argv[2])";
        run_command(&studio::norm_path(&py), &["-c".into(), code.into(), studio::norm_path(&zip), studio::norm_path(&staged)], &[], None)?;
        let sz = fs::metadata(&staged).map(|m| m.len()).unwrap_or(0);
        if (sz as i128 - size as i128).abs() > 65536 {
            return Err(format!("底模解包大小不对（{} / {}），可能下载不完整", sz, size));
        }
        let _ = fs::remove_file(&dest);
        fs::rename(&staged, &dest).map_err(|e| e.to_string())?;
        Ok(())
    };
    let r = run();
    let _ = fs::remove_file(&staged);
    let _ = fs::remove_file(&zip);
    match r {
        Ok(()) => SetupOutcome::Done("底模就位（DDSP 6.3 2048×10，约 1 GB）：以后训练从它起，不从零训".to_string()),
        Err(e) => {
            let tail: String = { let c: Vec<char> = e.chars().collect(); c[c.len().saturating_sub(240)..].iter().collect() };
            SetupOutcome::Failed(format!("底模没下成或校验失败：{}", tail))
        }
    }
}

// ====================== Batch 8k/9a：货架模型辅助（实现见 shelf_svc.rs，供 prepare 补齐模型复用） ======================
/// 同 Shelf.installed(...)：catalog 模型是否已装（msst 权重认 msst/pretrain 或旧 models/<id>；uvr6 认 models/uvr6/<uvrDir>；共享模型 ensureShared）。
pub fn shelf_installed(runtime_dir: &Path, home: &Path, settings: &Value, id: &str) -> bool {
    let Some(catalog) = studio::load_catalog(runtime_dir) else { return false };
    let data_dir_str = studio::norm_path(home);
    let shelf = studio::shelf_dir(settings, &data_dir_str);
    let pre = studio::pretrain_dir(settings, &data_dir_str);
    studio::shelf_installed(&catalog, &shelf, &pre, id)
}

/// 同 Shelf.download(id, mirror) 的同步版（Batch 9a 起复用 shelf_svc::download_sync：curl 续传/进度/错误状态一套实现）。
pub fn shelf_download(runtime_dir: &Path, home: &Path, settings: &Value, id: &str) -> Result<(), String> {
    crate::shelf_svc::download_sync(runtime_dir, home, settings, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_voice_is_xiaoman_and_shelf_lists_voices() {
        assert_eq!(DEFAULT_VOICE_ID, "xiaoman-dsvc");
        assert_eq!(voice_def(DEFAULT_VOICE_ID).unwrap().name, DEFAULT_VOICE_NAME);
        for id in ["xiaoman-dsvc", "opencpop-1500", "nansheng-tenor2", "kokkoro", "sakiko", "amiya", "teio"] {
            assert!(voice_def(id).is_some(), "missing voice {}", id);
        }
        assert!(voice_def("xiaoman-dsvc").unwrap().official);
        assert!(voice_def("opencpop-1500").unwrap().official);
        assert!(voice_def("nansheng-tenor2").unwrap().official);
        assert!(!voice_def("sakiko").unwrap().official);
        assert!(voice_def("nope").is_none());
        // 官方 3 个走 ModelScope 国内+国际；社区模型走 hf-mirror 国内镜像 + huggingface
        let urls = voice_urls(&voice_def("kokkoro").unwrap().repo, "model_600.pt");
        assert!(urls[0].starts_with("https://hf-mirror.com/"));
        assert!(urls.iter().all(|u| u.contains("resolve/main/model_600.pt")));
        let ms = voice_urls(&voice_def("xiaoman-dsvc").unwrap().repo, "model_3000.pt");
        assert!(ms[0].contains("modelscope.cn/") && ms[1].contains("modelscope.ai/"));
        // 默认音色：大小不对的占位文件不能算已装好
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-voice-ready-{}-{}", std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        assert!(!default_voice_ready(&d));
        let vd = d.join("voices").join(DEFAULT_VOICE_ID);
        fs::create_dir_all(&vd).unwrap();
        fs::write(vd.join("model.pth"), b"x").unwrap();
        fs::write(vd.join("config.yaml"), b"cfg").unwrap();
        fs::write(vd.join("voice.json"), r#"{"name":"小满"}"#).unwrap();
        assert!(!default_voice_ready(&d), "错误大小/哈希的占位文件不能算已装好");
        assert!(voice_present(&d, DEFAULT_VOICE_ID), "voice_present 只看 model.pth 非空");
        assert!(any_voice_ready(&d));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn male_voice_ready_and_import_link_shortcut() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-male-voice-{}-{}", std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        assert!(!male_voice_ready(&d));
        // 占位文件：model 大小/SHA 不对 → 仍不算就位（不会误判为已装）
        let vd = d.join("voices").join(MALE_VOICE_ID);
        fs::create_dir_all(&vd).unwrap();
        fs::write(vd.join("model.pth"), b"x").unwrap();
        fs::write(vd.join("config.yaml"), b"cfg-a").unwrap();
        fs::write(vd.join("voice.json"), b"{}").unwrap();
        assert!(!male_voice_ready(&d));
        // voice-import 链接补齐：model 硬链/复制 + config 内容变了会刷新
        ensure_voice_import(&d, MALE_VOICE_ID);
        let imp = d.join("svc").join("exp").join("voice-import").join(MALE_VOICE_ID);
        assert!(imp.join("model.pth").exists());
        assert_eq!(fs::read_to_string(imp.join("config.yaml")).unwrap(), "cfg-a");
        fs::write(vd.join("config.yaml"), b"cfg-b-longer").unwrap();
        ensure_voice_import(&d, MALE_VOICE_ID);
        assert_eq!(fs::read_to_string(imp.join("config.yaml")).unwrap(), "cfg-b-longer");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn install_sep_copies_code_and_configs_without_weights() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-sep-{}-{}", std::process::id(), n));
        let assets = d.join("assets").join("msst");
        fs::create_dir_all(assets.join("configs")).unwrap();
        fs::create_dir_all(assets.join("utils")).unwrap();
        fs::create_dir_all(assets.join("models")).unwrap();
        fs::write(assets.join("inference.py"), b"# code").unwrap();
        fs::write(assets.join("utils").join("u.py"), b"u").unwrap();
        fs::write(assets.join("models").join("m.py"), b"m").unwrap();
        fs::write(assets.join("configs").join("a.yaml"), b"cfg").unwrap();
        // 已有插件自带的 configs 不应覆盖用户已有配置
        fs::create_dir_all(d.join("msst").join("configs")).unwrap();
        fs::write(d.join("msst").join("configs").join("a.yaml"), b"old").unwrap();
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        match install_sep(&home, &assets, false, None, None) {
            SetupOutcome::Done(msg) => assert!(msg.contains("分离代码放好")),
            _ => panic!("expected Done"),
        }
        assert_eq!(fs::read_to_string(home.join("msst").join("configs").join("a.yaml")).unwrap(), "cfg");
        assert!(home.join("msst").join("inference.py").exists());
        assert!(home.join("msst").join("utils").join("u.py").exists());
        // 代码已放好再次调用 → 已装好文案
        match install_sep(&home, &assets, false, None, None) {
            SetupOutcome::Done(msg) => assert!(msg.contains("分离代码已经放好")),
            _ => panic!("expected Done"),
        }
        // 用户设置里已有自己的 MSST 目录 → 直接用，不写 home/msst
        let ud = d.join("usermsst");
        fs::create_dir_all(&ud).unwrap();
        fs::write(ud.join("inference.py"), b"").unwrap();
        fs::create_dir_all(ud.join("pretrain")).unwrap();
        let home2 = d.join("home2");
        fs::create_dir_all(&home2).unwrap();
        match install_sep(&home2, &assets, true, None, Some(ud.to_string_lossy().as_ref())) {
            SetupOutcome::Done(msg) => assert!(msg.contains("用你自己的 MSST 目录")),
            _ => panic!("expected user dir Done"),
        }
        assert!(!home2.join("msst").exists());
        // 插件包没带 assets/msst 且目标缺代码 → Skipped
        let home3 = d.join("home3");
        fs::create_dir_all(&home3).unwrap();
        match install_sep(&home3, &d.join("no-assets"), true, None, None) {
            SetupOutcome::Skipped(msg) => assert!(msg.contains("没带 assets/msst")),
            _ => panic!("expected Skipped"),
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn install_asr_shortcuts_without_network() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-asr-{}-{}", std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        match install_asr(&d, None, true) {
            SetupOutcome::Done(msg) => assert!(msg.contains("设置里已经配好听词路径")),
            _ => panic!("expected configured Done"),
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn install_bridge_copies_files_and_refreshes_svc_scripts() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-bridge-{}-{}", std::process::id(), n));
        let plugin = d.join("runtime").join("plugin");
        fs::create_dir_all(plugin.join("bridge")).unwrap();
        fs::create_dir_all(plugin.join("assets").join("pitch")).unwrap();
        fs::write(plugin.join("bridge").join("server.mjs"), b"// server").unwrap();
        fs::write(plugin.join("bridge").join("ddsp63_server.py"), b"# ddsp63").unwrap();
        fs::write(plugin.join("bridge").join("f0_server.py"), b"# f0").unwrap();
        fs::write(plugin.join("assets").join("pitch").join("p.py"), b"pitch").unwrap();
        let home = d.join("home");
        fs::create_dir_all(home.join("svc")).unwrap();
        fs::write(home.join("svc").join("ddsp63_server.py"), b"old").unwrap();
        fs::write(home.join("bridge-server-old.txt"), b"x").unwrap();
        fs::create_dir_all(home.join("bridge")).unwrap();
        fs::write(home.join("bridge").join("server.mjs"), b"// old version").unwrap();
        fs::write(home.join("bridge").join("token"), b"tok").unwrap();
        let runtime = d.join("runtime");
        match install_bridge(&home, &runtime, false) {
            SetupOutcome::Done(msg) => assert!(msg.contains("换声桥文件就位")),
            _ => panic!("expected Done"),
        }
        assert_eq!(fs::read_to_string(home.join("svc").join("ddsp63_server.py")).unwrap(), "# ddsp63");
        assert_eq!(fs::read_to_string(home.join("svc").join("f0_server.py")).unwrap(), "# f0");
        assert_eq!(fs::read_to_string(home.join("svc").join("pitch").join("p.py")).unwrap(), "pitch");
        // Batch 8：不再复制/覆盖 Node 版 server.mjs（插件包里就算有也不拷；旧 home 里原有的旧文件原样保留）
        assert_eq!(fs::read_to_string(home.join("bridge").join("server.mjs")).unwrap(), "// old version");
        assert_eq!(fs::read_to_string(home.join("bridge").join("token")).unwrap(), "tok");
        // 再调用：内容相同不重写（changed=false）
        match install_bridge(&home, &runtime, false) { SetupOutcome::Done(_) => {}, _ => panic!("expected Done again") }
        // 插件包缺 bridge/server.mjs → Skipped
        let home2 = d.join("home2"); fs::create_dir_all(&home2).unwrap();
        let rt2 = d.join("rt2"); fs::create_dir_all(rt2.join("plugin").join("bridge")).unwrap();
        match install_bridge(&home2, &rt2, false) { SetupOutcome::Skipped(m) => assert!(m.contains("没有 bridge/")), _ => panic!("expected Skipped") }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn install_uv_shortcut_existing_binary() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("xm-uv-{}-{}", std::process::id(), n));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(if cfg!(windows) { "uv.exe" } else { "uv" }), b"x").unwrap();
        assert_eq!(install_uv(&d).unwrap(), "已经有了");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn install_svc_existing_short_circuit_refreshes_scripts_and_checks_rmvpe() {
        use std::cell::Cell;
        let d = std::env::temp_dir().join(format!("xm-svc-{}-{}", std::process::id(), now_ms()));
        let rt = d.join("runtime");
        let bridge = rt.join("plugin").join("bridge");
        fs::create_dir_all(&bridge).unwrap();
        fs::write(bridge.join("preprocess_one.py"), b"# new one").unwrap();
        fs::write(bridge.join("ddsp63_server.py"), b"# new 63").unwrap();
        fs::write(bridge.join("f0_server.py"), b"# new f0").unwrap();
        fs::write(bridge.join("ddsp_server.py"), b"# srv").unwrap();
        let home = d.join("home");
        let svc = home.join("svc");
        fs::create_dir_all(svc.join("ddsp")).unwrap();
        fs::write(svc.join("ddsp").join("vocoder.py"), b"# voc").unwrap();
        fs::write(svc.join("ddsp63_server.py"), b"old 63").unwrap();
        fs::write(svc.join("preprocess_one.py"), b"keep me").unwrap();
        let called = Cell::new(0u32);
        let fake = |dir: &Path, _home: &Path| -> Result<(), String> {
            called.set(called.get() + 1);
            assert!(dir == svc.as_path());
            Ok(())
        };
        match install_svc_with(&home, &rt, true, &fake) {
            SetupOutcome::Done(m) => {
                assert!(m.starts_with("换声引擎源码已经在（"), "{}", m);
                assert!(m.ends_with("），模型要你自己训"), "{}", m);
            }
            _ => panic!("expected Done"),
        }
        assert_eq!(called.get(), 1);
        assert_eq!(fs::read_to_string(svc.join("ddsp63_server.py")).unwrap(), "# new 63");
        assert_eq!(fs::read_to_string(svc.join("f0_server.py")).unwrap(), "# new f0");
        assert_eq!(fs::read_to_string(svc.join("preprocess_one.py")).unwrap(), "keep me");
        assert!(!svc.join("ddsp_server.py").exists());
        // ensureRmvpe 失败 → Failed（TS 这里不在 try/catch 内，抛错 → 步骤 failed）
        let bad = |_dir: &Path, _home: &Path| -> Result<(), String> { Err("RMVPE 音高模型下载/校验不通过：x".to_string()) };
        match install_svc_with(&home, &rt, true, &bad) {
            SetupOutcome::Failed(m) => assert!(m.contains("RMVPE")),
            _ => panic!("expected Failed"),
        }
        // 缺 preprocess_one.py 的旧安装会被补上
        fs::remove_file(svc.join("preprocess_one.py")).unwrap();
        match install_svc_with(&home, &rt, true, &fake) {
            SetupOutcome::Done(_) => {}
            _ => panic!("expected Done"),
        }
        assert_eq!(fs::read_to_string(svc.join("preprocess_one.py")).unwrap(), "# new one");
        assert_eq!(called.get(), 2);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn install_pretrain_sync_offline_shortcuts() {
        let d = std::env::temp_dir().join(format!("xm-pre-sync-{}-{}", std::process::id(), now_ms()));
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        match install_pretrain_sync(&home, "nope") {
            SetupOutcome::Skipped(m) => assert_eq!(m, "不认识的底模：nope"),
            _ => panic!("expected Skipped unknown id"),
        }
        match install_pretrain_sync(&home, "ddsp6.3_6x512_10x2048") {
            SetupOutcome::Skipped(m) => assert_eq!(m, "换声引擎没装，底模先跳过（学歌不受影响）"),
            _ => panic!("expected Skipped no svc"),
        }
        let svc = home.join("svc");
        fs::create_dir_all(svc.join("ddsp")).unwrap();
        fs::write(svc.join("ddsp").join("vocoder.py"), b"x").unwrap();
        let pdir = svc.join("pretrain");
        fs::create_dir_all(&pdir).unwrap();
        let f = fs::File::create(pdir.join("ddsp6.3_6x512_6x512.pt")).unwrap();
        f.set_len(98915227).unwrap();
        match install_pretrain_sync(&home, "ddsp6.3_6x512_6x512") {
            SetupOutcome::Done(m) => assert_eq!(m, "ddsp6.3_6x512_6x512 已经在了"),
            _ => panic!("expected Done already"),
        }
        match install_pretrain_sync(&home, "ddsp6.3_6x512_6x768") {
            SetupOutcome::Failed(m) => assert_eq!(m, "底模要先装好学歌环境（PyTorch）再装；可以再点一次一键准备"),
            _ => panic!("expected Failed no python"),
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn shelf_installed_and_download_offline_behavior() {
        let d = std::env::temp_dir().join(format!("xm-shelf-{}-{}", std::process::id(), now_ms()));
        let rt = d.join("runtime");
        fs::create_dir_all(rt.join("plugin").join("assets")).unwrap();
        let catalog = json!({
            "mirror": "",
            "models": [
                {"id": "m1", "msst": {"type": "t", "config": "c.yaml", "checkpoint": "w.bin"}, "files": [
                    {"name": "w.bin", "size": 3, "sha256": "", "sources": ["{mirror}/w.bin"]},
                    {"name": "c.yaml", "size": 2, "sha256": "", "sources": ["{mirror}/c.yaml"]}
                ]},
                {"id": "m2", "files": [{"name": "w.bin", "size": 3, "sources": ["{mirror}/w.bin"]}]},
                {"id": "u1", "uvrDir": "foo", "files": [{"name": "a.bin", "size": 1, "sources": ["{mirror}/a.bin"]}]}
            ],
            "steps": [],
            "recipes": []
        });
        fs::write(rt.join("plugin").join("assets").join("catalog.json"), catalog.to_string()).unwrap();
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        let settings = json!({"paths": {}});
        assert!(!shelf_installed(&rt, &home, &settings, "m1"));
        assert!(!shelf_installed(&rt, &home, &settings, "nope"));
        // 2026-12-23 Batch 49：m1 msst 要求权重 + yaml 都在（yaml 也校验；可放 pretrain、旧 models/<id>/ 或 msst/configs/）
        fs::create_dir_all(home.join("msst").join("pretrain")).unwrap();
        fs::write(home.join("msst").join("pretrain").join("w.bin"), b"abc").unwrap();
        assert!(!shelf_installed(&rt, &home, &settings, "m1"));
        fs::write(home.join("msst").join("pretrain").join("c.yaml"), b"ab").unwrap();
        assert!(shelf_installed(&rt, &home, &settings, "m1"));
        assert!(shelf_download(&rt, &home, &settings, "m1").is_ok());
        // m2（无 msst）：models/m2/w.bin 大小对才算
        assert!(!shelf_installed(&rt, &home, &settings, "m2"));
        fs::create_dir_all(home.join("models").join("m2")).unwrap();
        fs::write(home.join("models").join("m2").join("w.bin"), b"abc").unwrap();
        assert!(shelf_installed(&rt, &home, &settings, "m2"));
        fs::write(home.join("models").join("m2").join("w.bin"), b"ab").unwrap();
        assert!(!shelf_installed(&rt, &home, &settings, "m2"));
        // uvrDir 模型
        fs::create_dir_all(home.join("models").join("uvr6").join("foo")).unwrap();
        fs::write(home.join("models").join("uvr6").join("foo").join("a.bin"), b"x").unwrap();
        assert!(shelf_installed(&rt, &home, &settings, "u1"));
        // 无可用下载源（镜像空 + 只有 {mirror} 模板源）→ Err，不触网
        let err = shelf_download(&rt, &home, &settings, "m2").unwrap_err();
        assert!(err.contains("没有能用的下载地址"), "{}", err);
        assert!(shelf_download(&rt, &home, &settings, "nope").unwrap_err().contains("货架上没有 nope"));
        let _ = fs::remove_dir_all(&d);
    }

}
