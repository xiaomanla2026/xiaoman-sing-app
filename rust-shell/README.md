# xiaoman-rust-shell · Rust 壳评估子项目

> **2026-12-26 23:40 最新**：Rust 壳已是正式主线——0.4.5（重打版，中文安装向导 + 新手指引分步）已发布：Windows NSIS 9,459,817 B、AppImage 98,863,608 B、deb 11,143,540 B；安装目录只剩 exe + `bundle-runtime` + webview2，**无 node.exe**。文末「2026-12-23 最终汇总」是开发期汇总；当前发布记录看 `F:/Xiaoman/projects/releases/`。

> **UI 真源（2026-12-27）**：`web/src/ui2` 是正本；插件仓 `dsh-xiaoman-cover/src/ui2` 是发布镜像。两份用 `node scripts/check-ui2-sync.mjs [--fix]` 校验/同步（两仓库各一份同内容脚本，自动找并排的仓库；`web/package.json` 的 `prebuild` 与插件 `build.mjs` 都会先跑它）。改了 UI 后 `cd web && npm run build` → 产物在 `ui/app/`（入库）→ 跑 `assemble-bundle-runtime.py` → 再打安装包。插件 npm 包的 `files` 已排除 `lib/**/*.map`（tarball 23.39→23.20 MB）。

> 2026-12-21 建。总项目：`F:/Xiaoman/xiaoman-pitch-engine/`（软件 + 插件的项目总目录）。
> 评估计划（已归档）：[_done/2026-12-21-Rust壳评估-计划.md](../docs/plans/_done/2026-12-21-Rust壳评估-计划.md) · 结论：[_done/2026-12-21-Rust壳评估-结论.md](../docs/plans/_done/2026-12-21-Rust壳评估-结论.md)
> 长期路线（**已完成并归档**）：[_done/2026-12-22-Rust化长期路线-计划.md](../docs/plans/_done/2026-12-22-Rust化长期路线-计划.md) —— Phase 1 评估 / Phase 2 原生件 / Phase 3 服务层去 Node 全部走完；Phase 4（前端热点、Python 管线重写）标为可选、不做。

## 定位

只做「把桌面壳换成 Rust（Tauri 2）」的评估与最小实验：

- **不改** UI 前端（TS/TSX 原样复用）、**不重写** Python/PyTorch 学歌管线、不动 60 条 HTTP 路由语义、不动发布流程与许可。
- 进度：**M0 基线已完成**（2026-12-21 23:56）→ **M1 最小 Tauri 2 壳已跑通**（2026-12-22 00:10，Tauri 2.13.1）→ **M3 同口径复测已完成**（2026-12-22 00:16：冷启动 1.245 s、空闲内存 477.4 MB、空闲 CPU 1.74% 单核）→ 评估收官（M4 结论：做、分阶段，`_done/2026-12-21-Rust壳评估-结论.md`）→ Phase 2.1–2.5 原生件 / 迷你播放条 / 回归 → **Phase 3 服务层去 Node 完成**（0.4.4 起全部路由 Rust 直答，node.exe 已移出）→ **0.4.4 正式发布**（2026-12-24）→ **0.4.5 发布**（2026-12-25；12-26 重打：中文安装向导 + 新手指引分步）；更新链路随 0.4.5 上线，独立代码签名按哥哥 12-26 决定不做。**构建前先跑 `python scripts/assemble-bundle-runtime.py`（或 `--check`）重组 `bundle-runtime/`（不入库）**。
- 工具链：rustc/cargo 1.101.0（stable-x86_64-pc-windows-msvc）+ 本机原有 VS Build Tools 2022 MSVC 14.44.35207 / Windows SDK 10.0.26100。

## 目录

```text
rust-shell/
├─ README.md                 本文件
├─ AGENTS.md                 本任务红线 + 要用的工具/技能清单（哪些放一边）+ 工具链状态
├─ Cargo.toml / Cargo.lock   Tauri 2 最小壳（tauri 2.13.1）
├─ build.rs                  tauri_build::build()
├─ tauri.conf.json           productName 小满的歌 / identifier com.xiaoman.sing.rustshell / icons/icon.ico
├─ .cargo/config.toml        走官方 crates.io（rsproxy 502/504 已弃用）
├─ icons/icon.ico            复制自安装版 ui/app/favicon.ico
├─ ui/index.html             占位前端资源（Tauri 的 frontendDist 必填；窗口实际加载本机 17890 的现有 UI）
├─ src/main.rs               ★ M1 最小壳：探活/拉起 node sidecar → 开 Tauri 窗口加载现有 UI → 退出清理
├─ tests/
│  ├─ verify_m1.ps1          UIA 5 步验证（首页/歌库/学歌/学歌进度/回首页；UTF-8 with BOM）
│  └─ verify_m1-result.txt   实测结果 5/5 PASS
├─ m0/
│  ├─ measure_m0.py          M0 基线采集脚本（静态 + 动态）
│  ├─ wait_home.ps1          UIA 首页特征轮询（必须 UTF-8 with BOM；-ProcName 指定窗口进程）
│  └─ results/               每次采样的原始 JSON 与摘要
├─ m3/
│  ├─ measure_m3.py          M3 复测脚本（同口径；--exe 可测安装版）
│  ├─ run.log / run-installed.log  M3 开发路径 / 安装版运行输出
│  └─ results/               m3-<时间>.json（release）/ installed-<时间>.json（安装版）
├─ bundle-runtime/           打包进安装包的运行文件（node.exe/plugin/ui/shell.mjs/update-verify.mjs/home.txt→fresh-home2；由安装版复制，833 文件 113.88 MB）
└─ docs/
   ├─ 2026-12-21-M0-基线报告.md
   ├─ 2026-12-22-M3-复测报告.md
   ├─ 2026-12-22-2.1-打包报告.md
   ├─ 2026-12-22-2.2-原生件报告.md
   ├─ 2026-12-22-2.3-迷你条报告.md
   ├─ 2026-12-22-2.4-更新与签名评估.md
   └─ 2026-12-22-2.5-回归记录.md
```

**状态（2026-12-22 01:25）**：Phase 2.1–2.3 完成（2.3 安装包 32.22 MB、冷启动中位 1.303 s、空闲内存 489.04 MB）；2.4 更新与签名评估完成（不买证书，正式版走 Tauri updater + 自生成签名密钥 + sha256）；**2.5 全功能回归第一、二批完成**（回归 home 真实歌库 32 首：首页/歌库/播放/设置/关于/退出 + 修音页《爱就爱》/常用设置/工作流画布/模型页/真实歌库下迷你条与歌词；见 `docs/2026-12-22-2.5-回归记录.md`）；剩余：完整学歌（GPU ~8–10 分钟）、训练音色页、DPI 切换/多显示器、拖动类交互 → 之后 Phase 3 服务层去 Node。 **01:25 修复**：迷你窗展开歌词时窗口变宽导致左侧露底（`resize_mini` 误用 outer 宽）→ 改用 inner 宽；修复后 初始 1179×140 / 展开歌词 1179×791 / 歌单 1179×749（宽度恒定、底边对齐）；重新打包 32,217,913 B（30.73 MiB）并覆装安装版。 **01:28 第二轮修复**：客户区偏移 (12,2) 的 Region 修正（截图确认左侧不再露底）+ release 去控制台黑窗（windows_subsystem，日志落 `%LOCALAPPDATA%\XiaomanSing\rust-shell.log`）；安装包 32,219,941 B（30.73 MiB）已覆装。 **2.5 第三批（完整学歌）通过（01:38）**：本地 flac 学《我们说好的》→ 11 节点、418,197 ms（6 分 58 秒）done；学歌进度 UI 5%→80%→学会了、库 33 首、首页「已经会唱 33 首」、播放 0:33/4:27、修音页 4:30 可开；产物全写回归 home（新歌 1.7GB），真实 home 未动；剩多显示器/DPI、训练音色页、拖拽类交互、改数据保存。下一步 Phase 3 服务层去 Node。

## M3 同口径复测（已完成 2026-12-22 00:16）

对象：`target/release/xiaoman-rust-shell.exe`（8,499,712 B = 8.50 MB／8.11 MiB；debug 12.62 MB），同机同一晚，口径与 M0 相同（3 次冷启动取中位；空闲 60 s 末 3 次采样均值；CPU 折单核 %）。原始数据 `m3/results/m3-20261222-001457.json`。

- **冷启动到首页可交互：5.84 s → 1.245 s**（三次 1281 / 1240 / 1245 ms，M0 是 5772 / 5837 / 5860 ms）→ **快 4.69 倍，−78.7%**。分解：node 进程出现 ~366 ms（M0 5126）、`/api/alive` 200 578 ms（M0 5469）、窗口可见 781 ms（M0 547）、首个 WebView2 进程 ~833 ms（M0 393）、首页按钮 1245 ms（M0 5837）。
- **空闲 60 s 常驻 Working Set 合计：549.9 → 477.4 MB（−72.5 MB，−13.2%）**（三次 477.36 / 472.06 / 477.46）。构成：WebView2 六进程 378.9 MB（占 79%，几乎没变）、node 63.4 MB（≈不变）、Rust 壳进程 35.1 MB（比 C# 窗口壳 65.8 MB 小 30.7 MB）、无 tray（M0 35 MB）。进程数 9 → 8。
- **空闲 60 s CPU：0.76% → 1.74% 单核（+0.98 个百分点，约 2.3×；整机 0.047% → 0.109%）**。三次 1.98 / 1.72 / 1.74 %。差在 WebView2 六进程（M3 0.80–1.05 s/60 s ≈ 1.33–1.74 %/core；M0 0.47 / 0.27 / 0.11 s），node 与壳进程相当。绝对值仍低；原因（Tauri/wry 的 WebView2 参数或动画节流）未深挖。
- **安装包体积：未验**——M1 未打包安装器（`bundle.active=false`），release exe 8.5 MB 不能直接和 M0 的安装包 30.8 MB 比；壳仍复用安装版目录的 node.exe（100.1 MB）/shell.mjs/ui/plugin。签名 / 自更新 / 托盘 / 单实例 / 迷你条 / 歌词窗都还没做（详见 M3 报告 §5–§6）。
- 未验证：真实歌库（32 首）下全功能回归、设置/修音/工作流画布交互、Linux。判断线对照与下一步 M4 见 `docs/2026-12-22-M3-复测报告.md`。

## Phase 2.1 打包（已完成 2026-12-22 00:32）

- 配置：`tauri.conf.json` → `bundle.active=true`、`targets=["nsis"]`、`resources=["bundle-runtime/**/*"]`、`installMode=currentUser`、`productName="小满的歌 RustShell 实验"`（不覆盖现有快捷方式）；`app_dir()` 新增：exe 同目录 / `bundle-runtime\` 有 node.exe+shell.mjs 就用它（安装版走这里），否则回退旧安装版目录。
- 产物：`target/release/bundle/nsis/小满的歌 RustShell 实验_0.1.0_x64-setup.exe` = **31,576,778 B = 31.58 MB（30.11 MiB）**；对 M0 安装包 30.80 MB **+0.78 MB（+2.52%）—— 没变小**（node.exe 100.1 MB 还在包里；壳 exe 8.5 MB 代旧 C# 31 KB + tray；NSIS 卸载器 89 KB 代 Inno 4.8 MB；不带 WebView2 DLL）。装后 **122.50 MB / 835 文件**（M0：119.59 MB / 842 文件，+2.43%）。→ 安装包变小要靠 Phase 3 去 Node。
- 安装：`/S` 静默装到 `%LOCALAPPDATA%\小满的歌 RustShell 实验`（桌面 + 开始菜单快捷方式「小满的歌 RustShell 实验.lnk」、HKCU 卸载项同名；旧版不动）。运行安装目录 exe：node 走自己的 `bundle-runtime\node.exe shell.mjs --no-window`；UIA `verify_m1.ps1` **5/5 PASS**；关窗 exit 0、node 退出、17890 释放、无残留。
- 装后冷启动/空闲复测（`m3/measure_m3.py --exe 安装目录exe --runs 3 --idle 60`，数据 `m3/results/installed-20261222-003022.json`）：首页可交互 1319 / 1245 / 1269 ms → **中位 1269 ms**（M0 5837，−78.3%，快 4.60×）；`/api/alive` 578 ms；窗口可见 766 ms；空闲 60 s Working Set 合计 472.76 / 476.47 / 472.32 MB → **中位 472.76 MB**（M0 549.86，−14.0%）；空闲 CPU 1.12 / 1.17 / 0.73 %/core → **中位 1.12%**（M0 0.76%，+0.36pp；有波动，绝对值低）。
- 未签名实验包；`home.txt` 指测试 home `F:\Xiaoman\xiaoman-fresh-home2`；未做 2.2 原生件（托盘等）/ 2.4 更新签名 / 全功能回归。详见 `docs/2026-12-22-2.1-打包报告.md`。

## Phase 2.2 原生件（已完成 2026-12-22 00:45）

- 实现（`src/main.rs` +约 200 行；`Cargo.toml`：`tauri` features `["tray-icon"]`，新增 `tauri-plugin-single-instance` 2.5.5、`tauri-plugin-autostart` 2.7.0）：
  - **托盘**内置在壳进程（Tauri tray API；不再有独立 tray.exe）：左键单击/双击唤回主窗；右键菜单：打开小满的歌 / 关闭窗口时重新询问 / 开机自启（CheckMenuItem）/ 退出（关掉服务）。
  - **关闭到托盘**：读与 C# 壳同一份 `%LOCALAPPDATA%\XiaomanSing\close-pref.txt`（现有值 `tray`）：`tray`→隐藏窗口服务继续；`exit`→直接退出；空→MessageBox「是=全部退出 / 否=最小化到托盘 / 取消」同 C# 文案，选后写入同一文件。
  - **单实例唤回**（tauri-plugin-single-instance）：再运行 exe → show/unminimize/focus 已有窗口，第二实例退出。
  - **开机自启**（tauri-plugin-autostart）：写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 值 `小满的歌 RustShell 实验` = `"<exe>" --minimized`；`--minimized` 只留托盘不弹主窗。测试开关 `--autostart-on` / `--autostart-off`。
- 验证（调试构建，详见报告）：关闭到托盘 ✓（点 X 后窗口隐藏、壳+node 仍在、17890 继续监听）；单实例唤回 ✓（第二实例 exit 0、原窗口重新可见、UIA 5/5 PASS）；close-pref=exit ✓（退出 0、node 被杀、端口释放）；空偏好弹框 ✓（出现 #32770 对话框、按钮 是/否/取消、点否后 close-pref 写 tray 并隐藏）；--minimized ✓（可见窗口 0、隐藏 1、服务在，第二实例唤回后 UIA 5/5 PASS）；自启开关 ✓（on 写 HKCU Run 带 --minimized，off 清除；测试后已关）。限制：Win11 托盘图标折叠区无法用 UIA 定位点击，托盘菜单鼠标路径未自动验证。
- 2.2 打包与装后复测：安装包 `target/release/bundle/nsis/小满的歌 RustShell 实验_0.1.0_x64-setup.exe` = **31,694,020 B = 31.69 MB（30.23 MiB）**（比 2.1 +117 KB；vs M0 30.80 MB +2.9%）；装后 **122.99 MB / 836 文件**（exe 9.01 MB）。2.2 安装版同口径三次：首页可交互 1411 / 1246 / 1256 ms → **中位 1256 ms**（vs M0 5837，−78.5%）；空闲 60 s Working Set 477.03 / 477.35 / 477.52 MB → **中位 477.35 MB**（vs M0 549.86，−13.2%；比 2.1 无托盘的 472.76 只 +4.6 MB；壳进程 35.59 MB 只比 2.1 的 35.09 多 0.5 MB，没有独立 tray 进程）；空闲 CPU 1.33 / 1.12 / 1.04 %/core → 中位 1.12%。原始数据 `m3/results/installed22-20261222-004144.json`；报告 `docs/2026-12-22-2.2-原生件报告.md`。
- 打包注意：`tauri build` 要通过 cmd 的原生 PATH（`cmd.exe /c "set PATH=C:\Users\Administrator\.cargo\bin;F:\Program Files\nodejs;%PATH% && ...\tauri.cmd build --bundles nsis"`）；直接 bash 下报 `cargo metadata ... program not found`。

## M1 最小壳（已完成 2026-12-22 00:10）

实现（`src/main.rs`，约 130 行）：

1. 启动先探 `http://127.0.0.1:17890/api/alive`（**Host 头必须带端口** `127.0.0.1:17890`，只写 `127.0.0.1` 会被 shell.mjs 的 Host 校验回 403——实测踩到）。
2. 服务没在跑 → 用安装版的 `node.exe shell.mjs --no-window` 当 sidecar（**`--no-window` 关键**：不带的话 shell.mjs 自己会再 spawn 现有 C# `xiaoman-sing.exe` 窗口和 `tray.exe`，桌面上会多出一套；实测踩到）。
3. 轮询 `/api/alive` 到 200（实测几十毫秒内）后创建 Tauri 窗口：标题「小满的歌」、1120×780 居中、最小 900×640，`WebviewUrl::External("http://127.0.0.1:17890/ui/app/")` 加载现有 UI（不复制、不改前端）。
4. 退出（`RunEvent::Exit`）只结束自己拉起的 node；若复用了外面已有的服务则不杀。

实测（2026-12-22 00:08–00:10，调试构建 `target/debug/xiaoman-rust-shell.exe`）：

- 构建：`cargo build`（tauri 2.13.1）首次下载+编译 **1m13s**；增量 3.74s。依赖走官方 crates.io（rsproxy 镜像报 502/504，弃用）。
- 启动日志：`[rust-shell] service ready = true (child spawned = true)`；窗口进程 `xiaoman-rust-shell`，只有 1 个窗口，无 C# 窗口、无 tray.exe；node 为 `node.exe shell.mjs --no-window`（pid 13764）＋ 6 个 WebView2 进程。
- UIA 验证 `tests/verify_m1.ps1`：**5/5 PASS** — [1] 首页（今天想听什么？/学首新歌）→ [2] 点「全部 1 首 →」进歌库（全部歌曲/搜索/排序/播放《G大调的悲伤》）→ [3] 主导航「学歌」进学歌页（学一首/学歌配方/看学歌进度）→ [4] 点「看学歌进度」出只读工作流节点图（G大调的悲伤 学会了 / 听 听）→ [5] 回首页。结果存 `tests/verify_m1-result.txt`。
- 退出：用 UIA `WindowPattern.Close()` 正常关窗 → 壳退出码 0、自启的 node 被杀、17890 释放、无任何残留进程。
- 说明：以上是调试构建，窗口出现约 1–2 秒；**不是** M3 的同口径正式对比（M3 用 release / 打包产物按 M0 脚本口径复测冷启动/内存/CPU）。
- 已知边界（M1 不做，留给 M2/M4）：系统标题栏（未做无边框/自定义拖动）；托盘/关闭到托盘/开机自启/单实例；迷你播放条与桌面歌词窗（现有 C# 壳才有）；自动更新；签名；Linux（WebKitGTK）；`window.chrome.webview` 消息通道未在 Tauri 注入。

## M0 量什么（与计划同口径；M3 复测沿用）

1. **安装包**：Windows 安装程序大小；安装后文件数、各部件大小（node.exe / tray / WebView2 DLL / ui / plugin）。
2. **冷启动**：双击 `xiaoman-sing.exe` → 首页可交互（秒，3 次取中位数）。本机是同一台机连续 3 次，不清系统缓存（只杀净小满的歌自己的进程）。
3. **常驻内存**：启动完成、空闲 60 秒后，`xiaoman-sing.exe`、`tray.exe`、`node.exe(shell.mjs)`、属于它的 `msedgewebview2.exe` 进程 Working Set 合计（启动后每秒采样一次，取 60 秒内平均/末尾值）。
4. **空闲 CPU**：同一 60 秒内这些进程 CPU 时间增量 ÷ 墙钟时间（折合单核 %；另给占整机逻辑核的 %）。
5. **发布文件数 / 依赖**：是否还需要 Node 运行时、tray.exe、若干 .mjs 脚本；源码行数（shell.mjs / Program.cs / tray.cs / 前端是否 1.9 万行）。

## 复测命令

```bash
env PYTHONIOENCODING=utf-8 F:/DSH/aibundle-venv/Scripts/python.exe \
  F:/Xiaoman/xiaoman-pitch-engine/rust-shell/m0/measure_m0.py --dynamic --runs 3 --idle 60
```

- 只做静态采集（不启动软件）：去掉 `--dynamic`。
- 结果默认写到 `m0/results/baseline-<日期时间>.json`。
- 测量期间会真的弹出「小满的歌」窗口（安装版，`C:/Users/Administrator/AppData/Local/Programs/XiaomanSing/`），约 1–2 分钟；测完会把本次拉起的这几个进程结束掉。
- 测试用的是已安装版的现有 `home.txt`（当前指向测试 home `F:/Xiaoman/xiaoman-fresh-home2`），不动真实歌库与设置。

## 约定

- 不装工具链、不改安装版与源码（`F:/Xiaoman/xiaoman-sing/app/xiaoman-sing-app` 只读参考）。
- 阶段交付：M0 报告 → M1 最小壳（需点头装工具链）→ M3 同口径复测 → M4 做/不做结论。
- 完成后：把计划 frontmatter 改 `status: done`，`node tools/plans-gc.mjs --apply` 归档。

## Phase 2.3 迷你播放条（已完成 2026-12-22 00:58）

- 壳 ↔ 页面桥：`src/main.rs` 的 `SHELL_SHIM_JS`（主窗+迷你窗 `initialization_script`，页面脚本前注入）：`window.chrome.webview.postMessage` 收到的对象若 `type` 以 `xm-` 开头 → `window.__TAURI_INTERNALS__.invoke('xm_host_msg', {msg: JSON.stringify(msg)})`；其它（含 Tauri 自己的字符串 IPC）走原 postMessage；`addEventListener('message')` 改为本地表，Rust 用 `eval("window.__xmHostDispatch(<json>)")` 回传 `xm-picked`。权限：`build.rs` 用 `tauri_build::try_build(Attributes::new().app_manifest(AppManifest::new().commands(&["xm_host_msg"])))` 生成 `allow-xm-host-msg`（kebab-case），`capabilities/default.json` 对 windows [main, mini] + `remote.urls ["http://127.0.0.1:17890/*"]` + permissions `["core:default","allow-xm-host-msg"]` 放行。没有这一步远程页面调 command 报 `xm_host_msg not allowed. Plugin not found`。新依赖 `tauri-plugin-dialog` 2.9.0（rfd）。
- `xm_host_msg` 处理：`xm-state`（记 PLAYING）/ `xm-close-mini` / `xm-drag`（ReleaseCapture+WM_NCLBUTTONDOWN/HTCAPTION）/ `xm-theme`（set_background_color day 244,247,252 / night 11,18,38）/ `xm-mini-h`（逻辑 60..640，保持底边，重设圆角 Region）/ `xm-pick-audio`（dialog 插件选文件或文件夹 → 回传 xm-picked）。
- 迷你窗：label `mini`，`WebviewUrl = http://127.0.0.1:17890/ui/app/?mini=1`；`decorations(false)`、`always_on_top(true)`、`skip_taskbar(true)`、不可缩放、`inner_size(660,72)` 逻辑像素、主屏工作区右下角（Right-18/Bottom-12 逻辑像素）、Win32 `SetWindowRgn(CreateRoundRectRgn(0,0,w+1,h+1,56,56))` 圆角（r=28 逻辑像素 × DPI）。实测物理 rect：默认 `(2653,1943) 1203×140`；展开歌词 `(2653,1306) 1227×791`；歌单页 `(2653,1362) 1251×749`。
- 弹出/收起：主窗隐藏到托盘且 `PLAYING=true` → `ensure_mini_window`；主窗重新显示（托盘/单实例唤回）→ 先关闭迷你窗。非主窗 CloseRequested 直接放行（之前 prevent_close 导致迷你窗关不掉，已修）。
- 歌词：新版前端在迷你窗内展开歌词卡片（444；点「展开歌词」后实测出现「歌词卡片 · G大调的悲伤」+ 歌词行）。旧 C# LyricsForm 的 `?lyrics=1` 前端已无入口，不实现独立歌词窗。媒体键：前端 `core/engine.ts` 的 `navigator.mediaSession` 由 WebView2 承载，壳侧无需代码（未用物理媒体键/SMTC 验证）。
- 实测（调试构建 + 2.3 安装版冒烟）：播放→关主窗→迷你窗出现（UIA：歌单/上一首/暂停/下一首/进度/音量/停止/歌单列表/展开歌词/停止并收起这条）；展开歌词/歌单/本地标签/添加文件（原生对话框「添加本地歌曲」#32770 出现）→ 返回播放器 → 停止并收起（迷你窗关、主窗仍隐藏、17890 仍在）→ 第二实例唤回主窗 UIA 5/5 → exit 退出无残留。迷你条 HTML 按钮 UIA 无 InvokePattern，用真实鼠标点击（SetCursorPos+mouse_event）验证。
- 未自动验证：按住拖动 xm-drag 实拖动；圆角肉眼效果；xm-theme 视觉；媒体键；实际选文件后的列表与播放。
- 2.3 安装包 **32,215,243 B = 32.22 MB（30.72 MiB）**（2.2 +521,223 B / +1.64%；vs M0 30.80 MB +4.6%）；装后 **125.78 MB（119.95 MiB）／836 文件**；exe 11,807,744 B = 11.81 MB（2.2 9.01 MB）。2.3 安装版同口径复测（`m3/results/installed23-20261222-005611.json`）：首页可交互 1318/1295/1303 → **中位 1303 ms**（M0 5837，−77.7%）；空闲 60 s Working Set 483.99/494.18/489.04 → **中位 489.04 MB**（M0 549.86，−11.1%；壳进程 44.80 MB 中位，比 2.2 +9.2 MB；WebView2 383.85 MB、node 63.44 MB）；空闲 CPU 0.89/1.64/1.07 → 中位 1.07%/core；进程 8。详见 `docs/2026-12-22-2.3-迷你条报告.md`。

