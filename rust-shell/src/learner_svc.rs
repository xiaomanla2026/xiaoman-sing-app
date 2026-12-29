//! 2026-12-22 Phase 3 · Batch 5b-7：Rust Learner 服务（单例 + 后台 worker + work/rerunWork + 路由对外方法）。
//!
//! 把 5b-1..5b-6 的基础件组装成可用的学歌编排：
//!   - 状态：jobs（jobs.json 读入时 running→failed 不自动续跑）、commands（player 队列，最多 20 条，id 从 1 递增）；
//!   - 后台 worker 线程（Condvar）：按队列顺序取第一个 queued，patch 成 running（label 重跑「step」… 或「去 B 站取这首歌」，progress 0，去掉 reason），
//!     执行 work / rerunWork，收尾（成功 / 跳过 / 失败文案、nodes running→done·waiting→skipped / running→failed、passthrough 提示），写 jobs.json；
//!     队列空时调用 bridge::stop_bridge 收桥；
//!   - work（本地文件 / YouTube yt-dlp / B 站 info+audio+download）：check(lack) → 已学过且未 relearn 跳过 → 建 out（relearn 用 .relearn-<id> 临时目录）→
//!     ensure_bridge + ensure_voice_ckpt + rest_svc + sync_svc_model + plan::build_plan_with_ckpt → 取源音频 → 调 prepare.py（--no-lyrics）→ 校验产物 →
//!     临时目录换入正式目录 → 后台 pythonw --lyrics-only 补歌词（日志 songsDir/../lyrics-spawn.log）→ prune_work_cache + slim_old_songs（protect=rerunProtected）；
//!   - rerunWork（--from step，沿用歌曲自己的 recipe.json 的 python，env 按当前 settings 构造，--max-sec 99999，非 lyrics 步骤加 --no-lyrics，--key 取 song.keyShift）→ 校验 → prune/slim；
//!   - 对外：learn(req, songs_dir) / jobs(after) / cancel(id) / rerun(songId,step) / remove(id) / player(body) / cache_clear / cache_tidy。
//!
//! 边界（不虚报）：缺模型时 Node 会自动 prepare（下载/安装），Rust 尚未迁 prepare，直接以 check 的 lack 失败；YouTube 下载走 plan.python -m yt_dlp；
//! 后台补歌词 spawn 后不等待（同 TS unref），日志文件记录 spawn 错误，不记录 exit 码；worker 退出/应用关闭不会强杀正在学的任务（同 Node 进程退出语义）。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use serde_json::{json, Map, Value};

use crate::bili;
use crate::bridge;
use crate::learner::{self, apply_job_event, step_progress, EDIT_KEEP_WHEN_SLIMMED, WORK_CACHE_KEEP, WORK_CACHE_MAX_BYTES};
use crate::learner_run;
use crate::learner_state::{self, CancelOutcome};
use crate::plan;
use crate::studio;

/// 同 Node learner.ts：needs 非空且没有 kind=="env" 的项 → 学歌前可自动 prepare 补模型；缺环境（5GB）不自动装。
pub fn should_auto_prepare(needs: &[Value]) -> bool {
    !needs.is_empty() && needs.iter().all(|n| n.get("kind").and_then(|v| v.as_str()) != Some("env"))
}

#[cfg(test)]
mod auto_prepare_tests {
    use super::*;

    #[test]
    fn should_auto_prepare_rules() {
        assert!(!should_auto_prepare(&[])); // 没 needs 不补
        let env = json!({"kind": "env", "name": "学歌环境（Python + PyTorch，约 5 GB）"});
        let model = json!({"kind": "model", "id": "sep-deux", "name": "Deux"});
        let voice = json!({"kind": "voice", "name": "默认音色小满（约 1.0 GB）"});
        let msst = json!({"kind": "msst", "name": "六轨分离模型（logic，约 0.7 GB）"});
        let asr = json!({"kind": "asr", "name": "听词组件"});
        assert!(!should_auto_prepare(&[env.clone(), model.clone()]));
        assert!(should_auto_prepare(&[model.clone()]));
        assert!(should_auto_prepare(&[model.clone(), voice.clone(), msst.clone(), asr.clone()]));
        assert!(!should_auto_prepare(&[env]));
    }
}

pub struct LearnerSvc {
    runtime_dir: PathBuf,
    data_dir: PathBuf,
    data_dir_str: String,
    state_file: PathBuf,
    inner: Mutex<Inner>,
    cv: Condvar,
}

struct Inner {
    jobs: Vec<Value>,
    commands: Vec<Value>,
    next_command: u64,
    /// 2026-12-23 Batch 34：play 类命令只给第一个来取（且执行）的播放器实例；被领走的 play 不重放给其它窗口/页面
    claimed_play: u64,
    current: Option<Arc<learner_run::RunControl>>,
}

enum WorkOutcome {
    Skipped(String),
    Failed(String),
}

static GLOBAL: OnceLock<Arc<LearnerSvc>> = OnceLock::new();

pub fn global() -> Option<Arc<LearnerSvc>> {
    GLOBAL.get().cloned()
}

pub fn songs_dir_of(settings: &Value, data_dir: &Path) -> PathBuf {
    let s = settings.get("songsDir").and_then(|v| v.as_str()).unwrap_or("").trim();
    if s.is_empty() { data_dir.join("songs") } else { PathBuf::from(s) }
}

pub fn init(runtime_dir: PathBuf, data_dir: PathBuf) -> Arc<LearnerSvc> {
    if let Some(g) = GLOBAL.get() {
        return g.clone();
    }
    let data_dir_str = studio::norm_path(&data_dir);
    let state_file = data_dir.join("jobs.json");
    let jobs = learner_state::load_jobs(&state_file);
    let svc = Arc::new(LearnerSvc {
        runtime_dir,
        data_dir,
        data_dir_str,
        state_file,
        inner: Mutex::new(Inner { jobs, commands: Vec::new(), next_command: 1, claimed_play: 0, current: None }),
        cv: Condvar::new(),
    });
    let _ = GLOBAL.set(svc.clone());
    let w = svc.clone();
    std::thread::spawn(move || w.worker_loop());
    svc
}

impl LearnerSvc {
    fn settings(&self) -> Value {
        studio::load_settings(&self.data_dir, &self.runtime_dir)
    }

    fn save_locked(&self, g: &Inner) {
        let _ = learner_state::save_jobs(&self.state_file, &g.jobs);
    }

