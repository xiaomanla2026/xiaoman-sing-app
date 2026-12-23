# Phase 3 · Batch 8（3.3）报告：去掉 node.exe / shell.mjs / update-verify.mjs / plugin/lib（2026-12-22 07:0x）

一句话：Rust 壳不再携带、不再启动任何 Node 运行时——`node.exe`（100,097,864 B）、`shell.mjs`（43,612 B）、`update-verify.mjs`（2,477 B）、`plugin/lib`（2,669,581 B）、旧 Node 换声桥 `plugin/bridge/server.mjs`（25,133 B）从打包副本移除（备份在 `rust-shell/_removed-node-runtime-b8/`）；代理回退、`NODE_READY`、`STUDIO_NODE_DIRTY`、`spawn_service`、`Sidecar` 全部删除；NSIS 加 `installer-hooks.nsh`（POSTINSTALL 清旧版 Node 残留，覆盖升级实测有效）。结果：**安装包 32,982,425 B → 6,201,079 B（5.91 MiB，-81.2%）**；安装目录 **130,406,051 B → 26,136,339 B（-80.0%，821 个文件）**；冷启动到首页可交互中位 **780 ms**（M3 安装版 1303 ms，-40.1%）；空闲 Working Set **433.82 MB**（M3 安装版 489.04 MB，-55.22 MB / -11.3%；其中 node.exe(shell.mjs) 组 63.44 MB 消失）；`cargo test` **91 passed / 0 failed / 2 ignored**、0 警告；去 Node 后 `verify_b8` 18/18、`verify_m1` 5/5。

## 一、代码改了什么
### 1. `src/main.rs`（636 行）
- 删除 `const NODE_PORT: u16 = 17891`、`struct Sidecar(Mutex<Option<Child>>)`、`fn spawn_service()`（原先 `node.exe shell.mjs --no-window` + `XIAOMAN_SING_PORT=17891`）、`.manage(Sidecar(...))`、退出时 kill sidecar 的 `RunEvent::Exit` 分支；`use std::process::{Child, Command, Stdio}`、`RunEvent`、`Mutex`、`Instant` 等未用 import 清理。
- `app_dir()`：不再用 `node.exe && shell.mjs` 定位，改为 `cand/plugin/assets` 是目录且 `cand/ui` 是目录 → 返回该目录（安装后即 `…/小满的歌 RustShell 实验/bundle-runtime`；`XIAOMAN_SING_APP_DIR` 仍优先）。
- `setup()`：`shell_http::start(app_dir())`（去 node_port 参数）；不再探 17891、不再等 20 秒 Node 就绪；`let ready = http_ok || service_alive_on(PORT);` 只用于日志；WebView 仍指向 `http://127.0.0.1:17890/ui/app/`。
- `app.run(|_app_handle, _event| {})`：不再持有子进程。

### 2. `src/shell_http.rs`（2,460 行）
- 删除 `NODE_READY` / `set_node_ready` / `STUDIO_NODE_DIRTY`、`Ctx.node_port`、`start(runtime_dir, node_port)` 的 node 参数、整个 `proxy()`（约 90 行流式反代）、`studio_direct()`、写路由置脏块、`use std::sync::atomic::AtomicBool`。
- `/api/alive`：恒 200 `{"ok":true,"service":"xiaoman-sing","alive":true}`（Rust 进程在处理请求即活着）。
- GET `studio` / `settings`：无条件 `handle_studio_get(stream, ctx, is_settings, head_only)` 直答；`studio_body/settings_body` 为 None（如 catalog.json 缺失）→ 500 `{"ok":false,"error":"插件模型清单（catalog.json）读不到，状态生成不了"}`。
- 未匹配路由（包括旧桌面壳的 `/api/version`、`/api/version/install`）：404 JSON `{"ok":false,"error":"not found"}`（不再有 Node 可代理）。
- 文件头注释更新为「全部路由由 Rust 直答，不再有 Node 宿主/反代」。

