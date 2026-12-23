# Phase 3 · Batch 7e 报告：Trainer 常驻迁入 Rust，train / train-start / train-stop 切到 Rust（假 home 真机回归通过；onDone 自动导入未迁）（2026-12-22）

## 结论

训练后端从 Node 切到 Rust：新增 `src/training_svc.rs`（606 行），`shell_http.rs`（2,316 → 2,326 行）直答 `GET /train`、`POST /train-start`、`POST /train-stop`，dirty 豁免加 `train-start`/`train-stop`。在**完全独立的假 home**（`F:/Xiaoman/tmp/b7e-fake-home`，不碰真实/回归业务数据）用假 `preprocess_one.py` / `train_reflow.py` + 4 个占位 wav 真机跑通：校验文案、queued→preparing→training→done（label「练好了：model_12.pt」、step 3、steps 5、tail 6 行）、干声 90%/10% 切分、`config.yaml` 生成、`model_0.pt` 底模种子 + `.seed-pack` + baseline 追加、`train-jobs.json` 落盘、`train-stop` 取消。`cargo test` **36 passed / 0 failed / 2 ignored**；已装 release 回归 `verify_b5a.py --release` **14/14**、`verify_m1.ps1` **5/5 PASS**；真实 home `settings.json`/`jobs.json`/`voices`/`svc/train-jobs.json` mtime 均未变。

## 改了什么

- 新增 `src/training_svc.rs`（606 行，`mod training_svc;`，`init` 在 `shell_http::start` 调用）：
  - 初始化：读 `<dataDir>/svc/train-jobs.json` → `trainer::restore_train_jobs`；`save` 写紧凑 JSON。
  - 选 python：manual 模式（settings.python 与 settings.config 都非空）用 settings.python，否则 `<dataDir>/engine/venv/Scripts/python.exe`；设备：env `XIAOMAN_TRAIN_DEVICE` 优先，否则 PowerShell 查 `Win32_VideoController` 名称含 nvidia/radeon/amd/rx 判 `cuda`，否则 `cpu`（启发式，非 TS setup.gpu 的精确检测）；底模取 settings.pretrainModel（缺省 ddsp6.3_6x512_10x2048）→ `pretrain_pack`。
  - `start(body)`：datasetDir 空 → Err「没给干声目录」；不存在 → Err「目录不存在：…」；未给 name → 在 outDir（或 svc/exp）下找第一个不存在或没有 `model_*.pt` 的 voice-N；`sanitize_model_name`（非法→Err「模型名不合法（不能是 . / .. 或系统保留名）」）；jobDir 必须直接在 baseRoot 下否则 Err「模型保存位置不合法」；job `{id,name,dataset,state:"queued",label:"排队中",tail:[],dir,startedAt,updatedAt,baseline:ckpt_names(jobDir)}` 入列、落盘、起线程。
  - `run`/`run_inner`：全局 run_lock 串行；已取消直接返回；错误 → 非取消时 failed/「没练成」/reason 截末 300。步骤：① 检查 svc 下 `train_reflow.py`、`configs/reflow.yaml`、`preprocess_one.py`（否则 `preprocess.py`），缺的文案同 TS；② `collect_wavs`，<3 →「干声只有 N 个 wav，至少要 3 个」；重建 `svc/data/train/audio`、`svc/data/val/audio`，cut=max(1,floor(n*0.9))，前 cut 个硬链接（失败复制）为 `train/audio/0001-<basename>`、其余 `val/audio/…`；③ `build_train_cfg(template, {expdir:jobDir,device,epochs,f0_min,f0_max,pack})` 写 `job.dir/config.yaml`；幂等补丁 `logger/utils.py`（open(path_config,"r") 加 encoding="utf-8"）与 `ddsp/vocoder.py`（fcpe 旧调用→`self.fcpe.infer(..., f0_min=self.f0_min, f0_max=self.f0_max, ...)`）；④ 底模种子：`svc/pretrain/<pack.id>.pt` 存在且 `job.dir/model_0.pt` 不存在 → 硬链接/复制为 model_0.pt、写 `.seed-pack`=pack.id、baseline 追加 "model_0.pt"；旧 `.seed-pack` 与当前 pack 不一致且已有种子 → 删种子；⑤ patch label「预处理（N 段）」→ `spawn_log(python,[preScript,-c,config.yaml],preprocess.log,id)`，取消返回，非 0 →「预处理失败（退出码 c），看 …」；⑥ `stepsPerEpoch=train_steps_per_epoch(cut,batch_for_pack)`；patch state training/label 训练中/step 0/steps=stepsPerEpoch*epochs/trainStartedAt → `spawn_log(python,[train_reflow.py,-c,config.yaml],train.log,id)`，取消返回，非 0 →「训练进程退出（码 c），看 …」；⑦ `latest_ckpt(job.dir, baseline)` → label「练好了：<文件名>」或无保存点提示；patch state done。**onDone 自动导入她的声音/改 settings/桥 reload 本批未迁**（只更新 job 状态，ckpt 留在 job.dir）。
  - `spawn_log`：File::create 日志；python 参数、cwd=svc_dir、env PYTHONIOENCODING=utf-8/PYTHONUNBUFFERED=1/MIOPEN_FIND_MODE=FAST/MIOPEN_DEBUG_DISABLE_FIND_DB=1、隐藏窗口；记 child_pid；stdout/stderr 两线程逐行写日志并 `feed_line`；主线程 120ms try_wait，6 小时超时 taskkill /pid /T /F 并 wait → -2；spawn 失败 → -1；结束清 child_pid。
  - `feed_line`：已取消/state failed 跳过；tail 追加只留末 6 行；state=="training" 时用 `parse_step` 更新 step（>0 才写）与 `label_from_log` 更新 label；updatedAt + save。
  - `stop()`：取最后一个 preparing/training 的 job；加入 cancelled；有 child_pid 则 taskkill /pid /T /F；patch state failed/label 已取消/reason 你自己取消的；返回 true；无活动任务 false。
  - `snapshot()`：对 label 是「上次训练被打断了」或「插件重启过，但训练进程还在跑」的 job，看 train.log/preprocess.log mtime 最新者：≤180 秒 → state training/preparing、label「插件重启过，但训练进程还在跑」、tail 末 12 行；否则 state training/preparing → failed/「上次训练被打断了」/reason「插件重启过，训练进程已不在或已结束；要续训请重新开始」；有改动写回；返回最后 10 条。
