# Phase 3 · Batch 7c 报告：训练配置生成 / 模型名 / 底模表基础件（trainer.rs 扩至 637 行；仍未接线）（2026-12-22）

## 结论

Batch 7 训练底座的第二步：`src/trainer.rs` 从 433 行扩到 637 行，把 `train.ts` 里「起进程之前」剩下的纯逻辑按 TS 正本移植：DDSP-SVC 6.3 七个底模包参数表与回退、按结构选 batch、验证/保存间隔、stepsPerEpoch、整份训练 `config.yaml` 生成（patchYaml + 全部 key 替换，顺序同 TS）、模型名清洗与保留名拒绝、未起名时的 `voice-N` 选取、`train-jobs.json` 存档恢复。`cargo test` **36 passed / 0 failed / 2 ignored**（新增 trainer 2 个测试，共 6 个 trainer 测试），编译 0 警告。**本轮仍未接线**：训练/数据集路由还是 Node，`trainer.rs` 没被运行时调用（未接线模块被链接器裁掉，exe 大小不变）。

## 改了什么（`src/trainer.rs` 追加部分）

- `PretrainPack` + `PRETRAIN_PACKS`（7 个，顺序同 `setup/constants.ts`）：ddsp6.3_6x512_6x512 (512/6/512/6)、6x512_6x768 (768/6/512/6)、6x512_6x1024 (1024/6/512/6)、6x512_10x2048 (2048/10/512/6)、6x1024_6x1024 (1024/6/1024/6)、10x1024_6x1024 (1024/6/1024/10)、10x1024_6x512 (512/6/1024/10)（字段 chans/layers/aux_chans/aux_layers）；`pretrain_pack(id)` 找不到回退索引 3（6x512_10x2048），同 TS `?? PRETRAIN_PACKS[3]`。
- `batch_for_pack`：chans≥2048→30，≥1024→48，否则 64。
- `train_interval_val(epochs)`：epochs≥100 → max(50, epochs/10)，否则 5（整数除同 Math.floor）。
- `train_steps_per_epoch(cut, batch)`：max(1, ceil(cut/batch))。
- `TrainConfigInput { expdir, device, epochs, f0_min, f0_max, pack }`；`build_train_cfg(tpl, inp)`：严格按 `Trainer.run()` 顺序——
  1. `patch_yaml` 同时改 `train_path: data/train`、`valid_path: data/val`、`expdir: <反斜杠全部换成 />`、`device: '<device>'`（单引号包裹）、`infer_step: 25`；
  2. 再逐个 first-line 替换：`epochs: <epochs>`、`interval_val: <iv>`、`n_chans/n_layers/n_aux_chans/n_aux_layers` 取 pack 值、`f0_extractor: 'fcpe'`、`f0_min: <round(f0Min)>`、`f0_max: <round(f0Max)>`、`batch_size: <batch_for_pack>`、`lr: 0.0002`、`cache_all_data: false`。每个 key 只替换第一处 `^\s*key:.*$`，保留缩进、缺失 key 不追加。
- `sanitize_model_name(raw)`：trim；保留 ASCII 字母数字/`_`/`.`/`-`/中文 `\u4e00-\u9fa5`，其余非法字符连续段折成一个 `-`；再 `trim_matches('.')` 去首尾点；空/仅点/Windows 保留名（con prn aux nul com1-9 lpt1-9，大小写不敏感）→ Err `模型名不合法（不能是 . / .. 或系统保留名）`。
- `next_voice_name(base_root)`：从 `voice-1` 起找第一个「目录不存在」或「目录存在但 `ckpt_names` 为空」的，复用该名（同 TS 续训复用规则）。
- `restore_train_jobs(raw)`：把 `state` 为 `queued`/`preparing`/`training` 的任务改成 `state:"failed"`、`label:"上次训练被打断了"`（其余字段保留）；done/failed 原样；非数组返回空。

## 验证（2026-12-22 04:3x）

- `cargo test`：**36 passed / 0 failed / 2 ignored**（新增 2 个；共 6 个 trainer 测试）：
  - `train_cfg_and_pack_values`：未知包回退 6x512_10x2048；1024/6x1024 的 chans=1024、10x1024_6x512 的 aux_layers=10；batch 512→64、768→64、1024→48、2048→30；interval_val 99→5、100→50、600→60、1200→120；stepsPerEpoch (10,30)→1、(31,30)→2、(100,30)→4；完整模板（17 个 key）经 `build_train_cfg`（expdir 用反斜杠 Windows 路径含中文、device cuda、pack 2048、epochs 200、f0_min 65.4、f0_max 800.6）输出逐字符断言：`expdir: F:/exp/我的模型`（反斜杠→/）、`device: 'cuda'`、`epochs: 200`、`interval_val: 50`、`n_chans: 2048`、`n_layers: 10`、`n_aux_chans: 512`、`n_aux_layers: 6`、`f0_extractor: 'fcpe'`、`f0_min: 65`、`f0_max: 801`、`batch_size: 30`、`lr: 0.0002`、`cache_all_data: false`；小 epochs 5→interval 5、pack 1024→batch 48；缺 key 的精简模板只输出存在的两行、不追加。
  - `model_name_and_restore_jobs`：`"  晴天  Live! v2  "`→`晴天-Live-v2`；`..foo..`→`foo`；`a/b\c`→`a-b-c`；`voice_1.2`、`COM10` 允许；空/`.`/`..`/`...`/CON/con/Prn/aux/NUL/com1/LPT9 都返回法规文案错误；`next_voice_name`：voice-1 有 model_5.pt、voice-2 空目录 → 选 voice-2；给 voice-2 放 model_1.pt 后 → voice-3；`restore_train_jobs`：queued/preparing/training 全改 failed +「上次训练被打断了」（training 保留 step 3），done/failed 原样，非数组 → 空。