### 3. 换声桥相关（旧 Node 桥 `server.mjs` 不随包分发后的判定）
- `setup_svc.rs install_bridge`：前置检查由 `plugin/bridge/server.mjs` 是否存在改为 `ddsp63_server.py` 或 `f0_server.py` 存在；复制清单去掉 `server.mjs`（保留 ddsp63_server.py / f0_server.py / dsvc_server.py / README.md 及 svc 脚本、pitch 复制）；单测更新为断言 `plugin/bridge/server.mjs` 即使存在也不再被复制/覆盖（home 里旧的 `// old version` 原样保留）。
- `bridge.rs ensure_bridge`：已装判定 `ddsp63_server.py` / `f0_server.py` / `server.mjs` 任一存在（旧 home 残留 server.mjs 的仍算已装；新 home 装了 Python 引擎脚本即算已装）。
- `studio.rs voice_state`：`own_bridge = bridge/port 存在 || bridge/server.mjs 存在 || bridge/ddsp63_server.py 存在`。
- 桥本体仍是同一个 exe 的 `--svc-bridge`（Batch 6c 已切），Python 引擎脚本（ddsp63_server.py / f0_server.py / dsvc_server.py 等）保留。

### 4. 打包
- `tauri.conf.json`：`bundle.windows.nsis.installerHooks = "installer-hooks.nsh"`。
- 新增 `rust-shell/installer-hooks.nsh`（纯 ASCII，NSIS `NSIS_HOOK_POSTINSTALL`）：覆盖安装完成后删除 `$INSTDIR\bundle-runtime\node.exe`、`shell.mjs`、`update-verify.mjs`、`plugin\lib`（RMDir /r）、`plugin\bridge\server.mjs`、`plugin\bridge\svc-bridge.log`、`plugin\bridge\__pycache__`、`plugin\bridge\work`（干净安装时这些路径不存在，Delete/RMDir 直接跳过）。
- `rust-shell/bundle-runtime/` 移除（移动到 `rust-shell/_removed-node-runtime-b8/`，保留相对路径，可整体移回）：`node.exe`（100,097,864 B）、`shell.mjs`（43,612 B）、`update-verify.mjs`（2,477 B）、`plugin/lib/`（2,669,581 B：index.js/agent.js/client.js/chunks/maps）、`plugin/bridge/server.mjs`（25,133 B）；另移走打包副本里运行时产生的垃圾 `plugin/bridge/__pycache__`、`svc-bridge.log`（214 B）、`work/`（空）。剩余 `bundle-runtime` 10,994,953 B：`home.txt`、`ui/`（887,061 B）、`plugin/`（assets、bridge 的 Python 脚本与 README、engine、README.md、package.json——`version.rs` 仍读 `plugin/package.json` 的版本号，保留）。

## 二、实测（最终包，2026-12-22 07:0x 前后）
### 1. 体积与文件
| 指标 | 10g（去 Node 前） | Batch 8（去 Node 后） | 变化 |
|---|---|---|---|
| NSIS 安装包 | 32,982,425 B（31.45 MiB） | **6,201,079 B（5.91 MiB）** | -26,781,346 B（-81.2%） |
| xiaoman-rust-shell.exe | 15,065,600 B | **15,052,288 B** | -13,312 B |
| 安装目录合计 | 130,406,051 B | **26,136,339 B（24.93 MiB）** | -104,269,712 B（-80.0%） |
| 安装目录文件数 | （未计） | **821** | — |
| bundle-runtime | ≈112 MB（含 node.exe） | **10,994,953 B** | — |

- 干净安装（先卸载并删空旧实验版目录，再 `setup.exe /S`）：目录只有 `xiaoman-rust-shell.exe`、`uninstall.exe`（89,098 B）、`bundle-runtime/{home.txt, plugin, ui}`；全目录 `find` 无 `node.exe`、无 `*.mjs`、无 `lib`。
- **覆盖升级（模拟旧残留）**：往干净新版目录的 bundle-runtime 里放回 `node.exe`、`shell.mjs`、`update-verify.mjs`、`plugin/lib/`、`plugin/bridge/server.mjs`、`__pycache__`、`svc-bridge.log`、`work/`（bundle-runtime 113,909,069 B）→ 再跑新安装包 `/S` → 全部被 POSTINSTALL 钩子清掉，bundle-runtime 回到 10,994,953 B，`plugin/` 只剩 `README.md assets bridge engine package.json`（4.2 KB 的 `__pycache__` 等也没了）。
- **卸载**：新版 `uninstall.exe /S` 后安装目录被整个删除（干净）；重装后 821 个文件、26,136,339 B。

