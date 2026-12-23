# Phase 3 · Batch 5b-9 报告：Rust B 站搜索（bili::search + guessTitle）接入 /api/sing，去掉对 Node /search 的依赖（2026-12-22）

## 结论

`/api/sing` 按歌名搜索不再调 Node 17891 的 `/api/dsh-xiaoman-cover/search`：`bili.rs`（391 → 531 行）新增 Rust 版 WBI 签名搜索 `search(query, page, retry)` 与 `guess_title`，`shell_http.rs`（2,234 → 2,202 行，删掉已无用的 `node_plugin_post_json`）里 `/api/sing` 的两处搜索（首搜 + 不足 3 分补搜「原唱」）直接调 Rust。debug 真实搜索与已装 release `/api/sing` 搜索入队都实测通过；`/api/sing` 现在零 Node 依赖（歌库命中 / 本地文件 / BV 号 / 按歌名搜索全走 Rust + Rust Learner；搜索入队后取消 5.6s 内 failed 取消了，下载阶段取消修复生效）。`cargo test` **26 passed / 0 failed / 2 ignored**（其中一个 ignored 是 live 搜索测试，单独跑 **1 passed**）；release `verify_b5a.py --release` **14 passed / 0 failed**、`verify_m1.ps1` **5/5 PASS**；真实 home 未动。

## 改了什么

- `src/bili.rs`：
  - `search(query, page, retry)`：取 auth 会话（已有 `auth()`），把 `[search_type=video, keyword, page]` 用已有 `sign_wbi` 按 mixin_key + 当前秒签名，GET `https://api.bilibili.com/x/web-interface/wbi/search/type?…`（cookie 走 `bili_get`）；`code!=0` 或结果为空且 retry=true → 清会话缓存（新增 `clear_session` 把 SESSION 置 None）睡 1.2s 再试一次（换 guest 身份绕风控）；最终 code 非 0 返回 None；结果每条过滤空 bvid、最多 20 条，字段 `{bvid, title(clean 90 字), up(clean 30 字), durationSec(clock_sec 解析 mm:ss / h:mm:ss), views(Number(v.play)||0), cover(https_url(pic))}`。`clock_sec` 同 `bili.ts` 的 split(':').reduce(sum*60+Number(n)||0)。
  - `guess_title(video_title, query)`：同 `bili.ts` 规则——搜索词非空、≤20 字符且标题（小写）包含搜索词 → 直接返回搜索词；否则删括号内容（【】、[]、（）、()）、按整词去英文关键词（MV/PV/Official/Lyric(s)/Video/Audio/HD/4K/Hi-Res，大小写不敏感）、中文关键词替换空格（官方/高音质/无损/完整版/动态歌词/歌词版/中文字幕/中字/修复版/重制版/音质）、去 `\d{3,4}[Pp]` 与 `\d+FPS` 词；标题里有《…》或「…」优先取其中文字；截 40 字符；空则回退原标题前 40 字符。当前 `/api/sing` 只调 `search`（标题用命中视频的 clean 标题），`guess_title` 供后续学歌链路/搜索接口统一用。
  - 单测新增：`guess_title_rules`（4 条：搜索词命中返回搜索词、《》取歌名并去官方/MV、【4K】+Official Video 去词、「」取词）；`live_search_returns_hits`（`#[ignore]`，live 调真实 B 站）。
- `src/shell_http.rs`：`handle_sing` 的 `search` 闭包从 `node_plugin_post_json(.../search...)` 改为 `crate::bili::search(term, 1, true).unwrap_or_default()`；删除不再使用的 `node_plugin_post_json` 函数（−32 行）。`/api/sing` 打分/歌库命中/BV/404 文案逻辑不变。

## 验证（2026-12-22 03:5x–04:0x，XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home）

