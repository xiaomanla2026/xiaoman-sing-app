# Phase 3 · Batch 7b 报告：训练/数据集纯逻辑基础件（trainer.rs；未接线，训练/数据集路由仍 Node）（2026-12-22）

## 结论

Batch 7（训练/两轨）第二块开始：新增 `rust-shell/src/trainer.rs`（433 行），把 `train.ts` / `dataset.ts` 里不依赖子进程与路由的纯逻辑按 TS 正本移植并单测：训练配置 YAML 改写、训练日志步数/epoch 解析与标签、保存点枚举与挑选、干声目录 `.wav` 收集、数据集存档恢复、数据集 JSON 事件状态归约。`cargo test` **34 passed / 0 failed / 2 ignored**（新增 trainer 4 个测试），编译 0 警告。**本轮未接线**：`GET /train`、`POST /train-start`、`POST /train-stop`、`GET /dataset`、`POST /dataset-start`、`POST /dataset-stop` 等仍代理 Node；未接线模块被链接器裁掉，exe 大小不变。已装 release 回归确认无破坏。

## 改了什么

- 新增 `src/trainer.rs`（433 行，`mod trainer;`），`#![allow(dead_code)]`（待 7c 接线）：
  - `patch_yaml(tpl, kv)`：同 `patchYaml` —— 对每个 key 找第一行 `^\s*key:.*$`（行首空白后 `key:`），只替换该行，保留缩进、写成 `key: val`，保留 `\r\n` 的 `\r`；同一 key 后面的行（如嵌套子块的同名 key）不动；找不到的行不追加任何内容；模板其余行与结尾换行原样。手写扫描（项目无 regex crate）。
  - `parse_step(line) -> Option<u64>`：同 `Trainer.parseStep` 的 `step[:\s]+(\d+)`（大小写不敏感，`:` 或空白至少一个，可重复出现取第一个有效）；`step45` 不算；多次出现取最先的有效匹配（TS regex exec 取最左）；用于日志行如 `epoch: 12 | 1/ 2 | step: 45` → 45。
  - `label_from_log(line)`：同 `labelFromLog` —— 先匹配 `step[:\s]+\d+`，否则 `epoch[^\d]*(\d+)`，命中就给 `训练中：<匹配串去首尾空白>`（如 `训练中：step: 45`、`训练中：Epoch 3`）；`epochs: abc`（无数字）或无关行 → `训练中`。
  - `ckpt_names(dir)` / `latest_ckpt(dir, baseline)`：同 `ckptNames` / `latestCkpt` —— 仅 `^model_\d+\.pt$`（区分大小写；`model_x.pt`、`.bak`、`MODEL_5.PT` 不算），`baseline` 里的名字排除；按数字大小（不是字符串序）取最大者 join 目录；目录不存在 → 空/None。
  - `collect_wavs(dir, out, depth)`：同 `collectWav` —— 最多下钻到 depth=2（depth>2 停；root=0 → 子目录=1 → 孙目录=2），找不到目录返回；文件扩展名 `.wav` 大小写不敏感（`.WAV` 算）；子项按文件名排序保证确定性；返回完整路径。
  - `dataset_restore(saved, now_ms)`：同 `DatasetPrep` 构造器 —— 存档 `state=="running"` → `state:"failed"`、`error:"上次拆干声被打断了，重新点一次就行"`、`endedAt:now_ms`；其它状态原样返回。
  - `dataset_apply_line(job, line, now_ms) -> bool`：同 `DatasetPrep.start` 的 `onLine` —— 空行忽略；不以 `{` 开头或 JSON 非对象 → 该行截 200 字符追加进 `tail`，只保留最后 4 行；JSON 事件：
    - `step=="done"`：`state:"done"`、`step:"完成"`、`segs=Number(e.segs ?? 旧)||旧`、`endedAt=now_ms`，返回 true（Node 此时 save）。
    - `step=="file"`：`index=Number(e.index)||旧`、`total=Number(e.total)||旧`、`name=String(e.name??"")`。
    - `step=="slice" && e.state=="done"`：`segs += Number(e.segs??0)||0`。
    - 标签：`e.state=="done"` 时 `step=="file"` → `"下一个"`，否则空串；否则 `name` 非空用 `name`，再否则 `stepName(step)`（scan→找文件、separate→六轨分离、karaoke→拆主唱、dereverb→去混响、slice→切段、空→处理中、其它→原 step）；结果为空串 → `"切段"`；写回 `job.step`。
    - `js_or_num` 模拟 JS `Number(x ?? old) || old`：缺/null→old，0/NaN 等假值→old，有效非零→新值。
- `src/main.rs` 加 `mod trainer;`；`shell_http.rs` / `learner_svc.rs` 未改，训练/数据集路由未切换。

## 验证（2026-12-22 04:3x）

