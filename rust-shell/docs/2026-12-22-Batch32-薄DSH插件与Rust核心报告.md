# Batch 32 · Rust 核心无窗口模式 + 薄 DSH 插件（2026-12-22 晚）

> 路线决定（哥哥定）：**Rust 核心 + 薄 DSH 插件 + 补 Linux**；只装 DSH 插件、不装桌面端，也能在 DSH 里直接跑。
> 本轮范围：Windows 先跑通；不改正式发布（只在本机 DSH profile 装了本地实验包 `0.4.4-dev.3`）。
> 状态：Rust 与薄插件已改完、构建完、离线端到端 36/36 通过；**真机 DSH 生效要哥哥重启 DSH**（重启归哥哥）。

## 一、改了什么

### 1) Rust 核心：无窗口 API 模式（`--headless` / `--api-only`）
- `rust-shell/src/main.rs`：`main()` 在 Tauri 初始化前拦截 `--headless` / `--api-only` → `run_headless()`：
  不建 Tauri、不建窗口、不挂托盘，只做 `shell_http::start(app_dir())`（127.0.0.1:17890）然后常驻；端口已被占用时探活 17890，若已有同款服务直接退出 0（由调用方复用）。
  `log()` 改为 `pub(crate)`，headless 启动/就绪/退出写进 `%LOCALAPPDATA%\XiaomanSing\rust-shell.log`。
- `rust-shell/src/shell_http.rs`：
  - 新增 `is_headless()`；headless 下 `/api/quit` 返回 `{"ok":true,"quitting":true}` 后约 250ms `exit(0)`（GUI 模式仍返回原 400「Windows 请在托盘里退出」）。**不**在退出里同步 `EditWorker::close()`（互斥锁可能被 warm 持有会卡住退出）；直接退出后常驻 python 的 stdin 关闭即 EOF 自退，桥有 parentPid 看门狗。
  - `handle_learn` 透传 `session` 到 Learner（`job.session`）。
- exe：`rust-shell/target/release/xiaoman-rust-shell.exe` 15,122,432 B（release `cargo build --release`，41s/重启后 31–34s）。

### 2) DSH 插件：宿主端变薄（旧 TS 编排退役，旧源码留档）
- 旧 `src/index.ts`（1,790 行 / 322 KB bundle）→ `src/legacy-full/index.full.txt`；旧 `src/agent.ts`（386 行）→ `src/legacy-full/agent.full.txt`（`.txt` 不进 tsc/打包，只备查）。
- 新增 `src/backend.ts`：Rust 核心连接层
  - 数据目录与旧插件一致：`XIAOMAN_SING_HOME/DSH_SING_HOME` → 否则 `(DSH_HOME || ~/.dsh)/dsh-xiaoman-cover`；给 Rust 传 `XIAOMAN_HOME`、`XIAOMAN_SING_APP_DIR=<插件包>/runtime`。
  - `pluginRoot` 从当前模块往上找含 `package.json` + `runtime/` 的目录（兼容 esbuild 把共享代码拆进 `lib/chunks/`）。
  - `ensureService()`：17890 已有服务 → 校验 `status.dataDir` 与 DSH 数据目录一致后直接复用；否则 `spawn(exe, ['--headless'], {detached, windowsHide, stdio:'ignore'})`，25s 内轮询 `/api/alive` + `/status`。端口上的服务若属于别的数据目录 → 明确报错不硬连。
  - `svcJson()`：调核心 JSON 接口（网络瞬断重连一次；非 2xx 抛 Rust 的 `error` 文本）。
  - `proxyToCore()`：把 DSH 路由收到的同源 Request 转给 17890（白名单头 content-type/accept/range/if-range/accept-language；去掉 Host/Origin/Sec-Fetch-*；POST 自动补 `application/json`；透传响应流，去掉 transfer-encoding/content-encoding）。
- 新 `src/index.ts`（bundle 9,750 B）：只做 2 件事
  - 注册 64 条 `/api/dsh-xiaoman-cover/*` 代理路由（旧 61 + voice-profile GET + voice-range POST）；宿主两种注册形态都支持：`connection.fetch.register`（老/桥）与 `webServer.register`（0.2.3+，auth required + owner 检查 + 4MB body 上限 + 流式写回）。
  - 保留 capsule `dsh-xiaoman-cover` / `dsh-xiaoman-sing`（给 QQ 点歌 `dsh-xiaoman-cover-qq` 用）：`search / learn / cancel / jobs / songs / songFile / originalFile / params / ready`，内部改走 Rust HTTP（songFile/originalFile 仍直接找歌库文件路径——下游要本机路径发文件）。
- 新 `src/agent.ts`：12 个 `music_*` 工具声明/描述/参数/返回文字与旧版一致；执行体全部改走 Rust HTTP：
  - `music_status`（/studio+/library+/jobs）、`music_prepare`（/studio needs → /prepare）、`music_import_voice`（/voice-import）、`music_train`（/train-start）、`music_train_status`（/train）、`music_search`（/library + /search）、`music_learn`（/learn，带 `session`）、`music_play`/`music_control`（/player，body `{action, song, value}`——注意 Rust 的字段名是 `action`/`song`，不是旧 runtime 的 `type`/`songId`）、`music_pitch`（GET /edit + /song → 构造 PitchDoc → pitchdesk.overview/detail）、`music_pitch_edit`（toOp → /edit-save，等 `/jobs` 里 `kind=resing` 的 done/failed）、`music_pitch_undo`（同上）。
  - 学完通知：薄层记 `jobId → {ctx, session}`，每 2s 轮询 `/jobs`，done/failed 后走旧 `tellSession`（`ctx.get('agents').get(session).followup(...)`），文案与旧版一致；定时器 `unref()`。
  - 音高文档：`/edit` 返回的 `raw`/`plan` 是 base64 f32，转 `Float32Array`；`song` 用 `/song?id=` 的详情（含 lyrics/sections/beats）供 pitchdesk 渲染。
  - 纯函数模块 `pitchdesk.ts`/`pitch.ts`/`pitchskill.ts` 保留复用。
- 前端：`src/core/api.ts` 的 `editSave` 类型同步为桌面新版（可返回 `{started,jobId}`）；`src/ui2` 与正本同步（29 文件 LF，`node ../../tools/check-ui2-sync.mjs` 通过）。`client.js` 542,540 B（同源页面走 DSH 路由 → 代理到 Rust）。
- `build.mjs`：sync 检查脚本路径从 `../../../xiaoman-sing/tools/check-ui2-sync.mjs`（旧，会报 8 个文件不一致）改为 `../../tools/check-ui2-sync.mjs`（正本 ROOT/app）。
- `package.json`：version `0.4.4-dev.1`（本地实验，不发版）；`files` 增 `runtime`。
- 插件包新增 `runtime/`（25.8 MB / 796 文件）：`xiaoman-rust-shell.exe`（15.1 MB）+ `plugin/assets`（11 MB，含 `sing/pitch_engine.py`，与正本 md5 一致）+ `ui`（888 KB，vite 静态前端）。这样**只装 DSH 插件就自带 Rust 核心与算法脚本**，不需要桌面端安装目录。
- tarball：`plugin/_packages/dsh-xiaoman-cover-0.4.4-dev.3.tgz`（1618 文件；dev.1 11,792,080 B → dev.3 更新 exe 与 lib/agent.js）。

## 二、验证（全是实测）

### 离线端到端：`plugin/dsh-sing-xiaoman/tests/thin-e2e.mjs` → **36 passed / 0 failed**
模拟 DSH 宿主加载 `lib/index.js` + `lib/agent.js`（`DSH_HOME=F:/Xiaoman/xiaoman-regression-home` 回归库，不碰真实歌库）：
- 注册 12 工具 / 64 路由 / capsule 两名 / 自动拉起插件包 `runtime/xiaoman-rust-shell.exe --headless`（17890）；`status.dataDir` = 回归 home。
- 代理：GET status/studio/library/asset、audio Range（206, ≤100B）、POST tour；经 `connection.fetch.register` 与 `webServer.register`（真实 http server + owner peer）两条宿主形态都通；非 owner → 403。
- 工具：music_status 文本（学歌已就绪、歌库 36 首、显卡 RX 7900 XTX）；music_prepare「已经准备好了」；music_train_status；music_search 走 Rust /search 返回 B 站结果+猜名；music_play 文案 + Rust `/jobs` 命令队列出现 `play`；music_control pause 同理；music_pitch 对 `local-rust-selftest-30s`（3010 帧）输出音高总览正常。
- capsule：songs/params/jobs/songFile/search 均通。
- 学完通知：对回归库里已学过的 BV 歌再 `music_learn`（不重学）→ Rust 很快给 done → 轮询 /jobs → `followup` 到 `test-session-thin` 收到 `[唱歌插件]` 消息。
- 复用：再起一个 `--headless` 探测到 17890 已有服务，直接退出 0，原服务仍活。
- `/api/quit` → 200 `{ok:true,quitting:true}` → 17890 关闭、无残留进程。
- **tarball 解压实测**：把 `_packages/dsh-xiaoman-cover-0.4.4-dev.1.tgz` 解到空目录 `F:/Xiaoman/tmp/thin-pkg-test` 再跑同一套 e2e → **36/36**。

### 本机 DSH 安装（已完成，等重启生效）
- 备份：`plugin/_backup-dsh-plugin-0.4.3-20261223/`（`package.json` + `pnpm-lock.yaml`）。
- `node F:/DSH-Desktop/resources/runtime/primary-runtime/dependencies/pnpm/bin/pnpm.cjs add file:F:/Xiaoman/xiaoman-pitch-engine/plugin/_packages/dsh-xiaoman-cover-0.4.4-dev.1.tgz --dir C:/Users/Administrator/.dsh/profiles/desktop`
  → dependencies: `dsh-xiaoman-cover 0.4.3 → 0.4.4-dev.1`（2.9s，无下载）；node_modules/dsh-xiaoman-cover 已是新包（含 runtime/）。profile 39 个依赖在 node_modules 里全都在。
- 安装后检查：DSH 仍在运行（3932 pid 2740），**未热加载**新插件（17890 未监听、无 xiaoman-rust-shell 进程）→ 需要哥哥重启 DSH 后薄插件才会加载并自动拉起 Rust 核心。

