# Phase 3 · Batch 7d 补测报告：回归 home 的 voices 隔离 + dataset slice 正例产出 8 段（2026-12-22）

## 结论

两件事：① 把回归 home 的 `voices` 从「指向真实 home voices 的 Junction」改成**独立真实目录**：`voices/train` 是独立空目录（以后 dataset 输出/状态文件、训练任务都写这里），两个模型目录 `xiaoman-dsvc`、`model_1200-mxak7wdb` 改成指向真实 home 对应目录的 Junction（只读模型，约 990 MB 级不复制）；旧 Junction 只删链接本身，真实 home `voices/xiaoman-dsvc`、`model_1200-mxak7wdb`、`train/corpus-1207` 均仍在。② 用隔离后的目录重跑 dataset `slice` 正例：`dry.flac`（2,681,478 B 干声）minSec 1 maxSec 6 → **done / 完成，segs 8，约 7.6 秒**，产出 `dataset.json` + `seg-0001.wav … seg-0008.wav`；状态文件写在回归 home 的 `voices/train`，真实 home 没有新增/改动（`voices/train/.dataset-job.json` 不存在、`voices/x` 不存在）。测试后清掉回归 home 的测试语料与状态文件（回归 `voices/train` 恢复为空）。本轮未改代码、未重打包。

## 做了什么

- 隔离回归 home voices（只动 `F:/Xiaoman/xiaoman-regression-home/dsh-xiaoman-cover/voices`）：
  - 先用 .NET `[System.IO.Directory]::Delete(path, false)` 删掉旧 Junction（确认 `LinkType=Junction, Target=C:\Users\Administrator\.dsh\dsh-xiaoman-cover\voices`；删后 `Test-Path` 为 False，真实目标仍在）。
  - `mkdir voices/train` 建独立目录；`New-Item -ItemType Junction` 建 `voices/xiaoman-dsvc → C:\...\voices\xiaoman-dsvc`、`voices/model_1200-mxak7wdb → C:\...\voices\model_1200-mxak7wdb`。
  - 结果：`voices` 本体是普通目录（非 Junction）；`train` 普通目录；两个模型目录 Junction 只读引用真实模型；真实 home `voices/train` 仍只有 `corpus-1207`。
- 真实 slice 正例（已装 release，`XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home`）：
  - 启动后 GET `/api/dsh-xiaoman-cover/dataset` → `{"ok":true,"job":null}`（干净）。
  - POST `/api/dsh-xiaoman-cover/dataset-start {mode:"slice", src:"…/songs/local-rust-selftest-30s/edit/dry.flac", out:"…/voices/train/corpus-b7d-test", minSec:1, maxSec:6, dereverb:false}` → **200，1.57s**，job `ds-1a29a52a109-495c` running/准备，out=`…\voices\train\corpus-b7d-test`。
  - 轮询 GET dataset：3.6s `running / 切段 / segs 0` → **7.6s `done / 完成 / segs 8`**；最终 `{state:"done", step:"完成", segs:8, index:1, total:1, name:"dry.flac", error:null, out:"…\voices\train\corpus-b7d-test"}`。
  - 输出目录内容：`dataset.json` + `seg-0001.wav` ~ `seg-0008.wav`（8 个 wav）。
  - 状态文件 `…\voices\train\.dataset-job.json` 存在；同时真实 home `voices/train/.dataset-job.json` 不存在、`voices/x` 不存在（隔离生效）。
  - 关闭后清理回归 home：删除 `voices/train/corpus-b7d-test` 与 `voices/train/.dataset-job.json`；回归 `voices/train` 为空；真实 home `voices/train` 仍 `['corpus-1207']`。
- 回归：关闭前 `verify_b5a.py --release` **14 passed / 0 failed**；`verify_m1.ps1` **5/5 PASS**；退出后无 `xiaoman-rust-shell.exe`/桥/worker/`dataset.py` 残留，`close-pref=tray`。
- 真实 home 核对：`settings.json`（2026/12/22 02:03:24，2,731 B）、`jobs.json`（2026/12/21 03:00:27，18,323 B）、`voices` 目录 mtime（04:34:33，上轮误写时变的）本轮均未变；本轮未往真实 home 写任何东西。

## 体积

- 本轮未改代码、未重打包：安装包沿用 **32,669,539 B = 32.67 MB（31.16 MiB）**，exe 13,726,720 B，安装目录 129,070,317 B = 123.09 MiB / 839 文件，`node.exe` 100.1 MB 仍在。

## 仍未做 / 边界

- 回归 home 的两个模型 Junction 仍指向真实 home（只读模型用途；目前没有任何测试往这两个模型目录写；Node 的「训练完成自动导入声音」若以后在回归 home 测，可能新建模型目录到回归 voices，或更新已有 xiaoman-dsvc——测之前需再确认不写真实模型目录）。
- 本次只验证了 `slice` 模式（`song`/`clean` 需跑 MSST/去混响，未测）；`dereverb:false`（默认 true 未测）；`stop()`/taskkill 未测；磁盘回退未 live 测（删状态后需重启才走，回归 home 现在没有 corpus-* 会返回 job null）。
- 训练路由（`GET /train`、`POST /train-start`、`POST /train-stop`）仍全部 Node，`trainer.rs` 仍纯逻辑未接线；下一步 7e Trainer 常驻接线（在已隔离的回归 home 上做，用假脚本/小样本干声）。
- 其它未迁照旧：setup.install / pretrain-download / voice-* / svc-model / model / import / prepare；缺模型自动 prepare、`/api/version*`、`DEFAULT_SVC_CONFIG`、bridge 文件刷新、uvr6、远程学歌、旧 Node v4 桥复用、`ensure_bridge` 仍要求 `server.mjs` 存在；Batch 8 未动。