- 已装 release：`verify_b5a.py --release` **14 passed / 0 failed**；`verify_m1.ps1` **5/5 PASS**；退出无 `xiaoman-rust-shell.exe`/`edit_worker.py`/`pythonw`/`node server.mjs`/`shell.mjs`，17890/17891/9881/6844/6845 全关，`close-pref=tray`。
- 真实 home 未动：`settings.json` 仍 2026/12/22 02:03:24（2,731 B）、`jobs.json` 仍 2026/12/21 03:00:27（18,323 B）。本轮未跑业务，回归 home 无新增改动（仍 36 首含 `two-两轨测试`）。

## 体积

- 安装包 **32,649,204 B = 32.65 MB（31.14 MiB）**（7b 32,653,134 B，−3,930 B 压缩波动）；exe **13,694,976 B**（未接线被裁，同前）；安装目录 **129,038,573 B = 123.06 MiB / 839 文件**；`node.exe` 100.1 MB 仍在。

## 未做 / 下一步（不虚报）

- **训练/数据集路由仍全部走 Node**：`shell_http.rs` 未改；`trainer.rs` 未被运行时调用、未与 Node 端到端输出/真实训练 py 配置逐字节对照（单测按 TS 代码复刻）。
- 7d 待做 Trainer 常驻与接线：启动任务（start 校验：干声目录必填/存在；名字清洗/自动 voice-N/保留名错误；outDir 默认 svcDir/exp、jobDir 必须在其下防路径穿越；epochs/f0Min/f0Max 默认 100/65/800）、`train-jobs.json` 读写与 `restore_train_jobs` 接上、训练线程/单任务队列（preparing→training→done/failed）、数据切分（wavs<3 报错；`data/train/audio`、`data/val/audio` 重建；cut=max(1,floor(n*0.9))；硬链接失败复制；`0001-<basename>` 命名）、模板配置写盘 `config.yaml`（用上面的 `build_train_cfg`）、`model_0.pt` 底模种子（从 `svc/pretrain/<id>.pt` 硬链接/复制；`.seed-pack` 记录旧包不匹配删种子；baseline 追加 model_0.pt）、官方 `logger/utils.py` UTF-8 读取补丁与 `ddsp/vocoder.py` fcpe infer f0_min/f0_max 补丁（幂等，仅改 engine 副本）、preprocess（preprocess_one.py 优先否则 preprocess.py）与 train_reflow.py 子进程（cwd=svcDir、env MIOPEN…、PYTHONIOENCODING/UNBUFFERED、日志写 preprocess.log/train.log、stdout/stderr 合并当行、tail 末 6 行、训练中用 `parse_step`/`label_from_log` 更新 step/label、6 小时超时、取消 taskkill /T /F）、done 时 `latest_ckpt` 写 label「练好了：…」或没到保存点提示、onDone 自动导入她的声音/改 settings/桥 reload（依赖 voices.importPath 等，后续一并迁或暂留 Node）、snapshot 孤儿任务恢复（train.log/preprocess.log mtime ≤3 分钟恢复 training/preparing +「插件重启过，但训练进程还在跑」并读末 12 行；超 3 分钟 failed 中断提示）、onChange 通知 studio。
- DatasetPrep 常驻与接线：datasetPlan 生成（需复用 plan 构建 config 写 out/dataset.json + python + env）、start 校验（running 中拒绝「上一批还在处理，等它跑完再来」；src 数组/字符串 trim 去空，至少一个；路径存在；minSec 默认 2/maxSec 默认 12，非法区间「切段秒数不对（最小至少 0.2 秒，最大要大于最小、不超过 600 秒）」；out 默认 dataDir/voices/train/corpus-MMDD，拒绝根目录和 defaultOut 的父目录「输出目录不合法」）、dataset.py 子进程与 `dataset_apply_line` 接上、状态文件 `.dataset-job.json`、stop、GET dataset 内存无任务时扫最新 corpus-* 目录（seg-N.wav 计数）与路由 `dataset/dataset-start/dataset-stop`；随后训练路由 `train/train-start/train-stop` 与 `STUDIO_NODE_DIRTY` 豁免切换、假脚本/真机回归。
- 再往后：`setup.install` / `pretrain-download` / `voice-*` / `svc-model` / `model` / `import` / `prepare` 等长流程；Batch 8 去 `node.exe`/`server.mjs`/`shell.mjs`；其它未迁照旧（缺模型自动 prepare、`/api/version*`、`DEFAULT_SVC_CONFIG`、bridge 文件刷新、uvr6、远程学歌、旧 Node v4 桥复用、`ensure_bridge` 仍要求 `server.mjs` 存在）。
