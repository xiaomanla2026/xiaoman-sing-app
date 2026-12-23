# Phase 3 · Batch 5b-7 报告：Rust Learner 单例 + 后台 worker + 学歌/重跑链路接线，learner 路由与 /api/events 切到 Rust（2026-12-22）

## 结论

学歌编排从 Node 切到了 Rust：新增 `rust-shell/src/learner_svc.rs`（640 行）组装 5b-1..5b-6 的基础件成单例服务（jobs/commands 锁 + Condvar 后台 worker + work/rerunWork），`shell_http.rs`（1,619 行）迁入 **POST learn / rerun / cancel / job-remove / player / cache-clear / cache-tidy、GET jobs、GET `/api/events`（SSE）**。真机全流程实测（回归 home）：Rust 发起本地 30 秒 flac 学歌 **172.2 秒完成**（11 节点全 done，`voiceEngine=dsvc` 换声成功），产物写回归 home、歌库 34→35 首、首页出现《Rust自测30秒》、后台补歌词异步完成（7 句）；`cargo test` **22 passed / 0 failed / 1 ignored**；已装 release `verify_b5a.py --release` **14 passed / 0 failed**、`verify_m1.ps1` **5/5 PASS**。真实歌库未动。

## 改了什么

- 新增 `src/learner_svc.rs`（640 行，`mod learner_svc;`）：
  - `init(runtime_dir, data_dir)` 在 `shell_http::start` 启动时调用：读 jobs.json（running→failed 不续跑），建全局单例，起后台 worker 线程（Condvar 等待）。
  - worker_loop：取第一个 queued → patch running（`startedAt`、label「重跑「step」…」或「去 B 站取这首歌」、progress 0、去掉 reason）→ 执行 work/rerunWork → 收尾：成功（done、progress 1、label「学会了」/「重跑完成」+ voiceEngine=passthrough 时加「（注意：换声失败，成品是原唱）」、nodes running→done / waiting→skipped）；Skipped(msg)（done、progress 1、label=msg、去 reason）；Failed(msg)（若 state 里 reason 已是「取消了」则 msg=「取消了」；failed、reason、endedAt、nodes running→failed 带 reason 截 300）。每次事件通过 `on_snapshot` 写回 state 并落盘 jobs.json（保留取消写下的 reason）；队列空时调 `bridge::stop_bridge` 收桥。
  - 对外方法：`learn`（enqueue_learn + save + 唤醒 worker）、`rerun`（enqueue_rerun 校验 + 唤醒）、`cancel`（CancelOutcome：StopRunning 时取 current RunControl 调 cancel 杀进程树）、`remove`、`player`（push_command）、`jobs_snapshot(after)`、`cache_clear`（protect=active_job_ids）、`cache_tidy`（prune_work_cache + slim_old_songs，protect=active ids，freedBytes=max(0,before-after)+slim.freedBytes，返回 removedWork/slimmed+stats）。
  - `work(job)`：`studio::settings_body` 的 missing 非空直接 Failed(lack)（**自动补模型 prepare 未迁**）；已学过且未 relearn → Skipped；relearn 用 `.relearn-<id>` 临时目录、非 relearn 清旧 work；建 out；plan 副作用：rest_svc（remote 空时）→ ensure_bridge → ensure_voice_ckpt → sync_svc_model → `plan::build_plan_with_ckpt`（clean 时把 safe ckpt 覆盖进 paths.svcCkpt）；三路输入：本地文件（校验存在、flac/wav/ape/aiff 无损、copy 到 source.m4a、who=本地）／YouTube（`python -m yt_dlp` 下 wav，id 正则校验）／B 站（bili::info 找分 P、时长超 maxSec 报错、who/cover patch、bili::audio 最高码率 + bili::download 到 source.m4a）；patch progress 3/85 + label「把人声和伴奏分开」；args 按 TS（`--config/--audio/--out/--title/--artist/--source/--who/--max-sec/--no-lyrics/--out-format`，key 非空带 `--key`）；`run_prepare_job` 存入 current RunControl 后 wait_prepare；成功后删源音频、校验 song.json+mix.(mp3|flac)、`.relearn` 目录逐项换入 final、后台 `pythonw`（不存在用 python）起 `--lyrics-only`（stdout/stderr 追加 songsDir/../lyrics-spawn.log，detached，不等待）、prune_work_cache + slim_old_songs（protect=rerun_protected_ids）。
  - `rerun_work(job)`：校验 song.json/work/recipe.json/（edit/orig.mp3|work/mix.wav）与 missing → ensure_bridge → 从歌曲 recipe.json 取 python（python→rvcPython→engine python）→ env=plan::process_env_managed → args（`--max-sec 99999`，step!=lyrics 加 `--no-lyrics`，`--out-format` 按 song.audio 是否 .flac，`--key` 取 song.keyShift，`--from step`）→ wait_prepare → 校验产物 → prune/slim。
  - `download_youtube`：id `[A-Za-z0-9_-]{6,20}` 校验；`python -m yt_dlp --no-warnings -f bestaudio/best -x --audio-format wav --audio-quality 0 --postprocessor-args "-ar 44100 -ac 2" -o <out>/source.%(ext)s https://www.youtube.com/watch?v=<id>`，失败取 stderr 末尾 300 字符。