### 2. 冷启动 / 空闲内存（`m3/measure_m3.py`，与 M3 同口径；安装版 exe；`XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home`；3 次冷启动、每次空闲 60 秒、UIA 轮询 40 ms 等首页特征按钮「学首新歌」）
原始数据：`rust-shell/m3/results/b8-20261222-063432.json`
- 冷启动到首页可交互：**860 / 628 / 780 ms → 中位 780 ms**；`/api/alive` 200：594 / 593 / 594 ms → 中位 594 ms；窗口可见同 alive。
  - 对照 M3 安装版（`installed23-20261222-005611.json`，带 Node）：home 1318 / 1295 / 1303 → 中位 **1303 ms**；alive 中位 578 ms。→ home **-40.1%**，alive 基本相同（+16 ms，同量级）。
  - 对照 2.1 打包报告口径（`installed-20261222-003022.json`）：冷启动 1.269 s → 0.780 s（-38.5%）。
- 空闲 Working Set 合计（末 3 次采样）：**438.54 / 433.82 / 433.79 MB → 中位 433.82 MB**；进程组：`xiaoman-rust-shell.exe` 1 个 49.63 MB + `msedgewebview2.exe` 6 个 388.91 MB（**没有 node 组**）。
  - 对照 M3 安装版：中位 **489.04 MB**（`msedgewebview2.exe` 6 个 383.85 MB + `node.exe(shell.mjs)` 1 个 **63.44 MB** + `xiaoman-rust-shell.exe` 36.69 MB）→ **-55.22 MB（-11.3%）**；对照 2.1 报告 472.8 MB → -39.0 MB（-8.2%）。
  - 说明：两个口径的壳进程自身波动（49.63 vs 36.69 MB）与 WebView 组（388.91 vs 383.85 MB）略有起伏，省下的主要是 node 组 63.44 MB 消失。
- 空闲 CPU：1.2 / 0.99 / 1.04 % 单核 → 中位 **1.04%**（M3 安装版中位 1.07%）。

### 3. 回归 / sanity（去 Node 后，回归 home 实例）
- 新增 `F:/Xiaoman/tmp/rust-install/verify_b8.py`（只连 Rust 17890；不再有 17891 可对照）：**18 passed / 0 failed**：
  - 17890 在监听、**17891 不在监听**；
  - `/api/alive` 200 `{"alive":true,"ok":true,"service":"xiaoman-sing"}`；`GET /` 200 HTML 13,047 B；`GET /ui/app/` 200 HTML 544 B；
  - `GET /api/version` → 404 JSON `{"error":"not found","ok":false}`；未知 `/api/no-such-route` → 404 JSON；`POST /settings` 带 `text/plain` → 403（同源 content-type 防护生效）；
  - `/status` 200 dataDir=`F:\Xiaoman\xiaoman-regression-home\dsh-xiaoman-cover`；`/health` 200（71 B）；`/api/songs` 200 36 首；`library` 200 36 首；
  - `studio` 200（separatorEngine=msst、needs=0）；`settings` 200（2,084 B）；`update` 200 JSON（89 B）；`asset?name=catalog.json` 200（135,951 B）；`edit?id=local-rust-selftest-30s` 200（33,445 B）；
  - `POST /search {"q":"BV1dNU9zEEnX"}` → 200、hits 1 条、bvid=BV1dNU9zEEnX（真实 B 站，0.2–0.5 s）。
- `tests/verify_m1.ps1`（UIA：首页 → 歌库 → 学歌页 → 学歌进度 → 返回首页）：**5/5 PASS**。
- 进程：运行中 `tasklist` 只有 `xiaoman-rust-shell.exe`（1 个）+ WebView2；系统里唯一的 `node.exe` 是 `F:\Users\Administrator\.dsh\dafeiyu-qq\napcat\node.exe`（QQ，和本项目无关）；没有 `node.exe shell.mjs`。
- `cargo test`：**91 passed / 0 failed / 2 ignored**、0 警告（Batch 8 未新增测试；更新了 `install_bridge_copies_files_and_refreshes_svc_scripts` 的断言）。
- 退出：`close-pref=exit` → `closed=1`、端口 17890/17891/9881/6844/6845 全关、`close-pref` 已回 `tray`、无 `xiaoman-rust-shell` 进程；真实 home `settings.json` mtime `1797876204`、`jobs.json` mtime `1797793227` **未变**（全程 `XIAOMAN_HOME` 指向回归 home，真实 home 只读）。
- `rust-shell/src` 19,648 行（main.rs 636、shell_http.rs 2,460）。

