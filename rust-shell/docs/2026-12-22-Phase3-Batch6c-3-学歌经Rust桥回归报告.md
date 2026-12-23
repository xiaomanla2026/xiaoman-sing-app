# Phase 3 · Batch 6c-3 报告：完整 30 秒学歌经 Rust 换声桥回归通过（2026-12-22）

## 结论

上一轮没来得及补的「整首学歌 prepare.py 全流程经 Rust 桥」补测完成：用已装 release（`XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home`）对《Rust自测30秒》发 `POST /api/dsh-xiaoman-cover/learn {file: rust-selftest-30s.flac, relearn:true}`，任务 `local-rust-selftest-30s` **169,818 ms（约 2 分 50 秒）done**，label「学会了」、progress 1.0，11 个节点全 done；全程换声桥由 **Rust `xiaoman-rust-shell.exe --svc-bridge`** 提供（日志可见 listening 9881、`/reload` switch model、F0 子进程 14.6s ready、`convert` 44s 产出 2,654,252 B、`/stop-engine` 与 `/shutdown` 收尾），产物 `voiceEngine=dsvc`（不是降级原声）、mix.flac 3,136,234 B、edit 9 文件、work 188,504,561 B、library 35 首；后台补歌词约 36.6 秒后异步写入 7 句（qwen3-asr），pythonw 自行退出。release `verify_b5a.py --release` **14 passed / 0 failed**、`verify_m1.ps1` **5/5 PASS**；真实 home 未动。**本轮没有改代码、没有重新打包**（安装包仍是 6c-2 的 32,631,790 B）。

## 实测细节（2026-12-22 04:15–04:19）

- 任务（GET `/jobs?after=0` 轮询）：`id=local-rust-selftest-30s`，`relearn:true`；节点进度：去B站取这首 0 → 分开 0.055 → 找出主唱 0.529 → 擦干净人声 0.529 → 听准每个音 0.565 → 换成她的声音 0.804 → 找节拍 0.896 → done 1.0；`startedAt=1797884124496`、`endedAt=1797884294314`、`duration_ms=169818`；11 个节点耗时（秒）：0.09 / 30.001 / 24.4 / 20.799 / 35.747 / 44.437 / 0.163 / 0.129 / 1.798 / 3.064 / 0.002（全部 done）。
- Rust 桥日志（`bridge/svc-bridge.log`，桥进程 `--svc-bridge F:/Xiaoman/xiaoman-regression-home/dsh-xiaoman-cover/bridge`）：
  - `20:15:28.709 listening on 127.0.0.1:9881`（ensure_bridge 起 Rust 桥）
  - `20:15:29.297 switch model，stopping engine`（`sync_svc_model` → `/reload`）
  - `20:15:32.861 ckpt -> F:\…\svc\exp\voice-import\xiaoman-dsvc\model.pth（下次换声时加载）`
  - `20:16:53.325 f0 service starting (lightweight pitch extractor only)` → `20:17:07.940 f0 ready in 14607ms` → `20:17:20.637 f0 ok bytes=963022`（学歌期间 F0 子进程调用 `/f0` 正常）
  - `20:17:24.838 convert in bytes=10616920 pitch=0 f0=13832 warm=false` → `20:17:26.349 engine starting (loading model)` → `20:17:45.462 engine ready in 19104ms` → `20:18:08.707 convert ok bytes=2654252 ms=43895`（DDSP 引擎冷加载 19.1s，换声 44s，产 2.65 MB wav）
  - `20:18:08.766 stopped by request，stopping engine pid=10060` → `20:18:08.838 stopped by request，stopping f0 service pid=16196`（学歌后 `rest_svc` / `/stop-engine`）
  - `20:18:14.378 shutdown requested` → `20:18:14.459 bridge shutdown，stopping engine` → `20:18:18.009 bridge shutdown，stopping f0 service`；随后 9881 不再监听，无 `--svc-bridge`/ddsp63_server/f0_server/edit_worker 残留。