## Phase 2.4 更新与签名（评估完成 2026-12-22 01:05；实现待定）

- 现有更新链路（读 `shell.mjs` + `update-verify.mjs`）：前端 → `GET /api/version` / `POST /api/version/install` → 查 GitHub latest / ModelScope / HuggingFace 的 `xiaoman-sing-<ver>-setup.exe` → 下载到 `%TEMP%\xiaoman-sing-update\` → 校验（CHANGELOG[version].sha256 优先，没 sha256 时要求 Authenticode 有效，否则拒装）→ node helper（apply-update.mjs）等父进程退出 → 跑 Inno `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`。
- 与 Rust 壳对不上：Rust 壳是 Tauri **NSIS**（currentUser，装 `%LOCALAPPDATA%\小满的歌 RustShell 实验`），版本 0.1.0 实验线、产物名不同、未签名；旧更新器下的是旧 Inno 包会装回旧目录 → **不能复用，正式版前要停用旧入口并换新通道**。
- 方案（未实现）：正式发布线 + GitHub Releases；Tauri 官方 `tauri-plugin-updater` + `tauri signer generate` 更新签名密钥对（私钥不进仓库/不打印）+ `createUpdaterArtifacts` 生成签名包 + `latest.json`；托盘「检查更新」；前端更新页适配；旧版迁移与 WebView2 安装模式验证。均可等 Phase 3 服务层迁 Rust 时一并做。
- 代码签名：Rust 壳 exe/安装包未签名；**已定不买 Windows 代码签名证书**（哥哥 2026-12-22：免费软件不付这笔钱，SmartScreen 提示由用户自行判断放行）；更新完整性只用免费的 Tauri 自生成签名密钥 + sha256；本次没接更新器（不虚报）。2.3 的 32.22 MB 安装包不变。
- 详见 `docs/2026-12-22-2.4-更新与签名评估.md`。下一步：2.5 全功能回归。

## Phase 2.5 全功能回归（进行中：2026-12-22 01:15 第一批完成）

- 回归 home：`F:/Xiaoman/xiaoman-regression-home/`（375 MB）——`<XIAOMAN_HOME>/dsh-xiaoman-cover/` 下 songs 38 目录/32 首的 `song.json`+`recipe.json`+`workflow-run.json`+`mix.*`（372.6 MiB，无 work/edit 分轨）；settings.json、jobs.json、covers、bridge 复制自真实 home；`engine/models/msst/asr/voices/opentune/svc` 用 NTFS junction 只读引用真实目录（不复制 35GB）。启动时设 `XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home`（注意指向 `dsh-xiaoman-cover` 的父目录）。真实 home 未改。
- 第一批已过（2.3 安装版 UIA 实测）：① 首页「已经会唱 32 首」+ 真实歌名；② 歌库「全部歌曲 · 32 首」+ 搜索/排序/+学一首 + 真实歌名歌手；③ 播放《G大调的悲伤》：播放条 上一首/暂停/下一首/进度 0:10→0:18/4:32/静音/音量/停止/收起 + 修音/重新学一遍/删除这首歌按钮；日志 xm-state 连续上报；④ 更多页（模型/训练我的声音/设置/关于）；⑤ 设置页：「学歌配置 v0.4.3 · 一切就绪，可以学歌了」/ 我的声音 小满（DDSP-SVC 6.3 · 3000 步）正在用 / 分离引擎 MSST 默认 + UVR6 内置 自定义链路 / 模型与存放位置 都装好了（默认位置）；⑥ 关于页：v0.4.3 · 已是最新 · 上次检查 01:13:29 · 检查更新 · 许可与来路（坐实 2.4 的旧版本线/旧更新入口）；⑦ close-pref=exit 关窗退出 0、node 退出、17890 释放、无残留，偏好恢复 tray。
- 未验（后续批次）：完整学歌流程（GPU ~8–10 分钟）；修音页（需某首歌的 work/edit 分轨副本）；常用设置子页/工作流画布/模型页/训练音色页；DPI 切换与多显示器；真实歌库下关托盘弹迷你条。
- 详见 `docs/2026-12-22-2.5-回归记录.md`。

### 2.5 第二批已过（2026-12-22 01:25）

- 给回归 home 补了真实 `songs/local-张靓颖-爱就爱` 完整目录（17 文件/103.7 MiB，含 edit 修音数据）。
- **修音页**（播放《爱就爱》→ 点「修音」）：「修音 · 爱就爱」「张靓颖 · 5:24」；整首升降调 0 半音/原调/一键自动修音/参数/撤销/重做/试听/保存并重唱；音高编辑画布（多么喜欢呆住 被你抱着呵护 0:23–0:29）；选择/画线/擦除；背景频谱图；选区操作（整句 0:23–0:29 ±半音 ±八度 对准半音 拉直 恢复自动）；歌词句列表 20+ 句带时间与音高。点第 2 句 → 选区/画布切到 0:29–0:35（多么开心漫步 为你狂舞）。未改音高未保存。
- **常用设置**：11 步（取音频/分离人声/拆主唱/去混响/修音高 20音分·0.6/换声 25步·60秒/节拍段落口型/混音 0.4·0.8/对歌词/降噪 -25dB/去齿音 0.5），6 可选、已就绪、预设 推荐/快速/轻量/自定义、保存按钮；未改参数。
- **工作流画布**：节点式学歌链路（滚轮缩放/拖空白平移）；节点工作流 自定义·可编辑；预设/恢复默认；最近一次学歌 G大调的悲伤 已完成；画布工具 缩小/50%/放大/适应/重新布局/只留必选/全部启用；节点运行态 取音频 172ms/分离人声 1分52秒/拆主唱 1分07秒。
- **模型页**：已装 25 个 · 14.5 GB；分离引擎 MSST/UVR6；当前 4 环节（Logic BS-RoFormer 六轨分离 699MB / 拆主唱 becruily 1.7GB / 去混响 anvuew 913MB / 音高提取 RMVPE）；全部模型与下载（108）；更换模型区（MSST 搜索/已装可用 5）；只读未切模型。
- **真实歌库下迷你条**：播放《爱就爱》（0:04/5:21）→ 关主窗 → 迷你窗 (2653,1943) 1203×140 → 展开歌词 → (2653,1306) 1227×791 歌词卡片「爱就爱」+ 歌词行 → 停止并收起 → 迷你窗关、服务在 → 唤回主窗 → exit 无残留、close-pref 恢复 tray。
- 剩余未验：完整学歌流程（GPU ~8–10 分钟）、训练音色页、DPI 切换/多显示器、鼠标拖动类交互、保存/切换类改数据操作。

### 2026-12-22 01:25 迷你条对齐修复

- 哥哥截图发现：展开歌词后浮动条左边露出一条窗口底色。原因：`resize_mini` 把 `outer_size().width`（含 DWM 不可见边框/阴影）当成了新 `inner_size` 宽度传给 `set_size`，窗口 outer 宽从 1203 变 1227（多 24 物理像素）；圆角 Region 也用了 outer 宽。
- 修法：`resize_mini` 用 `inner_size()` 的宽度不变；高度 new_h=逻辑×scale；用 `extra_h = outer.height - inner.height` 保持底边对齐；Region 用 `inner.width × new_h`。
- 修复后实测（安装版）：初始 `(2653,1929) 1179×140` → 展开歌词 `(2653,1278) 1179×791`（宽度不变、底边 2069 对齐）→ 歌单 `(2653,1320) 1179×749` ✓；唤回→exit 退出无残留。
- 新安装包 32,217,913 B = 32.22 MB（30.73 MiB），已覆装 `%LOCALAPPDATA%\小满的歌 RustShell 实验`。详见 `docs/2026-12-22-2.3-迷你条报告.md` §6。

### 2026-12-22 01:28 第二轮修复（客户区 Region + 去控制台黑窗）

- 左侧仍露底根因：Tauri 无边框窗口客户区在 WindowRect 内有偏移——实测 WindowRect 1179×140、ClientRect 1155×126、ClientToScreen 原点 (2665,1931) → 偏移 (12,2) 物理像素。`SetWindowRgn` 是窗口坐标，原 Region (0,0)-(inner.w,inner.h) 相对内容偏了 (12,2)。
- 修法：`apply_round_region` 用 GetClientRect + ClientToScreen(0,0) − GetWindowRect 得 (dx,dy,cw,ch)，`CreateRoundRectRgn(dx,dy,dx+cw+1,dy+ch+1,2r,2r)`。
- 去黑窗：main.rs 顶部加 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`；所有 println!/eprintln! 改 `log()`：追加写 `%LOCALAPPDATA%\XiaomanSing\rust-shell.log`，debug 下仍打印控制台。
- 验证：启动安装版无 console 窗口；`rust-shell.log` 有 service ready / xm msg；展开歌词截图像素：x=0..10 为外部背景 `(63,40,38)`、x=12 起卡片浅色 `(248,251,255)`、右圆角完整；rect 初始 1179×140 → 展开歌词 1179×791（宽不变、底边对齐）；exit 退出无残留。
- 新安装包 32,219,941 B = 32.22 MB（30.73 MiB），exe 11,842,048 B；已覆装 `%LOCALAPPDATA%\小满的歌 RustShell 实验`。

### 2.5 第三批：完整学歌通过（2026-12-22 01:30–01:38）

- 用本地 flac（张靓颖《我们说好的》，不在原 32 首里）走 `POST /api/dsh-xiaoman-cover/learn {file,title,artist}` 发起（前端本地文件学歌同一路由）；学歌页显示 自定义配方/约 8 分钟/已就绪、正在学 1、看学歌进度 → 面板「我们说好的 · 把人声和伴奏分开 · 5%」+ 节点图 →「换成她的声音 · 80%」→「学会了」。
- **实测 418,197 ms = 6 分 58 秒** done；节点：load 0.179s / separate 101.007s / karaoke 66.682s / dereverb 58.226s / pitch 39.711s / convert 125.331s / denoise 0.674s / deess 0.235s / analyze 2.477s / mix 22.267s / lyrics 0s（11 个全 done，20 s 轮询记录：5.5%→52.9%→56.5%→80.4%→91.3%→100%）。
- 产物：回归 home `songs/local-张靓颖-我们说好的/`（edit、mix.flac、recipe.json、song.json、work、workflow-run.json，1.7 GB）；库 33 首；首页「已经会唱 33 首」「继续听 · 我们说好的」「最近学会 我们说好的」；歌库页「全部歌曲 · 33 首」第一首《我们说好的》。
- 成品播放：点「播放《我们说好的》」→ 播放条 暂停/进度 0:33/4:27；点「修音」→ 修音页「修音 · 我们说好的」「张靓颖 · 4:30」控件齐全。
- 数据保护：真实 home songs 下无 `local-张靓颖-我们说好的`（0 匹配）；真实 settings.json（12-21 19:37）/ jobs.json（12-21 03:00）mtime 未变；全部写入回归 home（新增 1.7GB）。退出清理无残留、close-pref 恢复 tray。
- 附带：回归 home jobs.json（真实副本）里有旧的失败记录「G大调的悲伤 没学成 … run_msst.py No such file」——12-20 前旧路径的历史遗留（未清），不影响本次；现设置下分离脚本路径存在，本次 separate 101s 正常。
- 2.5 剩余未验：多显示器/DPI 切换、训练音色页、鼠标拖拽类交互、改数据保存/切换。主流程回归通过。下一步 Phase 3。

### 2026-12-22 01:44 学歌进度列表 UI 调整（哥哥要求）

- `web/src/ui2/Learn.tsx`：`MiniWorkflow` 只对 running/queued 的当前任务显示；失败卡点大块同样只给进行中；历史失败/取消副标题 `没学成：jobShortReason(reason, 60)`（title 悬停看全文）。`style.ts` `.xm-job-sub` 单行省略。已同步 `plugin/dsh-sing-xiaoman/src/ui2`（check-ui2-sync 2 文件更新）。
- vite 构建出新 UI：`ui/app/assets/index-BmO3NZH4.js`（638.81 kB）→ 同步 `bundle-runtime/ui` → 重新打包安装（32,219,413 B = 32.22 MB / 30.73 MiB）。
- 验证：无 running 时学歌进度列表「工作流」0 次、历史仅 标题+学会了/没学成(单行)+听听；发起《围城》running 时只有它显示「工作流（只读）：围城」+节点图+取消；取消后变「没学成：取消了」一行、图消失；库仍 33 首；退出无残留。
- 注：DSH 已装 0.4.3 插件 bundle 未重打包（这次更新的是 Rust 壳实验版 UI bundle）；发版时再带。

### 2026-12-22 02:00 学歌中间产物存储策略（哥哥要求）

- 为什么 1.7G：`work/` 1665.7 MB/41 文件（每步未压缩 wav 分轨：原曲/干声/主唱/六轨分离/换声/混音…）+ `edit/` 47.3 MB/10 文件（干声 flac、伴奏/人声/原唱/主唱/和声 mp3、频谱 png、npy）；成品 mix.flac 只有 26.9 MB。
- 新策略：学完/重跑完自动整理——**最新 1 首**保留完整 work+edit（修音/重唱/单节点重跑）；更早的歌只留 成品 mix.*（原格式不转码）、song.json/recipe.json/workflow-run.json、封面、伴奏 `edit/inst.mp3`、干声 `edit/dry.flac`（原文件不转码）；删 work/ 和 edit/ 其它。排序按 mix.* mtime；protect 不动；半成品目录（取消/失败残留，无 song.json/mix）的 work 直接清、不占名额。
- 代码：`learner.ts`（WORK_CACHE_KEEP=1、learnedAtMs、slimOldSongs、EDIT_KEEP_WHEN_SLIMMED、prune 半成品修复、学完/rerun 调用）、`editor.ts`（hasEdit 需 dry.flac+edit.json）、`index.ts`（`POST /api/dsh-xiaoman-cover/cache-tidy`）、`core/api.ts`（cacheTidy）、`ui2/studio/CacheCard.tsx`（「学歌中间产物」卡片 + 「整理旧歌（立即释放）」按钮）；新测试 `tests/storage-slim.test.ts`（4 个）。
- 构建：lib/index.js 321,530 字节；vite UI `index-De5sfuIO.js`（639.25 kB）；NSIS 安装包 **32,227,754 B = 32.22 MB（30.73 MiB）**覆装；单测 9 passed。
- 验证（回归 home）：cache-tidy 清掉半成品《围城》work 87.6MB（freed 91,841,284 B）；《爱就爱》edit 只剩 dry.flac+inst.mp3（74.7→30.7MB）；《我们说好的》edit 10 文件保留；/edit 旧歌 409 relearn、audio 200。端到端：30 秒短 flac 学歌 `local-short30` 150.2s done → 无手动 tidy 自动整理：新歌完整（188.6MB，work 26 文件+edit 9 文件），《我们说好的》74.2→48.7MB（edit 只剩 dry.flac+inst.mp3，mix.flac 无损在），库 34 首。回归 home 中《我们说好的》work 因第一轮 bug 丢失（已修，见报告 §4）。
- 真实库只读统计：32 首 songs 3986.3 MB（work 3174.8：G大调的悲伤 1492.2、玲珑 1683；edit 437.4）→ 按新策略最新《G大调的悲伤》完整保留、其余 31 首精简到约 2106.7 MB，预计释放 1879.6 MB（约 1.84 GB）。**未动真实库，等哥哥确认后执行**。
- 报告：`docs/2026-12-22-学歌中间产物存储策略-报告.md`。

### 2026-12-22 02:05 Phase 3.1 服务层去 Node 评估完成 + 真实歌库存储整理执行

- 真实歌库（哥哥确认后）执行 `cache-tidy`：32 首成品 songs **3986.3 → 2106.7 MB（−1879.6 MB）**，加清掉半成品 Dream-Party 的 work 77.4 MB → 总释放 **1957.0 MB（约 1.91 GB）**；最新《G大调的悲伤》1561.6 MB 完整保留（/edit 200）、《玲珑》50.0 MB、《爱就爱》59.7 MB（edit 只剩 dry.flac+inst.mp3，audio 200）；库 32 首；真实 settings.json 被软件启动时重存一次（值未变）。
- **Phase 3.1 评估**（`docs/2026-12-22-3.1-服务层去Node评估.md`）：安装目录 127.2 MB（121.3 MiB）/839 文件，node.exe 100.1 MB 占 78.7%；要迁 shell.mjs 866 行 + 插件宿主端 21 文件 8,368 行（61 条路由，deps=[]）+ bridge/server.mjs 567 行 ≈ 9,800 行 JS/TS；DSH 主插件 Node 版仍要保留 → 两套实现长期对齐。等价 Rust 估 12,000–18,000 行、7 个批次（Batch 1 外壳 → 2 只读数据路由 → 3 修音编辑 → 4 学歌编排 → 5 环境/模型/训练 → 6 换声桥 → 7 去 node.exe）。收益：装后约 27 MB（−78.7%）、安装包预计约 10 MB 上下（3.3 实测）；学歌/修音速度不变。**未动服务层代码，等哥哥拍板继续/暂缓**。

### 2026-12-22 02:10 Phase 3 · Batch 1 外壳层迁移完成

- 新增 `src/shell_http.rs`（约 430 行，手写 HTTP/1.1，无新依赖）：Rust 在 127.0.0.1:17890 提供 静态 UI（/、/ui/* → runtime/ui 候选 ui/ 与 ui/app/，MIME 同 shell.mjs）、`/api/alive`（node ready 前 503、就绪 200）、`/api/quit`（Windows 400）、`/api/xm-clipboard`（Win32 OpenClipboard/GetClipboardData/SetClipboardData 直读直写，不再 powershell）、同源防护（Host/Origin/Sec-Fetch-Site/JSON content-type，同 shell.mjs localApiAllowed → 403）。其余请求流式反代到 Node 插件宿主（17891）：重写 Host=127.0.0.1:17891、Origin（若有）=http://127.0.0.1:17891、去 Sec-Fetch-Site；响应透传状态行/头（Connection→close），body 16KB 流式（Range/206、chunked、SSE）。
- main.rs：`mod shell_http;`、`NODE_PORT=17891`、`service_alive_on(port)`、spawn_service 加 env `XIAOMAN_SING_PORT=17891`（shell.mjs 未改）、setup 先 shell_http::start 再起/等 node 就绪后 set_node_ready；17890 被外部服务占用时沿用复用旧逻辑。tests/verify_m1.ps1 第 4 步断言按 12-22 新 UI 更新（列表无“工作流”字样也 PASS）。
- 实测（安装版 + 回归 home）：17890=xiaoman-rust-shell.exe、17891=node.exe；/ui/app/ 200 html 544B、asset index-De5sfuIO.js 200 application/javascript 671,494B、/ 200 13,047B；alive 200；library 34 首、studio ok、audio Range 206（bytes 0-99/28182758 len 100）、全量 200 28,182,758B、health 200 {ready:true,songs:34}、SSE 200 text/event-stream + : connected、未知路径→Node 404；剪贴板 GET/POST 往返 ✓ 并还原；quit 400；4 类防护 403；Node 直连 17891 alive 200；UI 首页「已经会唱 34 首」、播放条 0:03/0:30、verify_m1 5/5；退出 left=[]、17890/17891 closed、close-pref=tray。
- 安装包 **32,248,105 B = 32.25 MB（30.75 MiB）**（上版 +20,351 B）；安装目录 121.41 MiB/839 文件，exe 11,963,392 B。node.exe 100.1MB 仍在——安装包不变小，到 3.3。
- 详见 `docs/2026-12-22-Phase3-Batch1-外壳层报告.md`。下一步 Batch 2：只读/数据路由（settings/library/song/audio/cover/lyrics/jobs/studio/货架列表…约 2,000 行）。

### 2026-12-22 02:17 Phase 3 · Batch 2 只读数据路由完成

- `shell_http.rs`（972 行）新增 Rust 直答：`GET /api/dsh-xiaoman-cover/status`（dataDir + engineVersion 0.2.0）、`library`（libraryDirs=主 songsDir+settings.libraries；brief；learnedAt=mtimeMs 降序）、`song?id=`（16 字段 detail；lyrics 过滤；坏 id 400 / 缺 404 / 200 no-store）、`audio?id=`（mix.flac→mp3→wav→original.*；Content-Type flac/wav/mpeg；Accept-Ranges bytes + Cache-Control no-cache；Range `bytes=a-b`/`a-`/`-n` → 200/206/416；64KB 流式）、`cache`（workCacheStats：count/bytes/limitBytes 5GB/keep 1/songs 按 bytes 降序）。home 解析同 pickHome（XIAOMAN_HOME→home.txt→%USERPROFILE%\.dsh→runtime/data）。其余 56 条 `/api/dsh-xiaoman-cover/*` 与 /api/events、/api/health、/api/songs、/api/sing、/api/version*、/files/* 仍代理到 Node 17891。
- **对照验证 `verify_b2.py`（Rust 17890 vs Node 直连 17891）：18 passed, 0 failed**——status 完全一致；library 34 首 deep-equal（除 learnedAt 最大差 0.0002ms）；song short30/我们说好的/爱就爱 全字段一致（lyrics 7/40/36、beats 46/662/818）；song/audio 坏 id 400、缺 404 一致；audio 全量 md5 一致（3,136,400B，audio/flac，accept-ranges bytes，no-cache）、Range 0-99 / -100 / 1000- / 0-0 / 999999999- 与 Node 同状态同头同 body（416 去掉多出的 Content-Length 已对齐）；cache 一致（count 1、bytes 188,504,561、keep 1、limit 5GB）；未迁 settings 仍代理 body 相同（2084B）。
- UI：首页 34 首、播「测试短歌30秒」→ 播放页显示歌词（忘了人，爱熄灭了灯…）+ 播放条 0:07/0:30；verify_m1 5/5；退出 left=[]、两端口关闭、close-pref=tray。
- **顺带修**：`bundle-runtime/home.txt` 从 `F:\Xiaoman\xiaoman-fresh-home2`（测试库）改为 `C:\Users\Administrator\.dsh`（真实库）——之前实验版快捷方式默认看到的是 fresh-home2 的 1 首测试库；验证不带 env 启动：dataDir 真实、library 32 首、首页「已经会唱 32 首」「听一首 · G大调的悲伤」、真实《爱就爱》audio Range 206 bytes 0-99/30352708。
- 安装包 **32,283,743 B = 32.28 MB（30.79 MiB）**（+35,638 B）；安装目录 121.59 MiB/839 文件；exe 12,157,952 B；node.exe 100.1MB 仍在。
- 报告 `docs/2026-12-22-Phase3-Batch2-只读数据路由报告.md`。下一步 Batch 3 修音/编辑类或 Batch 4 学歌编排。

### 2026-12-22 02:25 Phase 3 · Batch 3 修音只读部分完成

- `shell_http.rs`（1176 行，+205）新增 Rust 直答 `GET edit`（editable_gate：坏 id / 不在库 / 只读库 / 无 dry.flac+edit.json → 409；read_npy_f32 f4/f8 + 自写 base64；raw 缺失 → 代理 Node 走 202 measuring；有 raw → `{ok,id,title,artist,durationSec,frames,raw,plan,state,lyrics,layers}` no-store；不调 worker warm）与 `GET edit-audio`（orig/inst/vocals/lead/back → audio/mpeg、dry → audio/flac、phrase → audio/wav；cache private max-age=3600（phrase no-store）；Range 64KB 流式；accomp → 代理 Node；bad name 400；phrase 缺文件 404 不再断连；旧歌 Rust 409 relearn vs Node 500）。serve_audio 泛化为 serve_file_range。
- **对照 `verify_b3.py`：20 passed 0 failed**——edit local-short30 frames 3010 / dur 30.1 / raw·plan base64 各 16,056 字符完全相同 / state / lyrics 7 / layers [orig,inst,vocals,lead,back,dry] deep-equal；爱就爱、我们说好的、不存在、坏 id → 409 同文案；edit-audio 六个分轨 full md5 一致（orig 738,740B / inst 792,857B / vocals 824,869B / lead 823,771B / back 244,917B / dry 2,681,478B）+ Range 0-99 → 206 一致；bad name 400；phrase 无文件 404；旧歌 edit-audio Rust 409 relearn。
- UI：首页听「测试短歌30秒」→ 打开播放页 → 点「修音」→ 修音页正常打开（标题/整首升降调/一键自动修音/撤销重做/试听/保存并重唱/音高编辑画布/选择画线擦除/背景频谱 ComboBox；频谱 PNG 与 warm 走 Node worker 代理）；worker 随 node 退出，无残留；退出 left=[] 两端口 closed close-pref=tray。
- 安装包 **32,296,205 B = 32.30 MB（30.80 MiB）**（+12,462 B）；安装目录 121.57 MiB/839 文件；exe 12,127,744 B；node.exe 100.1 MB 仍在。
- 仍留 Node：edit-spec、edit-phrase、edit-save、edit-auto、edit-audio?accomp、raw 缺失 measuring —— 要连同 EditWorker（常驻 python edit_worker.py 的 stdin/stdout JSON 协议、队列、超时、idle）、studio.editRuntime、换声桥 bridge/server.mjs（567 行）一起迁（Batch 6）。
- 报告 `docs/2026-12-22-Phase3-Batch3-修音只读报告.md`。下一步 Batch 4 学歌编排。

### 2026-12-22 02:29 Phase 3 · Batch 4a（asset / telemetry 只读小路由）+ 学歌编排依赖分析

- `shell_http.rs`（1240 行）新增 Rust 直答 `GET asset?name=`（插件 assets：name `^[\w.-]{1,80}$` 且不以 . 开头否则 400 bad name；不存在 404；ASSET_TYPES 类型；Cache-Control private, max-age=600）与 `GET telemetry`（readTelemetry：asked/enabled 严格 true、sentAt 仅字符串；缺/坏文件默认 {asked:false,enabled:false}；POST 仍 Node）。
- 对照 `verify_b4a.py`：**9 passed 0 failed**——asset engine-version.json(150B)/catalog.json(139,129B)/default-cover.jpg(16,739B) 200 + 头/md5 一致；不存在 404；../secret、.hidden、编码穿越、空 name → 400 两边一致；telemetry 一致；sanity library 34、edit short30 200 frames 3010、settings 仍代理 2084B。
- **学歌编排本体（learner 795 行 + jobs/learn/cancel/rerun/job-remove/player/command）本轮没切**（不虚报）：状态是 Node Learner 单例内存对象，被多路由/SSE/命令队列共享；依赖 studio.check/plan/ensureBridge（studio 588 + setup 374 + shelf 457 + recipe 354 + voices 164）、bili/youtube 下载、prepare.py 行事件、TS 版 pruneWorkCache/slimOldSongs 移植；硬切会两处状态不同步。依赖分析与调整后的后续顺序（4b 设置/只读状态 → 5a 环境/模型/配方 ~2,000 行 → 5b 学歌编排 ~1,500 行 → 6 换声桥 bridge 567 行 + EditWorker + 修音写路径 → 7 训练/两轨 → 8 去 node.exe）写在 `docs/2026-12-22-Phase3-Batch4-学歌编排依赖分析.md`。
- 安装包 32,279,200 B = 32.28 MB（30.77 MiB，−17,005 B）；安装目录 121.56 MiB/839 文件，exe 12,122,112 B；node.exe 100.1 MB 仍在。退出 left=[]、两端口 closed、close-pref=tray。

### 2026-12-22 02:33 Phase 3 · Batch 4b 起步（GET pretrain）

- `shell_http.rs`（1278 行）新增 Rust 直答 `GET /api/dsh-xiaoman-cover/pretrain`：复刻 `pretrainStateFor(home)`（`<dataDir>/svc/pretrain/<id>.pt`，`|文件大小 − 声明大小| ≤ 64KB` → ready；`PRETRAIN_PACKS` 7 个 id/size 固定顺序）+ `current = settings.pretrainModel`（缺省 `ddsp6.3_6x512_10x2048`）。
- 实测（回归 home，Rust 17890 vs Node 17891）：JSON deep-equal——7 个包只有 `ddsp6.3_6x512_10x2048`（size 1,037,295,691）ready=true，其余 false；current `ddsp6.3_6x512_10x2048`；sanity library 34 首；退出 left=[]、17890/17891 closed、close-pref=tray。
- 安装包 **32,287,981 B = 32.29 MB（30.79 MiB）**（+8,781 B）；安装目录 121.57 MiB/839 文件；exe 12,127,744 B；node.exe 100.1 MB 仍在。
- **4b 其余项与 5a 本轮未动（不虚报）**：GET settings（要 studio.check 的 missing）、studio GET、update（联网版本检查：HTTPS client + cmpVer + 4 源 changelog）、train/dataset（内存 trainer/datasetPrep 状态）、tour/telemetry POST、cover 等依赖 studio/setup/shelf/recipe/voices 内存状态或联网；5a（studio 588 + setup 374 + shelf 457 + recipe 354 + voices 164 + pitchdesk/pitchEngine，约 2,000 行）是下一大块，建议在上下文充足的新会话继续（从 `studio.check/needs/status` → `setup` 的 ready/install/pretrainState 读起）。
- 已迁 Rust 直答：外壳层 + 10 条插件只读路由（status、library、song、audio、cache、edit、edit-audio、asset、telemetry GET、pretrain）；其余约 51 条插件路由与 /api/events、/api/health、/api/songs、/api/sing、/api/version*、/files/* 仍走 Node 17891 代理。

### 2026-12-22 02:48 Phase 3 Batch 5a：只读环境/货架/配方/声音 + GET settings/studio 直答

- 新增 `src/studio.rs`（1,165 行，`mod studio;`）；`shell_http.rs` 1,318 行。Rust 直答 GET `/api/dsh-xiaoman-cover/settings` 与 `/studio`：settings.json normalize（同 index.ts normalize）、`missing=studio.check()`；studio.status 全字段（recipe / needs / env.ready + GPU 探测缓存 / 15 步 setup / shelf 107+1 模型 installed·bytes·shared / stepSchema 14 步 / pathDefaults / asrRoute / voices 只读 list + voiceState 桥 health 与 inode 去重 / lastCorpus / pretrain 7 包）。
- **一致性闸门**：本进程代理过任意写请求（非 GET/HEAD/OPTIONS 的 `/api/dsh-xiaoman-cover/*`，除 tour/telemetry/player）后 `STUDIO_NODE_DIRTY=true`，GET settings/studio 回退 Node（preparing/steps/shelf busy 等内存态归 Node）；`separatorEngine=uvr6` 时也回退（UVR6 Python 探测未迁）。
- 对照（回归 home）：debug 版 `verify_b5a.py` **14 passed 0 failed**（`X-Rust-Direct` 头证明直答；studio 59,327 B / settings 2,084 B 两边字节数与 JSON deep-equal；headers 同 Node `application/json`+`no-store`；sanity status/library 34/pretrain/telemetry/asset/edit 全过）；已装 release `--release` **14 passed 0 failed**。`tests/verify_m1.ps1` **5/5 PASS**；设置页（一切就绪·可以学歌了 / 小满 3000 步正在用 / 模型与存放位置都装好了）与模型页（已装 25 个·14.5 GB / 全部模型与下载 108 / 当前 4 环节）实测正常。
- 安装包 **32,376,517 B = 32.38 MB（30.88 MiB）**（+88,536 B）；安装目录 127,876,333 B（121.95 MiB）/839 文件；exe 12,532,736 B；node.exe 100.1 MB 仍在。退出无残留（shell/edit_worker/node shell.mjs 均无，17890/17891 closed，close-pref=tray）；真实 home settings.json/jobs.json mtime 未变。
- **仍留 Node**：写路径 POST settings/recipe/model/import/voice-*/prepare/pretrain-download/svc-model/voice-sync/train*/dataset*；GET update（HTTPS+cmpVer+changelog 联网）；POST tour（写 settings 与 Node 内存一致性）；POST telemetry（写 telemetry+上报）；GET dataset/train（内存状态）；uvr6 探测；shelf.download/setup.install 长流程。报告 `docs/2026-12-22-Phase3-Batch5a-环境货架配方声音只读报告.md`。下一步 5b 学歌编排（learner 795 行 + jobs/learn/cancel/rerun/job-remove/player/command + SSE + pruneWorkCache/slimOldSongs 移植 + 4 单测）。