## 三、哥哥重启 DSH 后的验证清单
1. DSH 退出再开；等界面正常。
2. 看 17890 与进程：`netstat -ano | findstr 127.0.0.1:17890` 应有 LISTENING；`tasklist | findstr /i xiaoman-rust` 应有 `xiaoman-rust-shell.exe`；`C:/Users/Administrator/AppData/Local/XiaomanSing/rust-shell.log` 末尾应有 `headless start ... runtime=...\node_modules\dsh-xiaoman-cover\runtime` + `headless ready`。
3. 在 DSH 里叫我「music_status」或直接问「唱歌插件怎么样了」：应报**真实歌库 32 首**、学歌已就绪、显卡 RX 7900 XTX（这些来自 Rust `/studio`+`/library`）。
4. 打开侧栏「小满的歌」：应看到歌库/播放正常（页面走同一份 API 代理到 Rust）。
5. 点一首歌听 / 让我「放《…》」：`music_play` → Rust `/player` → 前端轮询 `/jobs` 播放；播放器能响、暂停/继续/下一首正常。
6. QQ 点歌（`dsh-xiaoman-cover-qq` 插件）依赖主插件 capsule：发「唱 歌名」应正常（`svc.learn/jobs/songFile/songs` 都走新 capsule）。
7. 若任何一步不对：告诉我日志/现象；**回滚** = 把 `_backup-dsh-plugin-0.4.3-20261223/package.json` 与 `pnpm-lock.yaml` 拷回 `C:/Users/Administrator/.dsh/profiles/desktop/`，跑 `node .../pnpm.cjs install --dir C:/Users/Administrator/.dsh/profiles/desktop`（或 `pnpm add file:F:/Xiaoman/xiaoman-pitch-engine/plugin/_packages/dsh-xiaoman-cover-0.4.3.tgz --dir ...`），再重启 DSH → 回到旧 0.4.3 完整 TS 插件。

## 四、没验到的（不编）
- 真实 DSH 进程重启后加载薄插件这一下：还没发生（重启归哥哥）；离线 mock 两种宿主形态都覆盖了，但 DSH 真实插件的 `connection`/`webServer` 具体走哪条、是否还有别的注入服务，要重启后才知道。
- `music_pitch_edit` / `music_pitch_undo` 的真实 resing 重唱链路（等 `/jobs` 里 resing done）：逻辑已写、`/edit-save` 异步语义已适配，但没在回归库真跑一次整首重唱（怕占 GPU/时间；可用《Rust自测30秒》试）。
- 完整学一首新歌（下载→分离→换声→混音）没在本轮重跑；回归库上只跑了「已学过 → 不重学 → 通知」。
- Linux：未编、未测（本轮只 Windows）。
- DSH 网页 client（`lib/client.js`）在真实 DSH 0.3.x 宿主里的渲染没单独验（走现成 ui2 + 同源代理，重启后看）。
- 没打 NSIS、没动正式 0.4.x 发布包、没发布 npm。

## 五、关键文件 / 命令
- Rust：`rust-shell/src/main.rs`（run_headless）、`shell_http.rs`（is_headless / /api/quit / handle_learn session）。
- 薄插件：`plugin/dsh-sing-xiaoman/src/backend.ts`、`src/index.ts`、`src/agent.ts`、`src/core/api.ts`、`build.mjs`、`package.json`、`runtime/`、`tests/thin-e2e.mjs`；旧宿主端在 `src/legacy-full/`。
- 构建：`cargo build --release`（PATH 带 cargo bin 与 nodejs）→ 复制 `target/release/xiaoman-rust-shell.exe` 到 `plugin/dsh-sing-xiaoman/runtime/`；插件 `node build.mjs`；打包 `node ".../npm/bin/npm-cli.js" pack --pack-destination .../plugin/_packages`。
- 测试：`env -u XIAOMAN_SING_HOME -u DSH_SING_HOME -u XIAOMAN_SING_APP_DIR -u XIAOMAN_RUST_EXE -u XIAOMAN_HOME DSH_HOME=F:/Xiaoman/xiaoman-regression-home node tests/thin-e2e.mjs`
- 日志：`%LOCALAPPDATA%\XiaomanSing\rust-shell.log`。

## 六、22:10 追加：重链路实测（薄插件 → Rust 核心 → Python/GPU）+ 两个真 bug 修复 → dev.3

脚本 `tests/thin-heavy-e2e.mjs`（回归 home，DSH_HOME=F:/Xiaoman/xiaoman-regression-home；会真占 GPU）：

**结果**
- **`music_pitch_edit` 修音重唱**：对回归库《Rust自测30秒》1.0–3.0 s 做 `snap` → Rust `/edit-save` 后台重唱（约 86.6 s）→ 返回「改好了，整首重新唱完（86 秒）…」→ `edit.json` ops 0→1 → `/jobs` 里 `kind=resing` 状态 done。
- **`music_pitch_undo` 撤销重唱**：修完竞态后重测（当前可修音歌是《薄插件自测短歌B》，3010 帧）→ `music_pitch_edit` 62.5 s 成功（ops 0→1）；紧接着 `music_pitch_undo` 用时 89.3 s 成功「撤销了 1 步，重新唱完（88 秒）。还剩 0 步改动」→ ops 回 0；`/api/quit` 退出干净。**10 passed / 0 failed**（HEAVY_SKIP_LEARN=1 的编辑+撤销段）。
- **完整学一首新歌（`music_learn`）**：把 30 秒 flac 拷成新路径 `rust-selftest-30s-b.flac`、新歌名「薄插件自测短歌B」→ 入队返回「开始学…」→ 实测进度：0 s 取 B 站（本地文件路径走本地）/12 s 分离 5%/36 s 找主唱 53%/59 s 去混响 53%/79 s 听准每个音 56%/116 s 换成她的声音 80%/160 s 找节拍 90%/162 s 混音 91% → **164.8 s 学完**；薄层轮询 `/jobs` 收到 followup「[唱歌插件] 《薄插件自测短歌B》学会了（用时 2:44）…」；新歌进回归库 `local-rust-selftest-30s-b`（30.09 s）。→ 学歌整链路 + 通知 **通过**（12 项里除当时 undo 外全过）。
  - 注意：学完新歌后，按存储策略旧歌自动瘦身：《Rust自测30秒》`edit/` 里 raw.npy/plan.npy 被删，只剩 dry.flac/inst.mp3 → 不再可修音。所以重链路测试改为动态挑当前带完整分轨的那首；这不是 bug。

**发现并修掉的两个真 bug（都是薄层联调暴露的，旧版没显式测过连续修音）**
1. `/edit-save` 的响应 `jobId` 是**歌曲 id**，不是 `resing::<歌曲id>`；而旧的已学完 resing job（历史 done 记录）的 id 恰好是歌曲 id → 我的 `savePitch` 第一次轮询命中旧 done 记录，0.4 s 假返回「重唱完（51 秒）」。修：只认 `kind==='resing' && (songId===id || id==='resing::'+id)`，并按 `startedAt` 取最新那条；完成后才返回。
2. 第一次重唱后立刻 `music_pitch_undo` 报 `URLError: <urlopen error [WinError 10061] 目标计算机积极拒绝>`：Rust `handle_edit_save` 后台线程先 `resing_done` 再 `stop_bridge` → 薄层看到 done 立即发下一次 `/edit-save` 并拉起桥，前一次的 `stop_bridge` 刚好把桥停掉（连续两次重唱竞态）。修（`shell_http.rs`）：**先 `stop_bridge` 再 `resing_done` / `resing_failed`**，保证任务状态翻成 done 时桥已清理完；修后 undo 89 s 通过。
3. 顺手：`learner_state::push_command` 允许 `edited` 动作；薄层 `savePitch` 重唱完成后 `POST /player {action:'edited', song:id}`（同旧 TS save 的 pushCommand edited），让 DSH 播放器刷新新音频。

**版本与安装**
- package.json → `0.4.4-dev.3`；`_packages/dsh-xiaoman-cover-0.4.4-dev.3.tgz`（含重排后的 exe + 修好的 lib/agent.js）。
- 本机 DSH profile 已 `pnpm add` 到 **0.4.4-dev.3**（2.7 s；dependencies: dev.1→dev.3）。17890 仍空闲、无 xiaoman-rust 进程、DSH 仍是 pid 2740（未重启）→ 等哥哥重启后真机验证。
- 复跑 `tests/thin-e2e.mjs`（dev.3）：**36 passed / 0 failed**。
- 另：用 DSH 自带的 `DeepSeek Harness.exe` 以 Node 方式（`ELECTRON_RUN_AS_NODE=1`，Node **24.22.3**，与 DSH 宿主同版本）复跑 dev.3 的 `thin-e2e.mjs` → **36 passed / 0 failed**。

## 七、22:05 真实 DSH 热加载验证（没有重启 DSH，pid 仍是 2740）

- **触发**：改 `C:/Users/Administrator/.dsh/profiles/desktop/package.json` 的 `dsh.profile.bundles` 顺序（把 `dsh-xiaoman-cover` 从第 35 位移到末尾）→ DSH 监听到 profile 变化，自动重载插件（记忆里的「改 bundles 数组才会触发热加载」机制）。
- **结果**：
  - 薄插件从 DSH profile 的安装目录加载：`rust-shell.log` 新增 `headless start exe=C:\Users\Administrator\.dsh\profiles\desktop\node_modules\dsh-xiaoman-cover\runtime\xiaoman-rust-shell.exe runtime=...\dsh-xiaoman-cover\runtime` + `headless ready on 127.0.0.1:17890`。
  - `netstat`：127.0.0.1:17890 LISTENING，pid **14988** = `xiaoman-rust-shell.exe`；`/api/alive` ok；`/api/dsh-xiaoman-cover/status` → `dataDir = F:\Users\Administrator\.dsh\dsh-xiaoman-cover`（真实 home）。
  - DSH 进程仍是 pid 2740，3932/3933/3941/3942 在监听；会话没断。