    fn on_snapshot(&self, snap: &Value) {
        let Some(id) = snap.get("id").and_then(|v| v.as_str()) else { return };
        let mut g = self.inner.lock().unwrap();
        if let Some(pos) = g.jobs.iter().position(|j| j.get("id").and_then(|v| v.as_str()) == Some(id)) {
            let cancelled = g.jobs[pos].get("reason").and_then(|v| v.as_str()) == Some("取消了")
                && snap.get("reason").and_then(|v| v.as_str()) != Some("取消了")
                && snap.get("state").and_then(|v| v.as_str()) == Some("running");
            let mut s = snap.as_object().cloned().unwrap_or_default();
            if cancelled {
                s.insert("reason".into(), json!("取消了"));
            }
            g.jobs[pos] = Value::Object(s);
        }
        self.save_locked(&g);
    }

    fn set_fields(&self, jm: &mut Value, p: Map<String, Value>) {
        learner_state::patch_job(jm, &p);
        self.on_snapshot(jm);
    }

    fn protected_ids(&self) -> Vec<String> {
        let g = self.inner.lock().unwrap();
        learner_state::rerun_protected_ids(&g.jobs)
    }

    // ---------- 对外操作 ----------

    pub fn learn(&self, req: &Value) -> Value {
        let settings = self.settings();
        let songs_dir = songs_dir_of(&settings, &self.data_dir);
        let mut g = self.inner.lock().unwrap();
        let job = learner_state::enqueue_learn(&mut g.jobs, req, &songs_dir, learner_state::now_ms());
        self.save_locked(&g);
        self.cv.notify_all();
        job
    }

    pub fn rerun(&self, song_id: &str, step: &str) -> Result<Value, String> {
        let settings = self.settings();
        let songs_dir = songs_dir_of(&settings, &self.data_dir);
        let mut g = self.inner.lock().unwrap();
        let job = learner_state::enqueue_rerun(&mut g.jobs, &songs_dir, song_id, step, learner_state::now_ms())?;
        self.save_locked(&g);
        self.cv.notify_all();
        Ok(job)
    }

    /// 2026-12-22 Batch 25：修音页「保存并重唱」→ 学歌进度页（jobs）里可见的后台任务（kind="resing"）。
    /// 用独立 job id `resing::<歌曲id>` + 字段 songId（不再原地替换同 id 的学歌记录 → 学歌历史保留，列表里学歌一条、重唱一条）；
    /// 同歌曲正在学/正在重唱 → false（不打断）。state 直接 running（不是 queued）→ 不会被 worker_loop 当学歌任务取走。
    pub fn resing_start(&self, song_id: &str, title: &str, artist: &str) -> bool {
        let jid = format!("resing::{}", song_id);
        let mut g = self.inner.lock().unwrap();
        // 2026-12-23 Batch 45：重唱与学歌/重跑共用换声桥和 GPU，全局互斥——有任务在学/重跑/重唱时不启动第二个（之前并发互相 stop_bridge 导致成品变原唱）。
        if g.jobs.iter().any(|j| matches!(j.get("state").and_then(|v| v.as_str()), Some("running") | Some("queued"))) {
            return false;
        }
        let job = json!({
            "id": jid, "songId": song_id, "title": title, "artist": artist, "kind": "resing", "state": "running",
            "label": "整首重唱中（换声约 2 分钟，然后伴奏移调/混音）…", "progress": 0.02, "startedAt": learner_state::now_ms(),
            "nodes": [{"id": "convert", "state": "running"}, {"id": "mix", "state": "waiting"}],
        });
        g.jobs.retain(|j| j.get("id").and_then(|v| v.as_str()) != Some(jid.as_str()));
        g.jobs.push(job);
        self.save_locked(&g);
        true
    }

    fn resing_pos(g: &Inner, song_id: &str) -> Option<usize> {
        let jid = format!("resing::{}", song_id);
        g.jobs.iter().position(|j| {
            j.get("kind").and_then(|v| v.as_str()) == Some("resing")
                && (j.get("id").and_then(|v| v.as_str()) == Some(jid.as_str()) || j.get("songId").and_then(|v| v.as_str()) == Some(song_id))
        })
    }

    /// 重唱任务估算进度（0.02 → 0.92；edit_worker 的整首 save 只有一个长调用，拿不到真实阶段，进度条是估算值）。
    pub fn resing_progress(&self, song_id: &str, progress: f64) {
        let mut g = self.inner.lock().unwrap();
        if let Some(pos) = Self::resing_pos(&g, song_id) {
            if let Some(o) = g.jobs[pos].as_object_mut() {
                if o.get("state").and_then(|v| v.as_str()) == Some("running") {
                    o.insert("progress".into(), json!(progress));
                }
            }
            self.save_locked(&g);
        }
    }

    pub fn resing_done(&self, song_id: &str) {
        let mut g = self.inner.lock().unwrap();
        if let Some(pos) = Self::resing_pos(&g, song_id) {
            if g.jobs[pos].get("state").and_then(|v| v.as_str()) == Some("running") {
            if let Some(o) = g.jobs[pos].as_object_mut() {
                o.insert("state".into(), json!("done"));
                o.insert("progress".into(), json!(1.0));
                o.insert("label".into(), json!("重唱完成"));
                o.insert("endedAt".into(), json!(learner_state::now_ms()));
                o.insert("nodes".into(), json!([{"id": "convert", "state": "done"}, {"id": "mix", "state": "done"}]));
                o.remove("reason");
            }
            }
            self.save_locked(&g);
            self.cv.notify_all();
        }
    }

    pub fn resing_failed(&self, song_id: &str, reason: &str) {
        let mut g = self.inner.lock().unwrap();
        if let Some(pos) = Self::resing_pos(&g, song_id) {
            if g.jobs[pos].get("state").and_then(|v| v.as_str()) == Some("running") {
            if let Some(o) = g.jobs[pos].as_object_mut() {
                o.insert("state".into(), json!("failed"));
                o.insert("label".into(), json!("没重唱成"));
                o.insert("reason".into(), json!(reason));
                o.insert("endedAt".into(), json!(learner_state::now_ms()));
                o.insert("nodes".into(), json!([{"id": "convert", "state": "failed", "reason": reason}, {"id": "mix", "state": "skipped"}]));
            }
            }
            self.save_locked(&g);
            self.cv.notify_all();
        }
    }