### 2026-12-22 03:0x Phase 3 Batch 5b-1：学歌编排纯逻辑基础件（存储策略 + 进度/节点事件；未切路由）

- 新增 `src/learner.rs`（613 行）：WORK_CACHE_KEEP=1 / MAX_BYTES=5GB / EDIT_KEEP_WHEN_SLIMMED=[inst.mp3,dry.flac] / KEEP_FINISHED=30 / LEARN_TIMEOUT_MS=25min；dir_bytes / path_bytes / learned_at_ms（mix.* mtime 优先，补歌词改 song.json 不算新歌）；work_cache_stats（`handle_cache` 改调它，`shell_http.rs` 1,283 行）/ clear_work_cache / prune_work_cache（最新 keep 首；最新一首即使超限也留；半成品 work 直接清、不占名额；protect 占名额不动）/ slim_old_songs（旧歌删 work、edit 只留 inst.mp3+dry.flac 不转码、顶层成品歌词封面 recipe 不动、protect/半成品不动）；step_progress（12 步权重合计 85）；apply_job_event（chain start→waiting / start→running 清 sec reason / done·cached·skipped 记 sec / failed 记 reason 截 300 / error failed 按 `stage <word> 失败` 归因否则 running 节点）。
- `cargo test` **7 passed / 0 failed**（TS storage-slim 4 个单测对应 + protect/字节上限 + 进度权重 + 节点事件）。已装 release：`verify_b5a.py --release` **14 passed 0 failed**、`GET cache` 两边 200 JSON deep-equal（188,504,561 B / count 1 / keep 1）、`verify_m1.ps1` **5/5 PASS**；退出无残留、两端口关闭、close-pref=tray；真实 home settings/jobs mtime 未变。
- 安装包 **32,364,960 B = 32.36 MB（30.87 MiB）**（−11,557 B）；安装目录 127,873,773 B = 121.95 MiB / 839 文件；exe 12,530,176 B；node.exe 100.1 MB 仍在。
- **未切路由（不虚报）**：learn/jobs/cancel/rerun/job-remove/player/command、/api/events、后台补歌词、dataset/train、cache-clear/tidy 仍 Node；完整 5b 状态机（Rust Learner 单例 + jobs.json 持久化 + bili/youtube 下载 + studio.plan + prepare.py 子进程事件/kill 进程树/超时/内存看门狗 + 学完收尾/rerun）留待下一轮。报告 `docs/2026-12-22-Phase3-Batch5b-1-学歌纯逻辑基础件报告.md`。

### 2026-12-22 02:55 Phase 3 Batch 4b-2：GET update 版本检查迁入 Rust

- 新增 `src/version.rs`（234 行）：`cmp_ver` 同 version.ts（预发布标签、正式版>预发布、数字段按数值、否则字典序）；`update_response` 实现 GET `/api/dsh-xiaoman-cover/update`：本地版本读 `<runtime>/plugin/package.json`；npmmirror + npmjs 取更高版本（各 5s，`curl.exe` 子进程，无新 crate）；有新版才抓 CHANGELOG.json（ModelScope .cn/.ai、HF、GitHub raw 四源）；6h 内存缓存、`?force=1` 强制刷新；headers `application/json` + `no-store`。
- `cargo test` **8 passed / 0 failed**（7 learner + cmpVer）；debug 直答 `X-Rust-Direct=update`；已装 release 对照 Node：200 两边、headers 同、去 `at` JSON 语义相等（local/latest 0.4.3、notes []、update false），第二次缓存命中 `at` 不变。`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；关于页 UI「v0.4.3 / 已是最新 / 上次检查 02:54:51」正常。退出无残留、两端口关闭、close-pref=tray；真实 home settings/jobs mtime 未变。
- 安装包 **32,376,070 B = 32.38 MB（30.88 MiB）**；安装目录 127,880,941 B = 121.96 MiB / 839 文件；exe 12,537,344 B；node.exe 100.1 MB 仍在。
- 仍留 Node：`POST /telemetry`（写 telemetry + 匿名上报）、`POST /tour`（写 settings，与 Node 内存一致性绑定）、`GET /dataset` `/train`（内存状态，随 Batch 7）、5b 学歌编排本体与 Batch 6/7/8。有新版时抓 CHANGELOG notes 的分支未用真实新版触发验证（当前 0.4.3 已是最新，notes=[]）。报告 `docs/2026-12-22-Phase3-Batch4b-2-update直答报告.md`。

### 2026-12-22 03:0x Phase 3 Batch 4b-3：POST telemetry 迁入 Rust

- `shell_http.rs`（1,428 行）新增 POST `/api/dsh-xiaoman-cover/telemetry` 直答：asked 缺省沿用 prev、enabled 严格 true、sentAt 保留；写紧凑 telemetry.json；`report_install_once` 同 telemetry.ts（disabled/already 分支；否则 `curl.exe -sS -L --fail --max-time 8` GET 公共计数端点，成功后重读仍 enabled 且未 sentAt 才写 ISO 毫秒 sentAt；失败吞错；Mutex 串行）；响应 `{ok, telemetry, reported:布尔 sent}`、headers `application/json` + `no-store`；不置 `STUDIO_NODE_DIRTY`。
- 已装 release 对照 Node：三组 body 状态 200、headers 相同、JSON 相等、写出 telemetry.json 字节一致 → **3 passed 0 failed**（首版把 reported 写成对象，实测 Node 回 `false` 后改对）；回归 home 测后恢复原状；`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、close-pref=tray；真实 home settings/jobs/telemetry mtime 未变。
- 安装包 **32,384,746 B = 32.38 MB（30.88 MiB）**（+8,676 B）；安装目录 127,861,997 B = 121.94 MiB / 839 文件；exe 12,518,400 B；node.exe 100.1 MB 仍在。
- 未 live 测：`enabled=true` 且未 sentAt 的真实匿名上报 + 写 sentAt（未触发对外计数请求）；失败 reason 文案与 Node `String(e)` 不完全一致。仍留 Node：POST tour、GET dataset/train（随 Batch 7）、5b 学歌编排本体、Batch 6/7/8。报告 `docs/2026-12-22-Phase3-Batch4b-3-telemetryPOST报告.md`。

### 2026-12-22 03:10 Phase 3 Batch 5b-2：studio.plan 学歌配置生成（纯配置部分；未切路由）

- 新增 `src/plan.rs`（630 行）：manual 模式不写文件；recipe 模式按 settings/catalog/steps.json/voices 生成 `{recipe, voice?, ...config}` 写 `<out>/recipe.json` 并构造 env。覆盖 resolveRecipe、选声音（settings.voice→xiaoman-dsvc）、svcCkpt 空补值、buildConfig（MSST 路径选择/默认值、fromShelf 货架小模型、各步配置对象、中文缺件报错）、svcFor（fast 25/推荐 50 + use.svc + <12GB 显存分块 45/75）、chainOf（自定义步骤白名单/必选/params 类型范围 clamp/backend 校验，或默认链路）、STEP_PARAM_MAP 17 条映射、studio.plan 收尾（混音比例节点优先否则 settings、lyricsEngine、keepWork=true）、buildProcessEnv（PYTHONUTF8/PYTHONIOENCODING、DSH_SING_SVC/_TOKEN、whisper/asr env、managed 的 XIAOMAN_SING_HOME/PATH 等）。
- `cargo test` **9 passed / 0 failed**：新增 `plan_for_regression_short30_matches_node_recipe_json` —— 用回归 home 当前 settings/catalog/steps/voices 生成 recipe.json，与 Node 真机学完《测试短歌30秒》生成的 `songs/local-short30/recipe.json` 深比较**完全相等**；env 关键项断言通过。已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、close-pref=tray；真实 home settings/jobs mtime 未变。
- 安装包 **32,389,091 B = 32.39 MB（30.89 MiB）**（+4,345 B）；exe 12,518,400 B（plan 未接线被链接器裁掉，同 4b-3）；安装目录 127,861,997 B = 121.94 MiB / 839 文件；node.exe 100.1 MB 仍在。
- **未切路由（不虚报）**：学歌编排本体仍 Node；plan 副作用 ensureBridge/ensureVoiceCkpt/restSvc/syncSvcModel、uvr6 分离后端 plan（返回 Err）、远程学歌 prepareRemote 未迁。下一步 5b-3：Rust Learner 状态机 + 本地文件路径 + 起 prepare.py 解析事件并接上 step_progress/apply_job_event + 取消/超时/内存看门狗/kill 进程树 + 收尾 prune/slim + rerun → 切 learn/jobs/cancel/rerun/job-remove/player/command/SSE。报告 `docs/2026-12-22-Phase3-Batch5b-2-plan配置生成报告.md`。

### 2026-12-22 03:1x Phase 3 Batch 5b-3：prepare.py 子进程运行器（事件/取消/超时/内存看门狗/kill 进程树；未切路由）

- 新增 `src/learner_run.rs`（488 行）：`start_prepare`（stdio 配置、env_clear+传入 env、Windows 隐藏窗口+低于正常优先级）返回 `Prepared` + `Arc<RunControl>`；`RunControl::cancel()` → taskkill /pid /T /F；`wait_prepare` 逐行解析 stdout JSON（state=failed 记 reason 优先；apply_job_event 更新 nodes 回调 on_patch；step_progress 更新 progress 单调不减 + label；mix done → label「成品出来了，正在补歌词」+progress 0.99）；stderr 尾部 500 字符；退出码顺序 memOver/25 分钟超时/reason/stderr 尾部/显存提示；25 分钟超时线程；Windows 内存看门狗每 10s tasklist 解析 MB，超过物理内存 60% clamp 6–24GB 杀树记 memOver；结束后 join 辅助线程。
- `cargo test` **12 passed / 0 failed**：三个新运行器测试（正常事件链 nodes/progress=0.99/label/patches；error failed reason 优先 + 无 failed 时 exit 2 用 stderr 尾；sleep(30) 400ms 取消后 Err 且 <10s 返回无残留 python）。已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、close-pref=tray；真实 home settings/jobs mtime 未变。
- 安装包 **32,377,556 B = 32.38 MB（30.88 MiB）**（−11,535 B）；exe 12,518,400 B（未接线被裁，同前）；安装目录 127,862,029 B = 121.94 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 未测：真实 prepare.py 长跑、25 分钟超时到点杀进程、内存看门狗超限触发、非 Windows 分支。**未切路由（不虚报）**：学歌编排本体仍 Node（尚无 Rust Learner 单例/jobs.json 持久化/队列/next/work/rerun/学完收尾/SSE）；plan 副作用与 uvr6 未接线。下一步 5b-4 组装 Rust Learner 状态机并切 learner 路由 + `/api/events` SSE。报告 `docs/2026-12-22-Phase3-Batch5b-3-prepare运行器报告.md`。

### 2026-12-22 03:2x Phase 3 Batch 5b-4：Learner 状态机核心（jobs/入队/取消/重跑任务/命令；未切路由）

- 新增 `src/learner_state.rs`（615 行）：`load_jobs`（jobs.json 恢复，running→failed+「上次没跑完」文案，不自动续跑）/ `save_jobs`（tmp+rename）/ `patch_job`（progress 单调不减）/ `sha1_hex` 纯 Rust / `clean_title`（去曲目编号）/ `slug_of_file`（同 TS 正则）/ `enqueue_learn`（page、去引号、id local-slug 或 bvid-pN、同名不同来源加 sha1(abs.toLowerCase()) 前 8 位、active 复用只更新 autoplay/session、Job 字段、完成失败超 30 条丢最早）/ `enqueue_rerun`（校验与字段、沿用 prev 来源、rerun 对象）/ `cancel_job`（queued/完成删、running 只 patch reason「取消了」→ StopRunning）/ `remove_job`（running/queued 不能删）/ `push_command`（动作白名单、id 递增、songId/value、最多 20 条）/ `commands_after` / `active_job_ids` / `rerun_protected_ids`。
- `cargo test` **17 passed / 0 failed**（新增 5 个状态机测试：sha1/slug/cleanTitle；load running→failed；本地入队/active 复用/撞名 sha1/保留 30；rerun 校验与字段；cancel/remove/patch/commands/protect）。已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、close-pref=tray；真实 home settings/jobs mtime 未变。
- 安装包 **32,384,699 B = 32.38 MB（30.88 MiB）**（+7,143 B）；exe 12,518,400 B（未接线被裁，同前）；安装目录 127,862,029 B = 121.94 MiB / 839 文件；node.exe 100.1 MB 仍在。
- **未切路由（不虚报）**：Node learn/jobs/cancel/rerun/job-remove/player/command/SSE 未动；状态机未对 Node 做 HTTP 对照（模块未接线）。仍缺：Rust Learner 单例 + worker 线程 + next/work（自动补模型 prepare、B站/YouTube 下载、学完换 `.relearn-` 目录 + 后台补歌词 + prune/slim、onIdle 收桥）+ rerunWork + SSE 路由切换；plan 副作用 ensureBridge/ensureVoiceCkpt/restSvc/syncSvcModel、uvr6、远程学歌未迁。下一步 5b-5 组装单例并切 learner 路由+SSE，做 Node 对照与真机学歌。报告 `docs/2026-12-22-Phase3-Batch5b-4-状态机核心报告.md`。

### 2026-12-22 03:2x Phase 3 Batch 5b-5：B 站取歌客户端（info / audio / download / WBI 签名；未切路由）

- 新增 `src/bili.rs`（391 行）：纯 Rust MD5；`sign_wbi`（wts、key 排序、encodeURIComponent 语义、md5(query+mixinKey)）；`parse_video_ref`；`auth()`（spi buvid3/4 + nav wbi_img mixin key，缓存 30 分钟）；`info(bvid)`（view，返回 bvid/title/up/durationSec/cover/parts）；`audio(bvid,cid)`（签名 playurl fnval=16，dash.audio 最高码率 → {url,headers}）；`download(url,headers,dest)`（curl `-o .part` → rename，120s）。HTTP 用 curl.exe，无新 crate。
- `cargo test` **20 passed / 0 failed / 1 ignored**（新增 MD5 向量、parseVideoRef+signWbi 结构与 md5 复算、clean/https 三单测）；另跑 `cargo test live_info_and_audio_for_known_bv -- --ignored --nocapture` **1 passed**（1.04s）：真 BV11HVhz1ErQ 取到 info（标题/UP/294s/parts cid 29840442452）和 playurl 音频 URL（WBI 签名被接受）。`download()` 未 live 下载落盘；search/guessTitle 留 Node。
- 已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、close-pref=tray；真实 home settings/jobs mtime 未变。安装包 **32,388,085 B = 32.39 MB（30.89 MiB）**（+3,386 B）；exe 12,518,400 B（未接线被裁，同前）；安装目录 127,862,029 B = 121.94 MiB / 839 文件；node.exe 100.1 MB 仍在。
- **未切路由（不虚报）**：bili 模块未接线、无 Node HTTP 对照；仍缺 Rust Learner 单例/worker/next/work（自动补模型 prepare、YouTube yt-dlp、学完换 `.relearn-` 目录 + 后台补歌词 + prune/slim、onIdle 收桥）、rerunWork --from、bridge 副作用（ensureBridge/ensureVoiceCkpt/restSvc/syncSvcModel）、learn/jobs/cancel/rerun/job-remove/player/command/cache-clear/tidy/SSE 路由切换；Batch 6/7/8 未动。报告 `docs/2026-12-22-Phase3-Batch5b-5-B站客户端报告.md`。

### 2026-12-22 03:3x Phase 3 Batch 5b-6：换声桥宿主侧工具（ensureBridge/ensureVoiceCkpt/syncSvcModel/restSvc/stopBridge；未切路由）

- 新增 `src/bridge.rs`（303 行）：`read_bridge_token`；`ensure_bridge`（无 server.mjs 跳过；同 home v4 活桥复用并 /adopt；否则 runtime/node.exe 起 `server.mjs`（隐藏窗口+新进程组、日志 bridge.log、env SVC_HOME/DSVC_HOME/DSVC_PY/DSVC_PITCH/DSVC_PITCH_ASSETS/DSH_BRIDGE_PARENT_PID/PORT），最多 15×500ms 等 health）；`ensure_voice_ckpt`（模型硬链接/copy 到 `svc/exp/voice-import/<id>/model.pth`，缺 config.yaml 从源目录或其它 exp 借，返回 safe ckpt）；`sync_svc_model`（/health 1.5s ckpt 不同才 POST /reload 15s）；`rest_svc`（POST /stop-engine 8s）；`stop_bridge`（只认自己 home+bridgePid；v4 /shutdown 6s+轮询 20×150ms；兜底 taskkill /pid /F）。HTTP 用 curl，无新 crate；桥本身仍是 Node。
- `cargo test` **22 passed / 0 failed / 1 ignored**（新增 bridge 2 单测：回归 home ensure_voice_ckpt 路径/config.yaml 存在、空/非法 voice→None；读 token 与离线 stop/rest/sync 安全）。**未 live 测** ensure_bridge 拉桥/adopt、/reload、/stop-engine、/shutdown/taskkill（9881 全程未监听）。
- 已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、17890/17891/9881 无监听、close-pref=tray；真实 home settings/jobs mtime 未变。安装包 **32,374,610 B = 32.37 MB（30.87 MiB）**（−13,475 B）；exe 12,518,400 B（未接线被裁同前）；安装目录 127,862,029 B = 121.94 MiB / 839 文件；node.exe 100.1 MB 仍在。
- **未切路由（不虚报）**：仍缺 Rust Learner 单例/worker/next/work/rerunWork（接本批副作用、本地/YouTube/B 站下载、prepare 事件、学完换 `.relearn-` 目录+补歌词+prune/slim、空闲 stop_bridge）、routes learn/jobs/cancel/rerun/job-remove/player/cache-clear/tidy/SSE 切换与 Node 对照、真机学歌；`DEFAULT_SVC_CONFIG` 模板未搬、bridge 文件刷新/版本变更停旧桥未搬；Batch 6/7/8 未动。报告 `docs/2026-12-22-Phase3-Batch5b-6-换声桥工具报告.md`。

### 2026-12-22 03:4x Phase 3 Batch 5b-7：Rust Learner 单例 + worker + work/rerunWork 接线，learner 路由与 SSE 切到 Rust