- `src/shell_http.rs`：init 调 `training_svc::init`；POST `train-start`（datasetDir 缺省时对 `voices/train/corpus-*` 排序取最后写回 body，找不到 → 400「还没有干声语料：先在上面选歌拆，或选一个干声目录再开始训练」/读目录失败 →「还没有干声语料：先选一个干声目录」；start Ok → 200 `{ok:true,job}`，Err → 400 `{ok:false,error}`）；POST `train-stop` → `{ok:bool}`；GET `train` → `{ok:true,jobs:[…]}`；dirty 豁免加 `train-start`、`train-stop`。

## 验证（2026-12-22 04:3x–04:4x）

- `cargo test`：**36 passed / 0 failed / 2 ignored**；编译 0 警告。
- **假 home 真机（debug 壳，`XIAOMAN_HOME=F:/Xiaoman/tmp/b7e-fake-home`；settings 手动模式 python=回归引擎 venv python + config:"x"；假 svc：4 个占位 wav、stub pretrain、假 preprocess_one.py / train_reflow.py；不接触真实/回归歌库与 voices）**：
  - GET train → `{ok:true,jobs:[]}`。
  - POST train-start `{}` → 400「还没有干声语料：先在上面选歌拆，或选一个干声目录再开始训练」；`datasetDir:"F:/nope"` → 400「目录不存在：F:/nope」；`name:"CON"` → 400「模型名不合法（不能是 . / .. 或系统保留名）」。
  - POST train-start `{datasetDir:"…/dry",name:"my-voice",epochs:5,f0Min:65,f0Max:800}` → 200 job `mxxqonb15yt1` queued；时间线：0.5s preparing/准备数据 → 1.5s preparing/预处理（4 段）tail 1 → 2.5s training/训练中/step 0/steps 5 → 3.0s「训练中：step: 2」step 2 → 3.5s「训练中：step: 3」step 3 → 4.0s done「练好了：model_12.pt」step 3 steps 5；final `baseline:["model_0.pt"]`、reason null、trainStartedAt 1797885633450。
  - tail 6 行：`preprocess start …\config.yaml`、`{"step":"preprocess","state":"done"}`、`epoch: 1 | 1/ 2 | step: 1`、`epoch: 2 | 2/ 2 | step: 2`、`epoch: 3 | 3/ 2 | step: 3`、`training finished`。
  - job dir 文件：`.seed-pack`、`config.yaml`、`model_0.pt`、`model_5.pt`、`model_12.pt`、`preprocess.log`、`train.log`；`.seed-pack`=`ddsp6.3_6x512_10x2048`；`data/train/audio`=`0001-a.wav 0002-b.wav 0003-c.wav`，`data/val/audio`=`0004-d.wav`。
  - config 关键行：`expdir: F:/Xiaoman/tmp/b7e-fake-home/dsh-xiaoman-cover/svc/exp/my-voice`、`device: 'cuda'`（PowerShell GPU 名称含 AMD/Radeon → cuda）、`epochs: 5`、`interval_val: 5`、`n_chans: 2048`、`f0_min: 65`、`f0_max: 800`、`batch_size: 30`、`lr: 0.0002`、`cache_all_data: false`；`svc/train-jobs.json` 已写。
  - 取消：start `{name:"long-voice",epochs:50}` → job `mxxqoqel5y8p`；等 state training/step 1/steps 50/label「训练中：step: 1」→ POST train-stop → **200 `{ok:true}`**；随即 GET train：state failed/label 已取消/reason 你自己取消的/step 1；再次 POST train-stop → `{ok:false}`。