- **真实 DSH 里的工具实测**（这次是 DSH 自己的 music_* 工具调用，经薄 agent → Rust HTTP）：
  - `music_status`：学歌准备好了，可以学；显卡 AMD Radeon RX 7900 XTX，24 GB；她的声音 model_1200.pt、小满（DDSP-SVC 6.3 · 3000 步）（在用）；配方 自定义；歌库 34 首；最近学的《伴你月落星沉》学会了；《爱就爱》学会了；《爱就爱》学会了。
  - `music_search("晴天")`：她会唱 1 首（《晴天》 周杰伦，歌库 id `final-晴天`）；B 站上找到 8 个（带猜的歌名）。
  - `music_pitch("爱就爱")`：读到真实 `local-张靓颖-爱就爱-d8857df0` 的 36 句音高总览（原调、A#3–E5 可唱音域、G#3–A#5 实唱、平均沙 10%、出音域 38 个、自动修正 11.3 秒…）。
  - `music_play("晴天")` → “在放《晴天》。”；Rust `/jobs?after=0` 的 commands 里出现 `1:play:final-晴天`；随后 `music_control pause`、`music_control stop` 都返回“好的。”。
  - **没验到的**：前端 engine 是否真的把这条 play 消费并出声/打开播放页——后端看不到 engine 的播放状态；请哥哥看一眼侧栏「小满的歌」和刚才是否听到《晴天》（若没响，刷新一下 DSH 页面加载新 client.js 再试）。
- **热加载的两点注意**：
  - 重载后 `dsh.profile.bundles` 里 `dsh-xiaoman-cover` 排在最后（顺序变了，功能无影响）；想恢复原顺序可以改回去（会再触发一次热重载）。
  - 热加载时我顺带重载了其它插件（整包重载）；QQ 点歌插件 `dsh-xiaoman-cover-qq` 的 `sing()` 是懒解析 `ctx.get('dsh-xiaoman-cover')`，主插件在它之后加载也没问题；胶囊接口的兼容性已离线 e2e 验证。真实 QQ 群点歌没发消息实测。
- 备份补充：`plugin/_backup-dsh-plugin-0.4.3-20261223/package.json.after-dev3-prereload`（热加载前 dev.3 版本的 package.json）。
- 因此 **哥哥不用重启 DSH 了**：DSH 已热加载薄插件并拉起 Rust 核心，工具实测通过。

## 八、22:12 修哥哥截图的两个问题 → 0.4.4-dev.4

### 1) 更新提示误弹（「有新版本 v0.4.0 / 现在是 v。」）
- **根因**：Rust `version.rs pkg_version()` 从 `<runtime>/plugin/package.json` 读本地版本；薄插件的 `runtime/` 只带了 `plugin/assets`、没带 `plugin/package.json` → `local=""`。`update = latest > ""` 恒 true → DSH 页面弹「有新版本」（latest 还可能是镜像的旧值 0.4.0），本地版本空白显示成「现在是 v。」。
- **修**：
  - `plugin/dsh-sing-xiaoman/build.mjs`：每次构建把 `{name, version}` 写入 `runtime/plugin/package.json`（打进包里；dev.4 共 1619 文件）。构建后 `/api/dsh-xiaoman-cover/update` → `local:"0.4.4-dev.4", latest:"0.4.3", update:false, notes:[]`（force=1 同样 false）。
  - `ui2/updates.ts`：`local` 为空时兜底用构建注入的 `__SING_VERSION__`（桌面 vite 构建没这个常量，用 typeof 保护）；`local` 或 `latest` 缺一个就把 `update` 置 false；`Pages.tsx` 弹窗文案 local 空时显示「版本号没读到」而不是「v。」。桌面端也同步重新构建（新 `index-DfLF1317.js` 673,821 B）。
- 桌面端用的是 `bundle-runtime/plugin/package.json`（version 0.4.3），local 正常本来就不弹；这次同步把兜底也给它了。

### 2) 学歌进度历史任务仍显示工作流（没和桌面端同步）
- **根因**：DSH 插件的 `src/ui2` 是从 `xiaoman-pitch-engine/app/.../web/src/ui2` 同步的，但那份镜像停在 10:35 的旧版；**真正最新的桌面 UI 源在 `F:/Xiaoman/xiaoman-sing/app/xiaoman-sing-app/web/src/ui2`**（12-22 14:04–15:22：Learn.tsx 已改成只有 `running`/`queued` 任务显示 MiniWorkflow，已完成/失败历史不显示；resing 任务不显示取消/右键菜单、完成显示「重唱完成」；Edit 新 resing 语义等）。桌面端 15:22 的 `index-DtA4-Vj2.js` 已经包含该逻辑，只有 DSH 的 client.js 还是旧的。
- **修**：
  - 用 `xiaoman-sing/.../web/src/ui2` 覆盖 `xiaoman-pitch-engine/app/xiaoman-sing-app/web/src/ui2` 镜像 + `plugin/dsh-sing-xiaoman/src/ui2`；`core/{api,engine,jobKeys}.ts` 同步（3 个文件 md5 一致）；`src/learner.ts` 的 `Job` 类型补 `kind?/songId?`（桌面新版字段，tsc 通过）。
  - 重建 DSH client.js → `lib/client.js` 560,302 B（含 `state==="running"||j.state==="queued"` 工作流守卫 7 处、resing 文案、`__SING_VERSION__` 兜底、`0.4.4-dev.4`）。
  - 桌面 vite 重新构建：`.../ui/app/assets/index-DfLF1317.js` 673,821 B；同步到 `rust-shell/bundle-runtime/ui/app`、桌面安装目录 `%LOCALAPPDATA%/小满的歌 RustShell 实验/bundle-runtime/ui/app`、插件 `runtime/ui/app`（都是 index-DfLF1317.js）。
  - 同步后的行为（= 桌面端现在）：**只有正在学/排队中的任务显示只读工作流；已完成/失败的历史条目只剩 封面+标题+状态+听听，不再显示工作流图**；任务完成后工作流自动消失。
- 安装：`npm pack` dev.4（11,800,812 B）→ `pnpm add` 时遇到 `EPERM`（正在运行的 `xiaoman-rust-shell.exe` 锁住 `node_modules/dsh-xiaoman-cover`，pnpm 先把目录清到只剩 runtime/exe）→ 手动把 dev.4 tarball 解压内容原地覆盖安装目录（exe 同一二进制，跳过被锁的 exe，其余 1618 文件写入），目录恢复完整（package.json 0.4.4-dev.4、lib/client.js=新、runtime/plugin/package.json 在、runtime/ui 新）。profile dependencies 已是 dev.4。
  - **教训**：DSH 运行中要升级插件包时先停核心（POST /api/quit 或停 DSH）再 pnpm add；或者在运行中只能原地覆盖非 exe 文件。
- 已再次改 bundles 顺序触发热重载（cover 移到 index 0）；music_status 工具照常；/update local=0.4.4-dev.4 update:false。**哥哥需要刷新一下 DSH 页面（Ctrl+R）加载新 client.js** 才能看到界面更新。
- 没验到：我无法看 DSH 页面渲染；已确认安装目录 client.js 含新逻辑 & DSH 热重载后工具可用。若刷新后更新提示仍弹，可能浏览器缓存了旧 client.js（强制刷新 Ctrl+Shift+R）或 DSH 需重开面板。

## 九、22:18 按哥哥要求：最近学会的那一首保留工作流 → 0.4.4-dev.5（两端同步）

- 需求：学歌进度里「最近学会的那一首」也保留工作流节点图（完成后仍能看到各步状态/耗时），更早的历史都消除工作流。
- 改动正本：`F:/Xiaoman/xiaoman-sing/app/xiaoman-sing-app/web/src/ui2/Learn.tsx`（真正桌面源；改完镜像到 `xiaoman-pitch-engine/app/.../ui2` + `plugin/dsh-sing-xiaoman/src/ui2`）：
  - 新增 `latestLearnedJobId` = `s.jobs` 里最后一个 `state === 'done' && kind !== 'resing'` 的任务 id（= 最近一首真正「学会了」的学歌任务；重唱 resing 完成不算学会，不参与保留）。
  - `showWorkflow(j) = j.state === 'running' || j.state === 'queued' || (j.state === 'done' && j.kind !== 'resing' && j.id === latestLearnedJobId)`；MiniWorkflow 和失败提示行都用它。
  - 效果：正在学/排队中的任务照旧实时显示工作流；最近学会的那一首（done）继续显示它的完整工作流状态；更早的学歌历史以及所有重唱任务都不显示工作流（只留封面+标题+状态+听听）。
- 构建与同步：
  - 桌面 vite 重建：`ui/app/assets/index-tBB7GgnW.js` 673,977 B；同步到 `rust-shell/bundle-runtime/ui/app`、桌面安装目录 `bundle-runtime/ui/app`、插件 `runtime/ui/app`；安装目录里旧的 index-DfLF1317.js 已删（index.html 只引新文件）。
  - DSH 插件 `build.mjs` 重建：`lib/client.js` 560,472 B（含 showWorkflow 判定与 0.4.4-dev.5）；`package.json` → `0.4.4-dev.5`；`runtime/plugin/package.json` 自动写为 0.4.4-dev.5。
  - 打包 `plugin/_packages/dsh-xiaoman-cover-0.4.4-dev.5.tgz` 11,800,928 B（1619 文件）。
- 安装（避开上次 EPERM 的 `pnpm add`）：解压 dev.5 原地覆盖 `node_modules/dsh-xiaoman-cover`（exe 同二进制被运行中进程锁住 → 跳过，其余 1618 文件写入；旧 ui js 删掉），并把 profile `package.json` dependencies 里 `dsh-xiaoman-cover` 改指 dev.5 tgz（原子写触发 DSH 热重载）。热重载后：3932/17890 都在、Rust 核心 pid 14988 复用；`/update` → local 0.4.4-dev.5、update:false；`music_status` 正常。
- **哥哥需刷新 DSH 页面（Ctrl+R / Ctrl+Shift+R）** 后看学歌进度：最近学会的那一首应有工作流，其他历史没有。
- 没验到：我看不到 GUI 渲染，只能确认两端构建产物都含该逻辑（桌面 bundle：`kind!=="resing"&&w.id===Ke`；插件 client.js 有同条件）。若哥哥想调整判定（例如「最近一次重唱也保留」或「最近学歌+最近重唱各保留一个」），再改。