- 新增 `src/learner_svc.rs`（640 行）：单例 + Condvar 后台 worker（queued→running→work/rerunWork→收尾/落盘 jobs.json/队列空 stop_bridge）；`learn/rerun/cancel/remove/player/jobs_snapshot/cache_clear/cache_tidy`；work 走 本地/YouTube/B 站三路输入 + bridge 副作用 + `plan::build_plan_with_ckpt` + `prepare.py --no-lyrics` + 换 `.relearn-` 目录 + 后台 `--lyrics-only` 补歌词 + prune/slim；rerunWork 用歌曲 recipe.json 的 python/env + `--from step`。`plan.rs` 加 `build_plan_with_ckpt`/`process_env_managed`。
- `shell_http.rs`（1,619 行）：POST learn/rerun/cancel/job-remove/player/cache-clear/cache-tidy、GET jobs、GET `/api/events` SSE 直答；dirty 豁免名单加 Rust 处理的写路径。
- 真机实测：**Rust 完整学 `rust-selftest-30s.flac` 172.2s done**（11 节点全 done，convert 45.0s，`voiceEngine=dsvc` 换声成功；bridge「桥已启动（换声引擎 ddsp63）」；产物 edit 9 文件/work 188,504,561 B/mix.flac 3,135,058 B；library 34→35；audio 200 audio/flac；后台补歌词 37.6s 后 +7 句，qwen3-asr；空闲收桥 9881 关闭无残留）；debug UIA 已会唱 35 / Rust自测30秒、verify_m1 5/5。`cargo test` 22 passed 0 failed 1 ignored；已装 release verify_b5a --release 14/14（edit sanity 改新完整歌，旧 short30 已瘦身两边 409）、GET jobs deep-equal、SSE 200 头+`: connected`、verify_m1 5/5；退出无 shell/worker/pythonw/server.mjs，17890/17891/9881 closed，close-pref=tray；真实 home settings/jobs mtime 未变；回归 home 新增 `local-rust-selftest-30s` 完整、local-short30 瘦身。
- 安装包 **32,532,276 B = 32.53 MB（31.03 MiB）**（+157,666 B）；exe 13,198,336 B（+680 KB）；安装目录 128,541,933 B = 122.59 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 已知未迁：外部 `/api/sing`（shell.mjs）仍调用 Node 插件进程内 Node Learner（与 Rust Learner 状态不互通，下一批处理）；缺模型自动 prepare 未迁；/prepare /model /import voice-* settings POST tour dataset* train* 仍 Node；YouTube 下载未 live、B 站整首未端到端；真实 cancel/rerun/cache-clear/tidy/SSE 数据帧未实测；DEFAULT_SVC_CONFIG/bridge 文件刷新/uvr6/远程未迁；Batch 6/7/8 未动。报告 `docs/2026-12-22-Phase3-Batch5b-7-Learner接线报告.md`。

### 2026-12-22 03:4x Phase 3 Batch 5b-8：shell.mjs 对外 API 收尾（health/songs/sing/job/file）迁入 Rust

- `shell_http.rs`（1,959 行）：GET `/api/health`（15s 缓存串行重算，studio ready/needs + 歌库数）、GET `/api/songs`、GET `/api/job/<id>`（Rust Learner jobs）、POST `/api/sing`（歌库 norm 包含匹配→fromLibrary；BV 直接取；否则调 Node 17891 `/search` 仅搜索 + 打分规则；调 Rust Learner.learn autoplay:false）、GET `/api/file/<id>` 与 `/files/<id>[.mp3]`（mp3 直出；flac/wav 用 engine/bin/ffmpeg.exe 转 320k mp3 管道）。`/api/sing` 的外部机器人点歌现在与桌面页面共用 Rust Learner。
- `learner_svc.rs`：run_prepare_job 挂上 RunControl 后若 state 里 reason 已是「取消了」立即杀进程树（修下载/plan 阶段取消边界；实测下载阶段 cancel 只写 reason，prepare 后再 cancel 约 1s 变 failed 取消了）。
- 验证：debug 对 Node 对照 health 200 deep-equal（ready true/needs []/songs 35）、songs 35 首忽略 learnedAt 浮点 deep-equal、sing 歌库命中语义一致、空 body 400 同文案、/api/job 存在 deep-equal/不存在 404 同文案、搜索路径真命中入队 `BV1Tebw6fE71-p1`（经 Node 搜索）；release `/api/file` 与 `/files` 都 200 audio/mpeg 1,204,811 B ID3 开头；**Node 直连 /api/file 对照时 Node 宿主退出（未深查，疑 ffmpeg PATH 环境），未比对**；误入队半成品目录已删，回归 jobs 留一条 failed 记录（取消了）。
- 已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、17890/17891/9881 closed、close-pref=tray；真实 home settings/jobs mtime 未变。安装包 **32,558,251 B = 32.56 MB（31.05 MiB）**（+25,975 B）；exe 13,255,680 B；安装目录 128,599,309 B = 122.64 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 仍留 Node：`/api/version*`（旧更新链路，2.4 已定换 Tauri updater）；`/api/sing` 的按歌名搜索仍调 Node `/search`（bili::search/guessTitle 未迁；Node 搜索挂时 Rust sing 返回 404）；缺模型自动 prepare；settings/recipe/model/import/voice-*/prepare/pretrain-download/svc-model/voice-sync/train*/dataset*、tour、dataset/train；plan DEFAULT_SVC_CONFIG、bridge 文件刷新、uvr6、远程学歌；真实 rerun/cache-clear/tidy/SSE 变更帧未实测；下载阶段取消修复未重复 live 回归；Batch 6/7/8 未动。报告 `docs/2026-12-22-Phase3-Batch5b-8-对外API收尾报告.md`。

### 2026-12-22 03:5x Phase 3 Batch 6a：修音基础件（EditWorker + pitch_engine 调用 + npy/edit.json；未切路由）

- 新增 `src/editor.rs`（633 行）：`write_npy_f32`/`read_npy_f32`（f4/f8，64 字节对齐 header）；`read_edit_state`/`write_edit_state`；`run_pitch_engine`（stdout 末 200k/stderr 末 8000、最后一行 JSON、错误优先级 data.error→stderr 末 3 行→退出码、超时 300s kill）；`apply_ops_with_engine`（临时目录 raw/ops/plan/params → apply-ops → f0.npy）；`auto_tune_with_engine`（缺 raw 先 analyze 原子写回；auto 产出 plan/report 原子写回 edit/plan.npy + pitch-report.json）；`EditWorker`（Mutex 串行队列、id 关联 mpsc 回复、reply.ok/error、runtimeKey 变化重启、stderr 末 2000、单次 15 分钟超时、后台每 30s 检查 5 分钟 idle 关闭、退出文案带 stderr 末 3 行截 300）。
- `cargo test` **25 passed / 0 failed / 1 ignored**（新增 editor 3 测：npy f32/f8 往返与 edit.json 归一化；run_pitch_engine 正常/error/stderr/超时；EditWorker 串行 id 1→2 同 pid、fail→boom、换 runtime env 重启新 pid、close 无残留）。**未用真 edit_worker.py/pitch_engine.py 跑**（假脚本 + 回归引擎 python）。
- 已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、17890/17891/9881 closed、close-pref=tray；真实 home settings/jobs mtime 未变。安装包 **32,554,448 B = 32.55 MB（31.05 MiB）**（−3,803 B）；exe 13,255,680 B（未接线被裁同前）；安装目录 128,599,309 B = 122.64 MiB / 839 文件；node.exe 100.1 MB 仍在。
- **未切路由（不虚报）**：修音写路径 edit-spec / edit-phrase / edit-save / edit-auto / edit-audio?accomp / edit GET（measuring·warm）仍 Node；`studio.editRuntime` 未接；`bridge/server.mjs` 567 行 Rust 化未开始；Batch 7/8 未动。下一步 6b：接 `editor.rs` 到修音路由 + editRuntime + ensureBridge，做 Node 对照与真机修音页测试；再接换声桥 Rust 化。报告 `docs/2026-12-22-Phase3-Batch6a-修音基础件报告.md`。

### 2026-12-22 04:0x Phase 3 Batch 6b：修音写路径接线（EditWorker + pitch_engine + 换声桥联动）

- `shell_http.rs`（2,234 行）：EDIT_WORKER 单例 + idle reaper；`edit_runtime`（recipe.json managed / settings.config manual，python 取 cfg.python/rvcPython/默认，env=plan::process_env）；GET `edit`（raw 缺 → measuring 去重后台 info + 202；有 raw → 后台 warm）；GET `edit-spec`（layer 校验 → worker spec → PNG）；GET `edit-audio?accomp`（worker accomp → audio/mpeg Range）；POST `edit-phrase`（ensureBridge+ckpt 同步；f0 或 ops 经 pitch_engine apply-ops；start/end 截 60s；worker phrase）；POST `edit-save`（key clamp ±24、写 edit.json、worker save、异步 stopBridge）；POST `edit-auto`（params→auto_tune_with_engine→plan b64+report）。`editor.rs` WorkerRuntime 加 cfg 字段 + Clone；`plan.rs` 公开 process_env。
- 真机实测（回归 home local-rust-selftest-30s）：GET edit 200 frames 3010；edit-spec PNG 366,758 B 6.41s；accomp mp3 751,939 B 0.43s；edit-auto 200 3.75s（plan 16,056 b64）；**edit-phrase 首版 500 → 查桥日志发现引擎用默认 exp/xiaoman63 缺 config.yaml → 加 ensure_voice_ckpt+sync_svc_model 后 200 47.44s（首次含加载引擎，renderSec 1.54，phrase.wav 740,920 B RIFF）**；**edit-save 200 11.3s（mix.flac 3,135,058→3,115,401 B，/audio 立即新大小，edit.json 重写，后台收桥）**；修音页 UI 正常打开（标题/整首升降调/一键自动修音/保存并重唱/音高编辑画布/选择画线擦除/背景频谱/歌词句列表）。
- 已装 release：`verify_b5a.py --release` 14/14、edit-spec dry 200 PNG 320,268 B 6.7s、edit-phrase 缺 f0 400「要渲染哪一段？」、`verify_m1.ps1` 5/5；`cargo test` 25 passed 0 failed 1 ignored；退出无 shell/edit_worker/pythonw/shell.mjs/server.mjs，17890/17891/9881/9902 closed，close-pref=tray；真实 home settings/jobs mtime 未变。安装包 **32,582,740 B = 32.58 MB（31.07 MiB）**（+28,292 B）；exe 13,309,440 B；安装目录 128,653,037 B = 122.69 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 未验：写路由无 Node md5 对照；measuring 路径、auto 带 params、phrase/save 走 ops 分支、非零 key、manual 模式、15 分钟超时/5 分钟 idle 仅单测。**换声桥本体仍是 Node `bridge/server.mjs`（Batch 6 另一半未开始）**；其它未迁照旧（自动 prepare、settings/voice/model/import/train*、/api/version*、/api/sing 搜索调 Node /search、DEFAULT_SVC_CONFIG、bridge 文件刷新、uvr6、远程学歌）；Batch 7/8 未动。报告 `docs/2026-12-22-Phase3-Batch6b-修音写路径报告.md`。

### 2026-12-22 04:0x Phase 3 Batch 5b-9：Rust B 站搜索（bili::search + guessTitle）接入 /api/sing，去掉 Node /search 依赖

- `bili.rs`（531 行）：`search(query, page, retry)`（WBI 签名 search/type；`code!=0` 或空结果清会话等 1.2s 重试一次；≤20 条 `{bvid,title,up,durationSec,views,cover}`）、`guess_title`（搜索词命中优先/去括号/去中英文关键词/《》「」优先/截 40）；单测 `guess_title_rules` + ignored `live_search_returns_hits`。
- `shell_http.rs`（2,202 行）：`handle_sing` 搜索闭包改调 `bili::search(term,1,true)`；删除不再用的 `node_plugin_post_json`。
- 验证：`cargo test` **26 passed / 0 failed / 2 ignored**；live 搜索单测 **1 passed**（0.66s，首条 BV1Bs421T7Ka 张靓颖《我们说好的》272s 1249142 播放）；release `/api/sing`「我们说好的 张靓颖」0.03s 歌库命中 fromLibrary；「不存在的随机测试歌名xyz123」0.64s 经 Rust 搜索入队 `BV1Tebw6fE71-p1` queued，随后一次 cancel → 5.6s failed 取消了（6b 取消修复生效），半成品目录已删、回归 jobs 留 failed 记录；release `verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、17890/17891/9881/9902 closed、close-pref=tray；真实 home settings/jobs mtime 未变。安装包 **32,595,133 B = 32.60 MB（31.09 MiB）**（+12,393 B）；exe 13,364,736 B；安装目录 128,708,333 B = 122.75 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 未做：`guess_title` 仅单测（原 TS `/api/sing` 也用原标题）；未做两路搜索结果逐条比对；**换声桥 `bridge/server.mjs`（567 行）本轮只通读分析，Rust 化未开始**（下一步 6c：`svc_bridge.rs` 重写 /health /adopt /stop-engine /shutdown /reload /f0 /convert + DDSP 6844/F0 6845 子进程 + 串行队列 + idle 看门狗 + EADDRINUSE 复用）；Batch 7/8 未动。报告 `docs/2026-12-22-Phase3-Batch5b-9-Rust搜索报告.md`。

### 2026-12-22 04:0x Phase 3 Batch 6c-1：换声桥纯逻辑基础件（svc_bridge.rs；未接线，桥仍是 Node）

- 新增 `src/svc_bridge.rs`（432 行）：`BridgeConfig::from_home`（env 推导；ENGINE 6844 / F0 6845 / idle 600000 / f0_idle 60000 / load_wait 240000 / CKPT_ROOTS / 版本 4）；`load_token`（env 优先、48 位 hex、create_new 原子写、EEXIST 重读≤3 次、空白文件不覆盖）；`ckpt_allowed`+`resolve_path`（仅 .pt/.pth、大小写不敏感、词法解 `..`、roots 内防前缀误放行）；`pid_alive`（Windows kernel32 OpenProcess+GetExitCodeProcess==259；非 Windows /proc）；`parse_multipart`（--boundary 切块、去尾 \r\n、name、二进制安全）；`build_engine_body`（字段+sample audio/wav+结尾）；`convert_fields`（固定字段 + 可选 f0/inferStep）；`new_boundary`/`now_ms`/`idle_stop_due`/`idle_tick`。
- `cargo test` **30 passed / 0 failed / 2 ignored**（新增 svc_bridge 4 测：token；ckpt 白名单正反例；multipart roundtrip 8 字段+512B 二进制 payload 与桥入参；idle 边界与 pid_alive）。
- 已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、17890/17891/9881/9902 closed、close-pref=tray；真实 home settings/jobs mtime 未变；本轮未跑学歌/修音/搜索。安装包 **32,594,570 B = 32.59 MB（31.08 MiB）**（−563 B 波动）；exe 13,364,736 B（未接线被裁同前）；安装目录 128,708,333 B = 122.75 MiB / 839 文件；node.exe 100.1 MB 仍在。
- **未接线**：`bridge.rs::ensure_bridge` 仍用 node.exe 起 `bridge/server.mjs`，`stop_bridge` 仍走它；`svc_bridge.rs` 未被运行时调用。下一步 6c-2：Rust 常驻桥 HTTP 服务（9881 起/端口复用或 ++/token/各路由/子进程管理/串行队列/multipart 转发/idle 与 PARENTS 看门狗）+ `ensure_bridge` 切换 + 真机学歌修音验证。报告 `docs/2026-12-22-Phase3-Batch6c-1-桥基础件报告.md`。

### 2026-12-22 04:1x Phase 3 Batch 6c-2：Rust 常驻换声桥接通，ensure_bridge 起 Rust 桥，真机修音通过

- 同一 exe 加 `--svc-bridge <home>` 模式（`main.rs` 在 Tauri 前拦截）；`svc_bridge.rs` 432→1,366 行：常驻 HTTP 服务（自写请求解析/100-continue/Content-Length/chunked；token 鉴权除 /health）、路由 `/health` `/adopt` `/stop-engine` `/shutdown` `/reload` `/f0` `/convert`、DSVC 引擎 6844 与 F0 6845 子进程（dsvc_py -u 脚本 cwd=dsvc_home、stdout/stderr→engine.log、探活复用/加载轮询/退出超时文案）、`enqueue` 串行队列 busy 计数、30s idle 线程（引擎 10 分钟 / F0 60 秒）、子进程退出监视 1s、PARENTS 看门狗、EADDRINUSE 探已有桥复用或端口+1。
- `bridge.rs`（289 行）：`ensure_bridge` 改用 `current_exe() --svc-bridge <dst>`（不再起 node server.mjs），仍复用运行中的 v4 桥并 `/adopt`；`stop_bridge` 未变。
- **实测**：debug 直跑 Rust 桥 health 200 字段齐全、无 token `/reload` 401、空 ckpt/不存在/白名单 400 文案、合法 ckpt 200 且 health 更新、adopt bad 400/ok 200 parentPids、stop-engine 200、shutdown 退出；脱离父 shell 启动的桥约 2s 被看门狗收掉；`/f0` 直调 200 35.93s 输出 1,959 B JSON（f0 service ready 19,622ms，f0 ok bytes=740,920）。**release 真机**：`ensure_bridge` 起 `xiaoman-rust-shell.exe --svc-bridge`，日志 listening 9881 → switch model → convert in bytes=16044 warm=false → engine starting → engine ready 21,603ms → convert ok 44,144 B ms=43,530（含加载）→ convert in bytes=134,444 f0=1928 warm=true → convert ok 370,484 B ms=1,499；热态 `edit-phrase` 200 1.66s `{start:0.4,end:4.6,renderSec:1.33}`，phrase.wav 740,920 B RIFF md5 `ca218d7c…`；`edit-save` 200 11.62s `{sec:11.1}`，convert ok 2,654,252 B ms=9,967，mix.flac 3,115,401→3,115,651 B，日志 shutdown requested → stopping engine pid=18600 → stopping f0 → 退出，9881/6844/6845 关闭无残留。
- 已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；`cargo test` 30 passed 0 failed 2 ignored 编译 0 警告；退出无壳/桥/worker/node server.mjs/shell.mjs，close-pref=tray；真实 home settings/jobs mtime 未变。安装包 **32,631,790 B = 32.63 MB（31.12 MiB）**（+37,220 B）；exe 13,601,280 B（+236,544 B）；安装目录 128,944,877 B = 122.97 MiB / 839 文件；node.exe 100.1 MB 仍在（已不由 ensure_bridge 启动）。
- 未验：完整 30 秒学歌 prepare.py 本轮未再跑（修音经 Rust 桥真机通过 + `/f0` curl 直测）；idle 10min/60s、EADDRINUSE 复用/换口、chunked 请求、`/f0` 缺 f0_server.py 回退引擎、子进程意外退出监视、inferStep 参数、adopt 重复 pid、`/stop-engine` 无引擎空等 ~3.6s 未 live；旧运行中的 Node v4 桥仍会被复用；`ensure_bridge` 仍要求 server.mjs 存在；其它未迁照旧；Batch 7/8 未动。报告 `docs/2026-12-22-Phase3-Batch6c-2-Rust换声桥报告.md`。

### 2026-12-22 04:1x Phase 3 Batch 6c-3：完整 30 秒学歌经 Rust 换声桥回归通过（未改代码未重打包）

- release 对《Rust自测30秒》`learn {relearn:true}` → `local-rust-selftest-30s` **169,818 ms done**（label 学会了，progress 1.0），11 节点全 done（0.09 / 30.001 / 24.4 / 20.799 / 35.747 / 44.437 / 0.163 / 0.129 / 1.798 / 3.064 / 0.002 秒）。
- Rust 桥全程日志：listening 9881 → switch model stopping engine → ckpt -> model.pth → f0 service starting → f0 ready in 14,607ms → f0 ok bytes=963,022 → convert in bytes=10,616,920 f0=13,832 warm=false → engine starting → engine ready in 19,104ms → convert ok bytes=2,654,252 ms=43,895 → stopped by request stopping engine pid=10060 / f0 pid=16196 → shutdown requested → bridge shutdown → 9881 关闭无残留。
- 产物：`voiceEngine=dsvc`、durationSec 30.09、mix.flac **3,136,234 B** audio/flac 200、edit 9 文件、work 188,504,561 B、GET edit 200 frames 3010 layers 6、library 35 首；后台补歌词约 36.6s 后写入 7 句（qwen3-asr），pythonw 自行退出。
- 已装 release：`verify_b5a.py --release` 14/14（edit 两边 32,381 B 同长）、`verify_m1.ps1` 5/5；关闭后无壳/桥/worker/引擎/F0 进程，17890/17891/9881/6844/6845 全关，close-pref=tray；真实 home settings.json（02:03:24，2731 B）/jobs.json（12-21 03:00:27，18323 B）未变；回归 home 仅《Rust自测30秒》重新学会（mix.flac/edit/work/song.json 等重写、桥日志/lyrics-spawn.log/jobs.json 更新，仍 35 首）。
- 未重打包：安装包仍 6c-2 32,631,790 B = 32.63 MB（31.12 MiB）；exe 13,601,280 B；安装目录 128,944,877 B = 122.97 MiB / 839 文件；node.exe 100.1 MB 仍在（未启动）。未验照旧：idle 10min/60s、EADDRINUSE 复用/换口、chunked 请求、/f0 缺 f0_server 回退、子进程意外退出监视、inferStep、adopt 重复 pid；旧运行中 Node v4 桥仍复用；ensure_bridge 仍要求 server.mjs 存在；其它未迁照旧；Batch 7/8 未动。报告 `docs/2026-12-22-Phase3-Batch6c-3-学歌经Rust桥回归报告.md`。

### 2026-12-22 04:2x Phase 3 Batch 7a：两轨翻唱（two-track / two-track-status）迁入 Rust 并真机通过

- `shell_http.rs`（2,306 行）：POST `/two-track`（vocals/inst 存在校验、title 校验、ensure_bridge_for_edit、id=`two-<slug>`、songsDir 建目录、后台 `python -u cover_two.py --vocals --inst --title --outdir --key` cwd=歌目录 env=managed 隐藏窗口、返回 `{ok,id}`、线程 wait 后 `stop_bridge` 收桥）；GET `/two-track-status`（valid_id 校验、读 status.json：空 waiting/排队中、可解析原文返回、解析失败 running/换声中）；dirty 豁免加 two-track。
- 真机（已装 release、回归 home）：`{vocals: edit/vocals.mp3, inst: edit/inst.mp3, title: 两轨测试, key: 0}` → **200 6.26s** `{id:"two-两轨测试"}`；轮询 running/换成她的声音 → **约 44.0s done/换好了**；产物 `songs/two-两轨测试/`：mix.mp3 **752,012 B**（ID3）、song.json `voiceEngine:dsvc source:two-track steps:[convert,mix]`、status.json done；Rust 桥日志 listening → switch model → ckpt → convert in bytes=5,308,494 → engine ready 19,590ms → convert ok 2,654,252 B ms=46,968 → shutdown requested → stopping engine pid=20380 → 9881 关闭无残留；library 35→36 含 `two-两轨测试`，`/api/songs` 36。
- 边界验证：status 未知 id → waiting/排队中；`id=../x` → 400 bad id；缺文件 → 400 没找到这两个音频文件。`cargo test` 30 passed 0 failed 2 ignored；release `verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；关闭无残留、端口全关、close-pref=tray；真实 home settings/jobs mtime 未变；回归 home 新增两轨歌（36 首）。安装包 **32,655,060 B = 32.66 MB（31.14 MiB）**（+23,270 B）；exe 13,694,976 B（+93,696 B）；安装目录 129,038,573 B = 123.06 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 未验：两轨非零 key、空 title 400 live、cover_two.py 失败路径 failed 文案/收桥、两轨 UI 点按、flac/wav 输入（本轮 mp3 stems）。Batch 7 其余仍 Node：训练 train/train-start/train-stop、数据集 dataset/dataset-start/dataset-stop、setup.install/pretrain-download、voice-*/svc-model/model/import/prepare 等；其它未迁照旧；Batch 8 未动。报告 `docs/2026-12-22-Phase3-Batch7a-两轨翻唱报告.md`。

### 2026-12-22 04:3x Phase 3 Batch 7b：训练/数据集纯逻辑基础件（trainer.rs；未接线）

- 新增 `src/trainer.rs`（433 行）：`patch_yaml`（每个 key 只替换第一条 `^\s*key:.*$`，保留缩进/CRLF，嵌套同名 key 不改，缺 key 不追加）；`parse_step`（`step[:\s]+(\d+)` 大小写不敏感，`step45` 不算）；`label_from_log`（step 优先、否则 epoch，命中 `训练中：<匹配串>` 否则 `训练中`）；`ckpt_names`/`latest_ckpt`（仅 `^model_\d+\.pt$`，数值排序取最大、排除 baseline）；`collect_wavs`（下钻≤2 层、`.wav` 大小写不敏感）；`dataset_restore`（running 存档→failed +「上次拆干声被打断了，重新点一次就行」+ endedAt）；`dataset_apply_line`（tail 截 200 末 4 行；done/file/slice 事件；stepName 映射；file done→下一个；空→切段；done 返回 true）。
- `cargo test` **34 passed / 0 failed / 2 ignored**，编译 0 警告（新增 trainer 4 测：parse_step/label 规则；patch_yaml 首行与嵌套/CRLF；ckpt 数值排序/baseline/干扰项 + collect_wavs 三层与大小写；dataset_restore 与事件归约）。
- 已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、17890/17891/9881/6844/6845 关闭、close-pref=tray；真实 home settings/jobs mtime 未变；本轮没跑业务，回归 home 无新增改动。安装包 **32,653,134 B = 32.65 MB（31.14 MiB）**（−1,926 B 波动）；exe 13,694,976 B（未接线被裁同前）；安装目录 129,038,573 B = 123.06 MiB / 839 文件；node.exe 100.1 MB 仍在。
- **未接线**：`trainer.rs` 未被运行时调用，训练/数据集路由仍全部 Node；7c 待做 Trainer 常驻（队列/子进程/日志按行/tail 6/step 更新/6 小时超时/取消 taskkill/保存点 label/train-jobs.json 恢复/baseline/模板改写）与 DatasetPrep 常驻（.dataset-job.json/start 校验/子进程/事件归约/stop/退出收尾）+ 路由切换 + 回归；之后 setup.install 等长流程；Batch 8 未动。报告 `docs/2026-12-22-Phase3-Batch7b-训练数据集基础件报告.md`。

### 2026-12-22 04:3x Phase 3 Batch 7c：训练配置 / 模型名 / 底模表基础件（trainer.rs 637 行；仍未接线）