## 三、未验 / 边界（如实）
1. **去 Node 后没有端到端重跑学歌 / 换声 / 修音 / 训练 / 补歌词 / 封面生成等长流程**：本次实测是 UIA 页面导航 5 步（首页/歌库/学歌页/学歌进度/返回）+ 18 条接口 sanity（含真实 B 站搜索 1 条、36 首库、studio/settings/update/asset/edit）+ 3 次冷启动。换声桥「新 home 由 `install_bridge` 复制 Python 引擎脚本（不再有 server.mjs）→ `ensure_bridge` 判定已装 → `--svc-bridge` 拉起换声」这条新路径没有真跑过（只在单测里验证了 install_bridge 的复制/不覆盖 server.mjs 与 ensure_bridge 的判定改动）；真实换声需在回归 home 上真学/真翻唱一首才能验证。
2. **冷启动/内存是回归 home 口径**：`XIAOMAN_HOME` 指向回归 home（36 首、msst 已就绪），不是真实歌库默认 home（真实库 32 首，量级接近但非同一环境）；与 M3/2.1 的数字对比属「同脚本同口径、不同 home」的近似对照。另外 `measure_m3.py` static 里的 `reused_installed_files` 读的是旧 C# 版安装目录 `C:\Users\Administrator\AppData\Local\Programs\XiaomanSing`（那里仍有旧 node.exe 100 MB，属正式版旧壳，与 Rust 实验版安装目录无关）——b8 结果 JSON 里那几项非零值是旧 C# 目录的，不代表 Rust 包里还有 Node。
3. **覆盖升级用「人工放回旧文件」模拟**：旧版安装包已被新包覆盖，没有拿旧包本体做旧→新升级；实测的是「新版目录里存在旧 Node 文件 → 跑新安装包 → POSTINSTALL 清干净」。旧版卸载器卸载后的残留（实测旧版 uninstall.exe /S 后目录仍剩 ~104 MB 的 bundle-runtime 旧文件）在随后装新包时也会被 POSTINSTALL 清掉。
4. **`/api/version` 等旧桌面壳专用接口现在返回 404 JSON**：打包 UI 里 `/api/version` 只做可选探测（`n.ok && content-type json && i.ok && typeof i.local === "string"`，否则忽略）；`verify_m1` 的 UIA 走通首页说明首屏无回归，但没有逐页点遍全部页面（未做全 UI 回归）。
5. **备份保留**：`rust-shell/_removed-node-runtime-b8/`（约 103 MB：node.exe、shell.mjs、update-verify.mjs、plugin/lib、plugin/bridge/server.mjs 与运行时垃圾）保留未删，可随时移回 `bundle-runtime/` 回退到带 Node 的旧行为；它不在 `bundle-runtime/**/*` 打包范围内，不进安装包。是否删除由哥哥定。
6. **未变的既有边界**：YouTube 成功路径、UVR6 真实安装/学歌、自动 prepare 真实链路等（见 Batch 10g 报告）仍如之前所述未真网真跑；Windows 之外的平台未测（hook/installer 为 NSIS）。

## 四、Phase 3 收尾对照
- 3.2 迁移：Batch 1–10g 覆盖外壳层、全部 `/api/dsh-xiaoman-cover/*` 路由、`/api/songs`、`/api/health`、`/api/sing`、`/api/events`、`/files/*`、补歌词、封面、搜索、UVR6、换声桥（`--svc-bridge`）、修音 worker、训练/两轨等；已无代理回退。
- 3.3 去 node.exe：**本报告完成**——安装包 6.20 MB、安装目录 26.14 MB / 821 文件、冷启动 0.780 s、空闲 433.82 MB、无 Node 进程。
- 计划文档 3.3 已勾选；README / AGENTS / 现状.md 同步。