## 十、22:22 桌面安装包（Batch 32）
- 新增 NSIS 包：`rust-shell/target/release/bundle/nsis/小满的歌 RustShell 实验_0.1.0_x64-setup.exe` **6,231,992 B（5.94 MiB）**，覆盖旧 Batch 31 包（6,227,771 B）。包含：今晚的 Rust exe（`--headless`、`/api/quit`、`handle_learn` 透传 session、`push_command` 允许 edited、resing 停桥/标 done 顺序修正）+ 新 UI（`bundle-runtime/ui/app/assets/index-tBB7GgnW.js`，最近学会保留工作流 + 更新兜底）。
- 三端同步：DSH 薄插件 ✓（0.4.4-dev.5 已装已热重载）；Windows Rust 桌面 ✓（源码+新包）；Linux ✗（未编译/未适配/未测）；正式 0.4.x 发布线 ✗（未回移、未发版）。

## 十一、22:30 改名打包（XiaomanSing 0.4.4，英文默认安装目录）
- 哥哥反馈：安装包别叫「实验」、默认目录别用中文。改 `tauri.conf.json`: productName→`XiaomanSing`, version→`0.4.4`; main.rs autostart app_name→`XiaomanSing`; `bundle-runtime/plugin/package.json` version→`0.4.4`。重打 NSIS → `target/release/bundle/nsis/XiaomanSing_0.4.4_x64-setup.exe` 6,232,277 B（22:30）。默认目录 `%LOCALAPPDATA%\XiaomanSing`。旧实验包（22:22，6,231,992 B）作废但文件留着。

## 十二、22:36 修「退出 DSH 后桌面版还是复用旧服务」→ 看门狗 + 日志目录迁移（dev.6 / 重打 0.4.4 包）

**哥哥反馈**：全新安装 XiaomanSing 0.4.4、启动前已退出 DSH，窗口还是显示 34 首（真实库）并疑似"接了旧目录"。
**查实**：
- 窗口显示 34 首是**共用数据目录**（`C:\Users\Administrator\.dsh\dsh-xiaoman-cover`，真实歌库/设置/模型）——设计如此，不是接旧程序。
- 真问题：DSH 薄插件之前拉起的 headless（pid 14988，路径 `…\.dsh\profiles\desktop\node_modules\dsh-xiaoman-cover\runtime\xiaoman-rust-shell.exe --headless`）是 detached 的、**没有父进程看门狗**，DSH 退出后还一直活着占着 17890；新桌面版（pid 10464，`C:\Users\Administrator\AppData\Local\XiaomanSing\xiaoman-rust-shell.exe`）启动时探到 17890 已有服务 → `service_alive_on` 为真 → 只建窗口、**复用了那个残留 headless 进程**，没自己起服务。
- 另：新安装目录 `%LOCALAPPDATA%\XiaomanSing` 里混着旧文件（close-pref.txt、restore.log、webview2/、rust-shell.log）——旧版把日志/关闭偏好写在 `%LOCALAPPDATA%\XiaomanSing`，与这次的产品目录同名，被当成安装目录残留。

**修（Batch 33）**：
1. `rust-shell/src/main.rs` run_headless：读 `XIAOMAN_HEADLESS_PARENT_PID`，线程每 2s 查 `svc_bridge::pid_alive(parent)`；父进程没了 → 写日志 `headless: parent pid N gone -> exit` → exit(0)。实测（dummy 父进程 4s 后退出）：headless ready → 父退出后 0.3s 退出、日志有因。
2. 薄插件 `src/backend.ts` spawn 时传 `XIAOMAN_HEADLESS_PARENT_PID: String(process.pid)`。dev.6 已装进 DSH profile，热重载后拉起的新 headless pid 15980（带看门狗；旧 14988 已停）。
3. 桌面 Tauri 主进程加服务守护线程（`main()` 里、`app.run` 前）：每 3s 查 `service_alive_on(PORT)`，若 17890 没了就 `shell_http::start(app_dir())` 自己接管（解决"启动时复用别人服务、对方退出后桌面断了"，也保证冷启动时自己起）。
4. 日志与 close-pref 目录迁到 `%LOCALAPPDATA%\XiaomanSingData`（log() 与 close_pref_file()），不再写进安装目录。
5. 版本：DSH 插件 `0.4.4-dev.6`（`_packages/dsh-xiaoman-cover-0.4.4-dev.6.tgz` 11,817,063 B）；`tests/thin-e2e.mjs` 36/36 复跑通过；已原地覆盖装进 DSH profile（1618 非 exe 文件 + 停核心后替换 exe 成功，md5 一致），profile 依赖指 dev.6，热重载后 17890 由新 headless 15980 服务。
6. 桌面 NSIS 重打：`target/release/bundle/nsis/XiaomanSing_0.4.4_x64-setup.exe` **6,237,714 B（5.95 MiB，22:36）**（同产品名/版本覆盖旧 22:30 包；含看门狗/服务守护/新日志目录 + 新 UI index-tBB7GgnW.js）。

**哥哥接下来**：关掉当前桌面版窗口（旧 exe pid 10464）→ 重新运行 `XiaomanSing_0.4.4_x64-setup.exe`（同版本会进维护页，选 Uninstall 或 Add/Reinstall components 覆盖都行；想彻底干净可卸载后手动删 `%LOCALAPPDATA%\XiaomanSing` 再装）→ 退出 DSH（DSH 的 headless 现在会在 ~2s 内自己退，17890 空出）→ 启动桌面版 → 它自己起服务。核对：`%LOCALAPPDATA%\XiaomanSingData\rust-shell.log` 里有桌面模式 `service ready = true…http_ok = true`（不是 headless ready）；`Get-CimInstance Win32_Process` 里 `xiaoman-rust-shell.exe` 只有一个且路径是 `…\XiaomanSing\xiaoman-rust-shell.exe`（无 --headless）；窗口仍显示 34 首（共用真实歌库）。

## 十三、22:43 修「桌面版自动放《暗恋》、点停止还响」→ 播放命令单次领取 + 跨源停止广播（Batch 34 / 插件 dev.7 / 桌面 0.4.4 22:43 包）

**哥哥反馈**：桌面版启动后自动开始放《暗恋》；点小浮条停止还有声音；进插件页点停止还在后台放歌。
**现场**：当时 17890 上是 DSH 的 headless（14988，dev.5 无看门狗；后被 dev.6 替换为 15980 → dev.7 的 16992）；桌面 10464（22:30 旧 exe，无 watchdog）启动时复用了 DSH 的 headless。当时命令队列在 14988 内存里、进程已被停，未持久化，**没法复原是哪条命令触发的《暗恋》**。但代码里找到的机制与现象完全吻合：
- **两处播放器同用一份命令队列**：桌面版窗口（源 `http://127.0.0.1:17890`）和 DSH 页面/小浮条（源 `http://127.0.0.1:<dsh端口>`）各有一个 engine/audio，且 **BroadcastChannel 跨不过 origin**。
- `/jobs?after=N` 的 commands 是「谁问都回」的队列：同一条 play 两边都执行 → 两路同时出声；某个页面被挂起/游标落后时，恢复后把没消费的旧 play 又执行一遍 → 看起来就是"自动开始播放某首歌"。
- 用户点小浮条/插件页「停止」只调本地 `engine.stop()`（只 pause 当前 origin 的 audio + 同源 BroadcastChannel），不会通知另一个 origin 的播放器 → 桌面窗口那个源还在响。
- `runCommand('play')` 是异步 `refresh().then(playSong)`：若 stop 紧挨着先到，会先停、然后迟到的 playSong 又放起来；`load()` 缓冲中若遇 stop，加载完仍会 `audio.play()`。
**修（Batch 34）**：
1. Rust（learner_state.rs/learner_svc.rs/shell_http.rs）：`push_command` 记录 `origin`（引擎广播命令带窗口实例 id）；`/jobs` 新增 `claim=1&origin=<id>`：`play` 命令只发给第一个来取它的实例（领过的不再给第二个窗口/页面重放）；`origin` 相同的命令不回流给自己（自己广播的 stop 不会自己收）；`/jobs` 返回 `boot`（服务进程启动毫秒时间戳）。
2. `core/engine.ts` + `core/api.ts`（桌面 web 源与 plugin/src/core 同步）：
   - pollJobs 带 `claim:true, origin:tabId`；`boot` 变了（服务重启）→ 重置 `lastCommand=-1 / seenDone / jobsLoaded`（按首次加载处理，只记录不重放旧命令/旧完成事件）。
   - `announceStop()`：本地 `playSong`（含点歌/自动学会/本地起播）、`pause`、`stop`、`closeBar` 时（且不是远端命令触发）POST `/player {action:'stop', origin:tabId}` → 另一个 origin 的播放器在下一次轮询（出声/学歌活动时轮询间隔 1.5s；闲时 8s）收到 stop 并停。
   - `runCommand('play')` 加 `cmdSeq` 代际：后续命令（stop/pause/next…）到来作废还没落地的 play；`stop()/closeBar()` `loadSeq++` 作废还在缓冲的 load。`runCommand` 执行远端命令时 `remoteCmd=true`，不会把 stop 再广播回去。
3. 协议手测（dev.7 服务）：`POST /player {action:'stop', origin:'probeA'}` → `GET /jobs?after=0&claim=1&origin=probeA` 不含该 stop；`origin=probeB` 含（能停到 B）。`POST /player {action:'play', song:'__probe_no_such_song__'}` → probeA 领到、probeB 再取拿不到（单次领取）。`boot` 字段在。
4. 版本/包：DSH 插件 `0.4.4-dev.7`（`_packages/dsh-xiaoman-cover-0.4.4-dev.7.tgz` 11,822,080 B）；`tests/thin-e2e.mjs` 36/36；已原地覆盖装进 DSH profile（非 exe 1618 文件 + 停旧 headless 后替换 exe；新 headless pid 16992 带父进程看门狗），profile dep→dev.7，热重载后 music_status 正常、`/update` local 0.4.4-dev.7 update:false。
   桌面 vite 重建 `index-l3KlLI3i.js`（642.29 kB；含 claim/origin 逻辑）→ 同步 rust-shell/bundle-runtime/ui/app、旧实验安装目录 ui、插件 runtime/ui/app。
   桌面 NSIS 重打：`target/release/bundle/nsis/XiaomanSing_0.4.4_x64-setup.exe` **6,241,437 B（5.95 MiB，22:43）**（同产品名/版本覆盖 22:36 包；含新 exe + 新 UI）。
