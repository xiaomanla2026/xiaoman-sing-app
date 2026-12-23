# Phase 3 · Batch 8b/8c 报告：setup 基础件（setup_base.rs）+ pretrain-download 接 Rust（curl 逐源下载/torch 解 sf_dlc 版）（2026-12-22）

## 结论

- 新增 `setup_base.rs`（约 145 行，纯逻辑）：`SETUP_STEPS` 15 个初始步骤（同 setup.ts：gpu/uv/python/venv/torch/deps/code/sep/asr/svc/bridge/pretrain/opentune/voice/check 及中文名）、`initial_steps()`、`PRETRAIN_SIZES` 7 个底模包字节数（98915227/149364635/219737219/1037295691/329303339/413847323/293025291，与 trainer::PRETRAIN_PACKS id/顺序一致）、`pretrain_urls(id)`（hf-mirror→huggingface，`<id>.sf_dlc`）、`pretrain_size_for`、`pretrain_size_ok`（±64 KiB）、`pretrain_state(home)`（`svc/pretrain/<id>.pt` → `[{id,size,ready}]`）。
- 新增 `setup_svc.rs`（约 130 行）+ `shell_http.rs` 新增 POST `/api/dsh-xiaoman-cover/pretrain-download` 直答，dirty 豁免加 `pretrain-download`：缺 id → 400 `{ok:false,error:"缺 id"}`；否则同 id 去重后台起（立即 200 `{ok:true,started:true}`），结果写 `<dataDir>/setup-pretrain.log`。`install_pretrain_once`：未知 id → 记录「不认识底模 <id>，跳过」；缺 `svc/ddsp/vocoder.py` → 跳过「换声引擎没装；底模先跳过」；`svc/pretrain/<id>.pt` 大小已合格 → 「已经在了」；缺学歌环境 python → 失败记录；删旧 dest、建目录、按 `pretrain_urls` 顺序逐个 `curl.exe -L --fail --retry 3 --retry-delay 2 --retry-all-errors -sS -o zip` 下载并校验 zip 大小 ±64 KiB；用 `<home>/engine/venv/Scripts/python.exe -c` 的 torch.load(weights_only=False) 取 `d["files"]["model_0.0"]`? 实际 `d["files"]["model_0.pt"]` 另存为 staged；staged 大小再校验；删旧 dest + rename 到 `<id>.pt`；finally 删 staged 与 zip；日志截末 240 字。
- 简化/未迁：未迁 `downloadAny` 的多镜像分片测速（按 URL 顺序逐个 curl），未迁 `downloadVerified` 的 SHA-256、`installDefaultVoice`/`installOpenTune`/`installAsr`/`installSep`/`installUv`、`setup.install()` 主状态机与 `setup/bridge.ts`；`pretrain` GET（只读）仍是旧 Rust `handle_pretrain` 实现，未改用 `setup_base::pretrain_state`（输出同结构，verify_b5a 仍过）。

## 验证

- `cargo test` **38 passed / 0 failed / 2 ignored**（新增 setup_base 2 测：步骤/包表/URL 一致；大小容差边界 ±65536/±65537、missing/目录 false、空 home 7 个 false、sparse 文件 98915227 字节后首项 true）。编译 0 警告。
- 已装 release（回归 home）：`POST pretrain-download {}` → 400 `缺 id`；`{"id":"nope"}` → 200 `{"ok":true,"started":true}`，`setup-pretrain.log` 出现 `不认识底模 nope，跳过`；`verify_b5a.py --release` **14 passed / 0 failed**；退出后端口关闭、close-pref=tray。
- **未实测真实下载/解包**：没有触发任何真实底模下载（1GB 级且按约定先不大量实验）；curl 逐源、torch 提取 `.sf_dlc`、staged 换入分支只按 TS 复刻，未 live 运行。
- 体积：安装包 **32,751,600 B = 32.75 MB（31.23 MiB）**（8a 32,744,261，+7,339 B）；exe **14,072,320 B**（+7,680 B）；安装目录未重新统计（约 123.42 MiB / 839 文件）；node.exe 100.1 MB 仍在。
- 待办：把本批摘要同步进计划/README/AGENTS/现状（尚未写入）；继续迁 setup.install 其余步骤/下载校验基础件、installDefaultVoice/OpenTune/Asr/Sep、model/import 货架与 prepare；Batch 8 去 node.exe 未动。