- `cargo test`：**26 passed / 0 failed / 2 ignored**（ignored：bili 旧 live info/audio、新 live 搜索）。
- live 搜索单测（`cargo test live_search_returns_hits -- --ignored --nocapture`）：**1 passed**，0.66s；首条 `{"bvid":"BV1Bs421T7Ka","title":"张靓颖《我们说好的》百万豪装录音棚大声听【Hi-res】","up":"JLRS-LeoFM","durationSec":272.0,"views":1249142,"cover":"https://i1.hdslb.com/bfs/archive/…jpg"}`。
- 已装 release `/api/sing`：
  - `{"query":"我们说好的 张靓颖"}` → 200 **0.03s** 命中歌库 `{ok:true, jobId:"library-local-张靓颖-我们说好的", title:"我们说好的", state:"done", fromLibrary:true, file:"local-张靓颖-我们说好的"}`（不走搜索）。
  - `{"query":"不存在的随机测试歌名xyz123"}` → 200 **0.64s**，经 Rust `bili::search` 拿到命中并入队：`{bvid:"BV1Tebw6fE71", jobId:"BV1Tebw6fE71-p1", ok:true, state:"queued", title:"听歌识曲-249"}`（不再调 Node /search）。
  - 随后 `POST cancel {id:"BV1Tebw6fE71-p1"}` → 200 `{ok:true}`；轮询 5.6s 后任务 `{state:"failed", label:"把人声和伴奏分开", reason:"取消了"}`——**6b 前补的「挂上 RunControl 时若已取消立即杀」修复在 release 生效**（只发了一次 cancel）。随后删掉回归 home 的半成品目录 `songs/BV1Tebw6fE71-p1`；回归 home jobs.json 里留有该 id 的 failed 记录（测试产物）。
- 已装 release 回归：`verify_b5a.py --release` **14 passed / 0 failed**；`verify_m1.ps1` **5/5 PASS**。
- 退出清理：无 `xiaoman-rust-shell.exe`/`edit_worker.py`/`pythonw.exe`/`node.exe shell.mjs`/`server.mjs`；17890/17891/9881/9902 无监听；`close-pref=tray`。
- 真实 home 未动：`settings.json` 仍 2026/12/22 02:03:24（2,731 B）、`jobs.json` 仍 2026/12/21 03:00:27（18,323 B）。回归 home：jobs.json 多/更新一条 failed `BV1Tebw6fE71-p1`（取消了），对应半成品目录已删；其余无变化。

## 体积

- 安装包 **32,595,133 B = 32.60 MB（31.09 MiB）**（6b 32,582,740 B，+12,393 B）；exe **13,364,736 B**（+55,296 B）；安装目录 **128,708,333 B = 128.71 MB（122.75 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 未做 / 已知边界（不虚报）

- Node 自己的 `/api/dsh-xiaoman-cover/search` 路由仍存在（其它调用方/后续可代理），Rust 内部已不再调它；未做两路搜索结果逐条比对（live 首条含中文标题/up/时长/播放/封面，字段齐全）。
- `guess_title` 只有单测，未接到 `/api/sing`（`/api/sing` 原 TS 也用命中视频原始标题，不用 guessTitle）；`bili.ts` 的其余 hot/time-machine 等未搬；搜索风控 412 下靠换 guest 重试一次，若仍失败 `/api/sing` 返回 404「没搜到…」。
- **换声桥 `bridge/server.mjs`（567 行）本轮只读完分析、Rust 化还没开始**：已通读 v4 桥全貌（HTTP 约 9881 起、token 鉴权除 /health、路由 /health /adopt /stop-engine /shutdown /reload /f0 /convert、串行 `enqueue` 队列、DDSP 引擎 6844 子进程 + F0 服务 6845 子进程（DSVC_HOME/README 里 f0_server.py）、`/f0` 在无 f0_server.py 时回退引擎 /f0、convert multipart→enginePost `/voiceChangeModel` 15 分钟 socket 超时、idle 引擎 10 分钟/F0 60 秒自动停、/reload 只切 ckpt 停引擎不预热、看门狗 PARENTS pid 1s 检查两次消失退出、EADDRINUSE 同 home 同版本复用否则 ++ 端口）。下一步 6c 用 Rust 重写该桥（`svc_bridge.rs`）并切换 ensure_bridge/stop_bridge 启动路径 + 真机学歌/修音验证；之后 Batch 7 训练/两轨、Batch 8 去 `node.exe`。
- 其它未迁照旧：缺模型自动 prepare；settings/recipe/model/import/voice-*/prepare/pretrain-download/svc-model/voice-sync/train*/dataset*、tour、dataset/train；`/api/version*` 旧更新；plan DEFAULT_SVC_CONFIG、bridge 文件刷新、uvr6、远程学歌。