**哥哥接下来**：重装 22:43 的 `XiaomanSing_0.4.4_x64-setup.exe`（同版本维护页选 Add/Reinstall components 覆盖或卸载再装）；DSH 页面刷新（Ctrl+R）加载新 client.js；测两端同时开时在任一处点停止/暂停 1.5s 内另一边也停、不会自动重放旧歌。未验到：声音/GUI 实际表现（我只能从协议测试与代码确认）。

## 十四、22:50 桌面快捷方式（NSIS 默认不建桌面图标）

- 哥哥反馈「装完没有创建桌面图标」。查：Tauri NSIS 默认只建开始菜单快捷方式，不建桌面图标。
- 修：`rust-shell/installer-hooks.nsh` 的 `NSIS_HOOK_POSTINSTALL` 里加 `CreateShortCut "$DESKTOP\XiaomanSing.lnk" "$INSTDIR\xiaoman-rust-shell.exe" "" "$INSTDIR\xiaoman-rust-shell.exe" 0`（ASCII 名，避免 ANSI hook 文件编码问题；图标用 exe 自带的）；新增 `NSIS_HOOK_PREUNINSTALL` 卸载时 `Delete "$DESKTOP\XiaomanSing.lnk"`。
- 重打 NSIS：`XiaomanSing_0.4.4_x64-setup.exe` **6,239,031 B（22:50）**（同产品名/版本覆盖 22:43 的 6,241,437 B；exe 22:49 编译，含全部修复）。
- 已静默安装（`/S`，Start-Process -Wait，退出 0；当时桌面版未运行，只有 DSH headless 16992 跑着，不受影响）：安装目录 exe 22:49、uninstall.exe 22:50；**桌面快捷方式已生成** `C:\Users\Administrator\Desktop\XiaomanSing.lnk`（2152 B，22:50，目标 `…\AppData\Local\XiaomanSing\xiaoman-rust-shell.exe`，图标同 exe）。开始菜单快捷方式由 Tauri 默认负责。
- 图标/快捷方式名目前是英文 `XiaomanSing.lnk`（与产品名/目录一致）；若哥哥想要中文「小满的歌」或自定义图标文件，再做。

## 十五、22:58 去硬编码 home.txt + 默认数据目录 `%USERPROFILE%\.dsh` + 干净新用户环境验证（Batch 35 / 插件 dev.8 / 桌面 0.4.4 22:58 包 6,240,468 B）

- 哥哥：「`C:\Users\Administrator\.dsh` 肯定要修；只是做干净新用户安装测试，要一个干净的环境检测」。
- **事实澄清**：窗口显示 34 首是共用数据目录 `~/.dsh/dsh-xiaoman-cover`（DSH 插件与桌面版共用，设计如此）；`rust-shell/bundle-runtime/home.txt` 里写死了 `C:\Users\Administrator\.dsh`（本机 Batch2 调试留下的），发给别人会指到不存在的目录。
- **修**：
  - 删除 `rust-shell/bundle-runtime/home.txt`（备份 `plugin/_backup-dsh-plugin-0.4.3-20261223/home.txt.hardcoded.bak`）；`installer-hooks.nsh` POSTINSTALL 加 `Delete "$INSTDIR\bundle-runtime\home.txt"`（覆盖安装时清掉旧包里的硬编码文件）。
  - `shell_http.rs pick_home`：顺序 = `XIAOMAN_HOME` 环境变量 → `<runtime>/home.txt`（若旧版有）→ **`%USERPROFILE%\.dsh`（默认；不再要求 dsh-xiaoman-cover 存在才用，也不再落到安装目录里的 runtime/data）** → `runtime/data`（无 USERPROFILE 极端情况）。于是：全新用户会自动在 `%USERPROFILE%\.dsh\dsh-xiaoman-cover` 新建空库；老用户/本机继续沿用已有真实库；DSH 插件仍通过 `XIAOMAN_HOME` 指到同一处。
  - 重打 NSIS：`target/release/bundle/nsis/XiaomanSing_0.4.4_x64-setup.exe` **6,240,468 B（22:58）**，已 `/S` 静默安装到本机：安装目录 exe 22:58、`bundle-runtime` 下已无 home.txt，桌面快捷方式 `XiaomanSing.lnk` 22:58 仍在。
- **干净新用户环境实测**（用安装的新 exe `--headless`，`XIAOMAN_HOME=F:\Xiaoman\tmp\xiaoman-fresh-user-home` 空目录 + `XIAOMAN_SING_APP_DIR=<安装目录>\bundle-runtime`，不动真实库）：
  - `status.dataDir` = `F:\Xiaoman\tmp\xiaoman-fresh-user-home\dsh-xiaoman-cover`（新目录）。
  - `/library` → **0 首**；`/studio` → `ready:false`，`needs`：[学歌环境（Python+PyTorch 约5GB）、Mel-RoFormer 去混响(anvuew)、BS-RoFormer 人声分离(kimmel bleedless)、Mel-RoFormer 拆主唱(becruily)、默认音色小满(约1GB)]；`voices: []`、`voice: null`、`tourSeen: false`、`preparing: false`、recipe recommended。
  - `/settings` → 默认（voice null / songsDir 空 / libraries [] / pitchEngine rmvpe / recipe recommended / tourSeen false）。
  - `/jobs` → 0 个任务，missing 提示「学歌还没准备好…在学歌设置点一键准备就行」。
- **给哥哥的新用户桌面测试入口**：`F:\Xiaoman\tmp\xiaoman-fresh-user-home\start-fresh-user-test.cmd`（内容：`set XIAOMAN_HOME=F:\Xiaoman\tmp\xiaoman-fresh-user-home` → `start "" "C:\Users\Administrator\AppData\Local\XiaomanSing\xiaoman-rust-shell.exe"`）。用前先完全退出 DSH（让 17890 空出来）；打开后应见 0 首/引导文案/缺环境与模型；点一键准备会下载环境与模型到 `F:\Xiaoman\tmp\xiaoman-fresh-user-home\dsh-xiaoman-cover`，不动真实 34 首库。正常双击桌面图标仍用真实 `~/.dsh` 库（34 首）。
- **顺带查实上次残留 headless 的原因**：DSH 热重载只在 profile `dsh.bundles` 顺序变化时触发；之前几次只改 `dependencies`（pnpm add / 改路径）+ 原地覆盖文件 → DSH 内存里还是旧插件模块（无父进程 env），新起的 headless（16992）没带 `XIAOMAN_HEADLESS_PARENT_PID` → 旧 DSH 后端退出后它没看门狗、一直占 17890。这次安装 dev.8 时同时改了 bundles 顺序触发重载，旧 16992 停掉后新 headless（pid 2004，ppid=164）由 reload 后的 dev.8 模块拉起（带 env）；之后 DSH 退出 headless 会 2s 内自退。插件 dev.8：`_packages/dsh-xiaoman-cover-0.4.4-dev.8.tgz` 11,821,699 B，已装 profile（lib/client.js 新 chunk 含 env 变量）。

## 十六、23:18 学歌配置「准备步骤/推荐卡」与默认 KIM 配方不一致 → 动态步骤 + 步骤内直接下模型（Batch 36 / 插件 dev.9 / 桌面 0.4.4 23:18 包 6,236,122 B）