- `trainer.rs` 433→637 行：`PretrainPack`+`PRETRAIN_PACKS`（7 包，未知回退 6x512_10x2048）；`batch_for_pack`（≥2048→30 / ≥1024→48 / 否则 64）；`train_interval_val`（epochs≥100→max(50,epochs/10)，否则 5）；`train_steps_per_epoch`；`build_train_cfg`（按 TS 顺序 patch train_path/valid_path/expdir 反斜杠→`/`/device 单引号/infer_step 25 → epochs/interval_val/四组通道层数/`f0_extractor 'fcpe'`/f0_min、f0_max 四舍五入/batch_size/lr 0.0002/cache_all_data false；每 key 只改第一处、缺 key 不追加）；`sanitize_model_name`（trim、非法连续段→`-`、保留中文等、去首尾点、拒绝空/点/保留名 con prn aux nul com1-9 lpt1-9）；`next_voice_name`（目录不存在或没有 model_*.pt 的 voice-N 复用）；`restore_train_jobs`（queued/preparing/training→failed「上次训练被打断了」，非数组空）。
- `cargo test` **36 passed / 0 failed / 2 ignored**，编译 0 警告（新增 2 测：17-key 模板逐字符断言、Windows 中文反斜杠 expdir→`/`、device 单引号、pack 2048/batch 30、epochs 200/interval 50、f0 65.4→65、800.6→801、小 epochs→5、pack1024→batch48、缺 key 不追加；模型名各种非法/保留名、next_voice_name 空目录复用与递增、restore_train_jobs 各状态）。
- 已装 release：`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、端口全关、close-pref=tray；真实 home settings/jobs mtime 未变；本轮未跑业务，回归 home 无新增改动。安装包 **32,649,204 B = 32.65 MB（31.14 MiB）**（−3,930 B 波动）；exe 13,694,976 B（未接线被裁同前）；安装目录 129,038,573 B = 123.06 MiB / 839 文件；node.exe 100.1 MB 仍在。
- **未接线**：`trainer.rs` 未被运行时调用，训练/数据集路由仍全部 Node；7d 待做 Trainer 常驻（start 校验/outDir 防穿越/train-jobs.json/单任务线程/数据切分/写 config.yaml 用 build_train_cfg/model_0.pt 种子与 .seed-pack/官方补丁/两个子进程与日志 tail/6 小时超时/取消/收尾 onDone/孤儿恢复）与 DatasetPrep（datasetPlan/start 校验/.dataset-job.json/子进程/事件归约/GET dataset 回退）接线与回归；之后 setup.install 等；Batch 8 未动。报告 `docs/2026-12-22-Phase3-Batch7c-训练配置基础件报告.md`。

### 2026-12-22 04:3x Phase 3 Batch 7d：DatasetPrep 迁入 Rust，dataset / dataset-start / dataset-stop 切到 Rust

- 新增 `src/dataset_svc.rs`（431 行）：启动读 `.dataset-job.json` + `dataset_restore`；`snapshot`（内存 job 或扫最新 corpus-* 数 seg-N.wav 回退）；`start` 校验（running 互斥、src 非空/存在、minSec 2/maxSec 12 区间、out 默认 corpus-MMDD 且拒根/父目录、手动模式/uvr6 拒绝）；datasetPlan 复用 `plan::build_plan` 把配置写到 `out/dataset.json`；起 `python -u dataset.py …`（stdout/stderr 逐行喂 `trainer::dataset_apply_line`，done 落盘；退出按 code 收尾；spawn 失败写 failed）；`stop` taskkill /T /F + failed「已停止」。
- `shell_http.rs`（2,316 行）：GET `/dataset`、POST `/dataset-start`、POST `/dataset-stop` 直答；dirty 豁免加 dataset-start/dataset-stop。
- 真机：校验文案全对；slice job `ds-1a29a4fb8e8-2978` running→done/完成（约 3.9s，index 1/1，name rust-selftest-30s.flac），running 互斥 400「上一批还在处理」生效；`.dataset-job.json` 写入一致。**输入用整曲 mix.flac，dataset.py 质量过滤把段全丢了：segs 0、输出只有 dataset.json，未验证到 seg-*.wav 正例**。
- ⚠️ 回归 home 的 `voices` 是指向真实 home voices 的既有 Junction：本轮测试在真实 home 新建了 `voices/x/dataset.json` 并覆写了 `voices/train/.dataset-job.json`（旧失败任务记录）；已删除 `voices/x` 与被覆写的 `.dataset-job.json`（非恢复旧内容；之后靠磁盘回退 corpus-1207）。真实 home settings.json/jobs.json mtime 未变；voices 目录 mtime 变为 4:34:33。**下一步需先把回归 home 的 voices Junction 换成独立目录再测训练/数据集**。
- `cargo test` 36 passed 0 failed 2 ignored；release `verify_b5a.py --release` 14/14；`verify_m1.ps1` 第一次 3/5，关闭重启复跑 5/5 PASS（未复现的 UIA 波动）；退出无残留、端口全关、close-pref=tray。安装包 **32,669,539 B = 32.67 MB（31.16 MiB）**（+20,335 B）；exe 13,726,720 B（+31,744 B）；安装目录 129,070,317 B = 123.09 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 未验：seg 正例、song/clean 模式、dereverb 默认 true、stop/taskkill、磁盘回退 live、重启恢复、dataset UI；训练路由（train/train-start/train-stop）仍 Node、`trainer.rs` 仍纯逻辑未接线；Batch 8 未动。报告 `docs/2026-12-22-Phase3-Batch7d-数据集Rust接线报告.md`。

### 2026-12-22 04:3x Phase 3 Batch 7d 补测：回归 home voices 隔离 + dataset slice 正例产出 8 段（未改代码未重打包）

- 回归 home `voices` 旧 Junction（→真实 home voices）用 .NET Directory.Delete 只删链接；新建独立 `voices/train`，`voices/xiaoman-dsvc`、`voices/model_1200-mxak7wdb` 改成指向真实模型的只读 Junction；真实 home voices 模型与 train/corpus-1207 完好。
- 隔离后真机 slice 正例：POST dataset-start `{mode:slice, src:…/edit/dry.flac, out:…/voices/train/corpus-b7d-test, minSec:1, maxSec:6, dereverb:false}` → 200 1.57s（job `ds-1a29a52a109-495c`）；3.6s running/切段/segs 0 → **7.6s done/完成/segs 8**（index 1/1，name dry.flac）；输出 `dataset.json` + `seg-0001.wav…seg-0008.wav`；状态文件写在回归 home voices/train，真实 home 同名状态与 voices/x 都不存在；关闭后清理回归测试语料与状态文件，回归 voices/train 为空，真实 home voices/train 仍 `corpus-1207`。
- `verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；退出无残留、close-pref=tray；真实 home settings.json（02:03:24，2731 B）/jobs.json（12-21 03:00:27，18323 B）/voices mtime 本轮未变。安装包沿用 32,669,539 B = 32.67 MB（31.16 MiB），exe 13,726,720 B，安装目录 129,070,317 B = 123.09 MiB / 839 文件。
- 未做：回归模型 Junction 仍只读引用真实模型（训练 onDone 若在回归测需确认不写真实模型）；song/clean 模式、dereverb 默认 true、stop、磁盘回退 live 未测；训练路由仍 Node、`trainer.rs` 未接线；下一步 7e Trainer 常驻接线；Batch 8 未动。报告 `docs/2026-12-22-Phase3-Batch7d-补测-voices隔离与切段正例报告.md`。

### 2026-12-22 04:4x Phase 3 Batch 7e：Trainer 常驻迁入 Rust，train / train-start / train-stop 切到 Rust

- 新增 `src/training_svc.rs`（606 行）：读/写 `svc/train-jobs.json` + `restore_train_jobs`；选 python（manual 用 settings.python，否则 engine/venv）；device 环境变量或 PowerShell 显卡名启发式；`start` 校验（datasetDir、name→voice-N、`sanitize_model_name`、jobDir 直属 baseRoot、baseline）；线程 `run` 串行：检查 svc 脚本、collect_wavs<3 报错、切分 `train/audio` 90% / `val/audio` 10% 硬链接或复制 `0001-name`、`build_train_cfg` 写 `config.yaml`、幂等补丁 `logger/utils.py` 与 `ddsp/vocoder.py`、`pretrain/<pack>.pt`→`model_0.pt`+`.seed-pack`+baseline、`preprocess_one.py|preprocess.py` 子进程（preprocess.log）→ `train_reflow.py`（train.log）→ `latest_ckpt` 写「练好了：…」或没到保存点提示；`feed_line` tail 末 6 行、训练中 parse_step/label_from_log；`spawn_log` 6 小时超时 taskkill /T /F；`stop` taskkill + failed「已取消/你自己取消的」；`snapshot` 孤儿按日志 mtime≤180 秒恢复或转 failed 中断。
- `shell_http.rs`（2,326 行）：GET `/train`、POST `/train-start`（缺 datasetDir 取最新 corpus-* 或报错）、POST `/train-stop` 直答；dirty 豁免加 train-start/train-stop。
- **onDone 自动导入她的声音/改 settings/桥 reload 本批未迁**（训练完只更新 job 状态，ckpt 留在 job.dir）。
- 假 home（`F:/Xiaoman/tmp/b7e-fake-home`，不碰真实/回归业务）真机：校验文案（无语料/目录不存在/CON 非法名）；`my-voice` epochs5 f0 65-800 → queued→preparing 准备数据→预处理（4 段）→training step0 steps5→step2→step3→**done 练好了：model_12.pt**（约 4s，baseline [model_0.pt]）；tail 6 行；job dir `.seed-pack config.yaml model_0.pt model_5.pt model_12.pt preprocess.log train.log`；train/audio `0001-a.wav 0002-b.wav 0003-c.wav`、val/audio `0004-d.wav`；cfg `expdir …/exp/my-voice, device 'cuda', epochs 5, interval_val 5, n_chans 2048, f0_min 65, f0_max 800, batch_size 30, lr 0.0002, cache_all_data false`；`.seed-pack ddsp6.3_6x512_10x2048`；`train-jobs.json` 写入。取消：`long-voice` epochs50 → training step1 steps50 → train-stop 200 ok → failed/已取消/你自己取消的；再次 stop `{ok:false}`。
- 已装 release（回归 home）：GET train 200 读到旧训练历史（回归 `svc` 也是 Junction→真实 home svc，只读；真实 `svc/train-jobs.json` mtime 12/6 0:09:24 6162 B 未变）；`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5；`cargo test` 36 passed 0 failed 2 ignored，编译 0 警告；退出无残留、端口全关、close-pref=tray；真实 home settings.json/jobs.json/voices/svc train-jobs mtime 未变。安装包 **32,712,927 B = 32.71 MB（31.20 MiB）**（+43,388 B）；exe 13,932,544 B（+205,824 B）；安装目录 129,276,136 B = 123.29 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 未验/边界：onDone 未迁；未跑真实 DDSP 训练（假脚本）；补丁/旧 .seed-pack 切包/6h 超时/preprocess.py 回退/自动 corpus 成功路径/孤儿 snapshot live 未测；device 启发式；回归 home `svc`/`engine`/`voices` 模型多为 Junction→真实 home，真机训练必须用独立假 home 或先隔离 svc；其它未迁照旧；Batch 8 未动。报告 `docs/2026-12-22-Phase3-Batch7e-训练常驻Rust报告.md`。

### 2026-12-22 04:5x Phase 3 Batch 7f：onDone 自动导入声音 / 改 settings / 桥 reload 迁完 + 修 Rust 桥 ckpt 白名单 `\?\` 前缀 bug

- `training_svc.rs`（768 行）：`DEFAULT_SVC_CONFIG`、`new_voice_id`、`import_voice`（复制 model.pth + 同目录 `.index` 同名/唯一/包含匹配 + voice.json）、`to_bridge_exp`（硬链接/复制进 svc/exp/voice-import/<id>/model.pth；config.yaml 缺→源同目录→借 exp 其它目录→默认模板）、`auto_import_voice`（settings.voice / paths.svcCkpt → normalize_settings 写 settings.json → ensure_bridge → sync_svc_model `/reload`；错误忽略）；`run_inner` done 后有 ckpt 就调用。
- `svc_bridge.rs`：`BridgeConfig::from_home` 的 canonicalize 结果去掉 Windows `\?\` 前缀（修 `/reload` 白名单把 `\?\F:\…\svc\exp` 与普通盘符 safe 比较失败 → 400）。
- 假 home2 真机（`F:/Xiaoman/tmp/b7f-fake-home`，假脚本产出 16 B `model_8.pt`）：修前导入/改 settings/起桥成功但 reload 400；修后第二次训练 → `voices/model_8-mxxqvm14/model.pth + voice.json`、`settings.voice=model_8-mxxqvm14`、`paths.svcCkpt=…\voice-import\model_8-mxxqvm14\model.pth`（存在，旁边 config.yaml 已借到）、桥 9881 `/health ckpt` 匹配 true、`model:"model.pth"`、日志 `switch model，stopping engine`。
- 已装 release（回归 home）：第一次 `verify_b5a.py --release` 11/14（3 项失败，edit Node 侧 409；关闭后残留 Node shell.mjs PID 19776 监听 17891，已手动结束本次测试残留）；清理重启同一安装包后 `verify_b5a.py --release` **14/14**、`verify_m1.ps1` **5/5 PASS**；退出无残留、端口全关、close-pref=tray。`cargo test` 36 passed 0 failed 2 ignored，编译 0 警告；真实 home settings.json/jobs.json/voices/svc train-jobs mtime 未变。安装包 **32,718,520 B = 32.72 MB（31.20 MiB）**（+5,593 B）；exe 13,902,336 B（−30,208 B）；安装目录 129,245,928 B = 123.26 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 未验/边界：真实 DDSP 训练仍未跑（假 16B 模型）；onDone 的 `.index` 分支/源 config 复制/DEFAULT_SVC_CONFIG 回退/真实完整 settings 规范化/真桥+真模型 onDone 未验；去前缀改动后未重跑整首学歌修音回归；首次 release 11/14 与残留 Node 宿主未定位根因；回归 home `svc`/`engine`/`voices` 模型仍 Junction→真实 home，真机训练需独立假 home 或先隔离 svc；其它未迁照旧；Batch 8 未动。报告 `docs/2026-12-22-Phase3-Batch7f-onDone自动导入报告.md`。

### 2026-12-22 05:0x Phase 3 Batch 7g：声音列表与换声桥模型 7 条路由迁入 Rust（voice-sync/check/import/use/remove/rename/svc-model）

- 新增 `src/voices_svc.rs`（370 行），`shell_http.rs`（2,367 行）直答这 7 条 POST；dirty 豁免补上；`training_svc.rs` 的 `new_voice_id`/`import_voice`/`to_bridge_exp` 改 `pub(crate)` 复用。
- 功能：`voice-check`（inspect_ckpt.py，90 秒超时，kind 或 unknown）；`voice-sync`（查自有桥 /health→ckpt；已有同名/同大小声音→true；否则导入）；`voice-import`（导入→toBridgeExp→settings.voice/svcCkpt→save→syncSvcModel→inspect→{ok,id,kind}）；`voice-use`（voice=id/null、svcCkpt=toBridgeExp 或空、save、sync、回 ckpt）；`voice-remove`（仅删带 voice.json+model.pth 的音色目录；非法/非音色 400；删当前选中则清 voice/svcCkpt）；`voice-rename`（voice.json name 截 40 字）；`svc-model`（认领/导入声音、toBridgeExp、改 settings、ensureBridge、POST /reload 合并响应、失败文案同 TS）。
- 假 home2 真机全过：svc-model 新模型 → 200 6.14s `{ok:true,warm:false,ckpt:…new-model\model.pth}`，voices 新增 `new-model-mxxr63un`，settings 同步；voice-sync 桥未起 false / 起后 true；voice-check 假模型 kind unknown、缺 path 400；voice-import `{id:"voice-mxxr68la",kind:"unknown"}`；rename 截 40；voice-use 回旧 id ckpt 正确；remove `train`/`../x` 400 声音 id 不合法、空目录 400 这个目录不是音色、删导入音色成功、删当前选中后 voice=null/svcCkpt=""。
- 已装 release：前两次 11/14 与残留 Node 的根因定位为更早假 home2 debug 遗留的 Node 宿主（17891 `/status dataDir` 指向 b7f-fake-home；导致 edit 409、settings 1281B）——清掉 PID 18884 并确认 17890/17891 都回归 home 后 `verify_b5a.py --release` **14/14**、`verify_m1.ps1` **5/5 PASS**；关闭无残留、端口全关、close-pref=tray。`cargo test` 36 passed 0 failed 2 ignored，编译 0 警告；真实 home settings.json/jobs.json/voices/svc train-jobs mtime 未变。安装包 **32,738,227 B = 32.74 MB（31.22 MiB）**（+19,707 B）；exe 14,039,552 B（+137,216 B）；安装目录 129,383,144 B = 123.39 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 未验/边界：svc-model 未用 inode（canonicalize 路径+大小；硬链接不同路径会重复导入）；voice-check/import 只用假模型（unknown）、无 .index 目录；voice-remove 仅假 home；voice-sync 仅假桥两态；仍 Node：model/import/reveal/open-dir/open-song-dir/prepare/pretrain-download/recipe/settings POST/voice 上传、setup.install 长流程；Batch 8 未动。报告 `docs/2026-12-22-Phase3-Batch7g-声音路由Rust报告.md`。

### 2026-12-22 05:0x Phase 3 Batch 8a：reveal / open-dir / open-song-dir 迁入 Rust（setup/目录类长流程前哨）

- `shell_http.rs`（2,475 行）：POST `reveal`（限 dataDir 内，词法越界 403「只能打开插件自己的数据目录」）、`open-dir`（which 枚举映射，不存在 404「目录不存在：dir」）、`open-song-dir`（id 非法 400「歌曲 id 不对」，不存在 404「这首歌的目录不存在」）；explorer.exe 隐藏 spawn；dirty 豁免补三条。
- release 实测（回归 home，先确认 17890/17891 dataDir 一致）：reveal `F:/Windows/System32` → 403、reveal `…/dsh-xiaoman-cover/../../..` → 403；open-song-dir `../x` → 400、`no-such-song-xyz` → 404；`verify_b5a.py --release` 14/14、`verify_m1.ps1` 5/5、`cargo test` 36 passed 0 failed 2 ignored，编译 0 警告；关闭无残留、端口全关、close-pref=tray；真实 home settings/jobs mtime 未变。安装包 **32,744,261 B = 32.74 MB（31.23 MiB）**（+6,034 B）；exe 14,064,640 B；安装目录 129,408,237 B = 123.41 MiB / 839 文件；node.exe 100.1 MB 仍在。
- 未验：成功路径真的弹 explorer 窗口未点开；setup.install 本体（setup.ts / setup/bridge.ts / installers.ts / runtime.ts 共 ~1200 行）未开始；pretrain-download/prepare/model/import/recipe POST/settings POST 仍 Node；其它未迁照旧；Batch 8 未动。报告 `docs/2026-12-22-Phase3-Batch8a-目录打开路由报告.md`。

### 2026-12-22 05:1x Phase 3 Batch 8b/8c：setup_base.rs + pretrain-download 接 Rust（简版 curl+torch）

- `setup_base.rs`（~145 行）：SETUP_STEPS 15 初始步骤、PRETRAIN_SIZES 7 包大小、pretrain_urls、pretrain_size_for/pretrain_size_ok（±64KiB）、pretrain_state(home)。
- `setup_svc.rs`（~130 行）+ `POST /pretrain-download` 直答：缺 id → 400「缺 id」；后台去重；未知 id 记日志「不认识底模 id，跳过」；缺 vocoder.py 跳过；已合格「已经在了」；curl.exe 逐源下载 `sf_dlc` 校验大小 ±64KiB → engine/venv python torch.load(weights_only=False) 取 model_0.pt → staged 校验 → rename 到 svc/pretrain/<id>.pt；日志 setup-pretrain.log。未迁分片多源测速/SHA256/默认音色/OpenTune/Asr/Sep/setup.install 主状态机。
- `cargo test` 38 passed 0 failed 2 ignored，编译 0 警告；release：`pretrain-download {}` → 400 缺 id；`{id:nope}` → 200 {ok:true,started:true} + 日志「不认识底模 nope，跳过」；`verify_b5a.py --release` 14/14；退出端口关 close-pref=tray。**未实测真实下载/解包**。安装包 32,751,600 B = 32.75 MB（31.23 MiB）；exe 14,072,320 B；node.exe 100.1 MB 仍在。报告 `docs/2026-12-22-Phase3-Batch8bc-setup基础件与pretrain下载报告.md`。

### 2026-12-22 05:3x Phase 3 Batch 8d–8k：setup 安装基础件 + 换声引擎安装 + Setup 主控 + POST /prepare 接线

- `setup_base.rs`（405 行）：15 步初始/`step_begin`/`step_ok`/`step_failed`/`reset_steps`、`ready_state`、`gpu_detail`、纯 Rust SHA-256 与 `verify_file`（大小严格 + 可选哈希）。
- `setup_svc.rs`（~1,300 行）：`handle_pretrain_download`（后台）；基础件 `install_default_voice`、`install_opentune`、`install_sep`、`install_asr`、`install_bridge`、`install_uv`、**`install_svc`**（DDSP-SVC 6.3 源码 zip→`ddsp/vocoder.py` 19,228 B/SHA 校验→ContentVec 378,342,945 B→RMVPE 368,492,925 B（镜像→rmvpe.zip）→NSF 56,663,267 B→服务脚本→缺依赖 uv pip→`import ddsp.vocoder, reflow.vocoder`；旧安装短路；失败 Skipped）、`install_pretrain_sync`、`shelf_installed`/`shelf_download`（catalog 模型精简同步下载）。统一 `run_command`（隐藏窗口，失败取 stderr/stdout 末 6 行）。
- 新增 `setup_run.rs`：`start_prepare(runtime_dir, data_dir)` 后台线程 + `BUSY`；全局 steps/prepareError；十五步主控（gpu/uv/python/venv/torch/deps/code/sep/asr/svc/bridge/pretrain/opentune/voice/check；env `UV_PYTHON_INSTALL_MIRROR` / `UV_PYTHON_INSTALL_DIR` / `UV_CACHE_DIR` / `UV_LINK_MODE=copy` / `UV_HTTP_TIMEOUT=120` / `PYTHONUTF8=1`；AMD 通道 9070/9060/9050→gfx120X-all、7\d{3}→gfx110X-all、6\d{3}→gfx103X-all；N 卡驱动 ≥570→cu128 否则 cu126；CPU→cpu）；失败即中止、prepareError 汇总全部 failed；之后按 `prepare_plan.model_ids` 补货架模型（失败继续）。
- `studio.rs`：`prepare_plan`（sixStem=logic-roformer、recommended→pretrain/opentune、installDir/msstHome、asrPaths 三件套、needs 的 model ids 排除 whisper-large-v3、recipe_compat）；`studio_body` 的 `preparing`/`prepareError`/`env.steps` 来自 setup_run；`setup_ready`/`pretrain_state` 接 setup_base；`detect_gpu` pub(crate)。
- `shell_http.rs`：`POST /prepare` → Rust 直答（`studio::direct_allowed`，即 separatorEngine != uvr6）返回 `{ok:true,started:true}`；dirty 豁免加 `prepare`。
- 修：`install_uv` 把 wheel 复制为 `.zip` 再用 Expand-Archive（`.whl` 会报「不是支持的存档文件格式」）；catalog.json 里 `derev-anvuew` 的 yaml sha256 改为实际值 `66963a9d60756076506a230b4e503c553a3beb7b4e9a10e6bcc73dee9dbd4866`（插件源与 bundle-runtime 两处；其余 5 个小文件 sha 复核一致）。
- `cargo test` **53 passed / 0 failed / 2 ignored**、0 警告。release 假 home 实测：POST prepare 200 → preparing true→false（约 10.2s）：gpu done 3s、uv done 3s「uv 0.9.9」、python done 4s「Python 3.11」、venv done「已经有了」、torch failed（假 python 0 字节；detail「uv.exe 失败（2）：…不是有效的 Win32 应用程序」）→ prepareError「安装 PyTorch（约 3 GB）：…」，deps…check 全 pending；已装模型被跳过。最终包回归：`verify_b5a --release` **14/14**、`verify_m1.ps1` **5/5**、退出无残留、close-pref=tray、真实 home mtime 未变。安装包 **32,823,163 B = 32.82 MB（31.30 MiB）**；exe 14,411,264 B；node.exe 100.1 MB 仍在。
- 未验：回归/真实 home 不跑 prepare（Junction 会写真实 home）；install_svc 全新下载分支与完整 torch/deps/sep/asr/svc/pretrain/opentune/voice/check 真机安装未走通；shelf_download 无分片/续传/进度；model/import/recipe POST/settings POST/uvr6 prepare 仍 Node；Batch 8 未动。报告 `docs/2026-12-22-Phase3-Batch8k-setup主控与换声引擎安装报告.md`。

### 2026-12-22 05:4x Phase 3 Batch 9a：货架写路径 `POST /model` / `POST /import` + 货架内存态

- 新增 `src/shelf_svc.rs`（670 行）：`State { queue, busy, errors, worker }`（`OnceLock<Mutex<_>>`）；`busy_progress(id)` / `error_of(id)` 给 studio 用。
- `handle_model(runtime_dir, data_dir, body)`：`body.id` 缺失/非字符串/空/不在 catalog → `(404, {"ok":false,"error":"货架上没有这个模型"})`；否则入队后台 FIFO（单 worker），立即 `(200, {"ok":true,"started":true})`；已装模型照常返回、worker 内短路。
- `download_core(job)`（同 `Shelf.downloadNow`）：读 catalog + `studio::shelf_installed`（已装 → Ok 不清 error）；`errors.remove(id)`；目标：msst → `pretrain_dir`，uvr6 → `models/uvr6/<uvrDir>`，其他 → `models/<id>`；逐文件：大小对跳过；共享 yaml 且 `msst/configs/<name>` 有 → 复制跳过；否则按 `sources`（`{mirror}` 替换；非 http(s) 与无镜像的 `/…` 过滤）逐个 `fetch_file`，失败换源，最后错误 `<host>：<原因>`；完成后共享模型调 `studio::shelf_installed` 触发 `ensureShared`。
- `fetch_file`：`curl.exe -L --fail --retry 3 --retry-delay 2 --retry-all-errors --connect-timeout 20 --speed-limit 50000 --speed-time 60 -s -o <target>.part <url>`；已有 `.part`（≤size）加 `-C -` 续传，续传失败删 part 从零重下一次；每 200ms 用 `.part` 大小更新 busy `{done,total,file}`；完成后大小必须 == size（否则「大小不对（got / size）」保留 part），sha256 非空则 `verify_file`（不符删 part「校验不对（文件内容和预期的不一样）」），通过后删旧 target + rename。
- `download_sync(...)`：同步版，供 `setup_svc::shelf_download`（prepare 货架补齐）复用；`setup_svc.rs` 删掉 8k 的重复实现（1,302 → 1,189 行）。
- `handle_import(runtime_dir, data_dir, body)`：`dirs` 只留非空字符串；空 → `(400, {"ok":false,"error":"要从哪个文件夹导入？"})`；否则 `import_from`：最多 3 层目录按 `文件名|大小` 收集；按 catalog 顺序，已装跳过，所有文件命中且带 sha256 的哈希一致才导入；硬链接（失败复制）到目标目录；共享模型 ensureShared；返回 `(200, {"ok":true,"imported":[...]})`。
- `studio.rs`：`shelf_status` 按需追加 `downloading` / `error`（来自 `shelf_svc` 内存态）。`shell_http.rs`：POST `model`/`import` 直答（404 `Not Found` / 400 `Bad Request` / 200 `OK`）；`STUDIO_NODE_DIRTY` 豁免补 `model`、`import`。
- `cargo test` **56 passed / 0 failed / 2 ignored**、0 警告（新增 3 个：已装/未知 model；本机 `TcpListener` HTTP + 真 curl 下载/校验失败/换源；目录导入含 sha 不符与共享模型两处副本）。
- release 实测（假 home `F:/Xiaoman/tmp/b9a-fake-home`，已删）：POST /model `{}` / `{"id":"nope"}` / `{"id":""}` → 404「货架上没有这个模型」；`{"id":"pitchy-sing"}` → 200 started；GET studio：0.01s `downloading {done:0,total:19620886,file:"pitchy.onnx"}` → 3.97s `done:19620086,file:"config.json"` → 5.40s `installed:true` 且 downloading/error 消失；文件 19,620,086 B + 800 B 落地、SHA 通过；已装再发 → started 无重复。POST /import `[]`/空白 → 400「要从哪个文件夹导入？」；不存在目录 → `imported:[]`；把两文件放 `.../b9a-import-src/sub/deeper/`、删假 home 模型目录后 `POST /import {"dirs":[".../b9a-import-src"]}` → 200 `{"imported":["pitchy-sing"],"ok":true}`（0.08s），文件回到 `models/pitchy-sing/`，再导 → `[]`。
- 最终包回归 home：`verify_b5a --release` **14/14**、`verify_m1.ps1` **5/5**、退出端口全关、close-pref=tray、真实 home mtime 未变。安装包 **32,831,060 B = 32.83 MB（31.31 MiB）**；exe 14,381,568 B；安装目录 129,721,987 B；node.exe 100.1 MB 仍在。
- 未验/边界：未迁并行分片（`fetchFileParallel`）与 Node fetch 兜底；断点续传未单独构造测试；共享模型下载路径本轮未真下大权重（import 的 ensureShared 有单测）；GET studio 的 downloading/error 只在 Rust 直答时可见（被其它代理写请求置脏回退 Node 时看不到）；`import_from` 跳过空 files 模型（TS 会当命中，catalog 无此情况）；仍留 Node：recipe POST、settings POST、web 上传音色、`/api/version*`、缺模型自动 prepare、uvr6 prepare、Batch 8 去 node.exe。报告 `docs/2026-12-22-Phase3-Batch9a-货架model与import写路由报告.md`。

### 2026-12-22 06:0x Phase 3 Batch 9b/9c：`POST /recipe`、`POST /settings`、`POST /tour` 直答

- 新增 `src/recipe_svc.rs`（420 行）：`handle_recipe_post`（id 非字符串→400「要哪个配方？」；`validRecipeChoice` 不过→400 自定义配方结构不对/没有这个配方；内置不在 catalog.recipes→400「没有这个配方」；custom→`normalize_use`→`chain_of`（14 个已知步骤；必选 load/separate/pitch/convert/mix；karaoke/dereverb 模型前提；`validate_step_params`：number（boolean/其它→要是数字；非空字符串 parse f64；非有限→要是有限数字；min/max clamp；整数化）/switch/select/text（String(v)；LEGACY_LIFT_KEYS 忽略；未知键「没有参数」；params 非对象「要是对象」；backend 白名单「不支持后端」））；原子写 `settings.json`（.tmp→rename）；返回 `{ok:true, recipe: resolveRecipe, needs: studio.needs()}`）。`normalize_use` 无 steps 时原样返回。
- 新增 `src/settings_svc.rs`（374 行）：`handle_settings_post`（recipe 校验/归一化；合并 `{...settings,...body,paths:{...paths,...bodyPaths}}`→normalize；`pitchEngine` 给了且 preview 变化：pitchy-sing/judge 先 `shelf_svc::download_sync("pitchy-sing")` → `ensure_pitch_backend`（swiftf0→swift_f0/swift-f0；pesto→pesto/pesto-pitch；pitchy-sing→onnxruntime；judge→三者；缺的 `uv pip install --python <py> <pkgs…> --index-url 清华`；uv/python 不在→「换声引擎还没装好：先在设置页点「一键准备」」）；失败 500「这个音高提取器没准备成：<末240>」不写盘；`uvr6Model` 给了而 `uvr6EnsembleModels` 没给→清空合奏；原子写盘；pitchEngine 变化→`bridge::rest_svc`（/stop-engine，失败忽略）；返回 `studio::settings_body`）；`must_proxy_node`（body.separatorEngine 存在且 preview 为 uvr6 → 路由整条代理 Node）；`merged_body_for_node`（代理前用「磁盘当前 settings + 本次 body（paths 合并）」作完整请求体：Node 合并结果与磁盘一致、不覆盖 Rust 之前保存的字段，并把 Node 内存同步到最新）；`handle_tour`（tourSeen 不是 true 时置 true 写盘；已是 true 不重写）。
- `studio.rs` 加 `recipe_and_needs`；`shell_http.rs` POST recipe/settings/tour 直答（settings 的 uvr6 切换 fall through 用合并完整 body 代理 Node）；`STUDIO_NODE_DIRTY` 豁免补 `recipe`、`settings`（tour 原已在）；`main.rs` 注册 `recipe_svc`、`settings_svc`。
- `cargo test` **64 passed / 0 failed / 2 ignored**、0 警告（新增 8 个：recipe 3、settings 4、merged_body 1）。
- 假 home `F:/Xiaoman/tmp/b9c-fake-home`（已删）release 实测：recipe `{}`/`{id:123}`→400「要哪个配方？」；`nope`→400「没有这个配方」；`custom` 无 custom→400「自定义配方结构不对」；`fast`→200 id fast / 快速 / sep-deux，needs `[env, model sep-deux, voice]`，磁盘 recipe `{id:"fast"}`，Rust GET settings 立即 `fast`（Node 17891 仍 `recommended`，过渡期边界）；custom 含 warp→400「链路里有不认识的步骤：warp（可用的见 assets/steps.json）」；合法 custom steps → `maxSec:"1500"`→1500、`toleranceCents:999`→50（clamp）、`step:55`。settings `{"recipe":{"id":"bad"}}`→400「配方不对（id 或自定义结构不合法）」；`{maxSec:777,libraries:["F:/fake-lib",""],paths:{modelsDir:"F:/fake-models"}}`→200 保存（libraries `["F:/fake-lib"]`、modelsDir 更新、其它 paths 保留、含 dataDir/missing）；`pitchEngine:"swiftf0"`→500「这个音高提取器没准备成：换声引擎还没装好：先在设置页点「一键准备」」且磁盘仍 rmvpe；`fcpe`→200 保存 fcpe；`separatorEngine:"uvr6"`→代理 Node 返回其 500「UVR6 推理环境没准备成：学歌环境还没装好…」；`tour`→200 `{ok:true}`，tourSeen=true 且 maxSec/libraries/recipe/pitchEngine/paths 保留，再发仍 200。第二次打包后复测同样通过（uvr6 代理 merged body 被 Node 正常解析）。
- 回归 home 最终包：`verify_b5a --release` **14/14**、`verify_m1.ps1` **5/5**、退出端口全关、close-pref=tray、真实 home mtime 未变。安装包 **32,851,527 B = 32.85 MB（31.33 MiB）**；exe 14,453,760 B；安装目录 129,794,179 B；`src` 16,355 行；node.exe 100.1 MB 仍在。
- 未验/边界：Node 内存 settings 不同步（仍代理的曲库/本地导入/歌词/browse/cover/img/search/旧 `/api/version*` 路由按 Node 旧 settings 工作直到重启；只有 uvr6 切换代理请求带完整合并 body）；uvr6 切换成功路径未验（假 home 只到 Node 的 500）；`ensure_pitch_backend` 的真实 pip 安装与桥存活时 `/stop-engine` 未实测（只验 500 提示与 fcpe 保存）；serde_json 键排序与 TS 插入顺序可能不同；仍留 Node：曲库系列、web 上传音色、缺模型自动 prepare、uvr6、Batch 8 去 node.exe。报告 `docs/2026-12-22-Phase3-Batch9bc-配方与设置写路由报告.md`。

### 2026-12-22 06:2x Phase 3 Batch 10a：曲库文件操作与本地浏览（song-delete / song-slim / local-audio / browse / img）

- 新增 `src/songs_svc.rs`（624 行）：
  - `handle_song_delete`：`valid_id`（否则 400 `{"ok":false,"error":"bad id"}`）；根 = `library_dirs` 第一个（settings.songsDir 或 `<dataDir>/songs`），目录必须在其下；无 `song.json` → 404「不是歌库里的成品」；`remove_dir_all` → 200 `{ok:true}`；只读歌库不碰。
  - `handle_song_slim`：同校验；保留 `song.json`/`mix.*`/`original.*`/`cover.*`/`status.json`，其余顶层条目递归删并计数 → 200 `{ok:true, removed}`。
  - `handle_local_audio` / `local_audio_info`：绝对路径 + 存在 + 文件否则 404「找不到音频文件」；扩展名 mp3/flac/wav/m4a/aac/ogg → 对应 content-type 否则 400「不支持的音频格式」；0 字节或非法 Range → 416 + `Content-Range: bytes */<size>` + `Accept-Ranges: bytes`；否则 `serve_file_range` 200/206（`Cache-Control: no-store`）。
  - `handle_browse` / `browse_core`：path 去引号、`F`/`F:` → `F:\`；`@corpus` → `voices/train` 下 `corpus-*` 最新否则 `@drives`；`@drives` → Windows A–Z 存在的盘（统计根目录 audios/dirs，按 audios、dirs 降序；非 Windows 简化只列 Music/主目录）；ext 逗号扩展名（默认 wav/mp3/flac/m4a/aac/ogg）；空 path → `~/Music` 或 home；隐藏项跳过；dirs 字符串排序截 300、files 截 500 带 size；盘根 parent=`@drives`；读失败 400「读不了这个目录：<系统错误>」。
  - `handle_img` / `img_url_ok`：白名单等价 `^https://i\d+\.hdslb\.com/bfs/[\w/.-]+\.(jpe?g|png|webp)$`（忽略大小写），否则 400 `{"ok":false,"error":"bad url"}`；`curl.exe -s -L --fail --max-time 10 -A Mozilla/5.0 -e https://www.bilibili.com/ -o <temp> <u>@480w_300h_1c.jpg`，成功 200 `image/jpeg`、`Cache-Control: private, max-age=86400`，失败 404 空 + no-store；临时文件即用即删。