- 产物（回归 home `songs/local-rust-selftest-30s/`，relearn 重新生成）：`song.json` `voiceEngine:"dsvc"`、`durationSec:30.09`、title「Rust自测30秒」；`mix.flac` **3,136,234 B**（fLaC 开头），GET `/api/dsh-xiaoman-cover/audio?id=…` → 200 `audio/flac` 3,136,234 B；`edit/` 9 文件；`work/` 188,504,561 B；`GET edit?id=…` → 200、ok、frames 3010、layers `[orig,inst,vocals,lead,back,dry]`；`GET library` → 200、35 首、含该歌。
- 后台补歌词：`lyrics-spawn.log` 新增 `{"step":"lyrics","state":"done","lines":7,"found":true,"method":"asr","linesMatched":7,"unitsMatched":1.0,"heardUnits":38,"source":"qwen3-asr"}` 与 `{"step":"done","state":"done","total":36.6,"out":"…local-rust-selftest-30s"}`；歌词约 36.6 秒后写入 7 句，后台 pythonw 自行退出（关闭应用后再等约 20 秒即无相关进程）。
- 已装 release 回归：`verify_b5a.py --release` **14 passed / 0 failed**（edit sanity 200，两边 32,381 B 同长——relearn 后 edit.json/state 结构变化导致长度与之前 33,445 不同，属正常；Rust 与 Node 两边一致）、`verify_m1.ps1` **5/5 PASS**。
- `cargo test` 未重跑（本轮未改代码；上轮同二进制 **30 passed / 0 failed / 2 ignored**）。
- 关闭与清理：`close-pref=exit` → close_xiaoman.ps1 → 写回 `tray`；无 `xiaoman-rust-shell.exe`/桥/`edit_worker.py`/`server.mjs`/`shell.mjs`/引擎/F0 进程；17890/17891/9881/6844/6845 无监听。
- 真实 home 未动：`settings.json` 仍 2026/12/22 02:03:24（2,731 B）、`jobs.json` 仍 2026/12/21 03:00:27（18,323 B）。回归 home 副作用（仅回归 home）：`local-rust-selftest-30s` 重新学会——`mix.flac` 3,136,234 B、`edit/` 重写、`work/` 重建 188.5 MB、`song.json` 重写并补 7 句歌词、`recipe.json/workflow-run.json` 重写；`bridge/svc-bridge.log`、`bridge/engine.log` 追加 Rust 桥记录；`jobs.json` 更新该任务；`lyrics-spawn.log` 追加；35 首数量不变。

## 体积

- 未重新打包：安装包沿用 6c-2 的 **32,631,790 B = 32.63 MB（31.12 MiB）**，exe 13,601,280 B，安装目录 128,944,877 B = 122.97 MiB / 839 文件，`node.exe` 100.1 MB 仍在（未启动）。

## 仍未做 / 边界（不虚报）

- Rust 桥的 idle 10 分钟 / F0 60 秒自动停、EADDRINUSE 复用或换口、chunked 请求体、`/f0` 缺 f0_server.py 回退引擎 `/f0`、子进程意外退出监视线程、`/convert` 带 `inferStep`、`/adopt` 重复 pid 去重仍未实测（本轮验证覆盖的是 `/health` `/reload` `/f0` `/convert` `/stop-engine` `/shutdown` 的正常路径 + 看门狗一次自动退出）。
- 旧 Node v4 桥若已在运行仍会被 `ensure_bridge` 复用；`ensure_bridge` 仍以 `server.mjs` 存在为前提；Node `server.mjs`/`shell.mjs`/`node.exe` 仍在安装包里。
- 其它未迁照旧：缺模型自动 prepare；settings/recipe/model/import/voice-*/prepare/pretrain-download/svc-model/voice-sync/train*/dataset*、tour、dataset/train；`/api/version*`；`DEFAULT_SVC_CONFIG`、bridge 文件刷新、uvr6、远程学歌；Batch 7 训练/两轨、Batch 8 去 node.exe 未动。