**哥哥反馈（全新用户一键准备截图）**：推荐卡还写「Logic 六轨分离 + 拆主唱 + 去混响 + 听词；全新安装约 13.0 GB」，步骤里「装分离模型（推荐配方约 4.2 GB）」0 秒 done（detail「分离代码放好（快速/轻量配方只下载小模型，不装六轨那 1.8 GB）」）、「装听词组件（推荐配方装，约 3.6 GB）」却 skipped「当前配方不用听词组件」，最后底部才冒出「下载 BS-RoFormer 人声分离（kimmel bleedless）697/913 MB」。默认推荐不是早换成 KIM 了吗？
**查实**：
- `catalog.json` 的 `recommended`（12-13 起）= **KIM 分离 `sep-kimmel-bleedless`（913 MB）+ `kara-becruily` 拆主唱（1.72 GB）+ `derev-anvuew` 去混响（913 MB）**，`use.lyrics=whisper-large-v3`（货架备选不自动下），不用 Qwen 听词组件、不是 Logic 六轨。
- 但 Rust 版一键准备（Batch 8k 按旧 TS `setup.ts` 翻的）仍是旧 15 步：`SETUP_STEPS` 里 sep/asr 的名称与大小是 Logic 六轨时代写死的；`prepare_plan` 只对 `use.separate=="logic-roformer"` 才 `sep=true/asr=true`；推荐(KIM) 时 `install_sep` 只放代码就标 done、asr 被 mark_skip；真正的 KIM/becruily/anvuew 模型走 `run_prepare` 末尾 `plan.model_ids` 的 shelf_download「补齐」→ 前端把 `downloading` 模型追加在步骤列表底部（「下载 …」）→ 看起来就是"装分离模型 0 秒完成、后面再补模型"。
- 前端 `Studio.tsx` 的 `PRESET_META.recommended.desc` 和「推荐链路」工艺说明还是「Logic 六轨分离…」旧文案（`App.tsx` 引导里已写 KIM）。
**修（Batch 36）**：
- `setup_base.rs`：SETUP_STEPS 拆成 `BASE_STEPS`(gpu/uv/python/venv/torch/deps/code) + 动态模型步骤 + `TAIL_STEPS`(svc/bridge/pretrain/opentune/voice/check)，`build_steps(model_steps)` 拼装；`initial_steps()` = 16 步默认（sep/kara/derev 通用名）。
- `studio.rs`：`PreparePlan` 加 `sep_model/kara_model/derev_model`（推荐→sep-kimmel-bleedless / kara-becruily / derev-anvuew；fast→sep-deux 无 kara/derev；light→sep-deux + kara-frazer + derev-anvuew；logic-roformer 仍走六轨 install_sep；uvr6 仍另行处理）；`model_label(runtime,id)` 取名字+字节；`studio_body` 用 `setup_run::steps_for` 动态 steps，并把正在步骤里下载的模型进度写进该步骤 `detail`（`xxx MB / xxx MB`）+ 顶层 `inlineDownloads: [id]`。
- `setup_run.rs`：`steps_for_plan` 生成带真实模型名/大小的步骤（如「装分离模型（BS-RoFormer 人声分离（kimmel bleedless），约 913 MB）」「装拆主唱模型（Mel-RoFormer 拆主唱（becruily），约 1.7 GB）」「装去混响模型（Mel-RoFormer 去混响（anvuew），约 913 MB）」）；`download_model_step` 在 sep/kara/derev 步骤里同步 shelf_download（已装则「已经有了」，否则下载并标 done「<模型名> 已装好」），期间置 `ACTIVE_DL` 供 /studio 写进度；删除旧 asr 步骤（推荐配方不需要 Qwen 听词）；末尾 `model_ids` 补齐循环保留作兜底（现在基本都已在步骤里下完，会 skip）。`start_prepare`/`prepare_blocking`/`steps_for` 都按当前配方初始化步骤表；`InstallOpts` 加 `sep_model/kara_model/derev_model`。
- 前端 `Studio.tsx`（xiaoman-sing web 正本 → 镜像 ROOT/app 与 plugin/src/ui2）：推荐卡 desc →「KIM 分离（kimmel bleedless）+ becruily 拆主唱 + anvuew 去混响；全新安装约 13.0 GB」；推荐链路说明 →「KIM 分离（kimmel bleedless）→ becruily 拆主唱 → anvuew 去混响 → 修音高 → 定调 → 换声 → 对歌词。」；路径提示「六轨/听词装这里」→「模型装这里」；显存紧张提示「六轨分离」→「分离/拆主唱/去混响」；`downloading` 排除 `inlineDownloads` 里的模型（进度已在对应步骤行，不再底部重复「下载 xxx」）。
- 测试：cargo test **92 passed, 0 failed**（更新了 setup_base/setup_run 旧断言：16 步、无 asr、mark_skip 用 kara；给动全局 RUN 的测试加 TEST_LOCK 串行）。
**部署/验证**：
- 插件 `0.4.4-dev.9`（`_packages/dsh-xiaoman-cover-0.4.4-dev.9.tgz` 11,819,548 B）；装进 DSH profile（替换 1618 非 exe 文件 + 停核心后替换 exe，md5 一致）+ 改 bundles 顺序（cover→index 2）触发真正热重载；新 headless pid 6960（ppid=4372，带父进程 env）。`/update` → local 0.4.4-dev.9 update:false。
- 实测 `/studio`（真实库，recommended）steps 已动态：`…7 基础步… | 装分离模型（BS-RoFormer 人声分离（kimmel bleedless），约 913 MB） | 装拆主唱模型（Mel-RoFormer 拆主唱（becruily），约 1.7 GB） | 装去混响模型（Mel-RoFormer 去混响（anvuew），约 913 MB） | 装换声引擎… | 自检`（16 步，无「装听词组件」）；顶层有 `inlineDownloads: []`。旧 asr 文案不再出现。
- 桌面 vite：`ui/app/assets/index-asMvgote.js` 642.39 kB（含新文案 + inlineDownloads 过滤）；同步 `rust-shell/bundle-runtime/ui/app` 与插件 `runtime/ui/app`（都是单文件新 bundle）。
- NSIS 重打：`target/release/bundle/nsis/XiaomanSing_0.4.4_x64-setup.exe` **6,236,122 B（5.95 MiB，23:18）**；已 `/S` 静默安装（当时桌面进程未运行，只有 DSH headless 6960）：安装目录 exe 23:18、uninstall 23:18、`bundle-runtime/ui/app/assets` 只留 `index-asMvgote.js`（旧的 index-l3KlLI3i.js 已清）；桌面快捷方式仍在。
- 新用户环境：旧测试目录 `F:\Xiaoman\tmp\xiaoman-fresh-user-home` 已 ready=true（needs 0，12.85GB，setup-prepare.log「一键准备完成」）；为复测新步骤，另建空目录 `F:\Xiaoman\tmp\xiaoman-fresh-user-home-2` + `start-fresh-user-test.cmd`（XIAOMAN_HOME 指它）。
- 备注：23:15:23 原 fresh 桌面进程（16800）退出（不知是哥哥关的还是异常，日志无错误），随后 DSH 的 headless（16392→6960）以真实库占用 17890；哥哥要复测干净新用户流程需先退 DSH，再跑 fresh-2 launcher。

## 十七、23:30 干净新用户（fresh-2）用新版重跑一键准备：验证通过

- 环境：桌面版 pid 4540 自己起服务（http_ok=true），dataDir=`F:\Xiaoman\tmp\xiaoman-fresh-user-home-2\dsh-xiaoman-cover`（全新）；23:24:10 点一键准备 → **23:30:06 完成**（约 5 分 56 秒）。
- 结果：`ready=true`、`needs=[]`、`prepareError=null`、`setup-prepare.log` 最后一行 `1797953404938 一键准备完成`；16/16 步全 done；目录 17,111.3 MB（含 uv 缓存/引擎/模型/底模/音色）。
- 关键三步（这次在各自步骤里直接下载，进度写进该步 detail、inlineDownloads 防底部重复行；全程仅一个 running 模型）：
  - 装分离模型（BS-RoFormer 人声分离（kimmel bleedless），约 913 MB）：23:25:21 开始（2 MB/913）→ 762/913 → **done 37 s**「BS-RoFormer 人声分离（kimmel bleedless） 已装好」；inline=['sep-kimmel-bleedless']。
  - 装拆主唱模型（Mel-RoFormer 拆主唱（becruily），约 1.7 GB）：23:25:55 开始（0/1719 MB）→ 1714/1719 → **done 59 s**；inline=['kara-becruily']。
  - 装去混响模型（Mel-RoFormer 去混响（anvuew），约 913 MB）：23:26:56 开始（11/913）→ 913/913 → **done 33 s**；inline=['derev-anvuew']。
- 其它步骤耗时：显卡 2 s、uv 3 s、Python 4 s、venv 0 s、PyTorch 34 s（2.10.0+rocm7.13.0 国内镜像）、依赖 29 s、引擎 0 s、换声引擎 79 s、换声桥 1 s、底模 37 s、OpenTune 6 s、默认音色 20 s、自检 14 s（能用显卡 RX 7900 XTX）。无「装听词组件」步骤、无底部重复「下载 xxx」行。
- 结论：哥哥指出的「步骤/推荐卡与默认 KIM 配方不一致」在干净新用户流程里已实测修正；新用户从 0 到 ready 全程 5 分 56 秒。

## 十八、23:35 fresh-2 学歌《暗恋》失败：MSST 推理代码缺失（Batch 36 回归）→ Batch 37 修复

- 现象：哥哥在 fresh-2（新用户）学《暗恋》（job id `local-张靓颖---暗恋`，23:32:10 起）失败：`load` done 0.338s → `separate` failed：`run_msst: cannot locate inference.py (tried config_path/parent, MSST_HOME, script dir): C:\Users\Administrator\AppData\Local\XiaomanSing\bundle-runtime\plugin\assets`；后续节点 waiting。`/jobs` 里 state=failed、reason=`stage separate 失败: run_msst: cannot locate inference.py ...`。
- 根因（Batch 36 回归）：新用户「装分离模型（KIM）」改为货架 `shelf_download` 只下权重，跳过了旧 `install_sep` 里把 `assets/msst` 的推理代码+configs 复制到 `<home>/msst` 的步骤 → fresh-2 的 `msst` 只有 `pretrain`（3 个 ckpt+config）；没有 `inference.py / utils / models / configs`。旧流程（旧 fresh-home 与真实库）有这份代码所以没暴露。plan.rs 对推荐配方期望：config/ckpt 在 `msst/pretrain`，kara/derev 的 config 在 `msst/configs`（文件名对得上：kimmel_unwa_ft2_bleedless.ckpt 913,101,368 B、mel_band_roformer_karaoke_becruily.ckpt 1,719,139,254 B、dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt 913,107,578 B，config_kimmel_unwa_ft.yaml、config_karaoke_becruily.yaml、dereverb_mel_band_roformer_anvuew.yaml）。
- 修（Batch 37）：`setup_run.rs` run_install 的 sep 步骤（sep_model=Some 分支）先调用 `setup_svc::install_sep(home, &assets_msst, false, o.dir, o.msst_home)` 把代码+缺失 configs 复制到 `<home>/msst`（返回 Failed/Skipped 则步骤失败），再 `download_model_step` 走货架下权重。cargo test 92 passed。
- 部署：插件 `0.4.4-dev.10`（`_packages/dsh-xiaoman-cover-0.4.4-dev.10.tgz` 11,827,512 B）；已整体覆盖装进 DSH profile（1619 文件；当时 DSH 无 headless 占 exe，17890 是桌面 fresh-2 pid 4540），profile dep→dev.10、bundles 里 cover 挪到 index 1 触发重载（未动桌面服务）。
- 桌面 NSIS 重打：`XiaomanSing_0.4.4_x64-setup.exe` **6,245,942 B（5.96 MiB，23:35）**（含 Batch 37 新 exe；未静默装——桌面 4540 在跑锁 exe，等哥哥关掉再装/或他自己覆盖安装）。
- 现场临时处置（让哥哥本轮能继续）：把安装目录 `bundle-runtime\plugin\assets\msst` 的代码+configs（inference.py、utils、models、11 个 configs）补拷进 `fresh-2\dsh-xiaoman-cover\msst`（与修好后的准备步骤等价；不动权重）。已起后台监控 `watch-jobs2.py` 等哥哥重试的新学歌 job（跟踪节点、失败 reason、结果与歌库数）。