    /// 2026-12-23 Batch 47：headless 被宿主退出/被 /api/quit 停止前，把还在 running/queued 的任务落为 failed（之前直接 exit(0)，任务停在 running，下次载入才变 failed / 或显示误导）。
    pub fn fail_running_on_exit(&self, reason: &str) {
        let mut g = self.inner.lock().unwrap();
        let now = learner_state::now_ms();
        let mut changed = false;
        for j in g.jobs.iter_mut() {
            let st = j.get("state").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if st == "running" || st == "queued" {
                if let Some(o) = j.as_object_mut() {
                    o.insert("state".into(), json!("failed"));
                    o.insert("reason".into(), json!(reason));
                    o.insert("endedAt".into(), json!(now));
                    if st == "running" {
                        if let Some(nodes) = o.get("nodes").and_then(|n| n.as_array()).cloned() {
                            let settled: Vec<Value> = nodes.iter().map(|n| {
                                let mut m = n.clone();
                                let ns = n.get("state").and_then(|v| v.as_str()).unwrap_or("");
                                if let Some(mm) = m.as_object_mut() {
                                    if ns == "running" { mm.insert("state".into(), json!("failed")); mm.insert("reason".into(), json!(reason)); }
                                    else if ns == "waiting" { mm.insert("state".into(), json!("skipped")); }
                                }
                                m
                            }).collect();
                            o.insert("nodes".into(), Value::Array(settled));
                        }
                        changed = true;
                    }
                }
            }
        }
        if changed { self.save_locked(&g); }
    }

    /// 2026-12-23 Batch 45：是否有任何任务在跑/排队（含重唱）——edit-save 落盘前预检，失败时不改 edit.json。
    pub fn any_active(&self) -> bool {
        let g = self.inner.lock().unwrap();
        g.jobs.iter().any(|j| matches!(j.get("state").and_then(|v| v.as_str()), Some("running") | Some("queued")))
    }

    /// 2026-12-23 Batch 45：是否有学歌/重跑任务在跑或在排队（重唱收尾时判断要不要停桥）。
    pub fn learner_active(&self) -> bool {
        let g = self.inner.lock().unwrap();
        g.jobs.iter().any(|j| {
            j.get("kind").and_then(|v| v.as_str()) != Some("resing")
                && matches!(j.get("state").and_then(|v| v.as_str()), Some("running") | Some("queued"))
        })
    }

    pub fn cancel(&self, id: &str) -> bool {
        let mut g = self.inner.lock().unwrap();
        // 2026-12-23 Batch 45：取消重唱（resing::<歌id>）只把该重唱任务标取消，绝不杀 worker 当前学歌子进程（之前误杀学歌）；
        // 换声线程没有可中断句柄，收尾时 resing_done/resing_failed 看到非 running 不会覆盖成 done。
        if id.starts_with("resing::") || g.jobs.iter().any(|j| j.get("id").and_then(|v| v.as_str()) == Some(id) && j.get("kind").and_then(|v| v.as_str()) == Some("resing")) {
            let now = learner_state::now_ms();
            let mut hit = false;
            for j in g.jobs.iter_mut() {
                if j.get("kind").and_then(|v| v.as_str()) == Some("resing") && j.get("id").and_then(|v| v.as_str()) == Some(id) {
                    let running = j.get("state").and_then(|v| v.as_str()) == Some("running");
                    if running {
                        if let Some(o) = j.as_object_mut() {
                            o.insert("state".into(), json!("cancelled"));
                            o.insert("label".into(), json!("已取消（换声收尾中）"));
                            o.insert("endedAt".into(), json!(now));
                        }
                        hit = true;
                    }
                }
            }
            if hit { self.save_locked(&g); }
            return hit;
        }
        let outcome = learner_state::cancel_job(&mut g.jobs, id);
        let ctrl = g.current.clone();
        self.save_locked(&g);
        match outcome {
            CancelOutcome::NotFound => false,
            CancelOutcome::Removed => true,
            CancelOutcome::StopRunning => {
                drop(g);
                if let Some(c) = ctrl {
                    c.cancel();
                }
                true
            }
        }
    }

    pub fn remove(&self, id: &str) -> bool {
        let mut g = self.inner.lock().unwrap();
        let ok = learner_state::remove_job(&mut g.jobs, id);
        if ok {
            self.save_locked(&g);
        }
        ok
    }

    pub fn player(&self, body: &Value) -> Result<(), String> {
        let mut g = self.inner.lock().unwrap();
        let Inner { commands, next_command, .. } = &mut *g;
        learner_state::push_command(commands, next_command, body)
    }