- `cargo test`：**34 passed / 0 failed / 2 ignored**（原 30 + trainer 4；编译 0 警告）：
  - `parse_step_and_label_rules`：`epoch: 12 | 1/ 2 | step: 45`→45；`STEP 7 done`→7；`step:45`→45；`step45`→None；无关行 None；两处 step 取最先有效 99；标签 `训练中：step: 45`、`训练中：Epoch 3`、`epochs: abc`→训练中、无关行→训练中、`step:\t12` 保留制表符。
  - `patch_yaml_only_first_matching_line`：模板含 `data:`、`epochs: 100000 # steps`、嵌套 `model.epochs: 5`、`lr` —— 改 `epochs→200` 只改顶层首个、嵌套不动；`data→X`、`lr→0.01` 生效；不存在的 `missing` 不追加；`\r\n` 保持。输出逐字符断言。
  - `ckpt_latest_and_collect_wavs`：目录放 7 个文件（含 `model_x.pt`/`model_2.pt.bak`/`other.pt`/`MODEL_5.PT` 干扰项）→ ckpt_names 仅 `model_9.pt/model_10.pt/model_100.pt`；无 baseline → `model_100.pt`；排除 100 → `model_10.pt`；全排除 → None；不存在目录 → None。collectWavs：root 的 a.wav/b.WAV 收、c.mp3 不收、sub/d.wav、sub/deep/e.wav 收、三层 `sub/deep/too/f.wav` 不收，顺序 `a.wav, b.WAV, sub/d.wav, sub/deep/e.wav`。
  - `dataset_events_reducer`：running 存档恢复 failed + 文案 + endedAt（done 存档原样）；空行忽略；非 JSON 行进 tail 截 200；连喂 5 行 tail 只留最后 4；file 事件写入 index 2/total 5/name 晴天/step 晴天；再来 index 0/total 0 保留旧 2/5；slice done segs +4 再 +2 → 6；`separate` running → step 六轨分离；file done → 下一步/下一个；done 事件 segs 9/state done/step 完成/endedAt 100 且返回 true；done 不带 segs 保留旧 7。
- 已装 release 回归：`verify_b5a.py --release` **14 passed / 0 failed**；`verify_m1.ps1` **5/5 PASS**。
- 退出清理：无 `xiaoman-rust-shell.exe`/`edit_worker.py`/`pythonw.exe`/`node.exe shell.mjs`/`server.mjs`；17890/17891/9881/6844/6845 无监听；`close-pref=tray`。
- 真实 home 未动：`settings.json` 仍 2026/12/22 02:03:24（2,731 B）、`jobs.json` 仍 2026/12/21 03:00:27（18,323 B）。本轮未跑学歌/修音/两轨/搜索，回归 home 无新增改动（仍含上轮的 36 首、`two-两轨测试`）。

## 体积

- 安装包 **32,653,134 B = 32.65 MB（31.14 MiB）**（7a 32,655,060 B，−1,926 B 压缩波动）；exe **13,694,976 B**（未接线被裁，同前）；安装目录 **129,038,573 B = 123.06 MiB / 839 文件**；`node.exe` 100.1 MB 仍在。

## 未做 / 下一步 7c（不虚报）

- **训练/数据集仍然全部走 Node**：`shell_http.rs` 未新增/切换任何 train/dataset 路由；`STUDIO_NODE_DIRTY` 里它们仍置脏回退 Node；`trainer.rs` 未被运行时调用（只单测过，未与 Node 输出逐条比对）。
- 7c 待做：Trainer 常驻管理（队列、单任务、preprocessing/train_reflow 子进程启动、cwd/env、stdout/stderr 捕获按 `\r?\n` 分行、tail 末 6 行、训练中 label/step 更新、6 小时超时、取消 taskkill /T /F、done 时找最新 ckpt 写 label、train-jobs.json 持久化/恢复上次 running→failed「上次训练被打断了」、baseline 记录旧 model_*、start 输入校验/name/outDir/f0Min/f0Max/epochs 模板改写、设备/pretrain 选取）；DatasetPrep 常驻管理（状态/存档 `.dataset-job.json`、start 校验/多 src、dereverb 参数、dataset.py 子进程、事件归约接上上面函数、stop taskkill、退出码收尾）；路由 `GET /train` `POST /train-start` `POST /train-stop` `GET /dataset` `POST /dataset-start` `POST /dataset-stop`；再往后 `setup.install` / `pretrain-download` / `voice-*` / `svc-model` / `model` / `import` / `prepare` 等长流程。
- 其它未迁照旧：缺模型自动 prepare、`/api/version*`、`DEFAULT_SVC_CONFIG`、bridge 文件刷新、uvr6、远程学歌；旧 Node v4 桥复用、`ensure_bridge` 仍要求 `server.mjs` 存在；Batch 8 去 `node.exe`/`server.mjs`/`shell.mjs` 未动。