- `src/plan.rs`：加 `build_plan_with_ckpt(..., ckpt_override)`（manual 不变）与 `process_env_managed(settings, data_dir_str)`（供 rerun 用）。
- `src/shell_http.rs`（1,428 → 1,619 行）：`start` 里初始化 learner 单例；`STUDIO_NODE_DIRTY` 豁免名单扩为 tour/telemetry/player/learn/rerun/cancel/job-remove/cache-clear/cache-tidy（这些现在 Rust 自己处理，不再让 studio/settings 回退 Node）；GET 新增 jobs、`/api/events` 直答 SSE；POST 新增 7 条；响应 headers 同 Node `application/json` + `no-store`；错误文案/状态按 index.ts（learn 无引用 400、缺件 409 带 needs、rerun 缺参 400、player 非法动作 400、cancel/job-remove 返回 {ok:bool}）；SSE 同 shell.mjs（`: connected`，每 1.5s 比签名 `[id,state,round(progress*100)]`，变了推 `data: {jobs}`，否则 `: ping`，断开即退出）。
- 测试辅助脚本 `F:/Xiaoman/tmp/rust-install/verify_b5a.py` 的 edit sanity 从 `local-short30` 改为新完整歌 `local-rust-selftest-30s`（原因是学歌收尾按新的「只留最新 1 首完整」策略把 local-short30 的 work/edit 瘦身了，旧校验预期 200 已过时；两边都返回同样的 409）。

## 验证（2026-12-22 03:27–03:4x，XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home）

1. 基本接口（debug 直连 17890）：GET jobs 与 Node 17891 **deep-equal**（31 条、missing null、commands []；debug 启动时 Node 也读同一 jobs.json）；无引用 learn → 400 `{"error":"没有 BV 号","ok":false}`；player 非法动作 → 400 `「不认识这个动作」`，合法 `{action:"play",song:"s1",value:12}` → 200 且 `jobs?after=0` 的 commands 为 `[{id:1,songId:s1,type:play,value:12}]`、`?after=1` 为空；cancel/job-remove 不存在 id → `{ok:false}`。
2. 已学过跳过：POST learn `{file: 原 short30 源, title:"测试短歌30秒"}` → 入队 `local-short30`，不到 1s 变 done，label「这首以前学过，没重学（要重学就跟我说「重学」）」progress 1。
3. **真机完整学歌（Rust Learner 执行 prepare.py）**：POST learn `{file:"F:/Xiaoman/tmp/rust-install/rust-selftest-30s.flac", title:"Rust自测30秒", artist:"小满"}` → id `local-rust-selftest-30s`；轮询进度：separate→karaoke（0.529）→dereverb→pitch（0.565）→convert（0.804）→analyze（0.896）→mix（0.913）→done（1.0，「学会了」）；`startedAt→endedAt = 172,243 ms`；11 节点全 done：load 0.089 / separate 30.888 / karaoke 25.405 / dereverb 24.182 / pitch 35.717 / convert 45.012 / denoise 0.152 / deess 0.119 / analyze 2.015 / mix 3.076 / lyrics 0.001（秒）。
   - 换声桥：`bridge-ensure.log` 记录「桥已启动（换声引擎 ddsp63）」，prepare.py 的 convert 走了她自己的声音（song.json `voiceEngine=dsvc`，不是 passthrough）；任务结束空闲后 worker 调 stop_bridge，退出后 9881 无监听、无 server.mjs 残留。
   - 产物（回归 home `songs/local-rust-selftest-30s/`）：`edit/` 9 文件（back.mp3/dry.flac/edit.json/inst.mp3/lead.mp3/orig.mp3/plan.npy/raw.npy/vocals.mp3）、work/ 188,504,561 B、mix.flac 3,135,058 B、song.json（durationSec 30.09、voiceEngine dsvc、lyrics 0→7）、recipe.json、workflow-run.json；GET audio?id=... → 200 audio/flac 3,135,058 B；library 34→35 首含该歌；GET cache：count 1（local-rust-selftest-30s 188,504,561 B，旧 short30 work 已被 prune）。
   - 后台补歌词：任务结束约 30s 后异步跑完，`lyrics-spawn.log` 新增该歌 `{"step":"lyrics","state":"done","lines":7,...,"source":"qwen3-asr"}` 与 `total 37.6`，song.json lyrics 变 7；退出后无 pythonw 残留。
   - 真机 UI（debug 实例，UIA）：首页「已经会唱 35」「全部 35 首 →」「Rust自测30秒」「测试短歌30秒」；`tests/verify_m1.ps1` **5/5 PASS**。