- `shell_http.rs`（2,555 行）：`write_raw`/`write_json`/`valid_id`/`parse_range_header`/`serve_file_range`/`query_param`/`library_dirs` 改 `pub(crate)`；POST 加 `song-delete`、`song-slim`；GET 加 `local-audio`、`browse`、`img`；`STUDIO_NODE_DIRTY` 豁免补 `song-delete`、`song-slim`。`main.rs` 加 `mod songs_svc;`。
- `cargo test` **69 passed / 0 failed / 2 ignored**、0 警告（新增 5 个：song_delete_rules、song_slim_keeps_only_finished_files、local_audio_info_rules、browse_lists_dirs_sorted_and_files_filtered、img_url_whitelist）。
- release 假 home `F:/Xiaoman/tmp/b10a-fake-home`（已删）实测：`song-slim del2` → 200 `{"ok":true,"removed":1}`（删 tmp.txt；song.json/original.flac/status.json 保留；Node 自己生成的 cover.online.jpg 属 cover.* 保留项），再发 `removed:0`；`song-delete del1` → 200 `{ok:true}` 目录消失、del2 在；`../x` → 400 bad id；`nope` → 404「不是歌库里的成品」；`lib-ro/ro1` → 404 且保留。`browse` 对临时目录（Adir/Bdir/.hidden/song1.mp3/Song2.FLAC/notes.txt/x.wav/zero.wav）`ext=mp3,flac` 与默认 ext 两种请求，Rust 与 Node(17891) JSON 深度相等（files 排序后）；不存在目录两边 400（Rust 系统错误原文 vs Node ENOENT）。`local-audio` 5 字节 song1.mp3：无 Range → 200 audio/mpeg len 5 no-store body `12345`；`bytes=1-3` → 206 `bytes 1-3/5` len 3 body `234`；`bytes=-2` → 206 `bytes 3-4/5` body `45`；`bytes=9-`/`bad`/`-0` → 416 `bytes */5`——状态/头/体均与 Node 一致；txt → 400；不存在/目录 → 404；zero.wav → 416 `bytes */0`。`img` 非法 URL → 400「bad url」；真实 `https://i0.hdslb.com/bfs/face/member/noface.jpg` → 200 `image/jpeg` 2,349 B 以 `ffd8ffe0` 开头（Node 同 URL 200 同内容）。
- 回归 home 最终包：`verify_b5a --release` **14/14**、`verify_m1.ps1` **5/5**、退出端口全关、close-pref=tray、真实 home mtime 未变。安装包 **32,865,265 B = 32.87 MB（31.34 MiB）**；exe 14,513,664 B；安装目录 129,854,083 B；`src` 17,002 行；node.exe 100.1 MB 仍在。
- 未验/边界：`browse @drives` 盘符枚举未 release 实测、非 Windows 简化（未做 /mnt /media）；browse 读错文案与 Node 不同、files 不排序、大目录 300/500 截断未测、normalize_lexical 只做词法规范化；`local-audio` 只注册 GET（HEAD/OPTIONS 走 Node）；`img` 只测一个真实 URL；song-delete/slim 非字符串 id 视为缺失、删失败 500 未构造。仍留 Node：`song-import`、`local-scan`、`local-lyrics`、`lyrics-match`、`lyrics-fill`、`cover`、`search` 的 YouTube 分支、旧 `/api/version*`、web 上传音色、缺模型自动 prepare、uvr6；Batch 8 去 node.exe 未动。报告 `docs/2026-12-22-Phase3-Batch10a-曲库文件操作与本地浏览报告.md`。

### 2026-12-22 06:3x Phase 3 Batch 10b：titles.rs（歌名/歌手/歌词解析）+ POST song-import / local-scan

- `Cargo.toml` 加 `regex = "1"`（用缓存中的 regex 1.13.2）；`main.rs` 加 `mod titles; mod library_svc;`。
- 新增 `src/titles.rs`（341 行）：`is_credit_line`（制作名单/多职务）、`strip_descriptor`（影视/主题曲后缀与末尾括号）、`lyr_bare`（去壳/去中间括号注释/小写）、`parse_artist_title`（先剥影视后缀→`" - "` 优先→无空格第一个非 ASCII 字母数字之间连字符；A-Lin 不断开）、`parse_lrc_lines`（BOM、时间戳多展开、丢制作名单/标题行、毫秒取整、稳定排序）、`accept_lyric_candidate`（拒伴奏/纯音乐/翻唱版；歌名/歌手匹配规则）、`clean_title`（去开头曲目编号）。逐条对照 `lyricsMatch.ts` 与 `library.ts`。
- 新增 `src/library_svc.rs`（515 行）：`handle_song_import`（扩展名 wav/mp3/flac/m4a/aac/ogg 且存在，否则 400「没找到这个音频文件」；`id=orig-<safe>`，safe 规则同 TS；`songs/<id>/song.json` 已存在且来源非库内同一文件 → `orig-<safe>-<sha1(resolve_lower(file)|size|mtimeMs) 前 8>`（纯 Rust SHA-1）；复制到 `original<ext>`；旧 song.json 保留 lyrics/lyricsFrom/bpm/beats/downbeats/sections/durationSec/keyShift，再设 title/artist（空保留旧）/who 本地/kind original/source（旧或 local）/durationSec（Number||0）/learnedAt（旧或 now_ms）；返回 `{ok,id,title,artist}`）；`handle_local_scan`（path 绝对且存在，否则 400「找不到这个文件或文件夹」；文件非音频 400「不是支持的音频文件」；目录最多两层、跳过 `.` 开头与 node_modules、名字码点序排序（近似 localeCompare）、上限 300 → `truncated`；每条 `{path,title,artist}`，title 空回退 base）。
- `shell_http.rs`（2,570 行）：POST `song-import`、`local-scan` 直答（400 Bad Request / 500 Internal Server Error / 200 OK）；`STUDIO_NODE_DIRTY` 豁免补两条。
- `cargo test` **77 passed / 0 failed / 2 ignored**、0 警告（新增 8 个：titles 5、library_svc 3；覆盖 SHA-1 标准向量、safe_name、导入/重复/冲突 hash、保留旧字段、local-scan 递归/过滤/305→300 截断等）。
- 假 home（`F:/Xiaoman/tmp/b10b-fake-home` + `b10b-src`，已删）实测：Rust 导入「张靓颖 - 玲珑.mp3」→ `{ok:true,id:"orig-张靓颖---玲珑",title:"玲珑",artist:"张靓颖"}`，目录 `original.mp3` + `song.json`（who 本地/kind original/source local/durationSec 0/learnedAt>0）；同一外源再导 → `orig-张靓颖---玲珑-97e81f97`；另一目录同名不同内容 → `orig-张靓颖---玲珑-a0425ea1`；不存在/txt → 400 没找到这个音频文件。清空 songs 后 Rust 与 Node(17891) 分别导入同一文件：**返回 JSON、目录名、文件列表、song.json（除 learnedAt）完全一致**。`local-scan` 同一目录 Rust 与 Node 都 200、truncated false、4 条、元组集合完全一致（`张靓颖 - 玲珑.mp3` → (玲珑,张靓颖)、`01. 歌名.wav` → (01. 歌名,空)、x.flac → x、y.mp3 → y）；单文件 200 一条 path 原样；txt → 400 不是支持的音频文件；不存在 → 400。
- 回归 home 最终包：`verify_b5a --release` **14/14**、`verify_m1.ps1` **5/5**、退出端口全关、close-pref=tray、真实 home mtime 未变。安装包 **32,891,104 B = 32.89 MB（31.37 MiB）**；exe 14,605,824 B；安装目录 129,946,243 B；`src` 17,875 行；node.exe 100.1 MB 仍在。
- 未验/边界：sameFile 照 TS（外部同源再导 → hash 后缀新 id；旧歌词保留只在 hash 目录已存在后）；parseArtistTitle 连字符下标按 char 近似 UTF-16（emoji 差异）；local-scan 目录排序用码点序近似 localeCompare（>300 截断边界可能差异）；mtimeMs 小数文本近似（仅影响冲突 id）；song.json 键序按 serde 排序；release 未造 >300 大目录（单测 305→300）。仍留 Node：local-lyrics、lyrics-match、lyrics-fill、cover、search 的 YouTube 分支、旧 `/api/version*`、web 上传音色、缺模型自动 prepare、uvr6；Batch 8 去 node.exe 未动。报告 `docs/2026-12-22-Phase3-Batch10b-标题解析与本地导入扫描报告.md`。

### 2026-12-22 06:4x Phase 3 Batch 10c：在线歌词匹配 `POST /local-lyrics` / `POST /lyrics-match`

- 新增 `src/lyrics_svc.rs`（276 行）：`url_encode`（encodeURIComponent 等价）；`http_get_json`（`curl.exe -s -L --fail --max-time 6 -A Mozilla/5.0 -e <referer> <url>` → serde_json；**不用 `--compressed`**：Windows 自带 curl 8.21.0 无 brotli，QQ 会回 br 块导致 JSON 解析失败）；`lyr_find(title0, artist0)`：`parseArtistTitle` → title / `artist = artist0.trim() || parsed.artist` / `want = lyrBare(title)`；QQ 音乐优先（`c.y.qq.com/soso/fcgi-bin/client_search_cp?...&n=8&cr=1&t=0` → `data.song.list` 前 5 → `accept_lyric_candidate` + `songmid` → `c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?...&nobase64=1&g_tk=5381` → `lyric` 去 `<br>` → `parse_lrc_lines` ≥6 行采用，source `qq`、matched `名 - 歌手1/歌手2`）；网易云兜底（仅 QQ 无结果、artist 非空、12 秒内：`music.163.com/api/search/get?...&type=1&limit=6` → `result.songs` 前 5 → `api/song/lyric?id=...&lv=1&tv=-1` → `lrc.lyric` ≥6 行，source `net`）。
- `handle_local_lyrics(body)`：`{title, artist}` → `{ok:true, found, lyrics, source, matched}`（整秒 start 输出整数）。`handle_lyrics_match(runtime_dir, data_dir, body)`：`valid_id` 否则 400 `bad id`；读不到 `songs/<id>/song.json` → 404「这首不在本机歌库」；已有非空 lyrics → `{ok:true,found:true,cached:true,lyrics}`；否则按 song.title/artist 匹配：无 → `{ok:true,found:false,lyrics:[]}`；有 → 写 `song.lyrics`、artist 空补 `parsed.artist`、`lyricsFrom={found:true,source,method:"lrc-title",matched,reason:null}` → 写 song.json → `{ok:true,found:true,source,matched,lyrics}`；写失败 500「歌词存不进去」。
- `shell_http.rs`（2,583 行）：POST `local-lyrics`、`lyrics-match` 直答；`STUDIO_NODE_DIRTY` 豁免补两条。`main.rs`：`mod lyrics_svc;`。
- 实测踩坑并修：① `--compressed` → 去掉；② `parse_artist_title` 返回 `(artist, title)`，`lyr_find`/`handle_lyrics_match` 解构写反 → 修正（`titles` 单测本身通过，问题在调用方）。
- `cargo test` **80 passed / 0 failed / 2 ignored**、0 警告（新增 3 个：url_encode、start/空查询、lyrics-match bad/cached/missing）。
- release 假 home `F:/Xiaoman/tmp/b10c-fake-home`（已删）真网实测：`local-lyrics {"title":"张靓颖 - 玲珑","artist":""}` Rust 与 Node 17891 都 `found=true source=qq matched="玲珑 - 张靓颖" n=36`，首行 `{start:28.65,text:"一颗红豆遗落天涯"}`（Rust 0.6s / Node 0.4s），**完全一致**；`{"title":"后来","artist":"刘若英"}` 两边都 `found=true source=qq matched="后来 - 刘若英" n=61` 首行 `{12.56,"后来"}`，一致。`lyrics-match {"id":"orig-test"}`（空 artist/空 lyrics）→ 200 `found=true source=qq matched="玲珑 - 张靓颖" n=36`；song.json `artist="张靓颖"`、`lyricsFrom={found:true,source:"qq",method:"lrc-title",matched:"玲珑 - 张靓颖",reason:null}`、`lyrics` 36 行；再 POST → `cached:true` 36 行；`orig-cached` → `cached:true` 原 1 行；`../x` → 400 `bad id`；`nope` → 404「这首不在本机歌库」。
- 回归 home 最终包：`verify_b5a --release` **14/14**、`verify_m1.ps1` **5/5**、端口全关、close-pref=tray、真实 home mtime 未变。最终安装包 **32,921,291 B = 32.92 MB（31.40 MiB）**；exe 14,747,136 B；安装目录 130,087,587 B；`src` 18,165 行；node.exe 100.1 MB 仍在。
- 未验/边界：网易云兜底分支未真网触发（两条都 QQ 命中）；真实候选过滤只靠单测；6s 单请求 / 12s 总时限未单独构造超时；song.json 键序按 serde 排序；仍留 Node：`lyrics-fill`、`cover`、`search` 的 YouTube 分支、旧 `/api/version*`、web 上传音色、缺模型自动 prepare、uvr6；Batch 8 去 node.exe 未动。报告 `docs/2026-12-22-Phase3-Batch10c-在线歌词匹配报告.md`。

### 2026-12-22 06:5x Phase 3 Batch 10d/10e：补歌词 `POST /lyrics-fill` 与封面 `GET /cover`

