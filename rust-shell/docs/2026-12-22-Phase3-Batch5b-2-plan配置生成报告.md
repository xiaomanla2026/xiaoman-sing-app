# Phase 3 · Batch 5b-2 报告：studio.plan 学歌配置生成（纯配置部分，未切路由）（2026-12-22）

## 结论

学歌编排依赖的 `studio.plan()` 配置生成已移植到 `rust-shell/src/plan.rs`（630 行）：按当前 settings + catalog + steps.json + voices 生成 `{recipe, voice?, ...config}`（写 `<out>/recipe.json`）并构造子进程环境 env。用回归 home 里 Node 生成并验证过的《测试短歌30秒》`recipe.json` 做对照：Rust 生成结果 **JSON deep-equal 完全一致**；`cargo test` **9 passed / 0 failed**。本轮**没有切任何路由**，学歌仍由 Node 执行。

## 改了什么

- 新增 `src/plan.rs`（630 行，`mod plan;`），对照 TS 正本 `studio.ts plan()` + `recipe.ts buildConfig/chainOf/validateStepParams/applyStepParamsToConfig/svcFor/msstComplete/modelsFor` + `studio/env.ts buildProcessEnv`：
  - manual 模式：settings.python 与 settings.config 都非空 → 不写文件，返回 `{python, config, key:null, remote, recipe:"manual", env(managed=false)}`。
  - recipe 模式：`resolveRecipe`；声音 `settings.voice` → 找不到退回 `xiaoman-dsvc` → 都没有则 voice 省略；`paths.svcCkpt` 为空时补 `<dataDir>/svc/exp/xiaoman-dsvc/model.pth`。
  - `buildConfig`：校验 `modelsFor(use)`（whisper-large-v3 跳过）；选 MSST 目录（用户 msstHome 可运行 → installDir/msst → `<dataDir>/msst`）；`msstPython/msstEntry/logicCfg/logicCkpt/karaCfg/karaCkpt/dereverbCfg/dereverbCkpt` 的默认值与 `pick`；小模型 `fromShelf`（MSST/pretrain 或 shelf/<id>）与缺模型/缺文件中文报错；`separator`（logic-roformer / sep-deux / 货架小模型）、`karaoke`（kara-becruily / kara-frazer / 货架）、`dereverb`（derev-anvuew / 货架）；`python/home/opentune/model/whisperModel/pitch/svc/steps`；`svcFor`（fast→25 步、推荐 50；use.svc 覆盖；GPU 显存 >0 且 <12000MB 时分块 45/75s——本机 24560MB 不改）；`steps[].params` 落到 cfg 兼容键（STEP_PARAM_MAP，17 条映射）。本机回归配置：separate logic-roformer、karaoke kara-becruily、dereverb derev-anvuew、steps 11 步（load/separate/karaoke/dereverb/pitch/convert{step:25}/analyze/mix{accompanimentMix:0.8}/lyrics/denoise/deess）→ svc `{chunkSec:60, step:25}`。
  - `chainOf`：自定义 steps 校验（已知步骤白名单 14 个、必选 load/separate/pitch/convert/mix、karaoke/dereverb 需对应模型、params 白名单+类型+范围 clamp、backend 校验），或按开关生成默认链路（load/separate/[karaoke]/[dereverb]/[opentune]/pitch/convert/analyze/mix/lyrics）；params 空则省略。
  - studio.plan 收尾：config 没有 `harmonyMix`/`accompanimentMix` 时才用 settings 的值（节点参数优先）；写 `lyricsEngine`（默认 auto）与 `keepWork=true`；包装 `{recipe:id, voice?:name, ...config}` 写 `<out>/recipe.json`（serde_json pretty，内容深比较与 Node 一致）。
  - `buildProcessEnv`：继承当前进程环境 + `PYTHONUTF8=1`、`PYTHONIOENCODING=utf-8`；`DSH_SING_SVC`（resolvedSvcUrl：settings.paths.svcUrl → bridge/port → 9881）、`DSH_SING_SVC_TOKEN`（`<dataDir>/bridge/token` trim）；whisperCli+Ggml 都非空才写 `DSH_SING_WHISPER_CLI/GGML`；asrCli/asrModel/asrAligner 各自非空写 `DSH_SING_ASR_CLI/MODEL`、`DSH_SING_ALIGNER`；managed=true 追加 `XIAOMAN_SING_HOME=dataDir`、`KMP_DUPLICATE_LIB_OK=TRUE`、`HF_HUB_OFFLINE=1`、`PATH=<dataDir>/engine/bin;<原 PATH>`。
- `src/main.rs` 加 `mod plan;`；`shell_http.rs` 未改（仍 1,428 行）；plan 模块暂未被路由引用（`#![allow(dead_code)]`），release 链接优化后 exe 大小未变。

## 验证（2026-12-22，回归 home）

1. `cargo test`：**9 passed / 0 failed**（新增 `plan_for_regression_short30_matches_node_recipe_json`）：用当前 `bundle-runtime` 的 catalog.json/steps.json + 回归 home `settings.json` + voices 生成 plan 到临时目录，读回 `<tmp>/recipe.json` 与回归 home `songs/local-short30/recipe.json`（B4b 真机学完由 Node 生成）深比较 **完全相等**；并断言 recipe=custom、key=0、remote=""、env 的 XIAOMAN_SING_HOME/KMP_DUPLICATE_LIB_OK/HF_HUB_OFFLINE/PYTHONIOENCODING、PATH 以 `<dataDir>/engine/bin;` 开头、含 DSH_SING_SVC。测试中 GPU 探测（PowerShell CIM）约 2.7s。
2. 已装 release 回归：`verify_b5a.py --release` **14 passed / 0 failed**；`tests/verify_m1.ps1` **5/5 PASS**。
3. 退出清理：无 `xiaoman-rust-shell.exe`、无 `edit_worker.py`、无 `node.exe shell.mjs`；17890/17891 closed；`close-pref=tray`。
4. 真实 home 未动：`settings.json` mtime 2026/12/22 02:03:24（2,731 B）、`jobs.json` 2026/12/21 03:00:27（18,323 B）。测试写文件只在系统临时目录（测后清理）。

## 体积

- 安装包 **32,389,091 B = 32.39 MB（30.89 MiB）**（4b-3 32,384,746 B，+4,345 B）；exe **12,518,400 B**（与 4b-3 相同，plan 未被引用被链接器裁掉）；安装目录 **127,861,997 B = 127.86 MB（121.94 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 未迁 / 未做（不虚报）

- plan 的**副作用部分未做**：`ensureBridge`、`ensureVoiceCkpt`（toBridgeExp 硬链接+复制 config.yaml）、`restSvc`（POST /stop-engine）、`syncSvcModel`（/health + POST /reload）——这些等 Learner 状态机接线时实现；`uvr6` 分离后端的 plan 配置未迁（`separatorEngine=uvr6` 时 `build_plan` 返回 Err）；远程学歌 `prepareRemote` 未迁。
- 学歌编排本体全部仍在 Node：POST learn、GET jobs、cancel、rerun、job-remove、player、command、/api/events SSE、后台补歌词、dataset/train、cache-clear/cache-tidy。
- 下一步（5b-3）：Rust Learner 状态机（jobs 持久化/队列）+ 本地文件路径 + 起 prepare.py 解析事件（接 5b-1 的 step_progress/apply_job_event）+ 取消/超时/内存看门狗/kill 进程树 + 学完收尾 prune/slim + rerun，再切 learn/jobs/cancel/rerun/job-remove/player/command/SSE 路由并做 Node 对照与真机学歌回归；随后 6/7/8。
