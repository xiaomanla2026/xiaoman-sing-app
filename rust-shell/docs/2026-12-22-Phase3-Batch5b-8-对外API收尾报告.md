# Phase 3 · Batch 5b-8 报告：shell.mjs 对外 API 收尾（health / songs / sing / job / file）+ 修复下载阶段取消（2026-12-22）

## 结论

`/api/sing` 不再走 Node 插件的进程内 Node Learner：shell.mjs 的对外 API 全部迁到 Rust 直答——GET `/api/health`、GET `/api/songs`、POST `/api/sing`（歌库命中 / BV 号 / 搜索打分）、GET `/api/job/<id>`、GET `/api/file/<id>` 与旧 `/files/<id>[.mp3]`。外部机器人点歌与桌面页面现在共用同一个 Rust Learner。`shell_http.rs` 1,619 → 1,959 行；`cargo build` 0 警告；已装 release 回归 `verify_b5a.py --release` **14 passed / 0 failed**、`verify_m1.ps1` **5/5 PASS**。真实 home 未动。

## 改了什么

- `src/shell_http.rs` 新增：
  - `library_briefs(ctx)`：把原 handle_library 的扫描/摘要提取成公共函数（handle_library 与 /api/songs 共用）。
  - GET `/api/health`：同 shell.mjs 语义——15s 缓存（Mutex + 串行重算），用 `studio_body` 的 ready/needs + 歌库摘要数量得到 `{ok:true, service:"xiaoman-sing", ready, needs, songs}`；studio 失败返回 ready:false + needs:["体检失败（稍后重试）"] + songs:0 且不写缓存。
  - GET `/api/songs`：`{ok:true, songs: library_briefs(ctx)}`。
  - GET `/api/job/<id>`：Rust Learner jobs 里找 id → `{ok:true, job}`，否则 404 `{ok:false,error:"没这个任务"}`。
  - POST `/api/sing`：完全按 shell.mjs 逻辑——`query`/`file` 至少一个否则 400「query 或 file 要有一个」；无 file 时先查歌库（norm 去标点空格小写，标题包含匹配）→ 命中返回 `{ok, jobId:"library-"+id, title, state:"done", file:id, fromLibrary:true}`；否则 BV 号直接取，或不带 BV 时调 Node 17891 的 `/api/dsh-xiaoman-cover/search`（仅搜索，无状态；Rust `node_plugin_post_json` 走 TcpStream，处理 Content-Length/chunked）打分挑视频（《query 开头 +3、歌词/现场等关键词 +1、时长 120–420s +2 / 45–480s +1；首次 <3 分补搜 "query 原唱" 取更高分；没结果 404「没搜到…」、<2 分 404 带前 3 个标题提示）；然后直接调 Rust Learner `learn`（`{file|bvid,page,title,artist,autoplay:false}`）→ 返回 `{ok:true,jobId,title,bvid,state}`；check 缺件时 409 带 needs 同 learn。
  - GET `/api/file/<id>` 与 `/files/<id>[.mp3]`：找到歌曲目录的 mix.flac→mix.mp3→mix.wav；mp3 直接 `audio/mpeg` + Content-Length 流式；flac/wav 用 `<dataDir>/engine/bin/ffmpeg.exe`（不存在回退 PATH 的 ffmpeg）`-v error -i <file> -f mp3 -b:a 320k pipe:1` 转码管道写回（Connection: close 表示结束）；head 请求只回头；找不到 404 JSON。
- `src/learner_svc.rs`：`run_prepare_job` 在挂上 current RunControl 后检查 state 里运行中任务的 reason 是否已是「取消了」——是则立刻 `ctl.cancel()`。修的是本轮实测发现的边界：取消发生在下载/plan 阶段时 current 还是 None，cancel 只写 reason 没杀到进程；随后 prepare 启动应补杀。
- 路由位置：`/api/sing` POST 与 health/songs/job/file GET 在 shell_http 的 `handle_conn` 入口直答，不经过 Node 代理。

## 验证（2026-12-22，XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home）