- 新增 `src/lyrics_fill.rs`（205 行）：`handle_lyrics_fill`（bad id 400；song.json 读不到 404「这首不在本机歌库」；已有非空 lyrics → `{ok:true,filling:false,lines}`；进行中集合 → `{ok:true,filling:true}`；无 `recipe.json` → 400「没有学歌配方，补不了」；否则 `plan::build_plan` 到临时目录（不 ensureBridge）→ 用 python/pythonw spawn `prepare.py --lyrics-only --config <plan.config> --audio <edit/dry.flac 或 orig.mp3> --out <dir> --title --artist`（env_clear+plan.env，隐藏窗口+新进程组，stdio 忽略）→ 后台线程等子进程退出删临时目录、清进行中标记；spawn 成功即返回 `filling:true`；plan/spawn 失败 500 末 160 字符并清理）。单测 2 个。
- 新增 `src/covers_svc.rs`（446 行）：`bvid_of`/`bvid_part_re`；`norm_cover`、`same_duration`（±max(5s, local×2%)）、`is_same_song`（同 covers.ts：跳过伴奏/纯音乐/instrumental/karaoke/off vocal；归一化后相等或互相包含（≥3/≥4 字符）；无歌手只认同名；候选歌手空 `!sg` 放行）、`clean_for_search`；`covers_get`（`<dataDir>/covers/<BV>.jpg` 缓存 → B站 view API → `@960w_600h_1c.jpg` 下载写缓存，失败 1 小时不重试）；`search_cover`（QQ `client_search_cp?...n=5&cr=1&p=1&new_json=1`：`albummid||albumMid||album.mid`、`name??title`、`singer[].name`、`interval` 秒 → `y.gtimg.cn/music/photo_new/T002R500x500M000<mid>.jpg`；网易云 `api/search/get...&type=1&limit=5`：`al.picUrl`、广告过滤、`duration/1000`）；`handle_cover`（valid_id → 400；song = libraryDirs 下 song.json summarize；bvid → covers_get → 200 `image/jpeg` `private, max-age=86400`；否则 coverDir（只读库用 `<dataDir>/cover-cache/<id>`）的 `cover.online.jpg` → 200 max-age=60；否则在线 `search_cover(cTitle,cArtist,dur)` → 写缓存返回；否则 `cover.gen.jpg`；否则 python 存在时 `cover_gen.py --title --artist --out`（cwd=plugin/assets，30s 超时 kill）；否则 `default-cover.jpg` → 200 max-age=60；都没有 404 空 + no-store）。单测 1 个。
- `shell_http.rs`（2,596 行）：POST `lyrics-fill` 直答（dirty 豁免补 `lyrics-fill`）；GET `cover` 直答。`main.rs`：`mod lyrics_fill; mod covers_svc;`。
- `cargo test` **83 passed / 0 failed / 2 ignored**、0 警告。
- 假 home `F:/Xiaoman/tmp/b10e-fake-home`（已删）真网实测：lyrics-fill `../x` → 400 bad id；`nope` → 404「这首不在本机歌库」；`orig-has` → 200 `{"filling":false,"lines":2,"ok":true}`；`orig-norec` → 400「没有学歌配方，补不了」；`orig-rec`（有 recipe.json、假 home 无环境）→ 500「还没装分离模型：找不到 …engine\venv\Scripts\python.exe。去学歌页点一次「一键准备」」，再发仍 500（进行中标记已清）。cover：`id=../x` → 400；`id=orig-cover-test`（title `张靓颖 - 玲珑`）→ **200 `image/jpeg`、`private, max-age=60`、93,504 B、`ffd8ffe0`**，`cover.online.jpg` 写入；再请求 0.00s 同字节；Node 17891 读同一缓存字节一致。`id=BV1dNU9zEEnX-p1` → **200 `image/jpeg`、`private, max-age=86400`、87,217 B、`ffd8ffe0`**（真实查 B站 API），`covers/BV1dNU9zEEnX.jpg` 写入。`id=nosuchsong` → 200 默认封面 16,739 B，等于 `plugin/assets/default-cover.jpg`（Node 同）。
- 回归 home 最终包：`verify_b5a --release` **14/14**、`verify_m1.ps1` **5/5**、端口全关、close-pref=tray、真实 home mtime 未变。安装包 **32,958,331 B = 32.96 MB（31.43 MiB）**；exe 14,923,264 B；安装目录 130,263,715 B；`src` 18,831 行；node.exe 100.1 MB 仍在。
- 未验/边界：lyrics-fill 成功后台路径未端到端真跑（假 home 无学歌环境，只验 plan 失败 500 与标记清理）；cover 网易云兜底未真网触发（QQ 命中）、`cover_gen.py` 标题图分支未跑（无 venv python → 默认封面）、并发槽/inflight 去重未做（每请求直查 + failedAt 1h）；`is_same_song` 候选歌手空放行（同 TS covers.ts）；仍留 Node：`search` 的 YouTube 分支、旧 `/api/version*`、web 上传音色、缺模型自动 prepare、uvr6 相关；Batch 8 去 node.exe 未动。报告 `docs/2026-12-22-Phase3-Batch10de-补歌词与封面路由报告.md`。

### 2026-12-22 07:0x Phase 3 Batch 10f/10g：`POST /search`、学歌缺模型自动 prepare、UVR6 接入

- 新增 `src/search_svc.rs`（269 行）：`POST /search` 直答——`q` trim 取 80 字符、空 → 400「要搜什么？」；`source="youtube"` → `<dataDir>/engine/venv/Scripts/python.exe -m yt_dlp --flat-playlist --dump-single-json --no-warnings ytsearch6:<q>`，失败按 stderr 分类（`No module named '?yt_dlp'?` → 学歌环境里没有 yt-dlp…；`URL open error|timed out|getaddrinfo|Name or service not known|Connection refused|Unable to download|proxy` → 连不上 YouTube…；否则「YouTube 搜索失败：<末200>」）；成功 entries → hits `{ytId,title,up:"YouTube",durationSec,views:0,cover,guess}`；出错 502「YouTube 搜不到+hint+：+raw 末160」（hint 按 raw 含 `yt-dlp|not found|not recognized|ENOENT` 区分）。非 YouTube：`bili::parse_video_ref` → `bili::info`（None 404「找不到这个视频」；Some 一条 hit，page/durationSec 取分P）→ 否则 `bili::search(q,1,true)`（None 502「B 站搜索暂时用不了，过一会儿再试」；hits 补 `page:1`、`guess`）。`shell_http.rs` POST `search` 直答，dirty 豁免补 `search`。单测 3 个。
- 学歌缺模型自动 prepare：`setup_run::prepare_blocking(runtime_dir, data_dir) -> Option<String>` 同步跑 `run_prepare`（BUSY 已置 → None；panic 捕获；写 setup-prepare.log；返回 prepareError）；`learner_svc::work` 在 `check_missing()` 非空时取 `studio::recipe_and_needs`，`should_auto_prepare(needs)`（非空且无 `kind=="env"`）为真 → label「正在补<names>…」progress 0.02 → `prepare_blocking` → 再 `check_missing()` 仍缺 → 失败（含 env 不自动装，同 TS）。单测 2 个。
- 新增 `src/uvr6.rs`（568 行）：`norm_uvr6_name`、`normalize_uvr6_ensemble`（`Arch: 名称`，Arch∈VR Arc/MDX-Net/Demucs/Apollo；算法两段合法；错误文案同 TS）、`parse_ensemble`、`uvr6_requirements`、`is_uvr6_installed`、`find_uvr6_catalog_model`、`parse_uvr6_model_list`（段头定 method、缩进行、去 ` [known]`/` [needs setup]`、use 分类）、`probe_uvr6_runtime`、`ensure_uvr6_runtime`（缺小依赖 `uv pip install --python <py> … --index-url 清华`；缺 torchvision：AMD `torchvision==0.25.0+rocm7.13.0 torch==2.10.0+rocm7.13.0 torchaudio==2.10.0+rocm7.13.0` 先 NJU 镜像（`amd_channel`）带 `--extra-index-url 清华 --index-strategy unsafe-best-match` 再 AMD 官方；NVIDIA 驱动主版本 ≥570 → cu128 否则 cu126；非 N → cpu；`torchvision torch==2.11.0+flavor torchaudio==…`；成功后清缓存）、`list_uvr6_models`（`python -m uvr6.cli [--models-dir <dir>] list-models`，`PYTHONPATH=assets/uvr6`，10 秒缓存）、`uvr6_plan`。单测 6 个。
- `plan.rs`：`BuildCtx` 加 `uvr6`（`uvr6::uvr6_plan(&settings, data_dir, runtime_dir)`）；删「uvr6 分离后端的 plan 配置本批未迁」；`build_config` 支持 uvr6：cli 非空且不存在 →「UVR_CLI.exe 不存在：…（留空则用插件内置 UVR6 推理代码）」；modelsDir 非空且不存在 →「UVR6 模型目录不存在：…」；model/karaokeModel/dereverbModel 为空报错；`separator={engine:"uvr6",cli,modelsDir,model,method(默认 mdx),+ensembleModels/ensembleAlgorithm（≥2）}`；`karaoke={…uvrBase,model:karaokeModel,method||"mdx",leadStem:"vocals",backStem:"instrumental"}`；`dereverb={…uvrBase,model:dereverbModel,method||"vr",dryStem:"no reverb"}`；uvr6 跳过 MSST 的 GPU python/home 与 msst 文件检查；`separateInstrumental=!uvr6&&sep-deux`。
- `studio.rs`：`Env` 加 `runtime_dir`；`studio_needs` 加 `uvr && env_ok` 的 uvr6 需求（`list_uvr6_models` 空且 `probe_uvr6_runtime` 假 → `{kind:"uvr6",id:"runtime",name:"UVR6 运行环境（natsort / onnx / torchvision 等小依赖）"}`；否则未装项 `{kind:"uvr6",id?,name:"UVR6 <label>「<uvr6Model||name>」",bytes?}`）；`studio_body.uvrModels`：uvr6 时 `list_uvr6_models(pathDefaults.uvr6ModelsDir)` 否则 `[]`；删 `direct_allowed`。
- `setup_run.rs`：`run_prepare` 末尾加 uvr6 块（`ensure_uvr6_runtime` Err → `prepareError` 拼「UVR6 运行环境：…」；未装项：`find_uvr6_catalog_model` 无 →「UVR6 <label>「<name>」找不到下载源，请手动放进 UVR6 模型目录」；有 → `shelf_download` 失败 →「…没下成：<e>」）；`TORCH`/`TORCH_AMD`/`AMD_FLAVOR`/`AMD_INDEX`/`AMD_MIRROR` 改 `pub(crate)`。
- `settings_svc.rs`：删 `must_proxy_node`/`merged_body_for_node` 及对应测试；`POST /settings`：带 `separatorEngine` 且合并 normalize 后为 uvr6 → `ensure_uvr6_runtime` 失败 → 500「UVR6 推理环境没准备成：<末 240 字符>」不写盘。`shell_http.rs`：POST `prepare` 无条件直答、POST `settings` 无条件直答、`studio_direct` 只看 `STUDIO_NODE_DIRTY`。
- 核对：旧 `/api/version*` 是旧桌面壳专用接口（打包 UI 里只做可选探测、拿不到 JSON 就忽略），随 shell.mjs 删除，不迁；「web 上传音色」不存在（`voice-import` 只有 JSON 本地路径导入，早已直答）。
- `cargo test` **91 passed / 0 failed / 2 ignored**、0 警告（新增 11 个）。
- release 10g 假 home（`F:/Xiaoman/tmp/b10g-fake-home`，已删）实测：search `{}`/空白 → 400「要搜什么？」；youtube（无 python）→ 502「YouTube 搜不到（网络或 yt-dlp 的问题）：YouTube 搜索失败：系统找不到指定的路径。 (os error 3)」；`BV1dNU9zEEnX` 与 `BV1dNU9zEEnX-p1` → Rust 与 Node 17891 都 200、hits 1、JSON 完全相等；`张靓颖 玲珑` → 两边 20 条 bvid 列表相等，首条 `BV1TP411C7KW`，guess 醉玲瓏。`POST /settings {"separatorEngine":"uvr6"}`（假 home 无环境）→ 500「UVR6 推理环境没准备成：学歌环境还没装好：先在设置页点「一键准备」」，未写盘；手动写 `settings.json {"separatorEngine":"uvr6"}` 重启壳后 GET studio/settings Rust 与 Node deep-equal True（separatorEngine uvr6、uvrModels []、needs env+voice、missing 一致）。
- 回归 home 最终包：`verify_b5a --release` **14/14**、`verify_m1.ps1` **5/5**、端口全关、close-pref=tray、真实 home mtime 未变。安装包 **32,982,425 B = 32.98 MB（31.45 MiB）**；exe 15,065,600 B；安装目录 130,406,051 B；`src` 19,841 行；node.exe 100.1 MB 仍在。
- 未验/边界：YouTube 成功路径未真跑（只 502 分支 + 单测 `parse_yt_dump`/`map_yt_error`）；UVR6 运行时安装 / prepare / 学歌成功路径未真网真跑（`ensure_uvr6_runtime` 缺环境报错与 studio/settings 对照已验；`build_config` uvr6 分支只编译未与 Node 的 uvr6 recipe.json 做 deep-equal；pip 安装命令按 TS 逐行移植未在真实卡上跑）；学歌缺模型自动 prepare 的真实整链路未端到端跑（只验条件函数与 `prepare_blocking` 失败路径）；仍留 Node：Batch 8 去 `node.exe`/`shell.mjs`/`update-verify.mjs`/`plugin/lib` 未动。报告 `docs/2026-12-22-Phase3-Batch10g-搜索UVR6与自动补模型报告.md`。

### 2026-12-22 07:0x Phase 3 Batch 8（3.3）：去 node.exe / shell.mjs / update-verify.mjs / plugin/lib

