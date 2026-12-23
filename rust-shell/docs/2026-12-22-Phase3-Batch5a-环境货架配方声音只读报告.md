# Phase 3 · Batch 5a 报告：环境 / 货架 / 配方 / 声音 只读状态（2026-12-22）

## 结论

Rust 壳现在直答 **GET `/api/dsh-xiaoman-cover/settings`** 与 **GET `/api/dsh-xiaoman-cover/studio`**，复刻 Node 插件宿主 `studio.status()` / `index.ts GET settings` 的只读语义。回归 home 上 Rust 17890 与 Node 直连 17891：**14 passed / 0 failed**，两个接口 JSON deep-equal，字节数也完全相同（studio 59,327 B、settings 2,084 B）。真实歌库未动。

本轮属于 Batch 5a 的「只读/环境部分」；4b 的 GET settings / GET studio 随之完成（预训练底模 GET pretrain 已在 02:33 迁过并复用同一份 `pretrain_state`）。

## 改了什么

- 新增 `rust-shell/src/studio.rs`（1,165 行）：`mod studio;` 接入 `main.rs`。对照 TS 正本（2026-12-22 版）：
  - `index.ts` `normalize()` / `validRecipeChoice` / `DEFAULTS` / `EMPTY_PATHS`：读 `<dataDir>/settings.json`（去 BOM）→ 规范化（字符串 trim、枚举默认值、`maxSec` clamp 10–7200、mix clamp、paths 默认 `msstEntry` 指 `<runtime>/plugin/assets/sing/run_msst.py`）；读不到/坏 JSON 回 DEFAULTS。
  - `recipe.ts`：`resolveRecipe`（custom 用 custom，否则按 id 找，找不到回第一项）、`modelsFor`、`msstComplete`（inference.py / utils/audio_utils.py / models / dereverb yaml / dereverb ckpt）。
  - `shelf.ts`：加载 `<runtime>/plugin/assets/catalog.json`（107 模型 + 末尾追加 `opentune-control` = 108）；`installed`（MSST 权重认 `msst/pretrain` 或旧 `models/<id>/`、skips yaml；`uvrDir` 认 `models/uvr6/<uvrDir>/`；`msst`+`uvrDir` 共享模型走 `ensureShared`（硬链接优先、copy 兜底，权重两处都要有）；`bytes` 为 files.size 之和；`status` 顺序同 catalog）。
  - `setup.ts` / `setup/runtime.ts`：`ready()` = `<dataDir>/engine/ready.json` 可解析且 `venv/Scripts/python.exe` 与 `code/msst` 存在；`ensureGpu()` 首次探测后缓存（`OnceLock`），Windows 路径同 `detectGpu`：4 个 nvidia-smi 位置（支持 `CUDA_VISIBLE_DEVICES` 选卡）→ PowerShell CIM 查 AMD 名称 + 注册表 `qwMemorySize` 算 memoryMB；15 个初始 setup 步骤（全 pending）；`pretrainState`（7 个底模包，|大小−声明|≤64KB → ready）。
  - `studio/asr.ts` `resolveAsrRoute`（qwen / whisper-cpp / faster-whisper + missing）、`studio/defaults.ts` `computePathDefaults`（MSST / kara / dereverb / ASR / whisper / modelsDir / uvr6ModelsDir 等 21 个字段）。
  - `voices.ts` 只读 `list()`（voice.json + model.pth、可选 index/indexRate、按 addedAt 降序）；`studio.ts` `voiceState()`：只认本数据目录自己的桥（bridge/port 或 bridge/server.mjs），`resolvedSvcUrl`（settings.paths.svcUrl → bridge/port → 9881），HTTP GET `/health` 1.2s 取 bridgeCkpt，Windows `GetFileInformationByHandle` 取 inode+size 去重、匹配桥在用的声音、用户选过的优先。
  - `status()` 输出全部字段：mode、ready、needs（env/model/voice/msst/asr 顺序与文案/bytes 同 TS；whisper-large-v3 不进清单；默认音色缺 model.pth 才列）、preparing、prepareError、env{ready,steps,gpu}、recipe、recipes、steps、stepSchema（来自 `<runtime>/plugin/assets/steps.json`，14 步，补默认 needs/inputs/outputs/backends/group/params）、models（108 个，catalog 模型去掉 files/msst/place，加 shared + installed/bytes；opentune-control 在末尾）、voices/voice/bridgeCkpt/bridgeVoice、paths、pathDefaults、asr、tourSeen、mirror、pitchEngine、lyricsEngine、separatorEngine、uvr6* 字段、uvrModels（msst 下 []）、harmonyMix、accompanimentMix、pretrainModel、pretrain、lastCorpus（voices/train 下字典序最大的 corpus-*）。
  - `check()`：recipeCompat（catalog 模型 requires=flash-attn 且非 NVIDIA 才给兼容性提示；当前 catalog 无 requires 模型 → 无提示）→ needs 为空 null，否则「学歌还没准备好：还缺…。在「学歌设置」点「一键准备」就行」。