- 已装 release（回归 home）：GET `/api/dsh-xiaoman-cover/train` → 200 `{ok:true,jobs:[…旧训练历史…]}`（回归 home `svc` 也是 Junction→真实 home `svc`，只读；真实 `svc/train-jobs.json` mtime 仍 2026/12/6 0:09:24、6162 B 未变）；`verify_b5a.py --release` **14 passed / 0 failed**；`verify_m1.ps1` **5/5 PASS**。
- 真实 home 核对：`settings.json`（2:03:24，2731 B）、`jobs.json`（12-21 3:00:27，18323 B）、`voices`（4:34:33）、`svc/train-jobs.json`（12-6 0:09:24，6162 B）均未变；本轮在真实 home 没有写。
- 退出无 `xiaoman-rust-shell.exe`/`train_reflow.py`/`preprocess_one.py`/桥/worker 残留；17890/17891/9881/6844/6845 全关；`close-pref=tray`。

## 体积

- 安装包 **32,712,927 B = 32.71 MB（31.20 MiB）**（7d 32,669,539 B，+43,388 B）；exe **13,932,544 B**（+205,824 B）；安装目录 **129,276,136 B = 123.29 MiB / 839 文件**；`node.exe` 100.1 MB 仍在。

## 未做 / 未验 / 边界（不虚报）

- **onDone 未迁**：训练完成后不会自动把新模型收进「她的声音」、不会改 `settings.voice`/`paths.svcCkpt`、不会调桥 `/reload`——用户需手动到声音页/训练页处理（Node 原来会自动做）。这是 7f 的首要项（voices.importPath + toBridgeExp + save + ensureBridge + reload）。
- **没有跑真实训练**（真 preprocess_one.py / train_reflow.py / DDSP 模型）：只用假脚本验证了状态机/配置/文件/取消；真机训练耗时与显存结果未验；`logger/utils.py`/`ddsp/vocoder.py` 补丁与 `.seed-pack` 旧包切换分支只写了未实跑；6 小时超时未测；`preprocess.py` 回退未测；`train-start` 省略 datasetDir 自动取最近 corpus-* 的成功路径未测（只测了无 corpus 的报错路径）；孤儿 snapshot 恢复/续跑未 live 测（`restore_train_jobs` 仅单测）。
- 设备检测是 PowerShell `Win32_VideoController` 名称启发式（AMD/NVIDIA→cuda，其它 cpu），非 TS `setup.gpu` 精确检测；GPU 名称含 "amd" 文本的集显也可能被判 cuda。
- 回归 home 的 `svc`、`engine`、`voices` 模型目录等仍是 Junction（svc→真实 home svc 整目录）：在回归 home 跑真实训练会写真实 home 的 `svc/data`、`svc/exp` 等，**以后真机训练测试务必用独立假 home 或先隔离 svc**；本轮真实训练历史只读，train-jobs.json 未改。
- 其它未迁照旧：setup.install / pretrain-download / voice-* / svc-model / model / import / prepare；缺模型自动 prepare、`/api/version*`、`DEFAULT_SVC_CONFIG`、bridge 文件刷新、uvr6、远程学歌、旧 Node v4 桥复用、`ensure_bridge` 仍要求 `server.mjs` 存在；Batch 8 去 `node.exe`/`server.mjs`/`shell.mjs` 未动。