### 23:38 补充：23:35 包已静默装；后台监控那条“爱就爱 done / 34 首”不是 fresh-2
- 23:37:59 后台监控报 NEW JOB `local-张靓颖-爱就爱-d8857df0` done、歌库 34 首 —— 实查：23:37:59 哥哥把 fresh-2 桌面进程（4540）关了，17890 改由 DSH 的 headless（pid 12120，ppid=15540，真实库）监听；监控读到的是**真实库的旧任务列表**（爱就爱 cached），不是 fresh-2 的学歌结果。
- fresh-2 的 `jobs.json`（mtime 23:32）仍只有一条 `local-张靓颖---暗恋 | failed | 暗恋`，`songs/` 下只有该失败任务目录；补拷 MSST 代码后的重试**尚未发生**（没看到新 job）。
- 已趁桌面进程关闭，`/S` 静默安装 23:35 新 NSIS 包：安装目录 exe 23:35（15,240,704 B，md5 80b1de0c0ddf37c4d68ddb75707e5573）、uninstall 23:38、UI `index-asMvgote.js`（单文件，无旧残留）、桌面快捷方式 23:38 仍在。**新修复已进安装目录**。
- 当前 17890 是 DSH headless（真实库）。哥哥复测 fresh-2 需：退出 DSH（看门狗令 headless ~2s 自退）→ 双击 `F:\Xiaoman\tmp\xiaoman-fresh-user-home-2\start-fresh-user-test.cmd` → 再学《暗恋》；测完重开 DSH 后我读 fresh-2 的 jobs.json / songs 核对（监控脚本随 DSH 退出会停）。

## 十九、23:43 fresh-2 学《暗恋》第二次失败：stage load WinError 2 → Windows PATH 大小写重复键（Batch 38 / 插件 dev.11 / 桌面 0.4.4 23:43 包 6,245,745 B）

- 现象（哥哥截图）：`学歌进度` 里「暗恋 / 没学成：stage load 失败: [WinError 2] 系统找不到指定的文件。」。fresh-2 `jobs.json`（23:39 写入）：`local-张靓颖---暗恋 failed stage load 失败: [WinError 2] 系统找不到指定的文件。`，nodes 只有 `load failed`；`songs/local-张靓颖---暗恋/` 有 `source.m4a`（10,715,524 B）、recipe.json、workflow-run.json（23:39，load failed，其余 waiting）。`engine/bin/ffmpeg.exe`（87,638,016 B）存在且手工直跑 `ffmpeg -version` rc=0；venv python 3.11.14 正常。
- **根因**：`plan.rs build_process_env`：`let mut env: HashMap<String,String> = std::env::vars().collect();` 在**桌面 GUI 进程**里 Windows 环境变量原键通常是 `Path`（不是 `PATH`）；随后 `env.insert("PATH", format!("<engine>\bin;{}", old_path))` → HashMap 里同时存在 `Path`（旧值，不含 engine\bin）和 `PATH`（新值）。`learner_run::start_prepare` 用 `Command::env_clear().envs(env)` 传环境；Rust Windows 的 `Command` 把 envs 收集成大小写不敏感的有序表时两者互相覆盖，而 HashMap 迭代顺序随机 → 子进程有时拿到带 `engine\bin` 的 PATH（第一次 23:32 load 成功），有时拿到原始 `Path`（23:39 这次）→ `stages/load.py` 里 `p.run(["ffmpeg",…])` 的 `CreateProcess` 在 PATH 里找不到 ffmpeg → Python 抛 `[WinError 2]`。回归测试/DSH headless（Node 传的 env 键多为大写 PATH）不易触发；桌面 GUI 进程会随机中招。
- **修（Batch 38）**：`build_process_env` 开头把将被覆盖的键（PATH、PYTHONUTF8、PYTHONIOENCODING、KMP_DUPLICATE_LIB_OK、HF_HUB_OFFLINE、XIAOMAN_SING_HOME、DSH_SING_*）按 `eq_ignore_ascii_case` 从 `std::env::vars()` 里全部剔除，再统一插入唯一一份；PATH 仍保证 `<dataDir>\engine\bin;` 在最前。新增测试 `process_env_has_single_path_key_with_engine_bin_first`：断言结果里只有 1 个（不区分大小写）PATH 键且前缀为 engine/bin；`cargo test` **93 passed, 0 failed, 2 ignored**。
- 部署：
  - 插件 `0.4.4-dev.11`（`_packages/dsh-xiaoman-cover-0.4.4-dev.11.tgz` 11,829,320 B）；已覆盖装进 DSH profile（1619 文件），dep→dev.11、bundles cover→index 3 触发热重载。
  - 桌面 NSIS 重打：`XiaomanSing_0.4.4_x64-setup.exe` **6,245,745 B（5.96 MiB，23:43）**；当时哥哥已关闭 fresh-2 桌面（17890 归 DSH headless pid 9188 真实库），已 `/S` 静默装：安装目录 exe **23:43、15,236,608 B、md5 e8c35bbf5c3aa95399ed25eefeb55e8a**；uninstall 23:43；UI `index-asMvgote.js`；快捷方式 23:43。
- 复测：退出 DSH → 双击 `F:\Xiaoman\tmp\xiaoman-fresh-user-home-2\start-fresh-user-test.cmd` → 学《暗恋》。fresh-2 jobs.json 目前仍只两条失败记录（23:32 separate / 23:39 load），新重试会再写。

## 二十、23:57 fresh-2《暗恋》成品是原唱 → settings.voice 为 null 导致换声桥拿不到 ckpt（Batch 39 / 插件 dev.12 / 桌面 0.4.4 23:57 包 6,246,999 B，已静默装）