    /// 2026-12-23 Batch 52b：给已完成的学习任务动态补「主唱分轨异常」警告（含旧任务/上次完成时没写进 job 的）。
    fn enrich_job_warning(&self, jobs: Vec<Value>) -> Vec<Value> {
        let songs = songs_dir_of(&self.settings(), &self.data_dir);
        jobs.into_iter().map(|mut j| {
            let st = j.get("state").and_then(|v| v.as_str()).unwrap_or("");
            let is_resing = j.get("kind").and_then(|v| v.as_str()) == Some("resing");
            if st == "done" && !is_resing {
                let has_warn = j.get("warning").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false);
                if !has_warn {
                    let sid = j.get("songId").and_then(|v| v.as_str()).or_else(|| j.get("id").and_then(|v| v.as_str())).unwrap_or("").to_string();
                    if !sid.is_empty() {
                        if let Ok(s) = fs::read_to_string(songs.join(&sid).join("song.json")) {
                            if let Ok(v) = serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')) {
                                if let Some(w) = v.get("multiSingerWarning") {
                                    if w.get("detected").and_then(|x| x.as_bool()) == Some(true) {
                                        let msg = w.get("message").and_then(|x| x.as_str()).unwrap_or("检测到这首歌的主唱分轨可能异常（拆主唱没分干净），换声后可能发糊、发乱。建议换一首歌曲；或去「模型」页下载其他的拆主唱模型自己试。").to_string();
                                        let lbl0 = j.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                        let lbl = if lbl0.contains("主唱分轨异常") { lbl0 } else { format!("{}（注意：主唱分轨异常，拆主唱没分干净；建议换一首歌曲或去「模型」页下载其它拆主唱模型自己试）", lbl0) };
                                        if let Some(o) = j.as_object_mut() {
                                            o.insert("warning".into(), json!(msg));
                                            o.insert("label".into(), json!(lbl));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            j
        }).collect()
    }

    pub fn jobs_snapshot(&self, after: f64) -> (Vec<Value>, Vec<Value>) {
        let g = self.inner.lock().unwrap();
        (self.enrich_job_warning(g.jobs.clone()), learner_state::commands_after(&g.commands, after))
    }

    /// 2026-12-23 Batch 34 + Batch 45：播放器实例轮询用（/jobs?after=..&claim=1&origin=<实例 id>）：
    ///  - `origin` 非空时过滤掉命令里 origin 与它相同的（窗口自己广播的 stop 不回流给自己）；
    ///  - 会起播的命令（play / next / prev / resume）是「领取制」：只要之前被领过（id <= claimed_play），无论 claim 与否都不再下发；
    ///    只有 `claim=true` 的请求才推进已领取游标（首轮/只观察的请求 claim=false，不会把待播命令吞掉）；
    ///  - 同一批里若积压多条未领的 play，只下发最后一条（前面的视为被覆盖，仍标记已领）；
    ///  - 其它命令（stop/pause/seek/volume/edited…）对所有实例可见（各管各的播放器，stop 才能把两端都停住）。
    pub fn jobs_snapshot_claimed(&self, after: f64, claim: bool, origin: &str) -> (Vec<Value>, Vec<Value>) {
        let mut g = self.inner.lock().unwrap();
        let g = &mut *g;
        let mut out = Vec::new();
        let mut max_seen = g.claimed_play;
        let mut play_positions: Vec<usize> = Vec::new();
        for c in g.commands.iter() {
            let id = c.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            if (id as f64) <= after {
                continue;
            }
            let orig = c.get("origin").and_then(|v| v.as_str()).unwrap_or("");
            if !origin.is_empty() && orig == origin {
                continue;
            }
            let ty = c.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let claimable = matches!(ty, "play" | "next" | "prev" | "resume");
            if claimable && id <= g.claimed_play {
                continue;
            }
            if claim && claimable {
                if id > max_seen {
                    max_seen = id;
                }
            }
            if ty == "play" {
                play_positions.push(out.len());
            }
            out.push(c.clone());
        }
        // 连续多条 play 只保留最后一条（前面的直接被后一条覆盖；它们仍会被 claim 游标覆盖成已领）
        if play_positions.len() > 1 {
            let drop: std::collections::HashSet<usize> = play_positions[..play_positions.len() - 1].iter().copied().collect();
            out = out.into_iter().enumerate().filter(|(i, _)| !drop.contains(i)).map(|(_, v)| v).collect();
        }
        if claim {
            g.claimed_play = max_seen;
        }
        (self.enrich_job_warning(g.jobs.clone()), out)
    }

    pub fn cache_clear(&self) -> Value {
        let settings = self.settings();
        let root = songs_dir_of(&settings, &self.data_dir);
        let protect = { let g = self.inner.lock().unwrap(); learner_state::active_job_ids(&g.jobs) };
        let res = learner::clear_work_cache(&root, &protect);
        let mut out = Map::new();
        out.insert("ok".into(), json!(true));
        if let Some(o) = res.as_object() {
            for (k, v) in o {
                out.insert(k.clone(), v.clone());
            }
        }
        if let Some(stats) = learner::work_cache_stats(&root).as_object() {
            for (k, v) in stats {
                out.insert(k.clone(), v.clone());
            }
        }
        Value::Object(out)
    }

    pub fn cache_tidy(&self) -> Value {
        let settings = self.settings();
        let root = songs_dir_of(&settings, &self.data_dir);
        let protect = { let g = self.inner.lock().unwrap(); learner_state::active_job_ids(&g.jobs) };
        let before = learner::work_cache_stats(&root).get("bytes").and_then(|v| v.as_u64()).unwrap_or(0);
        let removed_work = learner::prune_work_cache(&root, WORK_CACHE_KEEP, &protect, WORK_CACHE_MAX_BYTES);
        let slim = learner::slim_old_songs(&root, WORK_CACHE_KEEP, &protect);
        let after = learner::work_cache_stats(&root).get("bytes").and_then(|v| v.as_u64()).unwrap_or(0);
        let slim_freed = slim.get("freedBytes").and_then(|v| v.as_u64()).unwrap_or(0);
        let freed = before.saturating_sub(after) + slim_freed;
        let mut out = Map::new();
        out.insert("ok".into(), json!(true));
        out.insert("removedWork".into(), json!(removed_work));
        out.insert("freedBytes".into(), json!(freed));
        out.insert("slimmed".into(), slim.get("slimmed").cloned().unwrap_or(json!([])));
        if let Some(stats) = learner::work_cache_stats(&root).as_object() {
            for (k, v) in stats {
                out.insert(k.clone(), v.clone());
            }
        }
        Value::Object(out)
    }

    // ---------- worker ----------

    fn worker_loop(self: Arc<Self>) {
        loop {
            let mut job: Value;
            {
                let mut g = self.inner.lock().unwrap();
                loop {
                    // 2026-12-23 Batch 45：重唱在跑时先不取学歌/重跑队列（共用换声桥/GPU，互斥）。
                    if g.jobs.iter().any(|j| j.get("kind").and_then(|v| v.as_str()) == Some("resing") && matches!(j.get("state").and_then(|v| v.as_str()), Some("running") | Some("queued"))) {
                        g = self.cv.wait_timeout(g, std::time::Duration::from_millis(500)).unwrap().0;
                        continue;
                    }
                    if let Some(pos) = g.jobs.iter().position(|j| j.get("state").and_then(|v| v.as_str()) == Some("queued")) {
                        let rerun_step = g.jobs[pos].pointer("/rerun/step").and_then(|v| v.as_str()).map(|s| s.to_string());
                        let label = match &rerun_step {
                            Some(step) => format!("重跑「{}」…", step),
                            None => learner::source_fetch_label(&g.jobs[pos]).to_string(),
                        };
                        if let Some(o) = g.jobs[pos].as_object_mut() {
                            o.remove("reason");
                        }
                        let mut p = Map::new();
                        p.insert("state".into(), json!("running"));
                        p.insert("startedAt".into(), json!(learner_state::now_ms()));
                        p.insert("label".into(), json!(label));
                        p.insert("progress".into(), json!(0));
                        learner_state::patch_job(&mut g.jobs[pos], &p);
                        // progress 0 也要从旧值降下来（同 TS patch 取 max 会保持旧 progress？新任务 progress=0）
                        if let Some(o) = g.jobs[pos].as_object_mut() {
                            o.insert("progress".into(), json!(0));
                        }
                        self.save_locked(&g);
                        job = g.jobs[pos].clone();
                        break;
                    }
                    g = self.cv.wait(g).unwrap();
                }
            }
            let id = job.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let outcome = if job.get("rerun").map(|r| r.is_object()).unwrap_or(false) {
                self.rerun_work(&mut job)
            } else {
                self.work(&mut job)
            };
            {
                let mut g = self.inner.lock().unwrap();
                if let Some(pos) = g.jobs.iter().position(|j| j.get("id").and_then(|v| v.as_str()) == Some(id.as_str())) {
                    let is_rerun = g.jobs[pos].get("rerun").map(|r| r.is_object()).unwrap_or(false);
                    let jclone = g.jobs[pos].clone();
                    let mut p = Map::new();
                    match outcome {
                        Ok(()) => {
                            let mut warn = String::new();
                            let mut multi_warning: Option<String> = None;
                            // 2026-12-23 Batch 56：song.json 与子进程退出几乎同时；若读得太早可能还没写完 → 短暂重试，避免漏报「换声失败，成品是原唱」。
                            let mut song_val: Option<Value> = None;
                            for _ in 0..15 {
                                if let Ok(s) = fs::read_to_string(self.songs_dir_for_job(&id).join("song.json")) {
                                    if let Ok(v) = serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')) { song_val = Some(v); break; }
                                }
                                std::thread::sleep(std::time::Duration::from_millis(100));
                            }
                            if let Some(v) = song_val {
                                {
                                    if v.get("voiceEngine").and_then(|x| x.as_str()) == Some("passthrough") {
                                        warn = "（注意：换声失败，成品是原唱）".to_string();
                                    }
                                    // 2026-12-23 Batch 52：检测到主唱分轨异常（拆主唱质检回退）→ 任务标签短提示 + job.warning 完整建议（Learn 任务卡显示）。
                                    if let Some(w) = v.get("multiSingerWarning") {
                                        if w.get("detected").and_then(|x| x.as_bool()) == Some(true) {
                                            multi_warning = Some(w.get("message").and_then(|x| x.as_str()).unwrap_or("检测到这首歌的主唱分轨可能异常（拆主唱没分干净），换声后可能发糊、发乱。建议换一首歌曲；或去「模型」页下载其他的拆主唱模型自己试。").to_string());
                                            warn.push_str("（注意：主唱分轨异常，拆主唱没分干净；建议换一首歌曲或去「模型」页下载其它拆主唱模型自己试）");
                                        }
                                    }
                                }
                            }
                            if multi_warning.is_none() {
                                if let Some(existing) = g.jobs.get(pos).and_then(|j| j.get("warning")).and_then(|x| x.as_str()) {
                                    if !existing.is_empty() { multi_warning = Some(existing.to_string()); }
                                }
                            }
                            if multi_warning.is_some() && !warn.contains("主唱分轨异常") {
                                warn.push_str("（注意：主唱分轨异常，拆主唱没分干净；建议换一首歌曲或去「模型」页下载其它拆主唱模型自己试）");
                            }
                            p.insert("state".into(), json!("done"));
                            p.insert("progress".into(), json!(1));
                            p.insert("label".into(), json!(format!("{}{}", if is_rerun { "重跑完成" } else { "学会了" }, warn)));
                            p.insert("endedAt".into(), json!(learner_state::now_ms()));
                            if let Some(msg) = multi_warning {
                                p.insert("warning".into(), json!(msg));
                            }
                            if let Some(nodes) = jclone.get("nodes").and_then(|n| n.as_array()) {
                                let settled: Vec<Value> = nodes.iter().map(|n| {
                                    let mut m = n.clone();
                                    let st = n.get("state").and_then(|v| v.as_str()).unwrap_or("");
                                    if st == "running" { if let Some(o)=m.as_object_mut(){o.insert("state".into(),json!("done"));} }
                                    else if st == "waiting" { if let Some(o)=m.as_object_mut(){o.insert("state".into(),json!("skipped"));} }
                                    m
                                }).collect();
                                p.insert("nodes".into(), Value::Array(settled));
                            }
                            learner_state::patch_job(&mut g.jobs[pos], &p);
                        }
                        Err(WorkOutcome::Skipped(msg)) => {
                            p.insert("state".into(), json!("done"));
                            p.insert("progress".into(), json!(1));
                            p.insert("label".into(), json!(msg));
                            p.insert("endedAt".into(), json!(learner_state::now_ms()));
                            learner_state::patch_job(&mut g.jobs[pos], &p);
                            if let Some(o) = g.jobs[pos].as_object_mut() { o.remove("reason"); }
                        }
                        Err(WorkOutcome::Failed(msg)) => {
                            let cancelled = g.jobs[pos].get("reason").and_then(|v| v.as_str()) == Some("取消了");
                            let final_msg = if cancelled { "取消了".to_string() } else { msg };
                            p.insert("state".into(), json!("failed"));
                            p.insert("reason".into(), json!(final_msg));
                            p.insert("endedAt".into(), json!(learner_state::now_ms()));
                            if let Some(nodes) = jclone.get("nodes").and_then(|n| n.as_array()) {
                                let settled: Vec<Value> = nodes.iter().map(|n| {
                                    let mut m = n.clone();
                                    if n.get("state").and_then(|v| v.as_str()) == Some("running") {
                                        if let Some(o) = m.as_object_mut() {
                                            o.insert("state".into(), json!("failed"));
                                            let existing = n.get("reason").and_then(|v| v.as_str()).unwrap_or("");
                                            let r = if existing.is_empty() { final_msg.clone() } else { existing.to_string() };
                                            o.insert("reason".into(), json!(r.chars().take(300).collect::<String>()));
                                        }
                                    }
                                    m
                                }).collect();
                                p.insert("nodes".into(), Value::Array(settled));
                            }
                            learner_state::patch_job(&mut g.jobs[pos], &p);
                        }
                    }
                    g.current = None;
                    self.save_locked(&g);
                }
            }
            let more = { let g = self.inner.lock().unwrap(); g.jobs.iter().any(|j| j.get("state").and_then(|v| v.as_str()) == Some("queued")) };
            if !more {
                // 2026-12-23 Batch 45：有重唱在跑时不要停桥（它会继续用换声桥到收尾）。
                let resing_active = { let g = self.inner.lock().unwrap(); g.jobs.iter().any(|j| j.get("kind").and_then(|v| v.as_str()) == Some("resing") && j.get("state").and_then(|v| v.as_str()) == Some("running")) };
                if !resing_active {
                    let settings = self.settings();
                    let _ = bridge::stop_bridge(&settings, &self.data_dir);
                }
            }
        }
    }

    fn songs_dir_for_job(&self, _id: &str) -> PathBuf {
        songs_dir_of(&self.settings(), &self.data_dir)
    }

    fn run_prepare_job(&self, jm: &mut Value, command: &str, args: &[String], env: &HashMap<String, String>) -> Result<(), String> {
        let (prep, ctl) = learner_run::start_prepare(command, args, env)?;
        {
            let mut g = self.inner.lock().unwrap();
            g.current = Some(ctl.clone());
            // 取消可能发生在下载/plan 阶段（那时 current 还是 None）：进 prepare 时补一次杀进程树
            let jid_now = jm.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let cancelled = g.jobs.iter().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(jid_now.as_str()))
                .map(|j| j.get("reason").and_then(|v| v.as_str()) == Some("取消了")).unwrap_or(false);
            if cancelled {
                ctl.cancel();
            }
        }
        let svc = self;
        let mut on_patch = |snap: &Value| svc.on_snapshot(snap);
        learner_run::wait_prepare(prep, jm, ctl, &mut on_patch)
    }

    fn check_missing(&self) -> Option<String> {
        let body = studio::settings_body(&self.runtime_dir, &self.data_dir)?;
        body.get("missing").and_then(|v| v.as_str()).map(|s| s.to_string())
    }

    fn work(&self, job: &mut Value) -> Result<(), WorkOutcome> {
        let fail = |s: String| WorkOutcome::Failed(s);
        let settings = self.settings();
        if self.check_missing().is_some() {
            // 2026-12-14（Node learner.ts work）：只缺模型（不是环境）就自动补，补完再过闸；环境（5GB）仍让用户点一键准备
            let needs = studio::recipe_and_needs(&self.runtime_dir, &self.data_dir).map(|(_, n)| n).unwrap_or_default();
            if should_auto_prepare(&needs) {
                let names: Vec<String> = needs.iter().filter_map(|n| n.get("name").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
                let mut p = Map::new();
                p.insert("label".into(), json!(format!("正在补{}…", names.join("、"))));
                p.insert("progress".into(), json!(0.02));
                self.set_fields(job, p);
                let _ = crate::setup_run::prepare_blocking(&self.runtime_dir, &self.data_dir);
            }
            if let Some(lack2) = self.check_missing() {
                return Err(fail(lack2));
            }
        }
        // 2026-12-23 Batch 54：默认音高提取器三裁判（judge）——开始学歌前确保 pitchy-sing 模型与依赖就位（缺则自动补；rmvpe/fcpe 无额外依赖）。
        let _pe_now = settings.get("pitchEngine").and_then(|v| v.as_str()).unwrap_or("judge").to_string();
        if let Err(e) = crate::settings_svc::ensure_pitch_ready(&self.runtime_dir, &self.data_dir, &settings, &_pe_now) {
            return Err(fail(format!("音高提取器（{}）还没准备好：{}", _pe_now, e)));
        }
        let id = job.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
            return Err(fail("歌曲 id 不合法".to_string()));
        }
        let songs = songs_dir_of(&settings, &self.data_dir);
        let final_dir = songs.join(&id);
        let learned = final_dir.join("song.json").exists() && (final_dir.join("mix.mp3").exists() || final_dir.join("mix.flac").exists());
        let relearn = job.get("relearn").map(|v| v == &Value::Bool(true)).unwrap_or(false);
        if learned && !relearn {
            return Err(WorkOutcome::Skipped("这首以前学过，没重学（要重学就跟我说「重学」）".to_string()));
        }
        let out = if learned { songs.join(format!(".relearn-{}", id)) } else { final_dir.clone() };
        if learned {
            let _ = fs::remove_dir_all(&out);
        } else {
            let _ = fs::remove_dir_all(out.join("work"));
        }
        let max_sec = settings.get("maxSec").and_then(|v| v.as_f64()).unwrap_or(600.0);
        fs::create_dir_all(&out).map_err(|e| fail(format!("建目录失败：{}", e)))?;

        // plan 副作用：先收桥引擎、确保桥与声音模型、同步桥模型
        let base = studio::resolved_svc_url(&settings, &self.data_dir_str);
        let token_old = bridge::read_bridge_token(&self.data_dir);
        let remote = settings.get("remote").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if remote.is_empty() {
            bridge::rest_svc(&base, &token_old);
        }
        let ensure_msg = bridge::ensure_bridge(&self.runtime_dir, &self.data_dir, &settings);
        let _ = fs::write(self.data_dir.join("bridge-ensure.log"), format!("{}\n", ensure_msg));
        // 2026-12-23 Batch 56（新用户首学踩坑）：桥刚起时 token 文件才生成；必须在 ensure_bridge 之后重新读 token，否则 /reload 带空 token → 401 → 桥仍用默认 ckpt（exp/xiaoman63/model_3000.pt 不存在）→ 所有换声段失败退回原唱（passthrough）。
        let base = studio::resolved_svc_url(&settings, &self.data_dir_str);
        let token = bridge::read_bridge_token(&self.data_dir);
        let safe_ckpt = bridge::ensure_voice_ckpt(&self.data_dir, &settings);
        let sync_ckpt = safe_ckpt.clone().or_else(|| settings.pointer("/paths/svcCkpt").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
        if let Some(ck) = &sync_ckpt {
            bridge::sync_svc_model(&base, &token, ck);
        }
        // 2026-12-25 对唱双音色：把「女声轨音色 / 男声轨音色」也链接进桥的 voice-import（真的换模型由 Python 在对应轨换声前发 /reload）
        for dk in ["duetVoiceFemale", "duetVoiceMale"] {
            if let Some(id) = settings.get(dk).and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                let _ = bridge::ensure_voice_ckpt_for(&self.data_dir, id);
            }
        }
        let plan_res = plan::build_plan_with_ckpt(&self.runtime_dir, &self.data_dir, &out, safe_ckpt).map_err(fail)?;
        if !plan_res.remote.is_empty() {
            return Err(fail("远程学歌（remote）本批未迁到 Rust".to_string()));
        }
        let audio = if job.get("ytId").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false) {
            out.join("source.wav")
        } else {
            out.join("source.m4a")
        };
        let title = job.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let artist = job.get("artist").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let mut lossless = false;
        let meta: (String, String, String, String); // title artist source who
        let file = job.get("file").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let yt_id = job.get("ytId").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if !file.is_empty() {
            if !Path::new(&file).exists() {
                return Err(fail(format!("找不到这个文件：{}", file)));
            }
            let low = file.to_lowercase();
            lossless = [".flac", ".wav", ".ape", ".aiff"].iter().any(|e| low.ends_with(e));
            let mut p = Map::new();
            p.insert("who".into(), json!("本地"));
            p.insert("cover".into(), json!(""));
            self.set_fields(job, p);
            fs::copy(&file, &audio).map_err(|e| fail(format!("复制源文件失败：{}", e)))?;
            meta = (title.clone(), artist.clone(), file.clone(), "本地".to_string());
        } else if !yt_id.is_empty() {
            if !audio.exists() {
                download_youtube(&plan_res.python, &yt_id, &out, "source").map_err(fail)?;
            }
            meta = (title.clone(), artist.clone(), format!("https://www.youtube.com/watch?v={}", yt_id), "YouTube".to_string());
        } else {
            let bvid = job.get("bvid").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let info = bili::info(&bvid).ok_or_else(|| fail("B 站上找不到这个视频（可能删了或者要登录才能看）".to_string()))?;
            let parts = info.get("parts").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let want_page = job.get("page").and_then(|v| v.as_f64()).unwrap_or(1.0) as i64;
            let part = parts.iter().find(|p| p.get("page").and_then(|v| v.as_i64()) == Some(want_page)).or_else(|| parts.first()).cloned().ok_or_else(|| fail("这个视频没有可以播放的分 P".to_string()))?;
            let up = info.get("up").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let cover = info.get("cover").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let mut p = Map::new();
            p.insert("who".into(), json!(up));
            p.insert("cover".into(), json!(cover));
            self.set_fields(job, p);
            let dur = part.get("durationSec").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if dur > max_sec {
                return Err(fail(format!("这首有 {} 分钟，太长了（最长 {} 分钟）", (dur / 60.0).round() as i64, (max_sec / 60.0).round() as i64)));
            }
            if !audio.exists() {
                let cid = part.get("cid").and_then(|v| v.as_i64()).unwrap_or(0);
                let src = bili::audio(&bvid, cid).ok_or_else(|| fail("B 站没给这个视频的音频".to_string()))?;
                let url = src.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let headers = src.get("headers").cloned().unwrap_or(json!({}));
                bili::download(url, &headers, &audio).map_err(fail)?;
            }
            let page = part.get("page").and_then(|v| v.as_i64()).unwrap_or(1);
            meta = (title.clone(), artist.clone(), format!("https://www.bilibili.com/video/{}?p={}", bvid, page), up);
        }
        {
            let mut p = Map::new();
            p.insert("progress".into(), json!(3.0 / 85.0));
            p.insert("label".into(), json!(learner::STEPS[1].1));
            self.set_fields(job, p);
        }
        let mut args: Vec<String> = vec![
            self.script_path(), "--config".into(), plan_res.config.clone(), "--audio".into(), audio.to_string_lossy().to_string(), "--out".into(), out.to_string_lossy().to_string(),
            "--title".into(), meta.0.clone(), "--artist".into(), meta.1.clone(), "--source".into(), meta.2.clone(), "--who".into(), meta.3.clone(),
            "--max-sec".into(), format!("{}", max_sec), "--no-lyrics".into(), "--out-format".into(), if lossless { "flac".into() } else { "mp3".into() },
        ];
        if let Some(k) = plan_res.key {
            args.push("--key".into());
            args.push(k.to_string());
        }
        if let Err(e) = self.run_prepare_job(job, &plan_res.python, &args, &plan_res.env) {
            return Err(fail(e));
        }
        let _ = fs::remove_file(&audio);
        if !out.join("song.json").exists() || (!out.join("mix.mp3").exists() && !out.join("mix.flac").exists()) {
            return Err(fail("学完了却没有生成歌曲文件".to_string()));
        }
        if out != final_dir {
            let _ = fs::create_dir_all(&final_dir);
            if let Ok(rd) = fs::read_dir(&out) {
                for e in rd.flatten() {
                    let name = e.file_name();
                    let src = e.path();
                    let dst = final_dir.join(&name);
                    if dst.exists() {
                        if dst.is_dir() { let _ = fs::remove_dir_all(&dst); } else { let _ = fs::remove_file(&dst); }
                    }
                    let _ = fs::rename(&src, &dst);
                }
            }
            let _ = fs::remove_dir_all(&out);
        }
        // 后台补歌词（不阻塞、不纳入学歌完成）
        self.spawn_lyrics_only(&plan_res.python, &plan_res.env, &meta.0, &meta.1, &id);
        let protect = self.protected_ids();
        let _ = learner::prune_work_cache(&songs, WORK_CACHE_KEEP, &protect, WORK_CACHE_MAX_BYTES);
        let _ = learner::slim_old_songs(&songs, WORK_CACHE_KEEP, &protect);
        let _ = EDIT_KEEP_WHEN_SLIMMED;
        // 2026-12-23 Batch 52b：换目录完成后把 song.json 里的主唱分轨异常警告写进 job（经 on_snapshot 落进 jobs.json，不依赖 worker 收尾读取）。
        if let Ok(s) = fs::read_to_string(final_dir.join("song.json")) {
            if let Ok(v) = serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')) {
                if let Some(w) = v.get("multiSingerWarning") {
                    if w.get("detected").and_then(|x| x.as_bool()) == Some(true) {
                        let msg = w.get("message").and_then(|x| x.as_str()).unwrap_or("检测到这首歌的主唱分轨可能异常（拆主唱没分干净），换声后可能发糊、发乱。建议换一首歌曲；或去「模型」页下载其他的拆主唱模型自己试。").to_string();
                        let mut p = Map::new();
                        p.insert("warning".into(), json!(msg));
                        self.set_fields(job, p);
                    }
                }
            }
        }
        Ok(())
    }

    fn script_path(&self) -> String {
        studio::norm_path(&self.runtime_dir.join("plugin").join("assets").join("sing").join("prepare.py"))
    }

    fn spawn_lyrics_only(&self, python: &str, env: &HashMap<String, String>, title: &str, artist: &str, song_id: &str) {
        let settings = self.settings();
        let songs = songs_dir_of(&settings, &self.data_dir);
        let id = song_id.to_string();
        let final_dir = songs.join(&id);
        let pyw = if python.to_lowercase().ends_with("python.exe") {
            format!("{}pythonw.exe", &python[..python.len() - "python.exe".len()])
        } else {
            python.to_string()
        };
        let exe = if Path::new(&pyw).exists() { pyw } else { python.to_string() };
        let dry = final_dir.join("edit").join("dry.flac");
        let src = if dry.exists() { dry } else { final_dir.join("orig.mp3") };
        let log_path = songs.parent().map(|p| p.join("lyrics-spawn.log")).unwrap_or_else(|| self.data_dir.join("lyrics-spawn.log"));
        let log = fs::OpenOptions::new().create(true).append(true).open(&log_path).ok();
        let mut c = Command::new(&exe);
        c.args([self.script_path().as_str(), "--lyrics-only", "--config", &final_dir.join("recipe.json").to_string_lossy(), "--audio", &src.to_string_lossy(), "--out", &final_dir.to_string_lossy(), "--title", title, "--artist", artist])
            .stdin(Stdio::null())
            .env_clear()
            .envs(env);
        if let Some(f) = &log {
            if let (Ok(o), Ok(e)) = (f.try_clone(), f.try_clone()) {
                c.stdout(Stdio::from(o)).stderr(Stdio::from(e));
            } else {
                c.stdout(Stdio::null()).stderr(Stdio::null());
            }
        } else {
            c.stdout(Stdio::null()).stderr(Stdio::null());
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000 | 0x0000_0200);
        }
        if let Err(e) = c.spawn() {
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&log_path) {
                use std::io::Write;
                let _ = writeln!(f, "spawn error {} exe={} script={}", e, exe, self.script_path());
            }
        }
    }

    #[allow(dead_code)]
    fn current_song_id(&self) -> String {
        // 正在运行的任务 id（学完换目录后由 spawn_lyrics_only 使用；取 state 里 running 的第一个）
        let g = self.inner.lock().unwrap();
        g.jobs.iter().find(|j| j.get("state").and_then(|v| v.as_str()) == Some("running")).and_then(|j| j.get("id")).and_then(|v| v.as_str()).unwrap_or("").to_string()
    }

    fn rerun_work(&self, job: &mut Value) -> Result<(), WorkOutcome> {
        let fail = |s: String| WorkOutcome::Failed(s);
        let settings = self.settings();
        let song_id = job.pointer("/rerun/songId").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let step = job.pointer("/rerun/step").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let songs = songs_dir_of(&settings, &self.data_dir);
        let dir = songs.join(&song_id);
        let song_file = dir.join("song.json");
        let recipe_path = dir.join("recipe.json");
        if !song_file.exists() || !dir.join("work").exists() || !recipe_path.exists() {
            return Err(fail("这首歌的分步缓存不在了（可能被清理或以前学的歌没保留），不能单节点重跑".to_string()));
        }
        if let Some(lack) = self.check_missing() {
            return Err(fail(lack));
        }
        let song: Value = fs::read_to_string(&song_file).ok().and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()).unwrap_or(json!({}));
        let audio_edit = dir.join("edit").join("orig.mp3");
        let audio_in = if audio_edit.exists() { audio_edit } else { dir.join("work").join("mix.wav") };
        if !audio_in.exists() {
            return Err(fail("这首歌缺少可用的原始音频，不能单节点重跑".to_string()));
        }
        bridge::ensure_bridge(&self.runtime_dir, &self.data_dir, &settings);
        // 2026-12-22 Batch 24：单节点重跑也要先确保「当前声音模型」并同步给桥（同整首学歌 run_full 的 502–508 行）：
        // 否则桥没有 ckpt，换声引擎按默认 exp/xiaoman63/model_3000.pt 加载失败（找不到 config.yaml）→ 6 段 convert 全挂 → passthrough 用原唱。
        {
            let base = studio::resolved_svc_url(&settings, &self.data_dir_str);
            let token = bridge::read_bridge_token(&self.data_dir);
            let safe_ckpt = bridge::ensure_voice_ckpt(&self.data_dir, &settings);
            let sync_ckpt = safe_ckpt.clone().or_else(|| settings.pointer("/paths/svcCkpt").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
            if let Some(ck) = &sync_ckpt {
                bridge::sync_svc_model(&base, &token, ck);
            }
            for dk in ["duetVoiceFemale", "duetVoiceMale"] {
                if let Some(id) = settings.get(dk).and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    let _ = bridge::ensure_voice_ckpt_for(&self.data_dir, id);
                }
            }
        }
        let cfg: Value = fs::read_to_string(&recipe_path).ok().and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()).unwrap_or(json!({}));
        let pick_str = |k: &str| cfg.get(k).and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty());
        let python = pick_str("python").or_else(|| pick_str("rvcPython")).unwrap_or_else(|| {
            let engine = crate::setup_base::setup_python(&self.data_dir.join("engine"));
            studio::norm_path(&engine)
        });
        let env = plan::process_env_managed(&settings, &self.data_dir_str);
        let song_audio = song.get("audio").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
        // 2026-12-23 Batch 46：重跑的成品格式按现有成品文件决定（mix.flac 优先，其次 mix.mp3/wav）；只看 song.audio 时旧 mix.flac 会遮蔽新生成的 mix.mp3（播放/下载仍拿到旧文件）。
        let out_format = if song_audio.ends_with(".flac") || (dir.join("mix.flac").exists() && !song_audio.ends_with(".mp3")) { "flac" } else { "mp3" };
        let s_or = |k: &str, d: &str| song.get(k).and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| d.to_string());
        let title = s_or("title", job.get("title").and_then(|v| v.as_str()).unwrap_or(""));
        let key_shift = song.get("keyShift").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let key_s = if key_shift.fract() == 0.0 { format!("{}", key_shift as i64) } else { format!("{}", key_shift) };
        let mut args: Vec<String> = vec![
            self.script_path(), "--config".into(), studio::norm_path(&recipe_path), "--audio".into(), studio::norm_path(&audio_in), "--out".into(), studio::norm_path(&dir),
            "--title".into(), title, "--artist".into(), s_or("artist", ""), "--source".into(), s_or("source", ""), "--who".into(), s_or("who", ""),
            "--max-sec".into(), "99999".into(),
        ];
        if step != "lyrics" {
            args.push("--no-lyrics".into());
        }
        args.extend(["--out-format".into(), out_format.into(), "--key".into(), key_s, "--from".into(), step.clone()]);
        if let Err(e) = self.run_prepare_job(job, &python, &args, &env) {
            return Err(fail(e));
        }
        if !song_file.exists() || (!dir.join("mix.mp3").exists() && !dir.join("mix.flac").exists()) {
            return Err(fail("重跑完了却没有生成歌曲文件".to_string()));
        }
        let protect = self.protected_ids();
        let _ = learner::prune_work_cache(&songs, WORK_CACHE_KEEP, &protect, WORK_CACHE_MAX_BYTES);
        let _ = learner::slim_old_songs(&songs, WORK_CACHE_KEEP, &protect);
        Ok(())
    }
}

fn download_youtube(python: &str, id: &str, out_dir: &Path, name: &str) -> Result<(), String> {
    let ok = !id.is_empty() && (6..=20).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !ok {
        return Err("YouTube 视频 id 不对".to_string());
    }
    let out_tpl = out_dir.join(format!("{}.%(ext)s", name));
    let mut c = Command::new(python);
    c.args(["-m", "yt_dlp", "--no-warnings", "-f", "bestaudio/best", "-x", "--audio-format", "wav", "--audio-quality", "0", "--postprocessor-args", "-ar 44100 -ac 2", "-o", &out_tpl.to_string_lossy(), &format!("https://www.youtube.com/watch?v={}", id)])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().map_err(|e| format!("YouTube 下载失败：{}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        let chars: Vec<char> = err.chars().collect();
        let tail: String = if chars.len() > 300 { chars[chars.len() - 300..].iter().collect() } else { err };
        return Err(format!("YouTube 下载失败：{}", tail.trim()));
    }
    Ok(())
}

#[allow(dead_code)]
fn _ensure_used_imports() {
    let _ = (apply_job_event, step_progress, EDIT_KEEP_WHEN_SLIMMED);
}