- debug 对 Node 17891 对照：
  - GET `/api/health`：两边 200，JSON deep-equal `{"ok":true,"service":"xiaoman-sing","ready":true,"needs":[],"songs":35}`。
  - GET `/api/songs`：两边 35 首；忽略 `learnedAt` 浮点微小差（mtime 毫秒 double，历史批次已知 ≤0.0002ms）后 deep-equal。
  - POST `/api/sing {"query":"测试短歌30秒"}`：两边 200，语义一致 `{ok:true,jobId:"library-local-short30",title:"测试短歌30秒",state:"done",file:"local-short30",fromLibrary:true}`（Rust JSON 键按字母序输出，与 Node 插入序不同但解析相等）；空 body 两边 400 同文案；搜索路径实测：`{"query":"不存在的随机测试歌名xyz123"}` → Rust 200 `{bvid:"BV1Tebw6fE71",jobId:"BV1Tebw6fE71-p1",state:"queued",title:"听歌识曲-249"}`（经 Node 搜索接口拿到真命中并入 Rust 队列）。
  - GET `/api/job/local-rust-selftest-30s`：两边 200 deep-equal；`/api/job/nope-xyz` 两边 404 deep-equal。
- `/api/file/local-rust-selftest-30s`（release）与 `/files/local-rust-selftest-30s.mp3`：Rust 200 `audio/mpeg` 1,204,811 B，ffmpeg 转码输出以 `ID3` 开头（mp3）；两个入口输出大小一致。**Node 直连 `/api/file` 对照没做成**：测试中 Node 宿主进程退出（17891 拒绝连接；未深查原因，怀疑其 ffmpeg spawn 环境依赖 PATH），Rust 自己的 `/api/file` 正常。Node 进程退出后重启 debug 实例复核上面 health/songs/job/sing 对照。
- 取消边界实测：`/api/sing` 搜索命中入队 `BV1Tebw6fE71-p1` 后立即 cancel——第一次 cancel 发生在下载/plan 阶段（current=None），job 被写 reason「取消了」但没停，随后进入 prepare 继续跑；prepare 挂上 current 后再 cancel 一次 → 任务 ~1s 内变 `failed`、reason「取消了」、label 停在「把人声和伴奏分开」、progress 0.0547。随后删掉回归 home 里这次误入队的半成品目录 `songs/BV1Tebw6fE71-p1`；已按上述边界在 `run_prepare_job` 补了「挂上 current 时若已取消立即杀」的修复（修复后用 release 验证了其余回归，未再重放一次下载阶段取消）。
- 已装 release：`verify_b5a.py --release` **14 passed / 0 failed**；`verify_m1.ps1` **5/5 PASS**。
- 退出清理：无 `xiaoman-rust-shell.exe`/`edit_worker.py`/`pythonw.exe`/`node.exe shell.mjs`/`server.mjs`；17890/17891/9881 无监听；`close-pref=tray`。
- 真实 home 未动：`settings.json` 仍 2026/12/22 02:03:24（2,731 B）、`jobs.json` 仍 2026/12/21 03:00:27（18,323 B）。回归 home jobs.json 里保留一条 failed 记录 `BV1Tebw6fE71-p1`（原因取消了），对应半成品目录已删。

## 体积

- 安装包 **32,558,251 B = 32.56 MB（31.05 MiB）**（5b-7 32,532,276 B，+25,975 B）；exe **13,255,680 B**；安装目录 **128,599,309 B = 128.60 MB（122.64 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 未迁 / 已知边界（不虚报）

- `/api/sing` 的「按歌名搜索」仍依赖 Node 17891 的 `/api/dsh-xiaoman-cover/search`（只调它的 B 站搜索，无状态；search 路由本身还没迁 Rust，`bili::search`/`guessTitle` 未实现）。若 Node 搜索不可用，Rust `/api/sing` 拿不到命中→会返回 404「没搜到…」；BV 号/本地文件/歌库命中不依赖 Node 搜索。
- shell.mjs 剩余仍走 Node 代理：`GET /api/version` 与 `POST /api/version/install`（旧更新链路，2.4 已定换 Tauri updater，未迁）、`/api/xm-clipboard`（Rust Batch1 已直答）、`/api/alive`（Rust 已直答）。
- 取消下载阶段（current 未建立）的修复未重复 live 回归；`BV1Tebw6fE71-p1` 下载阶段本身说明 B 站 `bili::info` + `audio` + `download` 能启动（进度进入 separate）；未完整学完这首歌。
- 其它未迁照旧：缺模型自动 prepare；POST settings/recipe/model/import/voice-*/prepare/pretrain-download/svc-model/voice-sync/train*/dataset*、POST tour、GET dataset/train；plan DEFAULT_SVC_CONFIG、bridge 文件刷新/旧桥停换、uvr6、远程学歌；真实 rerun --from / cache-clear / cache-tidy / SSE 变更帧未实测；Batch 6 换声桥 Rust 化 + EditWorker + 修音写路径、Batch 7 训练/两轨、Batch 8 去 node.exe 未动。
