# Phase 3 · Batch 7a 报告：两轨翻唱（POST two-track / GET two-track-status）迁入 Rust 并真机通过（2026-12-22）

## 结论

Batch 7（训练/两轨）先做完整的「两轨翻唱」一块：`shell_http.rs`（2,202 → 2,306 行）新增 POST `/api/dsh-xiaoman-cover/two-track` 与 GET `/api/dsh-xiaoman-cover/two-track-status`，不再代理 Node。真机实测（已装 release、回归 home）：把《Rust自测30秒》的 `edit/vocals.mp3` + `edit/inst.mp3` 作为两轨输入，`POST two-track {vocals,inst,title:"两轨测试",key:0}` → **200（6.26s，含 ensure_bridge + 模型同步）** 返回 `{ok:true,id:"two-两轨测试"}`；`two-track-status` 轮询：`running / 换成她的声音` → **约 44.0s 后 `done / 换好了`**；产物 `mix.mp3` 752,012 B（ID3 开头）、`song.json` `voiceEngine:"dsvc"` `source:"two-track"` `steps:["convert","mix"]` `keyShift:0`、`status.json {"state":"done","label":"换好了"}`；Rust 桥日志 `convert in bytes=5308494 pitch=0 f0=0 warm=false` → engine ready 19,590ms → `convert ok bytes=2654252 ms=46968`；脚本结束后 `stop_bridge` 自动收桥（9881 关闭无残留）。`GET library` 与 `/api/songs` 均为 **36 首**（含 `two-两轨测试`）；`cargo test` **30 passed / 0 failed / 2 ignored**；release `verify_b5a.py --release` **14 passed / 0 failed**、`verify_m1.ps1` **5/5 PASS**；真实 home 未动。

## 改了什么

- `src/shell_http.rs`：
  - 路由：POST match 加 `two-track` 直答；GET match 加 `two-track-status` 直答；`STUDIO_NODE_DIRTY` 豁免名单加 `two-track`（Rust 自己写歌目录/收桥，不再让 studio/settings 回退 Node；`two-track-status` 是 GET 不置脏）。
  - `handle_two_track`：`json_body` 取 `vocals/inst/title/key`（JSON 值转字符串同 JS String，缺省空）；`vocals`/`inst` 空或文件不存在 → 400 `{ok:false,error:"没找到这两个音频文件"}`；`title.trim()` 空 → 400 `{ok:false,error:"先给这首歌起个名"}`；`ensure_bridge_for_edit`（起 Rust 桥 + ensure_voice_ckpt + sync_svc_model）；id=`two-` + slug（标题过滤：ASCII 字母数字/`_`/`.`/`-`/中文 `\u4e00-\u9fa5` 保留，其余连续段折叠成一个 `-`，取前 50 字符，空则 `song`）；歌目录=`songsDir`（settings.songsDir 或 dataDir/songs）下 `<id>`，`create_dir_all`；起后台 `python -u <runtime>/plugin/assets/sing/cover_two.py --vocals … --inst … --title … --outdir <dir> --key <key>`，cwd=歌目录，env=`plan::process_env(settings, dataDir, true)`（含桥地址/token、PATH 等），stdin/stdout/stderr null、隐藏窗口；成功返回 `{ok:true,id}`；同时线程 `child.wait()` 后无论成败调 `bridge::stop_bridge` 收桥（同 TS coverChild.on('exit', stopBridge)）；spawn 失败 → 500 `{ok:false,error:"两轨唱不起来：…"}`。
  - `handle_two_track_status`：`id` 不合法（valid_id）→ 400 `{ok:false,error:"bad id"}`；读 `<songsDir>/<id>/status.json`：空/不存在 → `{ok:true,state:"waiting",label:"排队中"}`；JSON 可解析 → 原文对象返回（Python 写的 state/label/updatedAt/error）；解析失败 → `{ok:true,state:"running",label:"换声中"}`。
- 未改 `svc_bridge.rs` / `bridge.rs` / `learner_svc.rs`；`cover_two.py` / `svc_convert.py` 沿用现成脚本（未改）。

## 验证（2026-12-22 04:2x，XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home，已装 release）