## 五、真机实测补记（2026-12-22 10:13–10:22，真实 home，哥哥亲自试学《伴你月落星沉》）
> 这一节补上第三节「未验边界」第 1 条里最关键的一环：去 Node 后真实 home 上完整学完一首（不再是回归 home 的页面导航）。

- **任务**：`local-张靓颖---伴你月落星沉`（标题「伴你月落星沉」/ 张靓颖，本地无损专辑 mp3 242.85 s）→ `state=done`、`label=学会了`、progress 1.0，用时 **499.9 秒（8 分 20 秒）**（对比之前 Node 版学《G大调的悲伤》489.4 s，同量级）。
- **11 个节点全 done**：load 0.388s、separate 92.263s、karaoke 60.726s、dereverb 52.503s、pitch 132.446s、convert 127.172s、denoise 0.571s、deess 0.221s、analyze 3.613s、mix 20.748s、lyrics 0.0s（后台补词见下）；无 failed、无 reason、label 无「成品是原唱」警告。
- **无 Node 宿主**：整个任务期间只有 17890 监听（Rust 壳 pid 9940），17891 未监听、没有 `node.exe shell.mjs`。
- **Rust 换声桥新路径真跑通过**：`bridge-ensure.log` 10:13:52「桥已启动（换声引擎 ddsp63）」；进程列表出现 `xiaoman-rust-shell.exe --svc-bridge C:\Users\Administrator\.dsh\dsh-xiaoman-cover\bri…`（pid 12804）；桥端口取 `bridge/port` 文件 = **9902**（该 home 历史端口，不是 9881）；`GET /health` 返回 `bridgeVersion:4, engine:ddsp63, ckpt=…\svc\exp\voice-import\xiaoman-dsvc\model.pth`；`svc-bridge.log` 本次 **convert in 5 次 / convert ok 5 次**（输出合计 22,275,948 B ≈ 21.24 MB，无 fail/error 行），`engine.log` 对应 5 次 `POST /voiceChangeModel 200 OK`；`song.json` 的 `voiceEngine = "dsvc"`（不是 passthrough）。
- **学完自动收桥**：`svc-bridge.log` 10:21:38 stopping engine/f0 → 10:22:07 shutdown requested → 10:22:11 bridge shutdown；随后 netstat 无 9902，进程只剩 `xiaoman-rust-shell.exe` 9940。
- **后台补歌词成功**：`lyrics-spawn.log` 10:22:25 `{"step":"done","state":"done","lines":59,"found":true,"id":"003ZpJyQ163STJ","name":"伴你月落星沉","artist":"张靓颖","source":"qq","offsetSec":-0.0,"hit":0.746,"words":0.797}`、total 17.8 s → `song.json.lyrics` 59 行（11.38 s 起、末行 210.03 s；开头几行是录音师/录音棚制作名单，属 QQ 歌词原文），`lyricsFrom` 记录完整。
- **产物**：歌目录 `edit/`、`mix.mp3`（5.72 MB）、`work/`、`recipe.json`、`song.json`、`workflow-run.json`；`GET /api/dsh-xiaoman-cover/audio?id=local-张靓颖---伴你月落星沉` → 200 `audio/mpeg` 5,721,692 B；`quality={voiceDb:-4.3, voiceLevelDb:-16.6, singingSec:168.8, leadLost:0.002, pitchCover:1.0}`、`autoTune` notesTotal 461 / corrected 197 / within 264 / outOfRange 0。
- **留意**：学歌步骤不写封面缓存，歌目录里暂无 `cover.online.jpg`/`cover.gen.jpg`（封面是前端请求 `/cover?id=` 时按需在线搜并缓存；打开播放页显示正常即可，若没封面再查 `/cover` 路由）。
- 边界仍成立的部分：本次只覆盖「学歌 + 换声 + 自动补词 + 自动收桥」；修音保存、重唱、训练/两轨、`/lyrics-fill` 路由手动触发等其它长流程未在这次真机实测里逐一跑过；YouTube/UVR6 安装等仍未真网真跑。