4. 已装 release：`verify_b5a.py --release` **14 passed / 0 failed**（studio 59,327 B / settings 2,084 B deep-equal、library 35、pretrain、telemetry、asset、edit 新歌 200 两边一致）；GET jobs 两边 200/31 条 deep-equal；SSE 200 `text/event-stream; charset=utf-8` + `cache-control: no-cache` 首行 `: connected`；POST player 后 GET commands 正常；`tests/verify_m1.ps1` **5/5 PASS**。
5. `cargo test`：**22 passed / 0 failed / 1 ignored**。
6. 退出清理：无 `xiaoman-rust-shell.exe`/`edit_worker.py`/`pythonw.exe`/`node.exe shell.mjs`/`server.mjs`；17890/17891/9881 无监听；close-pref=tray。
7. 真实 home 未动：`settings.json` 仍 2026/12/22 02:03:24（2,731 B）、`jobs.json` 仍 2026/12/21 03:00:27（18,323 B）；真实歌库仍 32 首（未写入）。回归 home 状态变化（仅回归 home）：新增完整歌 `local-rust-selftest-30s`（35 首），旧 `local-short30` 按新瘦身策略只剩 inst.mp3+dry.flac+mix 等（/edit 409 relearn），`jobs.json` 更新为含该任务、`bridge-ensure.log`/`bridge.log`/`lyrics-spawn.log`/`bridge/` 日志更新。

## 体积

- 安装包 **32,532,276 B = 32.53 MB（31.03 MiB）**（5b-6 32,374,610 B，+157,666 B——learner 服务接线后代码真正进二进制）；exe **13,198,336 B**（+680 KB）；安装目录 **128,541,933 B = 128.54 MB（122.59 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 未迁 / 已知边界（不虚报）

- **外部 `/api/sing`（shell.mjs）仍调用 Node 插件进程内胶囊的 Node Learner**：桌面页面与插件路由现在走 Rust，但 QQ/Coopanion 等机器人走 `/api/sing` 点歌时仍是 Node learner（两个 Learner 内存状态互不可见，且共享 jobs.json 文件）。这是下一批必须处理的（让 `/api/sing` 走 Rust learner，或把 `/api/sing` 一并切过来）。
- 缺模型时自动 `prepare`（下载/已装模型补齐）未迁：Rust work 遇 check lack 直接失败（不再自动补模型）；`/prepare`、`/model`、`/import`、`voice-*`、`settings` POST、`tour`、`dataset*`、`train*` 仍 Node。
- YouTube 下载代码已搬但**未 live 测试**；B 站 `download()` 只测过 API 取 URL（本轮真机学歌用的是本地文件），B 站整首学歌未端到端实测。
- `cancel` 正在学的真实任务、`rerun --from` 真实重跑、`cache-clear/cache-tidy` live 修改、SSE 数据帧（只验了连接头与首行；jobs 变更推送未逐帧对照）未实测；`rerun` 逻辑仅按 TS 复刻 + 单测。
- 目录合法性/worker 退出：应用关闭时不强杀正在学的任务（同 Node 进程退出语义）；启动时 jobs.json 若遗留 queued 任务，Rust worker 与 Node 插件 Learner 都可能各自 next()（正常结束不会出现；异常遗留时是已知风险）。
- plan 的 `DEFAULT_SVC_CONFIG` 模板、bridge 文件刷新/旧版本停桥、`uvr6` 分离后端、远程 `prepareRemote` 未迁；Batch 6（换声桥 Rust 化 + EditWorker + 修音写路径）、Batch 7（训练/两轨）、Batch 8（去 node.exe）未动。