**现场**：fresh-2《暗恋》学成（mix.mp3 5,862,692 B / 263.65s / workflow ok，16 节点 done），但 `song.json voiceEngine="passthrough"`、`model="model"`（原唱）。`bridge/svc-bridge.log`：6 段 convert 都是 `engine starting (loading model)` → `engine exit code=1` → `convert fail engine died during load` → 最终 passthrough。`bridge/engine.log`：`loading exp/xiaoman63/model_3000.pt` → `FileNotFoundError: 'exp/xiaoman63\config.yaml'`（与猫伟草私信里他 DSH 诊断的换声桥起不来一致）。
**根因**：fresh-2 `settings.json` 的 `voice` 是 **null**（干净安装时 `voice` 默认 null；Rust 的 voice 准备步骤 `install_default_voice` 只下了 `voices/xiaoman-dsvc/model.pth` + `voice.json` 到 `svc/exp/xiaoman-dsvc/{config.yaml,model.pth}`，没把 `settings.voice` 写成 `xiaoman-dsvc`）。`/studio` 的 voice 回退显示 `xiaoman-dsvc`、`plan.rs` 也回退默认音色，所以 recipe.json 的 `model` 路径对；但 `bridge::ensure_voice_ckpt` 原实现要求 `settings.voice` 非空 → 返回 None → `run_full` 的 `sync_ckpt` 为 None → 没给桥 `/reload` 音色 → 桥按默认 `exp/xiaoman63/model_3000.pt` 起引擎 → 没有 config.yaml/权重 → exit 1 → `svc_convert.py` passthrough → 成品原唱。真实库 `settings.voice=xiaoman-dsvc`（旧版流程持续写入），所以老用户/DSH 回归不暴露。
**修（Batch 39）**：
- `bridge.rs ensure_voice_ckpt`：`settings.voice` 为空 → 回退到 voices 里的 `xiaoman-dsvc`（没有则按 addedAt 倒序第一个）；显式非法 id（含 `/`、`\`、`..`）仍返回 None。它会建 `svc/exp/voice-import/xiaoman-dsvc/model.pth`（硬链接）并从 `svc/exp/xiaoman-dsvc/config.yaml` 借 config → 返回 safe ckpt → 学歌/重唱/编辑（learner_svc run_full/rerun、shell_http ensure_bridge_for_edit）都调用同一函数并 `sync_svc_model` 给桥 `/reload`。
- `setup_run.rs` voice 步骤：`install_default_voice` 成功后调用 `persist_default_voice_setting(home)`：若 settings.json 的 voice 为空/null → 写 `"voice":"xiaoman-dsvc"`（只改这个字段，原子替换）。以后干净新装直接有 voice。
- 测试：更新 `voice_ckpt_links_existing_model_and_borrows_config`（空 voice 现回退默认音色）；新增 `voice_ckpt_falls_back_to_installed_default_when_settings_voice_is_null`（模拟新用户：settings.voice null + voices/xiaoman-dsvc + svc/exp/xiaoman-dsvc/config.yaml → 得到 voice-import ckpt 且 config 借到；无音色时仍 None）。`cargo test` **94 passed, 0 failed, 2 ignored**。
**部署**：插件 `0.4.4-dev.12`（`_packages/dsh-xiaoman-cover-0.4.4-dev.12.tgz` 11,841,171 B）已装 profile（1618 文件复制 + 停旧 headless 后 exe 重试成功）并改 bundles 顺序触发重载；桌面 NSIS 重打 `XiaomanSing_0.4.4_x64-setup.exe` **6,246,999 B（5.96 MiB，23:57）**；当时桌面版已关（17890 是 DSH headless），已 `/S` 静默装：安装目录 `xiaoman-rust-shell.exe` **23:57、15,265,280 B、md5 fdf546bbf10ebeaeda6a5c5890d59471**；uninstall/快捷方式 23:57；UI 仍 index-asMvgote.js。
**哥哥复测**：退出 DSH → 双击 fresh-2 launcher；新 exe 启动后，fresh-2 的旧《暗恋》是 passthrough 版，需要重唱/重学（学歌进度里对《暗恋》右键重唱或重学；现 ensure_bridge_for_edit 也会 fallback + /reload 音色）→ 应听到小满的声音（voiceEngine 不再是 passthrough）。
**附：封面不是 bug**：`GET /cover?id=…暗恋` 返回 200、16,739 B JPEG（按需从在线取并缓存），fresh-2 的 songs 目录没有 cover.online.jpg 只是缓存不在那里；UI 封面正常。**仍存的真缺口**：歌词为空（fresh-2 lyrics 0 行，`lyricsFrom found:false RuntimeError: 听不出人声里的词`）：新用户一键准备没装 whisper-large-v3（3.09GB 货架模型；fresh 的 pathDefaults.whisperCli=…/asr/whisper-cli.exe、ggml-large-v3.bin 都不存在）也没装 Qwen3 ASR 三件套；推荐配方 `use.lyrics=whisper-large-v3` 但 prepare 刻意跳过 whisper（studio_needs/prepare_plan 都 filter whisper-large-v3），真实库有 ASR 三件套所以老歌有词。待定：把听词模型/组件纳入推荐配方一键准备，或调整推荐配方 lyrics（待哥哥定方向）。

## 二十一、00:04 澄清体积 & 推荐配方漏装听词组件 → Batch 40 恢复 Qwen3 ASR（插件 dev.13 / 桌面 0.4.4 00:04 包 6,250,826 B，已静默装）

**哥哥问**：Qwen3 ASR 3.6GB 不是一直默认一键准备都带着吗？为什么这次一键准备 17G（原来最大 16G、全功能），反而少了听词？
**体积真相**：
- “17.1GB”是监控脚本按路径累加文件大小、把**硬链接重复计算**了：`msst/pretrain/mel_band_roformer_karaoke_becruily.ckpt`(1.72GB) 与 `models/uvr6/MDX_Net_Models/…` 同一 inode（nlink=2）；`derevervb…anvuew…ckpt`(0.91GB) 同理；`voices/xiaoman-dsvc/model.pth`(1.04GB) 与 `svc/exp/xiaoman-dsvc/model.pth` 同一 inode；另外 du 子目录也各算一遍。
- `du -sk` 实测真实占用：fresh-2 = **13.48 GB**（含刚学《暗恋》songs/work 1.21 GB；准备完成时约 12.3 GB），fresh-1 = **12.25 GB**（未学歌）。所以并没有变大，反而少了听词组件那 3.7GB（真实库 `asr/` = 3.70GB：audiocpp_cli.exe + qwen3-asr-1.7b + aligner）。
**为什么没听词**：
- 12-13 推荐链路换成 KIM（`catalog.json` recommended.use：separate=sep-kimmel-bleedless、karaoke=kara-becruily、dereverb=derev-anvuew、lyrics=whisper-large-v3）；Rust `prepare_plan` 里 `asr: six_stem`（只对 `separate==logic-roformer` 才 true）、`studio_needs` 里 ASR 缺项只在 logic-roformer 分支加，Rust/TS prepare 都把 Qwen3 ASR 三件套绑在旧六轨配方上；而 `whisper-large-v3`(3.09GB) 又被 `studio_needs`/`prepare_plan` 显式排除（"whisper 备选不自动下"）。→ 推荐配方既不装 Qwen ASR 也不下 whisper，新用户歌词为空（`lyricsFrom RuntimeError: 听不出人声里的词`；fresh 的 `asr/` 目录都不存在）。真实库有 ASR 三件套，所以老歌有词。
**修（Batch 40）**：
- `studio.rs studio_needs`：推荐（recipe_name=="推荐"）也要求听词组件：`asr_route != qwen` 时 push `{kind:"asr", name:"听词组件（Qwen3 ASR + 对齐，约 3.6 GB）", bytes:3.6e9}`（六轨分支保留，uvr6 不要求）；`prepare_plan`：`asr: six_stem || recommended`。`check_message` 走同一 needs → 缺 ASR 时 ready=false。
- `setup_run.rs`：`steps_for_plan` 在去混响步骤后加 `("asr","装听词组件（Qwen3 ASR + 对齐，约 3.6 GB）")`（推荐配方准备表变 17 步）；`run_install` 在 `o.asr==true` 时重新调用 `setup_svc::install_asr(home, o.dir, o.asr_configured)`（下载 audiocpp_cli + qwen3-asr + aligner 到 `<home>/asr/`，走既有校验）。
- 测试：`cargo test` **94 passed, 0 failed, 2 ignored**（顺手修了 `prepare_blocking_without_catalog…` 测试未加 TEST_LOCK 导致的偶发 running() 断言失败）。
**部署/验证**：
- 插件 `0.4.4-dev.13`（`_packages/dsh-xiaoman-cover-0.4.4-dev.13.tgz` 11,831,717 B）已装 profile（停旧 headless 后替换 exe 成功）+ bundles 顺序（cover→index 5）重载。
- 桌面 NSIS：`XiaomanSing_0.4.4_x64-setup.exe` **6,250,826 B（00:04）**；已 `/S` 静默装：exe **00:04、15,240,192 B、md5 e5401ebc29ffab0e240cbcd13f87fe7d**；uninstall 00:04。
- 新 exe `--headless` + `XIAOMAN_HOME=fresh-2` 实测：`ready:false`、`needs:[('asr','听词组件（Qwen3 ASR + 对齐，约 3.6 GB）')]`；步骤 17 步，含「装听词组件（Qwen3 ASR + 对齐，约 3.6 GB）」在去混响之后、换声引擎之前；pathDefaults.asrCli=`…\asr\audiocpp_cli.exe`；随后 quit。
**哥哥复测**：退 DSH → 双击 fresh-2 launcher（00:04 新 exe）→ 学歌页/设置应显示「还差 1 项：听词组件（约 3.6 GB）」，点一键准备补上（其它已就绪会很快，只下 ASR 三件套 ~3.7GB）→ 完成后 ready=true、目录 ~16GB（12.3+3.7）→ 对《暗恋》重唱/重学：这次应有小满声音（Batch 39）+ 歌词（ASR 对词/后台补词）。

## 二十二、00:19 fresh-2 重学《暗恋》验证通过：小满声音（dsvc）+ 47 行歌词

- 前置：哥哥补装了听词组件（asr/ 三件套在，ready:true、needs:[]），settings.voice=xiaoman-dsvc；`/studio` bridgeCkpt=`…\svc\exp\voice-import\xiaoman-dsvc\model.pth`、bridgeVoice=xiaoman-dsvc。
- 重学《暗恋》：00:10:34 起 → 00:18:59 done（约 8 分 25 秒）；节点：load 0.4s、separate 65.2s、karaoke 65.5s、dereverb 55.9s、pitch 61.5s、**convert 222.5s**、denoise 0.6s、deess 0.2s、analyze 3.5s、mix 22.5s、lyrics 0.0s（后台补词）。`svc-bridge.log` 本轮 6 段 convert 全部 `convert ok`（warm=true，每段 20–42s；日志里累计的 5 条 `convert fail`/engine.log 的 `exp/xiaoman63` traceback 是上一轮 passthrough 时留下的旧记录，本轮没有新增）。
- `song.json`：**voiceEngine="dsvc"**（不再 passthrough）、durationSec 263.65、mix.mp3 5,826,572 B（时间 00:18）、quality voiceDb -4.6 / singingSec 199 / pitchCover 1.0；目录有 cover.online.jpg 54,047 B（00:06，UI 请求封面后缓存）。
- **歌词**：学完时 `lyricsFrom: {'found': False, 'reason': '歌词留到学完再补（不挡播放）'}`（后台 `--lyrics-only` 在跑，pythonw 进程 14592/6884）；约 10–20 秒后 song.json 更新：**lyrics 47 行，`found:True, id:003yaOvA2sMEih, name:暗恋, artist:张靓颖, source:'qq', hit:0.851, words:0.935`**，前几行「音乐制作营销：奔跑怪物 / 我曾经有本藏起的日记 …」→ 歌词补词成功（Qwen ASR 对词 + QQ 歌词匹配）。library 1 首《暗恋》。
- 结论：Batch 39（voice ckpt 回退+持久化）与 Batch 40（推荐配方恢复 Qwen3 ASR 听词）在干净新用户环境实测生效：重学后是小满声音、有 47 行歌词、有封面。

## 二十三、00:27 混音：伴奏略压人声 → 默认伴奏比例 0.9→0.8，《暗恋》已按 0.8 重混（Batch 41 / 插件 dev.14 / 桌面 0.4.4 00:27 包 6,251,163 B，待装）

- 哥哥听感：重学的《暗恋》「很完美，只有一点点小问题：伴奏声稍微有点压人声」。
- 混音公式（`sing/prepare.py mix_song` + `stages/mix.py`）：人声 `loudnorm=I=-16:TP=-2:LRA=11`，伴奏 `volume=accompanimentMix`，和声 `volume=harmonyMix`（默认 0.4，仅当 work/back.wav 存在且>0.02），`amix normalize=0 → alimiter 0.891`。`accompanimentMix` 默认原 0.9（可调 0–1.5，步进 0.05；「更多→调整/高级」里有「伴奏比例」滑块 & 工作流 mix 节点参数）。
- 改动（Batch 41）：默认伴奏比例 **0.9 → 0.8**（约 −1 dB；20·log10(0.8/0.9)≈−1.02dB 相对原混音）。位置：Rust `studio.rs` default_settings/normalize_settings/studio_body 三处、`plan.rs` s_acc fallback；Python `prepare.py mix_song(accomp=0.8)`、`stages/mix.py cfg.get(...,0.8)`；`steps.json` mix 节点 accompanimentMix default 0.8 + desc 更新；TS legacy `studio.ts` 默认 0.8；UI `Advanced.tsx` 回退 `?? 0.8`（xiaoman-sing web 正本 → ROOT/app、plugin/src/ui2 镜像）；plugin assets + plugin runtime assets + bundle-runtime assets 三份同步。
- 现有测试歌《暗恋》立即重混（fresh-2，旧桌面 00:04 exe 仍在跑但 recipe 已是 0.8）：备份 `settings.json.bak-mix09`、`recipe.json.bak-mix09`；把 fresh-2 settings.accompanimentMix 与歌曲 recipe.accompanimentMix 都改 0.8；`POST /rerun {id:"local-张靓颖---暗恋", step:"mix"}` → 00:24:59 排队 → **00:25:36 重跑完成**（label 重跑完成，rerun.step=mix，denoise 0.7s/deess 0.2s 重跑、mix 用 0.8）；`mix.mp3` 5,837,276 B（00:25:36，旧 5,826,572 B）；song.json 00:25:36 更新，voiceEngine 仍 `dsvc`、lyrics 仍 47 行（found true）。
- 构建：`cargo test` 94 passed；vite 新 UI `index-Qd5iMwwc.js`（642.39 kB）同步 bundle-runtime & plugin runtime；插件 `0.4.4-dev.14`（`_packages/dsh-xiaoman-cover-0.4.4-dev.14.tgz` 11,831,781 B）已装 profile（1619 文件）+ bundles 顺序 cover→index 6 热重载（未动桌面 fresh-2 的 17890）；NSIS 重打 `XiaomanSing_0.4.4_x64-setup.exe` **6,251,163 B（00:27）**。
- **待装**：桌面 fresh-2 进程 16668 在跑（哥哥在听歌），安装目录 exe 仍是 00:04 锁着 → 00:27 包未静默装；等哥哥关掉桌面版后静默装（或他自己覆盖装），新装/重唱即默认 0.8。已有《暗恋》已重混可直接听；想再调可在「调整/高级 → 伴奏比例」微调（如 0.75）。