- `rust-shell/src/shell_http.rs`（1,278 → 1,318 行）：
  - GET 匹配新增 `settings` / `studio` → 直答 JSON（`Content-Type: application/json`、`Cache-Control: no-store`，与 Node `json()` 同头）；debug 构建额外带 `X-Rust-Direct: settings|studio` 头用于验证直答路径（release 不带）。
  - **一致性闸门**：`STUDIO_NODE_DIRTY`——本进程一旦代理过 `/api/dsh-xiaoman-cover/*` 的写请求（GET/HEAD/OPTIONS 以外，除 tour/telemetry/player），后续 GET studio/settings 一律回退代理 Node（因为 `preparing`、`setup.running`、`steps`、`shelf busy/errors` 只在 Node 内存里，本轮写路径仍归 Node）；`separatorEngine=uvr6` 时也回退 Node（UVR6 的 `list-models`/runtime 探测要跑 Python，本轮未迁）。
  - `handle_pretrain` 改用 `studio::pretrain_state`（输出不变）。

## 验证（2026-12-22 02:44–02:48，XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home）

1. **debug 直答证据**（`target/debug/xiaoman-rust-shell.exe`，`XIAOMAN_SING_APP_DIR` 指安装目录 bundle-runtime）：`verify_b5a.py` 14/14 PASS：studio/settings 的 `X-Rust-Direct` 分别为 `studio` / `settings`；headers 两边都是 `('application/json', 'no-store')`；studio 两边 59,327 B、settings 两边 2,084 B，deep-equal 0 差异；sanity status 103 B、library 34 首、pretrain 484 B、telemetry 55 B、asset catalog 139,129 B、edit short30 200 全过。
2. **已装 release**：NSIS 静默覆装后启动安装目录 exe（回归 home）→ `verify_b5a.py --release` **14 passed 0 failed**（studio 59,327 B / settings 2,084 B deep-equal；release 无 debug 头；headers 同 Node；sanity 同上）。
3. **真机 UI 回归**：
   - `tests/verify_m1.ps1`：**5/5 PASS**（首页→歌库 34 首→学歌→学歌进度→回首页）。
   - 设置页（更多→设置）：学歌配置 / v0.4.3 / 「一切就绪，可以学歌了」/ 我的声音「小满（DDSP-SVC 6.3 · 3000 步）正在用」/ 分离引擎 MSST 默认 + UVR6 内置 / 自定义链路 / 模型与存放位置「都装好了」；设置页数据来自 GET settings/studio（debug 已用响应头确认直答；release 同代码同数据）。
   - 模型页（更多→模型）：已装 25 个 · 14.5 GB；当前配置 4 个环节（Logic BS-RoFormer 六轨 699 MB / Mel-RoFormer 拆主唱 becruily 1.7 GB / Mel-RoFormer 去混响 anvuew 913 MB / RMVPE 已装好）；全部模型与下载（108）；「还没装的（可下载 24 个）」。模型页数据来自 GET studio（直答结果与 Node deep-equal）。
4. **退出清理**：close-pref=exit → UIA 关主窗 → 3s 后无 `xiaoman-rust-shell.exe`、无 `edit_worker.py`、无 `node.exe shell.mjs`；17890/17891 未监听；close-pref 写回 `tray`。
5. **数据保护**：真实 home `settings.json` mtime 仍 2026/12/22 02:03:24（2,731 B）、`jobs.json` 仍 2026/12/21 03:00:27（18,323 B）；全程只用回归 home。

## 体积

- 安装包 `rust-shell/target/release/bundle/nsis/小满的歌 RustShell 实验_0.1.0_x64-setup.exe` = **32,376,517 B = 32.38 MB（30.88 MiB）**（B4b 32,287,981 B，+88,536 B）。
- 安装目录 `C:\\Users\\Administrator\\AppData\\Local\\小满的歌 RustShell 实验`：**127,876,333 B = 127.88 MB（121.95 MiB）/ 839 文件**；exe **12,532,736 B**。
- `node.exe` 100.1 MB 仍在（Batch 8/3.3 才去）。

## 未迁 / 留 Node（不虚报）

- GET studio/settings 的直答前提：本进程启动后还没代理过写请求、且 `separatorEngine != uvr6`。一旦代理过任意写请求（prepare/model/import/voice-*/settings/recipe/pretrain-download/svc-model/train*/dataset* 等，除 tour/telemetry/player），本进程后续 GET studio/settings 回退 Node——因此 Node 内存态（preparing、setup.running、setup.steps、shelf downloading/error、prepareError）不会与 Rust 直答不一致；代价是同一进程用过写操作后这两个 GET 不再走 Rust。
- 直答模式下 `preparing` 恒 false、`prepareError` null、`steps` 恒初始 pending、无 `downloading/error` 字段（Node 未做过写操作时本来就如此）。
- **仍留 Node**：POST `settings`/`recipe`/`model`/`import`/`voice-*`/`prepare`/`pretrain-download`/`svc-model`/`voice-sync`/`train-*`/`dataset-*`；`GET update`（联网 npm registry + changelog 多源，需 HTTPS client + cmpVer）；POST `tour`（写 settings.json，与 Node 内存态一致性）、POST `telemetry`（写 telemetry + 联网上报）、GET `dataset`/`train`（Node 内存状态）；`separatorEngine=uvr6` 时的 studio/settings 直答与 UVR6 Python 探测；shelf.download / setup.install 长流程（Batch 7/后续）。
- 回退方式：删 `shell_http.rs` GET 匹配里的 settings/studio 两个分支与 `mod studio;` 即回到代理 Node；Node 侧代码本轮一行未改。

## 下一步

5b 学歌编排（learner 795 行 + jobs/learn/cancel/rerun/job-remove/player/command + SSE + pruneWorkCache/slimOldSongs 移植带 4 单测）→ Batch 6 换声桥 + EditWorker + 修音写路径 → Batch 7 训练/两轨/setup写路径 → Batch 8 去 node.exe。