- `cargo test`：**30 passed / 0 failed / 2 ignored**。
- 接口边界：`GET two-track-status?id=two-nope` → 200 `{"ok":true,"state":"waiting","label":"排队中"}`；`GET two-track-status?id=../x` → 400 `{"ok":false,"error":"bad id"}`；`POST two-track {vocals:"x",inst:"y",title:"t"}` → 400 `{"ok":false,"error":"没找到这两个音频文件"}`。（空 title 分支代码已写，未单独 live 调。）
- 真机 `POST /api/dsh-xiaoman-cover/two-track {vocals:"…/songs/local-rust-selftest-30s/edit/vocals.mp3", inst:"…/edit/inst.mp3", title:"两轨测试", key:0}`：**200，6.26s**，`{"id":"two-两轨测试","ok":true}`（6.26s 是 ensure_bridge 起桥 + `/reload` 同步模型耗时）。
- 轮询 `GET two-track-status?id=two-两轨测试`（URL 编码）：`running / 换成她的声音`（0s）→ `done / 换好了`（约 44.0s 后）。
- 产物（回归 home `songs/two-两轨测试/`）：`mix.mp3` **752,012 B**（`ID3\x04` 开头）；`song.json`：`title:"两轨测试", artist:"", who:"本地（两轨）", kind:"cover", source:"two-track", durationSec:0, keyShift:0, voiceEngine:"dsvc", steps:["convert","mix"], learnedAt:1797884579664`；`status.json`：`{"state":"done","label":"换好了","updatedAt":1797884579665}`。
- Rust 桥日志（`bridge/svc-bridge.log`）：`20:22:06.947 listening on 127.0.0.1:9881` → `switch model，stopping engine` → `ckpt -> …model.pth（下次换声时加载）`（20:22:11.081）→ `convert in bytes=5308494 pitch=0 f0=0 warm=false`（20:22:11.675，svc_convert 未带 f0 字节，由引擎/自身处理）→ `engine starting`（20:22:13.185）→ `engine ready in 19590ms`（20:22:32.784）→ `convert ok bytes=2654252 ms=46968`（20:22:58.632）→ `shutdown requested`（20:22:59.738）→ `bridge shutdown，stopping engine pid=20380` → `stopping f0 service`；9881 不再监听、无 cover_two.py/桥/引擎残留。
- 歌库：`GET /api/dsh-xiaoman-cover/library` → 200、**36 首**、含 `two-两轨测试`；`GET /api/songs` → 200、36 首。
- 已装 release 回归：`verify_b5a.py --release` **14 passed / 0 failed**、`verify_m1.ps1` **5/5 PASS**；关闭后无 `xiaoman-rust-shell.exe`/桥/`edit_worker.py`/`server.mjs`/`shell.mjs`/`cover_two.py` 残留，17890/17891/9881/6844/6845 关闭，`close-pref=tray`。
- 真实 home 未动：`settings.json` 仍 2026/12/22 02:03:24（2,731 B）、`jobs.json` 仍 2026/12/21 03:00:27（18,323 B）。回归 home 侧新增 `songs/two-两轨测试/`（mix.mp3 752,012 B、song.json、status.json）、`bridge/svc-bridge.log`/`engine.log` 追加记录、`bridge/port`/token 状态；歌库 35→36。

## 体积

- 安装包 **32,655,060 B = 32.66 MB（31.14 MiB）**（6c-2 32,631,790 B，+23,270 B）；exe **13,694,976 B**（+93,696 B）；安装目录 **129,038,573 B = 129.04 MB（123.06 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 未做 / 未验（不虚报）

- 两轨未实测：非零 `key` 移调（只测 key 0；伴奏移调在 cover_two.py 的 ffmpeg asetrate/atempo 分支，未实跑）；空 title 400 分支 live；cover_two.py 失败路径（如缺 ffmpeg/换声桥不可用）下 status.json `failed` 文案与 `stop_bridge` 收桥；多轨页面 UI（本轮走 HTTP API 直测，未做 UIA 点按）；输入文件是 flac/wav（本轮用 mp3 stems）。
- Batch 7 其余仍全部 Node 代理：**训练**（`GET /train`、`POST /train-start`、`POST /train-stop`、trainer 状态机/事件、训练日志）、**数据集**（`GET /dataset`、`POST /dataset-start`、`POST /dataset-stop`、`dataset-job.json` 预处理）、`setup.install`/`pretrain-download`/两条模型安装长流程、`/voice-*` 导入/同步/删除、`/svc-model`、`/model`、`/import`/`/prepare` 等；`STUDIO_NODE_DIRTY` 里这些路径仍会置脏让 studio/settings 回退 Node。
- 仍未迁/未验：缺模型自动 prepare、`/api/version*`、`DEFAULT_SVC_CONFIG`、bridge 文件刷新、uvr6、远程学歌；旧 Node v4 桥复用、`ensure_bridge` 仍要求 `server.mjs` 存在；Batch 8 去 `node.exe`/`server.mjs`/`shell.mjs` 未动。
- 下一步 7b：读 `train.ts` + `dataset.ts` + `studio/trainer` 的状态/进程/事件协议，按基础件（状态机/日志解析）→ 路由接线 → 真机短训练或假脚本回归推进；最后做 setup.install。