- 打包副本 `bundle-runtime/` 移除并备份到 `rust-shell/_removed-node-runtime-b8/`：`node.exe`（100,097,864 B）、`shell.mjs`（43,612 B）、`update-verify.mjs`（2,477 B）、`plugin/lib/`（2,669,581 B）、旧 Node 换声桥 `plugin/bridge/server.mjs`（25,133 B）与 bridge 的 `__pycache__`/`svc-bridge.log`/`work`；剩余 bundle-runtime 10,994,953 B（home.txt、ui、plugin{assets,bridge(Python 脚本+README),engine,README.md,package.json}）。
- `src/main.rs`（636 行）：删除 `NODE_PORT`、`Sidecar`、`spawn_service`、退出 kill sidecar；`app_dir()` 改按 `plugin/assets` 目录 + `ui` 目录定位；`shell_http::start(app_dir())`；不再探 17891/不再等 Node 就绪；`app.run(|_,_|{})`。
- `src/shell_http.rs`（2,460 行）：删除 `NODE_READY`/`set_node_ready`/`STUDIO_NODE_DIRTY`/`Ctx.node_port`/`proxy()`/`studio_direct`/置脏块；`/api/alive` 恒 200；GET studio/settings 无条件直答（body None → 500 JSON）；未匹配路由（含旧 `/api/version*`）→ 404 JSON `{"ok":false,"error":"not found"}`；头注释更新。
- 换声桥：`setup_svc::install_bridge` 不再要求/复制 `server.mjs`（前置检查 `ddsp63_server.py`/`f0_server.py`；复制清单去 server.mjs；单测断言插件包即使有 server.mjs 也不覆盖旧 home 旧文件）；`bridge::ensure_bridge` 已装判定 = ddsp63_server.py / f0_server.py / server.mjs 任一；`studio::voice_state` 的 own_bridge 加 `ddsp63_server.py`。
- `tauri.conf.json`：`bundle.windows.nsis.installerHooks = "installer-hooks.nsh"`；新增 `installer-hooks.nsh`（NSIS_HOOK_POSTINSTALL 清旧版残留 node.exe/shell.mjs/update-verify.mjs/plugin/lib/plugin/bridge/server.mjs/svc-bridge.log/__pycache__/work）。
- `cargo test` **91 passed / 0 failed / 2 ignored**、0 警告（未新增测试；更新 install_bridge 测试断言）。
- 实测（安装版 exe）：安装包 **6,201,079 B（5.91 MiB，-81.2% 对比 10g 的 32,982,425 B）**；exe **15,052,288 B**；安装目录 **26,136,339 B（24.93 MiB，821 文件，-80.0%）**；bundle-runtime 10,994,953 B；干净安装目录无 node.exe/*.mjs/lib；模拟旧残留（113,909,069 B）→ 覆盖安装后全部清掉回 10,994,953 B；新版卸载删干净、重装 821 文件 26,136,339 B。
- 冷启动/内存（`m3/measure_m3.py` 同口径，安装版 exe，`XIAOMAN_HOME=回归 home`，3 次×空闲 60s，原始数据 `m3/results/b8-20261222-063432.json`）：首页可交互 860/628/780 ms → **中位 780 ms**（M3 安装版 installed23 中位 1303 ms，-40.1%；2.1 报告口径 1.269 s → 0.780 s）；alive 中位 594 ms（对照 578）；空闲 Working Set **中位 433.82 MB**（Rust 壳 1 个 49.63 MB + WebView2 6 个 388.91 MB，**无 node 组**；M3 安装版 489.04 MB 含 node 组 63.44 MB → -55.22 MB / -11.3%；2.1 报告 472.8 MB → -39.0 MB）；空闲 CPU 中位 1.04% 单核（对照 1.07%）。
- 去 Node 回归：`verify_b8.py` **18/18**（17890 监听 / 17891 不监听、alive 200、GET / 与 /ui/app/ HTML、/api/version 与未知路由 404 JSON、POST settings text/plain 403、status dataDir=回归 home、health 200、songs 36、library 36、studio msst needs=0、settings 2,084 B、update 200、asset catalog 135,951 B、edit 33,445 B、POST search BV 链接 hits 1）；`verify_m1.ps1` **5/5 PASS**；运行中无 node.exe shell.mjs（系统唯一 node.exe 是 QQ napcat）；退出端口全关、close-pref=tray、真实 home mtime 未变；`src` 19,648 行。
- 未验/边界：去 Node 后未端到端重跑学歌/换声/修音/训练等长流程（只 UIA 导航 5 步 + 18 条接口 sanity + 3 次冷启动）；换声桥新 home 路径（install_bridge 装 Python 引擎脚本 → ensure_bridge 拉起 --svc-bridge）未真跑（仅单测）；冷启动/内存是回归 home（36 首）口径非默认真实 home（32 首）；`measure_m3` 的 static.reused_installed_files 读的是旧 C# 版目录（仍含旧 node.exe，与 Rust 实验版无关）；覆盖升级用机放回旧文件模拟、未拿旧包本体；备份 `_removed-node-runtime-b8/`（~103 MB）保留可回退。报告 `docs/2026-12-22-Phase3-Batch8-去Node运行时报告.md`。

### 2026-12-22 10:4x Batch 11：舒适音域自动定调（有限幅）+ 修音页接入

- 问题：`_range_fix` 原只按 `range.minHz 65.0`（C2）–`maxHz 1046.5`（C6）判超范围，正常歌曲（A2–C5）永不触发，`autoKeyShift` 实际总为 0。
- `pitch_engine.py`（正本 + `rust-shell/bundle-runtime/plugin/assets/sing/` 副本）：新增 `_HOARSE_FROM=42` / `_HOARSE`（44 值，与 `src/pitch.ts` 同表）/ `_hoarse_arr`；`_DEFAULT_PARAMS.range.autoShift = {enabled: True, maxUp: 3, maxDown: 3, minGainPct: 0.5}`；`_merge_params` 校验覆盖；`_range_fix` 保留原生理超域逻辑，无生理超域时 `_comfort_eval`：对 `k ∈ [−maxDown, +maxUp]` 逐帧按半音查沙哑率表求全曲平均，取最小（`|k|` 小优先），改善 ≥ minGainPct 才整首 `f *= 2^(k/12)` → `mode="whole_transpose"`, `reason="comfort"`, `shiftSemitones=k`, `autoKeyShift=k`, `comfort{maxUp,maxDown,fromMeanPct,toMeanPct,rangeLow:58,rangeHigh:76}`；否则 0。学歌链路（`stages/pitch.py`：`state.key=autoKeyShift`、`f0_transposed`；`stages/convert.py`：`conv_key=0`；`song.json.keyShift=k`）不变。
- 修音页 `Edit.tsx`（`app/xiaoman-sing-app/web/src/ui2/` 正本，`tools/check-ui2-sync.mjs --fix` 同步 `plugin/src/ui2/`）：`autoTune()` 传 `range.autoShift{enabled,maxUp,maxDown}`；`report.autoKeyShift=k` 时把 plan 还原成移调前基准（`p[i] *= 2^(-k/12)`）并 `setKey(k)`、`state.autoKey=k`（修音页移调由保存/重唱的 key 施加，避免人声移两次、伴奏同步移）；提示「自动定调 +k 半音（把小满放进舒服的音域，伴奏跟着移）」；参数面板加「自动移调最多升 / 最多降」（默认 3/3，0–6；重置默认恢复）。
- 构建：vite → `ui/app/assets/index-P1kDm-6L.js`（672,618 B）+ index.html（旧 index-De5sfuIO.js 被替换）；已同步 `rust-shell/bundle-runtime/ui/app/`；新包 **6,204,549 B（5.92 MiB）**；exe 15,052,288 B；安装目录 26,812,063 B（含残留旧 hash `index-De5sfuIO.js` 671,494 B，无影响）。
- 上下限建议：**升最多 +3 / 降最多 −3**（+4 只多降 0.2 点却顶到 E5 边；+5 出 F5（沙 0.28）；降 3 给偏高歌 G5→E5 余量，低音区沙哑率表会阻止降过头；改善 <0.5 个百分点不动）。两输入 0–6 可调；要完全不动调就都设 0 或 `enabled=false`。
- 实测：真实 home《伴你月落星沉》raw（输出写 `F:/Xiaoman/tmp/b8-autoshift-test/`，未改真实歌）：默认 → `autoKeyShift=3`、`whole_transpose(comfort)`、from 9.65% → 5.87%、summary 468/202/266/0、meanAbs 20.44、max 29.88、risk false；`enabled:false` → 0/none 且与旧打包副本引擎同 raw 输出 **np.array_equal True**；`maxUp:2` → +2（to 6.66）；`maxUp:0,maxDown:0` → 0；default/disabled 多数帧比 2^(3/12)、default/maxUp2 max 比 2^(1/12)。真实库仅 2 首有音高分轨：《伴你月落星沉》±3 选 +3（不限会选 +6）；`.failed-我的模样-uvr6-20261216` +1 只降 0.1 点 → 按阈值不动。
- 安装版回归 home：`verify_b8.py` **18/18**、`verify_m1.ps1` **5/5**；`GET /ui/app/` 引用 `index-P1kDm-6L.js`（200，672,618 B）；`POST edit-auto`（local-rust-selftest-30s，带 range）200（3.1s）`comfort {4.11→3.87}` 改善 0.24<0.5 → `autoKeyShift 0`（符合阈值）；关闭后端口全空、close-pref=tray；真实 home 实例是安装前关闭的，装完未自动重开。
- 未验/边界：修音页「一键自动修音 → 自动定调 +3 → 保存并重唱」整链没在真实这首上点过（会改 song.json keyShift 与成品）；新学歌的自动定调（stages/pitch.py 消费 autoKeyShift、convert key=0、伴奏移 k）未重学一首验证；修音页重算 plan 与学歌时 plan 有 237 帧（0.95%）既有微差；参数面板新输入未在 UI 上点过；HOARSE 表为 11-18 默认声音实测。报告 `docs/2026-12-22-Phase3-Batch11-舒适音域自动定调报告.md`。

### 2026-12-22 10:4x Batch 12：职员表（制作信息行）过滤——credit 规则补全

- 问题：《伴你月落星沉》QQ 歌词里的人声录音师/人声录音棚/鼓录音师/鼓录音棚/人声音频编辑/鼓音频编辑/混音·母带 7 行职员表被 `--lyrics-only` 当成歌词对齐进 `song.json.lyrics`（59 行里 7 行，落在 0:11–0:13 无人声前奏）；原因：原 credit 正则只认「角色词+冒号」，不认「前缀+角色」（人声+录音师、鼓+录音棚、人声+音频编辑），Python 侧还缺「多职务分段」规则。**自动修音不受影响**：pitch 引擎/自动定调只看 F0 音高曲线，与歌词文本无关。
- 修复三处同步：TS `src/lyricsMatch.ts`（`CREDIT_PREFIX` + `ROLE_CN` 74→86 + `CREDIT_RE`/`ROLE_ONLY_RE` 改 `new RegExp` 构造）、Rust `src/titles.rs`（`ROLE_CN` 加 音频编辑|声音编辑|录音制作|录音助理|录音统筹|混音制作|母带处理|声音设计|音频工程师|声音工程师|后期制作|音乐编辑；新增 `PREFIX_CN`；`credit_re`/`role_only_re` 允许「前缀?角色后缀?」；单测加真实 7 行 + 正常歌词不误判）、Python `assets/sing/lyrics.py`（`_CREDIT_PREFIX/_CREDIT_CN/_CREDIT_SUFFIX/_CREDIT_EN` 重建 `_CREDIT_RE`；`is_credit` 补多职务分段规则；同步 `bundle-runtime/plugin/assets/sing/lyrics.py`）。未把「设计」加入角色，避免误杀「设计：一场梦」。
- 验证：Python / TS（esbuild 编译 `lyricsMatch.ts`）/ Rust（cargo test **91 passed / 0 failed / 2 ignored**）同一组用例：9 条职员表全判 credit、7 条正常歌词全不误判；真实库 33 首有 song.json 的歌仅《伴你月落星沉》含 credit 行共 7 行。
- 新包已打包 **6,206,933 B（5.92 MiB）**，exe 15,052,800 B；**尚未安装**（安装要关软件）；等哥哥翻唱重唱完成后：装新包 + 备份后清洗这首 `song.json` 的 7 行（保留其余 52 行时间/tokens）。报告 `docs/2026-12-22-Phase3-Batch12-制作信息行过滤报告.md`。

### 2026-12-22 10:56 Batch 12 补全：4 行漏网 + 声明行 + 重唱成功 + 清洗 48 行
### 1. 又发现 4 行漏网 → 规则再补全，最终清洗 59 → 48 行
- 第一次规则只删了 7 行，清洗后 52 行开头还有 4 行不是歌词：`混音/母带棚：Studio21A Beijing`、`音乐联合发行：华策音乐（天津）有限公司/北京潮石音乐科技有限公司`、`音乐统筹：赵劼/李爽`、`未经允许，不得翻唱`（版权/翻唱声明，没有冒号）。
- 补全（三处同步）：中文角色表再加 `母带棚|混音棚|联合发行|统筹`（86→90 项）；新增**声明行**规则 `NOTICE_RE = ^\s*(?:未经允许|未经许可|版权所有|违者必究|禁止翻唱|不得翻唱|翻唱请联系|版权归)`（TS `lyricsMatch.ts` / Rust `titles.rs` `notice_re()` / Python `lyrics.py` `_NOTICE_RE`），`is_credit`/`isCreditLine`/`is_credit_line` 最先判它。
- 测试：Python / TS（esbuild 编译）/ Rust（`cargo test` **91 passed**）同组用例——11 条真实行（7 + 4）全判 credit；9 条正常歌词（`你说：我爱你`、`我记得：那天`、`治愈了我的灵魂`、`后来：我们`、`设计：一场梦`、`我和你：永远`、`封面设计：某某`、`这世上没有人`、`能代替你一分`）全不误判。
- 最终包：**6,202,638 B（5.92 MiB）**，exe 15,011,328 B；已安装（安装目录 26,774,593 B，bundle-runtime 的 `lyrics.py` 含最终规则）。`close-pref=tray`、端口全关。
- 清洗（真实 home，先备份后改）：第一次 59 → 52（删 7 行，备份 `F:/Xiaoman/tmp/rust-install/lyric-clean-backup/local-张靓颖---伴你月落星沉-song.json.bak-20261222-105206`）；第二次 52 → **48**（删 4 行，备份 `…-song.json.bak-20261222-105342`）。`song.json` 现在 `lyrics` 48 行：首行 `20.47 这世上没有人`，末行 `210.03 要成为最幸福的人`；其余行的时间/`tokens`/`at` 原样；`keyShift=3`、`editedAt=1797907852230` 保留。真实库 33 首有 song.json 的歌只有这一首有 credit 行。

### 2. 重唱结果（「已经跑完了」的核对）
- 第一次（哥哥点的「保存并重唱」）：10:39:52 `convert in pitch=3` → 10:42:00 `convert ok`（21,481,126 B，128.2 s）——但到 10:47 实例退出前 `mix.mp3`/`song.json` 仍是 10:22 的旧版（`keyShift 0`），没有写盘；`edit/edit.json`（10:39:52，`key:3`）、`edit/plan.npy`、`edit/pitch-report.json`（10:39:38，新引擎：`autoKeyShift 3`、`whole_transpose`、`comfort 9.65→5.87`）已更新。卡住原因未能确认（没有 edit_worker 自己的日志；可能保存后续尚未跑完时软件被关闭/worker 被打断）。
- 第二次（我通过安装版壳直接 `POST /api/dsh-xiaoman-cover/edit-save {id, f0: edit/plan.npy 的 base64, key:3, ops:[]}`）：10:48:18 启动壳 → 10:48:26 `convert in pitch=3` → 10:50:52 `convert ok` 并自动 `shutdown` 收桥、写盘成功（启动到写完约 154 s；换声 ~146 s + 伴奏移调/混音/写盘）。结果：
  - `song.json`：`keyShift 3`、`editedAt 1797907852230`、`voiceEngine dsvc`、`durationSec 242.85`；`mix.mp3` 新 5,511,956 B（10:50:52，旧 5,721,692）；`lyrics` 48 行。
  - `GET /edit?id=…` → 200 `ok:true`、frames 24355、`state={autoKey:0,key:3,keyScores:{},ops:[]}`、lyrics 48、首行「这世上没有人」；`GET /audio?id=…` → 200 `audio/mpeg` 5,511,956 B；`edit-audio?name=dry` → 200 `audio/flac` 17,074,232 B；`/ui/app/` 引用 `index-P1kDm-6L.js`（200，672,618 B）。
  - 注：`song.json.autoTune` 仍是学歌时的旧报告（autoKeyShift 0）；edit-save 不更新它；当前修音状态以 `edit/plan.npy` + `edit/pitch-report.json`（autoKeyShift 3）+ `edit.json`（key 3）为准。
- 最终包回归（回归 home 实例）：`verify_b8.py` **18/18**、`verify_m1.ps1` **5/5**；`edit-auto` 默认（30 s 自测歌）→ `comfort 4.11→3.87` 改善不足 → `autoKeyShift 0`；`range.autoShift.enabled=false` → `comfort None`、`autoKeyShift 0`。

### 3. 「歌词不太对是 ASR 的错吗？咬字不清是因为这个吗？」（依据）
- 歌词**文字**来自 QQ 音乐歌词原文（`lyricsFrom.source=qq`，`id=003ZpJyQ163STJ`）；学歌/补词的「ASR 听词」（Qwen3-ASR）只用于给候选版本打分（`lyrics.py` 的 `pick`）与词级/行级时间对齐（`hit` = LRC 行起唱命中率 **0.746**、`words` = 词级对齐吻合度 **0.797**，均为与听词结果的吻合度）——**ASR 不写歌词文字**。所以错字/缺句/多出职员表、声明行是 QQ 歌词源本身（或过滤规则漏了）；某句**时间**偏早/偏晚、字级 `at` 对不上才是 ASR/对齐的锅（约八成吻合，属于中等）。
- 咬字不清**不是**歌词/ASR 的问题：换声桥（`svc_bridge` / `edit_worker.render`）只接收干声、F0、pitch（key），不接收歌词文本；修音引擎也只处理 F0。咬字由 DDSP-SVC 6.3 换声模型、干声（分离/拆主唱/去混响后）质量、修音强度/平滑、混音（deess/denoise）等决定。歌词文字错/时间偏不会改变换声的咬字。
- 未做：没有保存 ASR 听词原文，未逐词核对正文是否与演唱有错字；哥哥若指出具体哪几句，可以再对照 QQ 歌词原文与演唱判断是源文本问题还是对齐问题。

### 2026-12-22 11:1x Batch 13：修音「保存并重唱」后台任务 + 自动跳学歌进度页

- `learner_svc.rs`（749 行）：新增 `resing_start(song_id,title,artist) -> bool`（同 id 已有 running/queued → false；否则把同 id 旧学歌记录原地替换为 `kind:"resing"`、`state:"running"`（不进 queued，worker_loop 不会取走）、label、progress 0.02、startedAt、nodes convert running/mix waiting；写 jobs.json）、`resing_progress`、`resing_done`（done/100%/label 重唱完成/endedAt/nodes 都 done）、`resing_failed(reason)`。
- `shell_http.rs`（2,504 行）`handle_edit_save`：参数校验、f0（空 ops 跳过 apply-ops）、key clamp、写 edit.json 后 `resing_start` → 后台线程 `ensure_bridge_for_edit` + `edit_worker.call(save)` → `resing_done`/`resing_failed`（末 200 字符）+ `stop_bridge`；ticker 线程估算进度每 4 秒 +0.03 封顶 0.92；路由立刻 200 `{ok:true,started:true,jobId,title}`；有活跃任务 → 409「这首正在学/正在重唱，等它完成再点保存重唱」；路由不再同步 ensure_bridge。
- 前端（web/src 正本 → check-ui2-sync 同步 plugin/src/ui2）：`Edit.tsx` save() 收到 `started` → `finishReSing(id, undefined, false)` + 提示 + `window.dispatchEvent(new CustomEvent('xm:open-learn-jobs'))`；`App.tsx` 监听事件 → `setLearnTab('jobs'); setNav('learn')`；`Learn.tsx`：kind=resing 的 done 文案「重唱完成」、failed「没重唱成：…」、不显示取消按钮；`core/api.ts` editSave 返回类型加 started/jobId/title；`learner.ts` Job 加 `kind?: string`。
- 构建：`ui/app/assets/index-BW2Q3OeQ.js`（673,130 B）+ index.html，已同步 `bundle-runtime/ui/app/`。最终包 **6,216,020 B（5.93 MiB）**、exe 15,107,072 B、安装目录 27,543,445 B；`cargo test` **91 passed / 0 failed / 2 ignored**、0 警告。
- 实测（回归 home `local-rust-selftest-30s`，`F:/Xiaoman/tmp/rust-install/test_resing_job.py`）：POST edit-save → **200，0.01 s** `{ok:true,started:true,jobId,title}`；运行中再 POST → 409；`/jobs` 立刻有 `kind:"resing"` running、label「整首重唱中（换声约 2 分钟，然后伴奏移调/混音）…」、progress 2% 起每 4 秒 +3%、nodes convert running/mix waiting；约 **82.5 s** 后 `state:"done"`、`label:"重唱完成"`、progress 100%、nodes convert/mix done；`mix.flac` 3,119,359 B、`song.json.editedAt=1797908986173`、`jobs.json` 记录 done；`verify_b8` **18/18**；关闭端口全关。
- 未验/边界：前端自动跳转与 Learn 页对 resing 任务的渲染未真机点击/UIA 验证（安装包含新 UI、事件/文案在构建产物里、API job 字段已对；verify_m1 5/5）；进度条为估算（封顶 92%，完成 100%；nodes 完成前不单独亮 mix）；resing 不能取消（不显示取消按钮；接口 cancel 未特殊处理）；resing_failed 只代码路径；`edit-save` 响应不再含 sec/editedAt（改看 jobs/song.json）；安装目录残留旧 UI hash 文件（无影响）。报告 `docs/2026-12-22-Phase3-Batch13-重唱后台任务与进度反馈报告.md`。

### 2026-12-22 11:25 Batch 14：真实 home 后台重唱 FileNotFoundError 修复（ffmpeg 绝对路径兜底）

### 现象
- 11:12:18 哥哥在修音页点「保存并重唱」→ 后台任务 `kind=resing` 启动 → 11:12:24 `convert in pitch=3` → 11:14:26 `convert ok`（21,481,126 B，121.6 s，换声本身成功）→ 随后任务在 11:14:27 变成 `failed`：`reason: "FileNotFoundError: [WinError 2] 系统找不到指定的文件。"`，nodes `convert failed / mix skipped`；`mix.mp3`（10:50:52）、`song.json`（10:53:42）没更新；桥在失败路径里被 stop_bridge 关掉。
- 失败点在 `edit_worker.save` 换声完成后的混音一步：`P.run(["ffmpeg", …])` 找不到 `ffmpeg`。证据：失败时活着的 edit worker 进程（pid 13260/8756，11:11:57 启动）环境变量 `PATH` 开头是 `F:\Program Files\ImageMagick…`，**不含** `C:\Users\Administrator\.dsh\dsh-xiaoman-cover\engine\bin`（`ffmpeg.exe` 就在那）；11:19:37 再 `GET /edit` 触发 warm 起的 worker 进程 `PATH` 开头是 `C:\Users\Administrator\.dsh\dsh-xiaoman-cover\engine\bin;…`（正确）。回归 home 之前直接 POST edit-save 时 worker 由带 managed PATH 的 rt 启动 → 成功；页面打开路径下某次 worker 的 PATH 缺了 `engine\bin`（具体是哪一个调用/环境覆盖导致未完全查清，第二次未能复现）。

### 修复（Batch 14，`edit_worker.py`，正本 + `bundle-runtime/plugin/assets/sing/` 副本）
- 顶部新增 `_ffmpeg_exe()`：若 `%XIAOMAN_SING_HOME%\engine\bin\ffmpeg.exe` 存在 → 用它（并把该目录前插进 `os.environ["PATH"]`，让 P.run 的 `{**os.environ}` 也带上）；否则 `shutil.which("ffmpeg") or "ffmpeg"`；全局 `FFMPEG = _ffmpeg_exe()`。
- `save()` 与 `accomp()` 里的 `P.run(["ffmpeg", …])` 改为 `P.run([FFMPEG, …])`（ffmpeg 不再依赖 worker 进程的 PATH）。`py_compile` 通过。
- 新包 **6,217,916 B（5.93 MiB）**（+1,896 B），exe 15,107,072 B 不变；已安装。

### 复测（真实 home《伴你月落星沉》，安装 Batch 14 包后，`F:/Xiaoman/tmp/rust-install/test_resing_real.py`）
- `POST edit-save {id, f0: edit/plan.npy 的 base64, key:3, ops:[]}` → 立刻 `{ok:true, started:true, jobId, title}`。
- `/jobs`：`kind=resing`、`running`、label「整首重唱中（换声约 2 分钟，然后伴奏移调/混音）…」、progress 2% → … → 92%（每 4 秒 +3%）、nodes convert running/mix waiting；**162.8 s** 后 `state=done`、`label=重唱完成`、`progress=100%`、nodes convert done/mix done、reason null。
- 桥日志：11:22:5x convert in pitch=3 → **11:23:41 convert ok（128.9 s）** → 混音/写盘约 22 s → 11:24:03 写完 → 11:24:04 bridge shutdown（自动收桥）。
- `song.json`：`editedAt=1797909843489`（已更新）、`keyShift=3`、`voiceEngine=dsvc`、`lyrics=48`，mtime 11:24:03；`mix.mp3` 新 **5,515,508 B**（11:24:03，上次 5,511,956）。
- 关闭实例后端口 17890/17891/9902 全关、close-pref=tray。真实成品已是 +3 重唱后的新版本。

### 边界 / 未验
- 「某次 worker 的 PATH 为什么缺 engine/bin」未完全定因（只在 11:11:57 那对 worker 进程上观察到；11:19:37 重新起的 worker PATH 正常，第二次真实重唱成功）；修复不依赖 PATH（绝对路径），即使再出现同样的 PATH 缺失也能找到 ffmpeg。
- `edit_worker` 里其它外部程序调用只有这两处 ffmpeg（及 `P.run` 内部 prepare 的 ffmpeg 调用——若走 `P.run` 的 `{**os.environ}`，修复里前插 PATH 已覆盖）；未发现别的 FileNotFoundError 风险点。
- 失败原因在进度页只显示短句（`jobShortReason(reason,60)`）——完整 reason 在 `jobs.json`；后台任务失败后「重唱完成/没重唱成」由 jobs 记录直接展示，无单独通知弹窗。
- 未重新在真实 home 上测「在修音页手动改音（ops 非空）再保存重唱」路径（本次两轮都是 ops:[] 自动定调结果）。

### 2026-12-22 11:45 Batch 15：修音整首移调双移调修复——plan 一律存未移调基准

Batch 15 修复 11:45：修音整首移调双移调 → plan 一律基准】问题：11:24 成品跑调——引擎 `_range_fix` whole_transpose 已把 plan ×2^(k/12)，而 `ddsp63_server.py _convert` 又 `f0_t = f0 × 2^(key/12)`；我 11:24 代跑用磁盘移调版 plan + key=3 → 人声 +6、伴奏（Pedalboard +3）只 +3 → 高 3 个半音跑调。数据修复：edit/plan.npy 还原基准（×2^(-3/12)，备份 F:/Xiaoman/tmp/rust-install/plan-shifted-backup/），edit.json {autoKey:3,key:3}；用基准 plan+key=3 于 11:28→11:32:03 重跑成功（song.json editedAt=1797910323311、keyShift=3、lyrics=48、mix.mp3 新 **5,503,076 B** 11:32:03）——人声+3/伴奏+3 同调。根治：Rust `editor.rs auto_tune_with_engine` 当 autoKeyShift≠0 && rangeFix.mode==whole_transpose → plan 各帧 ×2^(-k/12) 后写合法 .npy（新增 `npy_f32_bytes` + roundtrip 单测；report 保留 autoKeyShift）；前端 Edit.tsx autoTune 去掉前端还原（只 setKey(k)）；prepare.py 学歌收尾 f0_transposed 时 edit/plan.npy 存基准（work/pitch.npy 仍移调版、conv_key=0 不变）；中途第一版写裸 f32 把 plan.npy 写坏 → 立即从备份恢复并改 npy_f32_bytes。最终包 **6,215,319 B（5.93 MiB）**，exe 15,126,528 B，UI index-C5kwzR5a.js（673,020 B）；cargo test **92 passed / 0 failed / 2 ignored**。实测（Batch 15b 安装版）：真实歌 POST edit-auto 200（3.7s）report.autoKeyShift=3/whole_transpose；返回 plan 与落盘 edit/plan.npy 均 plan/raw 中位比值 1.0000（基准）+ 逐元素相等 + np.load 合法（shape 24355）；GET /edit 200 ok plan b64 129,896 state {autoKey 3,key 3} lyrics 48；song.json/mix 未被改动（仍 11:32 正确版）；回归 home verify_b8 **18/18**、verify_m1 **5/5**、30s 测试歌 edit-auto autoKeyShift 0 → plan 与之前逐元素相同；关闭端口全关。**未验/边界**：未在 UI 重新点「一键自动修音→保存并重唱」全链（API 层分别验证）；新学歌自动移调时 prepare.py 存基准 edit/plan.npy 未真学一首验证；手动 ops 非空保存路径未在真实歌测。报告 `docs/2026-12-22-Phase3-Batch15-修音移调基准化修复报告.md`。

### 2026-12-22 11:50 Batch 16：自动定调 +3 换声走音 → 回退原调

Batch 16 回退原调 11:50】+3 成品仍「不在调上」的根因：不是伴奏/移调错，是**换声模型升 3 后唱不准**——实测（抓 edit_worker 临时分轨 cover.wav/acc.wav）：伴奏 acc 相对 inst +2.90 半音 ✓；人声整体升 ~+2.8 半音、基准 plan 与学歌原调 plan 逐帧比值 1.000 ✓；但换声输出实际音高 vs 目标 f0：学歌原调 |误差| 中位 44 cents（>100c 占 22.5%），11:43 重唱(+3) |误差| 中位 **136 cents**（P90 399；>100c 占 **58.4%**、>50c 75.6%）→ 人声走音。已回退：edit.json {autoKey:0,key:0}、POST edit-save(key=0, 基准 plan) → 11:48:56 convert ok(127.5s) → 11:49:04 写盘（job done 144.5s）；song.json keyShift=0、editedAt=1797911344744、lyrics 48、mix.mp3 新 **5,582,996 B**（11:49:04）。+3 版备份 `F:/Xiaoman/tmp/rust-install/key3-attempt-backup/`、分轨 `F:/Xiaoman/tmp/rust-install/captured/`、分析脚本 analyze_pitch/2/3/4/5/6.py。结论：舒适音域自动定调 +3 对换声不成立（模型唱不准）；建议修音页自动移调默认关/只提示，待试小样本误差检测、先移干声再换声或限制升调。

---

## 2026-12-23 最终汇总（Batch 17–60；详细逐批记录见 `docs/2026-12-23-全量审查报告-全新用户链路.md` 与 `docs/2026-12-22-*`）

> 本节补 README 只写到 Batch16 之后的空白；给未来的我和 Linux 端一份可读的总账。2026-12-23 07:08 终态。

### 完成的大项
- **Rust 核心完全接管**（Batch17–32）：学歌状态机/队列/SSE、一键准备 15 步、模型货架/下载校验、换声桥（Rust 原生桥，不再 Node）、修音/重唱、训练/数据集、声音管理、歌库/歌词/封面/搜索/本地导入、设置/配方/更新检查等全部迁入 Rust；Python/PyTorch 学歌阶段保留。DSH 主插件变薄宿主：只代理 `/api/dsh-xiaoman-cover/*` 并保留下游 capsule/15 工具；不再随加载预热，首次请求按需拉起核心。原 `node.exe`/`shell.mjs` 退出发布包。
- **音频/修音/歌词修复**（Batch17–31）：重唱补后处理、自动移调默认关（改自动定调保守化/回退原调）、f0 编码错位、爱就爱伴唱轨/掉音高调查、修音移调基准化、重唱后台任务/进度、KIM 分离/三裁判 F0 实验、首页工作流、删局部整音八度折叠、0.4.3 哑音定位等。
- **默认链路定版（Batch53–58，dev.29–36）**：推荐 9 步 `sep-kim + becruily + anvuew + pitch_engine 轻修 10/0.2/30 保留颤音不自动移调 + DDSP-SVC 6.3 25 步 chunkSec60 + analyze + mix + lyrics`；默认音高提取 `judge` 三裁判 F0（RMVPE+FCPE 粗测，>300 音分时 SwiftF0/Pitchy-Sing/PESTO 投票，自动备 19.6MB Pitchy 模型/deps）；默认关 denoise/deess/OpenTune；默认小满女声 3000 步（弹窗提示男声低音吃力建议自训）；三档 13 / 6.5 / 7.6 GB；默认单曲 600s；本地无损 `mix.flac` 否则 `mix.mp3`；UVR6 引擎内置、默认共享三件套（MB-Roformer-Kim / becruily.ckpt / anvuew.ckpt），首次切换自动补依赖。
- **全新用户大修（Batch53–58）**：修复新用户首学 bridge token 读取时机导致 `/reload` 401、换声退回原唱且标签漏报（dev.34）；`ensure_bridge` 后重读 token/端口、reload 重试 4 次、收尾重读 song.json 保证 passthrough 告警；删生产代码 `F:\UVR5\app\models` 候选；修复归一化 `rmvpe` 误归 judge；UI 旧文案清理（Studio/Advanced/TrainCard，dev.35）；新用户弹窗加粗 + 默认音色提醒（dev.33）。干净测试目录（`F:/Xiaoman/tmp/xiaoman-newuser-clean`）实测：一键准备 6m45s（MSST，约20.4GB含缓存）→ 切 UVR6 40.6s → 整首《出境入境》7m55s done/dsvc，mix.flac 24,375,502 B / 230.8s / 歌词45行 / pitch notes567 corrected144 meanAbs3.68c max5.95c / autoKeyShift0；quality voiceDb-4.9/leadLost0.049/pitchCover1.0。
- **测试/审计/文档（Batch58–60）**：Rust `cargo test` **94 passed / 0 failed / 2 ignored**（测试夹具自包含化）；插件 vitest 清掉退役测试/过期默认后 **11 文件 / 89 tests 全绿**，`tsc` 0 错；DSH 同款 ctx 端到端干净目录 31 PASS（40s 本地片段 `music_learn` 157s、`voiceEngine=dsvc`、歌库2首、followup 收到、`/edit`/`music_pitch` 可读；2 项“失败”仅无令牌 `/api/quit` 被拒，属安全策略预期）；插件 runtime 新 UI `/ui/app/` Playwright/Edge 走查首页/学歌B站搜索/本地文件弹窗/歌库/播放/修音（参数 10/30/0.2/自动移调0/0）/更多/设置/模型均正常（console 仅已知 `/api/version` 404 P2）。
- **对外文档/搜索**（Batch59）：`plugin/dsh-sing-xiaoman/README.md` 重写（身份澄清=Windows 独立桌面软件+DSH 插件同一引擎；关键事实速查；0.4.3 vs 0.4.4-dev 差异表；常见问答；真实限制；新截图 4 张、删 5 张 12-12 旧图）；新增 `llms.txt`、`docs/说明书-0.4.4-详细版.md/.html/.pdf`；`package.json` description/keywords 更新；插件包 dev.36 把 `docs`、`llms.txt` 收入包。
- **点歌三端（Batch60 后，未推送）**：接口兼容新 Rust 壳/插件（实测 studio/library/jobs/audio/search 字段一致）；AstrBot `main.py`/README、QQ 层 `src/index.ts`+重建 `lib/index.js`/README、Coopanion README 已更新并转发 `job.warning`/label「注意：…」提醒（换声失败成品原唱、可能多人/双人合唱拆不干净）；均已同步本机副本；tsc/构建/语法检查通过；未实际用 QQ/AstrBot 账号发消息验收。

### 最终产物（2026-12-23 07:08）
- 桌面 NSIS：`target/release/bundle/nsis/XiaomanSing_0.4.4_x64-setup.exe` **6,553,135 B，md5 `422e34fc8482b7e2…`**（06:21 构建；逻辑 dev.34 修复版）；安装目录 `C:/Users/Administrator/AppData/Local/XiaomanSing/xiaoman-rust-shell.exe` 20,210,176 B md5 `5dd63730da796d57…`；UI `index-Dl0ysZ9Y.js` 684,686 B。
- 插件 `plugin/_packages/dsh-xiaoman-cover-0.4.4-dev.36.tgz` **14,019,704 B，md5 `ae5abc8fbef7f271bd7c35aacb5235a5`**，1632 文件；DSH profile 已同步 dev.36（`runtime/plugin/package.json`、`lib/client.js` __SING_VERSION__ 均 dev.36）；runtime exe `7b39f9eee1a4…` 20,211,712 B（dev.34 修复逻辑）。
- 以上改动大多未 commit/push（插件仓库 working tree 大量改动）；真实 Windows 数据目录未动；Linux 版尚未编译。

### Linux 接手
- **先读**：`F:/Xiaoman/xiaoman-pitch-engine/给Linux端的工程笔记.md`（状态/改动/产物/系统依赖/Tauri 配置/Rust 平台阻塞点/验收清单/红线）。Windows 的 NSIS/tgz 是最终产物，Linux 产物分开放，别覆盖；Linux 测试用独立 `XIAOMAN_DATA_DIR`（如 `/tmp/xiaoman-linux-test`），不要复制 Windows venv/exe/ffmpeg。
