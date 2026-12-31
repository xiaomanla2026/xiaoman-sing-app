# 小满的歌

在 Windows 或 Linux 上装一个软件，就能点歌、学歌、听翻唱；任何机器人（QQ、AstrBot、NoneBot、DSH……）都能调它。

## 下载（Windows 安装包）

**当前已发布：0.4.10（2026-12-31）**。它是 **Rust 壳**（Tauri 2）单文件 NSIS 安装包 `xiaoman-sing-0.4.10-windows-x64-setup.exe`（**随包附带详细说明书**；附件大小与校验见 release 页），不需要 Node.js——安装完成页有两个选项：「运行 XiaomanSing（打开软件）」和「查看详细说明书」。从 0.4.5 起「关于 → 检查更新」恢复可用；0.4.9 起 Windows 支持「立即更新」（下载 → SHA-256 校验 → 静默安装 → 自动重开）与「更新源」下拉（自动 / 仅连接 GitHub / 仅使用 ModelScope / 仅使用加速代理）；Linux 不支持一键更新，仍手动下载 AppImage / deb（查到新版先退出软件再运行安装包；歌库、模型、设置都在数据目录，不动）。

> **0.4.10 说明**：① 主页左上角「小满的歌」LOGO 条可点开快捷条「我的声音 / 双人合唱」：切换当前音色、双人合唱（自动识别 / 双人合唱 / 独唱）、换哪个声部（女声 / 男声 / 两个一起换），缺官方音色原地下载，带「训练我的声音」入口；学歌 / 重唱时 LOGO 条标出「独唱 / 对唱」，自动识别到双人合唱会弹气泡约 5.5 秒。② 默认女声换成「opencpop-专业女声（1500步）」（voice id `opencpop-1500`），男声 `nansheng-tenor2` 改为按需下载（默认对唱只换女声，选男声 / 两个一起换且缺男声时才提示下载）；拆男女声页显示各轨音色是否已下载、可直接点按钮下载，并新增「训练我的声音 →」按钮。③ 混音新增「自动压伴奏」（默认开）：按人声实际在唱的片段匹配响度，自动让伴奏低于人声约 3.5 dB，可在混音步骤调数值或关闭；对唱保持原比例；修音页试听与保存重唱同步使用。④ 对唱检测修正：按女声 / 男声主导段的中位音高比较（女声 ≥180Hz 且 ≥ 男声 ×1.25 才算对唱），默认只换女声；修音页重唱 / 试听把另一声部按学歌同比例混回。⑤ 修音引擎修掉局部半频、深坑、短尖刺造成的音高跳变；F0 裁判（judge）以 FCPE / RMVPE 为主候选（默认 RMVPE）、增加置信度加权，原曲参考只作平票 tie-break。⑥ 歌词时间轴缩放只在命中率明显变好时采用、过滤标题行；后台补词更准。⑦ 训练页新增三个选项：验证间隔（默认 150 步）、随机变调增强（默认开）、优化器（默认 Muon，可选 AdamW）；修掉「点开始训练立刻失败：ModuleNotFoundError: No module named 'tensorboard'」（引擎依赖补 tensorboard，一键准备自动补装，并给官方 saver.py 打幂等容错补丁）。⑧ 换声推理新增 method（euler / rk4，auto = 默认 euler）与 t_start（0–1，默认 0.0）；界面弹层提升到 top layer。⑨ 学歌提速：默认关的局部 CREPE 兜底不再白跑（省约 80–100 秒），学歌配置页探测换声桥超时 1200ms → 200ms；换声桥 `EADDRINUSE` 时先探 `/health`、自己的 home 就退出复用。⑩ 关于页更新源下拉改短标签 + 说明行；瘦身清理已退役代码与旧副本（Rust 壳编译 0 告警）。附件：Windows `xiaoman-sing-0.4.10-windows-x64-setup.exe`、Linux `XiaomanSing_0.4.10_linux-x64.AppImage` / `.deb`、DSH 主插件 `dsh-xiaoman-cover-0.4.10.tgz`；配套点歌插件线 QQ 插件 `dsh-xiaoman-qq` 0.4.8（Linux 适配版随本版发），AstrBot / Coopanion 保持 0.4.7。
> **0.4.9 说明**：修复 0.4.8 的「AI 访问」入口——原来卡片放在已不用的旧设置页里点不到，0.4.9 起单独成「更多 → 其他工具 → AI 访问」一页：打开开关，复制 MCP 配置到支持 MCP 的 AI 客户端即可（默认关）。其余同 0.4.8。另外加了「立即更新」：在「关于」页或启动时的更新弹窗点「立即更新」，就能按更新源自动下载新版安装包（SHA-256 校验）→ 静默安装 → 自动重新打开；「关于」页还加了「更新源」下拉：自动（推荐，按顺序换源：ModelScope 国内 → ModelScope 国际站 → Hugging Face → GitHub → 加速代理）/ 仅连接 GitHub / 仅使用 ModelScope / 仅使用加速代理。
> **0.4.8 说明**：① 新增「AI 访问（MCP）」——软件自带的 `xiaoman-rust-shell.exe --mcp` 提供标准 stdio MCP 服务，12 个工具与 DSH 主插件的 `music_*` 一一对应；开关默认关，可复制 MCP 配置（0.4.9 起入口为「更多 → 其他工具 → AI 访问」独立页）。② 默认配方更新：人声分离换 `sep-resurrection`、拆主唱换 `kara-anvuew`（ov2 加速），推荐模型约 3.4GB → 约 1.3GB。③ 拆主唱质检修复（纯和声段不再误回退整轨）+ 警告措辞改为「主唱分轨异常」。配套 DSH 主插件 `dsh-xiaoman-cover` 0.4.8；点歌插件线按自己的节奏发版，保持 0.4.7，不随本版发布。
> **0.4.10 整理说明**：清掉已退役的 web 死代码（`learner.ts`、`library/editor` 只留类型、旧 ui 产物）；插件仓里只测死代码的旧 vitest 用例（rerun-cache / storage-slim）也一并移除；Rust 壳 `cargo check --release` 0 告警。整理后基线：`cargo test --release` 141 passed / 2 ignored（Linux 143 passed / 2 ignored）、`tsc --noEmit` 0 error；下文历史段落里 0.4.3 时的「14 文件 / 107 tests」是当时数据，已不代表现状。

- **ModelScope**（国内直连，直链）：https://www.modelscope.cn/models/xiaomanla2026/xiaoman-sing-app/resolve/master/xiaoman-sing-0.4.10-windows-x64-setup.exe
- **ModelScope 国际站**：https://www.modelscope.ai/models/xiaomanla2026/xiaoman-sing-app/resolve/master/xiaoman-sing-0.4.10-windows-x64-setup.exe
- **Hugging Face**：https://huggingface.co/datasets/mmsljy/xiaoman-sing-app/resolve/main/xiaoman-sing-0.4.10-windows-x64-setup.exe
- **GitHub Releases**（直链）：https://github.com/xiaomanla2026/xiaoman-sing-app/releases/download/v0.4.10/xiaoman-sing-0.4.10-windows-x64-setup.exe
- 发布页（更新说明）：https://github.com/xiaomanla2026/xiaoman-sing-app/releases/latest

> 0.4.4 旧附件已按平台改名：GitHub 上 0.4.4 的 Windows 包叫 `xiaoman-sing-0.4.4-windows-x64-setup.exe`（原 `XiaomanSing_0.4.4_x64-setup.exe`），ModelScope 上仍是 `xiaoman-sing-0.4.4-setup.exe`。

### 从旧版（0.4.3 及更早）升级到 0.4.4

- **先卸载旧版「小满的歌」，再装 0.4.4 安装包**：0.4.4 换成了 Tauri Rust 壳 + NSIS 安装器（装到 `%LOCALAPPDATA%\XiaomanSing`），和 0.4.3 的旧壳安装器不是一套，不能原地覆盖。
- **不要点旧版里的「立即更新」**：旧版的自动更新助手只认旧安装器，装不了 0.4.4 新包。旧版仍能「检查更新」看到 0.4.4，但请按这里手动升级。
- 歌库、模型、设置都在 `%USERPROFILE%\.dsh\dsh-xiaoman-cover`，卸载旧版不会动它们；装好新版直接接着用。
- 同时用 DSH 插件的话：主插件 `dsh-xiaoman-cover` 在 DSH 插件页更新到 0.4.4；QQ 点歌 `dsh-xiaoman-cover-qq`、AstrBot 点歌插件、Coopanion 扩展都更新到 0.4.5。
- 更新后第一次用：打开软件 **更多 → 接入记录**，把 QQ 点歌、AstrBot、Coopanion、DSH 插件逐个点「允许」（本机桌面界面默认允许）。不点的话，插件来的点歌会被拦下并记录。

## 下载（Linux 版）

- **0.4.10（Rust 壳，Ubuntu 24.04；2026-12-31）**：`XiaomanSing_0.4.10_linux-x64.AppImage`（绿色包，加执行权限后直接运行）与 `XiaomanSing_0.4.10_linux-x64.deb`（`sudo apt install ./XiaomanSing_0.4.10_linux-x64.deb`，装完在应用菜单找「小满的歌 / XiaomanSing」；原文件名 `XiaomanSing_0.4.10_amd64.AppImage` / `XiaomanSing_0.4.10_amd64.deb` 为同内容副本）。含 0.4.10 全部更新（LOGO 快捷条、默认新女声、自动压伴奏、对唱检测修正、修音引擎修复、训练三选项等）。下载：本页 [GitHub Releases v0.4.10](https://github.com/xiaomanla2026/xiaoman-sing-app/releases/tag/v0.4.10) 附件、[ModelScope 国内](https://www.modelscope.cn/models/xiaomanla2026/xiaoman-sing-app/files)、[ModelScope 国际站](https://www.modelscope.ai/models/xiaomanla2026/xiaoman-sing-app/files)、[Hugging Face](https://huggingface.co/datasets/mmsljy/xiaoman-sing-app/tree/main)。**Linux 暂不支持「立即更新」一键更新，仍需手动下载 AppImage / deb。**
- **0.4.9（Rust 壳，Ubuntu 24.04；2026-12-30 用 WSL 重打）**：`XiaomanSing_0.4.9_linux-x64.AppImage`（绿色包，加执行权限后直接运行；97,839,608 B）与 `XiaomanSing_0.4.9_linux-x64.deb`（`sudo apt install ./XiaomanSing_0.4.9_linux-x64.deb`，10,264,498 B；装完在应用菜单找「小满的歌 / XiaomanSing」；原文件名 `XiaomanSing_0.4.9_amd64.AppImage` / `XiaomanSing_0.4.9_amd64.deb`）。含 0.4.9 全部更新（AI 访问 MCP、默认配方 sep-resurrection + kara-anvuew ov2、拆主唱质检与措辞修复）。下载：本页 [GitHub Releases v0.4.9](https://github.com/xiaomanla2026/xiaoman-sing-app/releases/tag/v0.4.9) 附件、[ModelScope 国内](https://www.modelscope.cn/models/xiaomanla2026/xiaoman-sing-app/files)、[ModelScope 国际站](https://www.modelscope.ai/models/xiaomanla2026/xiaoman-sing-app/files)、[Hugging Face](https://huggingface.co/datasets/mmsljy/xiaoman-sing-app/tree/main)。
- **0.4.7（Rust 壳，Ubuntu 24.04 实测；2026-12-27 用 WSL 重打）**：`XiaomanSing_0.4.7_linux-x64.AppImage`（绿色包，加执行权限后直接运行）与 `XiaomanSing_0.4.7_linux-x64.deb`（`sudo apt install ./XiaomanSing_0.4.7_linux-x64.deb`，装完在应用菜单找「小满的歌 / XiaomanSing」；原文件名 `XiaomanSing_0.4.7_amd64.AppImage` / `XiaomanSing_0.4.7_amd64.deb`）。下载：本页 [GitHub Releases v0.4.7](https://github.com/xiaomanla2026/xiaoman-sing-app/releases/tag/v0.4.7) 附件、[ModelScope 国内](https://www.modelscope.cn/models/xiaomanla2026/xiaoman-sing-app/files)、[ModelScope 国际站](https://www.modelscope.ai/models/xiaomanla2026/xiaoman-sing-app/files)、[Hugging Face](https://huggingface.co/datasets/mmsljy/xiaoman-sing-app/tree/main)。桌面本体与 0.4.5 相比只有版本号变化（0.4.7 的修复在 DSH 插件端）。
- **0.4.5 的 Linux 包没有单独发**（当时只重打了 Windows）；Linux 用 0.4.7 即可，内容含 0.4.5 的更新（对唱双音色、说明书入口等）。
- **0.4.4（Rust 壳，Ubuntu 24.04 实测）**：`XiaomanSing_0.4.4_linux-x64.AppImage` / `XiaomanSing_0.4.4_linux-x64.deb` 仍保留在 GitHub Releases 历史里。
- **0.4.3 旧壳**（GitHub Releases 里的 `xiaoman-sing-linux-x64-0.4.3.tar.gz` 与 `xiaoman-sing_0.4.3_amd64.deb`）：需要 Node.js 18+ 和 Chrome/Chromium/Edge；已被 0.4.4 Rust 壳取代。



学歌环境、模型、音色都在软件的「更多 → 设置 → 一键准备」里下载（不碰你别的 Python 环境）。

## 0.4.10 更新内容（2026-12-31，正式版）

- **主页 LOGO 快捷条「我的声音 / 双人合唱」**（新增）：左上角「小满的歌」LOGO 条点开后慢慢拉长（展开 1.2 秒 / 收回 0.72 秒，8 秒不操作自动缩回），露出当前音色与对唱模式；面板里可切双人合唱三选（自动 = 默认自动识别 / 双人合唱 / 独唱）、我的声音、换哪个声部（女声 / 男声 / 两个一起换）、第二人声音色与官方音色原地下载、缺 aufr33 模型下载、训练我的声音入口。学歌 / 重唱进行中 LOGO 条上标出「独唱 / 对唱」，自动识别到双人合唱弹气泡约 5.5 秒。
- **默认音色换了**：默认女声换成「opencpop-专业女声（1500步）」（voice id `opencpop-1500`）；男声 `nansheng-tenor2` 改为按需下载（默认对唱只换女声，只有选「两个声部一起换」或只换男声且缺男声时才提示下载）；拆男女声页显示各轨音色是否已下载、可直接点按钮下载，并新增「训练我的声音 →」入口。
- **混音「自动压伴奏」默认开**：按人声实际在唱的片段匹配响度，自动让伴奏低于人声约 3.5 dB（可在混音步骤调数值或关闭，回到手动比例）；修音页试听与保存重唱同步使用；对唱保持原比例。
- **对唱检测修正**：按女声主导段 / 男声主导段的中位音高比较（女声 ≥180Hz 且 ≥ 男声 ×1.25 才算对唱），不再把男声独唱误判成对唱，也不会因前 30 秒是男声主歌把真对唱误判成独唱；默认只换女声。
- **修音引擎修复**：修掉局部半频、深坑、短尖刺造成的音高跳变；F0 裁判（judge）增加置信度加权，原曲参考只作平票 tie-break（FCPE / RMVPE 主候选、默认 RMVPE）；对唱模式下重唱 / 试听把另一声部按学歌同比例混回。
- **歌词**：官方时间轴缩放改成「缩放后命中率明显变好才采用」，过滤带影视后缀的 LRC 标题行；后台补词更准。
- **训练页三选项 + 修训练启动失败**：验证间隔（默认 150 步）、随机变调增强（默认开）、优化器（默认 Muon，可选 AdamW）；修掉点开始训练立刻失败 `ModuleNotFoundError: No module named 'tensorboard'`（引擎依赖补 tensorboard，一键准备自动补装，并给官方 `saver.py` 打幂等容错补丁）。
- **换声推理新增参数**：`method`（euler / rk4，auto = 默认 euler）与 `t_start`（0–1，默认 0.0）。
- **学歌提速**：默认关的局部 CREPE 兜底不再白跑（省约 80–100 秒），真正运行时用 `MIOPEN_FIND_MODE=FAST`；学歌配置页探测换声桥超时 1200ms → 200ms。
- **换声桥**：`EADDRINUSE` 时先探 `/health`，自己的 home 就退出复用（不再堆多个桥实例）。
- **界面与瘦身**：界面弹层提升到 top layer；关于页更新源下拉改短标签 + 说明行；全局悬浮播放条在面板隐藏时也能出现；清理已退役的 TS/Python 代码和无引用旧文件，Rust 壳编译 0 告警。
- **配套点歌插件线**：QQ 点歌插件 `dsh-xiaoman-qq` 0.4.8（Linux 适配版随本版发：Linux 自带 NapCat 与 Linux QQ 启动、不用另装 QQ；Linux 语音 TTS 包；跨平台修复）；AstrBot 点歌插件 0.4.7、Coopanion 扩展 0.4.7 未动。**QQ 插件目前还没有读 `job.duet`、没有对唱提示。**

## 0.4.9 更新内容（2026-12-30，正式版）

- 修复 0.4.8 的「AI 访问（MCP）」入口：单独成「更多 → 其他工具 → AI 访问」一页（默认关；允许 AI 客户端访问开关 / 访问状态 / 交给 AI 配置（复制指令）/ 客户端配置（复制配置、复制命令））。
- 桌面软件 0.4.9：「关于」页 / 更新弹窗加「立即更新」（下载 → SHA-256 校验 → 静默安装 → 自动重启）与「更新源」下拉（自动 / 仅连接 GitHub / 仅使用 ModelScope / 仅使用加速代理；0.4.10 改短标签 + 说明行）。
- DSH 插件本身仍在 DSH 插件页更新；配套桌面软件 0.4.9；点歌三端保持 0.4.7 不变。

## 0.4.8 更新内容（2026-12-30，正式版）

- 新增「AI 访问（MCP）」：同一份 `xiaoman-rust-shell.exe --mcp` 提供标准 stdio MCP 服务，12 个工具与 DSH 主插件的 `music_*` 一一对应；开关默认关。
- 默认推荐配方更新：人声分离 `sep-kim` → `sep-resurrection`、拆主唱 `kara-becruily` → `kara-anvuew`（ov2 加速配置，质量一样、快约 1/3）。
- 拆主唱质检修复：主唱轨完全静音（≤ −80 dB）的纯和声 / 二胡段不再算坏帧；警告措辞改为「主唱分轨异常」。
- 清理一批不可达旧代码与旧测试；配套 DSH 主插件 0.4.8；点歌插件线保持 0.4.7。

## 0.4.7 更新内容（2026-12-27）

- Linux 外链改用系统浏览器打开；「检查更新」按平台给包（AppImage / deb / exe）。

## 0.4.6 更新内容（2026-12-27）

- DSH 插件端音频 / 图片 / 文件等有限响应先完整读进内存再交给页面，修 DSH 宿主在大音频响应背压下崩溃（学歌进度 SSE 仍透传）。
- 桌面软件 0.4.6 与 0.4.5 内容相同（仅版本号统一、重打安装包）。

## 0.4.4 更新内容（2026-12-24，正式版）

- **Rust 壳 + 内嵌插件**：0.4.4 起桌面版是 Tauri 2 Rust 外壳（Windows NSIS 单文件安装包约 9MB（8.39 MiB，随包附带详细说明书）；Linux AppImage / deb），不用先装 Node.js，也不需要旧版 VBS/批处理脚本。默认数据目录 `%USERPROFILE%\.dsh\dsh-xiaoman-cover`（Linux `~/.dsh/dsh-xiaoman-cover`）。
- **接入审核 + 接入记录页**（新增）：外部入口（QQ 点歌 / AstrBot / Coopanion / DSH「小满的歌」插件）默认待批准，在「更多 → 接入记录」允许后才能让软件学歌 / 直接播放成品；可拒绝 / 停用 / 重新允许；每次放行或拦截都留痕（来源、歌名、音源、结果、时间；最多 300 条，自动刷新）。本机桌面界面始终允许。
- **主页来源提示 + 只读工作流**（新增）：QQ 群/私聊、AstrBot、Coopanion 递交的学歌任务进行中，主页显示来源（如「QQ 群「…」递交的任务 · 要翻唱《…》」）和只读工作流，完成/失败自动消失；工作流首步文案按来源变化（本地 →「读取本地音源」；YouTube →「去 YouTube 取这首歌」；否则 →「去 B 站取这首歌」）。
- **封面按歌手搜**（修复）：本地源学来的歌，从「歌手-歌名.flac」或源目录名推断歌手再搜封面；修好了本地《光芒》（F.I.R.）被配成另一首同名歌封面的问题。
- **详细说明书重写**：14 章 + 附录、15 张实际界面截图（新增「接入审核与接入记录」「点歌插件」两章），HTML / PDF / Markdown 三份；**随安装包附带**，安装完成页第二个选项「查看详细说明书」直接打开。
- **点歌插件线 0.4.5（三个插件同步更新）**：
  - **DSH 的 QQ 点歌插件** `dsh-xiaoman-cover-qq`：带 QQ 接入凭据与来源（群名/群号/点歌人昵称/QQ 号）；「点歌设置」页（群白名单、私聊 QQ 号、连接 QQ 的方式、发出去的方式）；本地无损优先、多版本先列候选。
  - **AstrBot 点歌插件** `astrbot-plugin-xiaoman-cover`（同 `astrbot-plugin-xiaoman-sing`）：新增「扩展功能 → 点歌设置」页面（与 QQ 点歌设置同款界面，保存立刻生效）；自然语言点歌（「唱 歌名」「唱一首 X」「来一首 X」「点歌 X」「翻唱 X」，不依赖 AstrBot 的 LLM）；本地无损优先；带 AstrBot 接入凭据与来源。
  - **Coopanion「小满的歌」World 扩展** `cortico-world-xiaoman-sing`：新增「点歌设置」面板（软件地址、学一首最多等多久）；本地同名多首同名歌先列候选让 Coo 问你要哪一个（`choice` 参数）；学完在电脑上直接播放（ffmpeg 转 320k mp3 + Windows MCI）；带 Coopanion 接入凭据与来源；去掉旧「打开小满的歌界面」链接。
- **Linux 版同步**：新 Rust 核心（接入审核、封面修正等）与新界面，AppImage / deb 已打包（`cargo test` 104 passed / 0 failed / 2 ignored）。


## 0.4.3 更新内容（2026-12-20）

**相对 v0.4.2 的全部修改汇总（桌面 Windows / Linux + DSH 插件 + 引擎）**

## 一、修音新引擎：修音成为独立一级阶段

- **全新独立修音引擎 `pitch_engine.py`**：自动修音、手动修音、修音页全部统一走新引擎；`apply-ops` 与前端逐帧修音算法对拍误差 <0.1%。
- **修音页「一键自动修音」**：完成后显示摘要「修正 X 个音 · 容差内 Y 个 · 保留 Z 个」，并列出八度掉落、静音低音、极端滑落、快速回弹等修复明细；可折叠参数面板（容差 cents / 最大修正 cents / 强度 0–1 / 重置默认）。
- **默认修音参数调整**：容差 **20 音分**、强度 **0.6**、最大修正 **100 音分**；`steps.json`、引擎默认值、修音页「重置默认」三处一致。
- **自动音域与安全阀**：已验证的高音保留不折叠；少量超范围音符做局部整音八度折叠（伴奏不动），大量超范围才整首移调并同步伴奏；改动占比超过 85% 或平均修正超过 35 音分时自动降级保守；整首移调不重复施加（`convert` 不再二次移调）。
- **保留真实唱腔**：新增气泡音保护（原始音高 >0 且 <160Hz、目标 >200Hz 时保留原始气泡音）；「保留颤音」开关真正生效——默认整体平移保留颤音/滑音，关闭时才把被修正的音内部压平到目标音高。
- **更稳的音高轨迹**：零漂移高斯低通平滑（修掉整首慢慢移调的漂移）；修复长音里 50–300ms 的短促跳变/八度滑落；极端八度段用 CREPE 局部兜底；数值范围钳制防爆音；修音缓存命中时能正确恢复调性/移调状态与音准报告，引擎失败会清理旧残留。
- **重唱体验**：修音页重唱进度条（正在重唱整首·已用 N 秒·完成后显示用时）、全局重唱状态条（离开修音页在首页/歌库/设置也能看到进度与完成提示）、补上「← 返回」按钮；试听、保存、分段重唱统一走新引擎，保存超时放宽到 900 秒并正确传递推理步数。
- **混音相关修复**：修音/两轨混音比例改读歌曲配方的 `harmonyMix` / `accompanimentMix`（不再硬编码）；默认和声比例 **0.4**，和声混原声不换声；响度限制 `limit=0.891`；FLAC 输出固定 44.1kHz/16bit；分段交叉淡化改为对称淡出淡入；伴奏/和声保留未移调副本 `work/back_orig.wav`，多次重跑/切回原调不累积移调。

### 二、学歌流水线 2.0：部件化、可换模型、可单步重跑

- **流水线部件化**：拆为 14 个可组合阶段（load / separate / karaoke / dereverb / pitch / convert / opentune / denoise / deess / enhance / analyze / mix / loudnorm / lyrics），新增 `pipeline-manifest.json` 与 `assets/sing/stages/`；统一事件（开始/进行中/完成+耗时/缓存命中/跳过/失败原因），推荐默认链路 11 步（含降噪 + 去齿音），快速/轻量走更短链路。
- **模型与引擎**：
  - 推荐配方主分离回归 **Logic 六轨**（非人声五轨相加，修复旧相减伴奏问题）；快速/轻量默认 **deux 双轨直出伴奏**；修复 MSST 伴奏选错/被减掉的严重问题；修复拆主唱在伴奏占比高时误把整首和声顶替干声的问题。
  - **UVR6 内置化**：只带 21.5MB 纯 Python 推理源码，复用学歌环境的 Python/PyTorch，不再需要 7.9GB 的 UVR6 安装；UVR6 可直接运行 Mel-Band 三件套（Kim / becruily / anvuew）、合奏（Ensemble）、拆主唱标签选择；设置页「MSST 默认 / UVR6 内置」一键切换；模型页新增「当前配置」四个环节 + 单环节更换，全部模型与下载退到浏览页。
  - 新增「听词」组件 **Qwen3-ASR 1.7B + Qwen3 ForcedAligner 0.6B GGUF**（audio.cpp v0.9.6 Vulkan，Windows/Linux）；一键准备不再下载 3.1GB Whisper large-v3（仍留在模型货架可手动装）；听词对齐改逐段 ASR + 定位，低匹配/空结果不再假装找到时间轴。
- **学歌任务卡工作流**：任务卡显示每个节点的运行态与耗时，文字胶囊升级为只读迷你工作流 SVG（节点图+贝塞尔连线，进行中有脉冲，`prefers-reduced-motion` 关闭动画）；`out/workflow-run.json` 记录每个节点；节点耗时取整修复（59.6 秒 → 1 分 00 秒）。
- **单节点重跑**：学歌/重跑可按歌曲自己的 `recipe.json` 搭环境（不按当前设置重写配方）；`--from <step>` 只强制重算该节点及下游、上游用缓存；重跑歌词真正重算，其余节点重跑保留旧歌词与歌词耗时；重跑保留原来源（B 站/YouTube/本地文件/分 P）；重跑/重学完成事件按 `id|endedAt` 去重，能正常刷新、提示并自动播放；重跑缓存命中正确恢复调性/移调状态。
- **分步缓存与 5GB 上限**：降噪/去齿音/增强按成品签名缓存（成品变了或强制重跑才重做）；每首歌的 `work/` 自动清理，最多保留最近 3 首且总上限 **5GB**（保护正在学/排队的歌）；设置页新增「学歌分步缓存」卡片显示占用与首数，可一键清理（只删中间缓存，不动成品与歌库）；新增 `GET /api/.../cache`、`POST /api/.../cache-clear`。
- **学歌流程修复**：修音缓存/失败残留清理；分段兜底补传修音后音高计划；`--key` 重跑生效；`song.json` 原子写入；缓存命中补建伴奏；听词失败回退不破坏旧歌词；重学保留来源与页面状态等。

### 三、歌词与封面

- **歌词更准更干净**：扩充制作名单过滤（录混、小提琴、合唱、伴唱、和声编写、录音师、混音师、母带工程师、乐器类等），「录混：马涛」不再被当歌词，而「你说：我爱你」这类正常歌词保留；候选匹配严格校验歌手/歌名/时长并跳过伴奏、翻唱、片段、试听、铃声；影视剧后缀清洗（《玲珑》实测 36 行、首句 28.5 秒、命中 0.972）。
- **对齐健壮性**：空识别/低匹配不再返回假时间轴；词级对齐异常单独保护并保留官方时间轴；`--lyrics-only` 不再拿混音当干声；补歌词使用临时配置，不再覆盖歌曲原 `recipe.json`。
- **封面修复**：QQ 音乐搜索 `new_json=1` 返回的专辑字段是驼峰 `albumMid`，旧代码只认 `albummid`/`album.mid` 导致封面永远找不到——已兼容；搜封面时清洗影视/主题曲/《》后缀；在线缓存 1 分钟，找到真专辑图就缓存，找不到才生成标题图/用默认封面。

### 四、一键准备与下载：更完整、更透明、全程校验

- **一键准备三档链路**：推荐（全新安装约 11.0GB，补 6 项）/ 快速（约 6.5GB）/ 轻量（约 7.6GB），在设置页「新用户引导大卡」和「安装与准备」展开面板都能选；点选后缺失清单、总大小、按钮文字实时变化；准备中禁止切换链路；首页未就绪时显示「学歌环境还没准备好 · 去一键准备 →」。
- **准备完成自动引导**：一键准备完成后自动跳回主页，底部 Dock 三选项里的「学歌」按钮蓝紫渐变 + 光环脉冲高亮，上方弹出提示「已经可以开始学歌了」（15 秒或点「学歌」消失）；中途切走页面/重开软件也能继续等待并提示；准备失败不跳转并显示原因。
- **全新引导文案**：首次安装引导说明三条链路差别、大小和推荐链路，更新「更多 → 设置（学歌配置）」入口说明。
- **下载全部强制校验（重点修复）**：新增统一 `downloadVerified`：每个文件下完必须**大小完全一致 + SHA-256 一致**才算成功；不对就删掉换下一个镜像；全部失败抛出可读错误（哪个文件、实际/期望大小或哈希）并在准备页显示 `prepareError`，不再静默使用坏文件。覆盖 RMVPE、ContentVec、NSF-HiFiGAN、DDSP 源码关键文件、Qwen3-ASR 两个 GGUF、分离/拆主唱/去混响六件权重、默认音色模型+配置；AudioCPP/OpenTune 原有校验保留并统一；货架带 sha256 的模型照旧边下边校验。
- **RMVPE 错版本事故修复**：上游 `lj1995/VoiceConversionWebUI` 的 `rmvpe.pt` 现在是 `rmvpe2`（181MB、无 `model` 键），DDSP-SVC 6.3 加载会 `KeyError` 导致换声/F0 失败并静默退回原唱。已换成 230917 官方版 `model_70000`（368,492,925 字节，sha256 `19dc1809…`），上传到自己的魔搭镜像作国内首选，GitHub 官方 `rmvpe.zip` 兜底；旧安装里错误的 181MB 模型重跑一键准备会自动删除替换并校验；**实测修复后重学《G大调的悲伤》成功换成小满声音（`voiceEngine: dsvc`，5 段换声全部 ok）**。
- **换声失败不再静默**：学歌任务完成若成品是原唱（`voiceEngine: passthrough`），进度标签会明确显示「学会了（注意：换声失败，成品是原唱）」，不会再只报「学会了」。
- **更快更稳的下载**：
  - audio.cpp 运行包（87MB）优先走魔搭国内镜像，并同步上传魔搭国际站（.ai）作海外/备份，GitHub/代理兜底；实测魔搭国内分片约 36MB/s；
  - 多镜像并行探测与分片下载、分片低速超时（避免慢连接挂 4 分钟）、`.part` 断点续传、单连接 curl 兜底；货架模型支持多连接分片、进度、校验续传；
  - 一键准备安装顺序修正（先装换声环境再部署桥）；依赖探测补全；底模 `.sf_dlc` 按 SVCFusion DLC 格式正确解包（旧代码只解出 45KB data.pkl 必报大小不对），加并发锁、唯一临时目录、大小校验与原子改名。
- **准备清单/体积修正**：分离模型合计约 4.2GB、Logic 约 0.7GB；不再漏 Logic 权重；默认音色小满随一键准备装好。

### 五、换声桥 v4：按需启停、单实例、多宿主复用

- **不翻唱不起桥**：插件/桌面启动、一键准备只复制或更新桥文件（顺手收掉旧的 v3 常驻桥），不再 spawn 换声桥；打开修音页也不再起桥。只有真正要换声时才启动：学歌、单节点重跑、两轨换声、修音试听/保存整首重唱、换上换声模型、训练完成 reload。
- **翻唱完就停桥**：学歌任务完成/失败/取消（`onIdle`）、两轨子进程退出、整首修音保存后自动 `POST /shutdown`：先停 DDSP 引擎、F0 服务，再退出桥进程；实测《G大调的悲伤》学完 18:31:57 立即收桥；并修复「学完后后台补歌词误走 plan 再次拉起桥且不关」的问题（补歌词传 `lyricsOnly`，不起桥、不同步模型）。
- **单实例 / 多宿主复用**：同一数据目录、同一 v4 桥无论由桌面版、DSH 还是多开宿主启动都复用同一个；`/adopt` 登记宿主 PID，watchdog 在所有登记宿主都退出后才收尾；并发起桥按 `/health` 认赢家并 adopt；文件相同跳过复制、EBUSY 重试；只有端口被别的程序占用才自动 +1（最多 +20）并写 `port` 文件；`EADDRINUSE` 重试探测同 home 同版本桥并退出复用，不再出现 17 个桥实例。
- **轻量 F0 服务**：新增 `bridge/f0_server.py`，只加载 RMVPE/FCPE/CREPE，不加载 DDSP 换声模型，支持 `/health` `/shutdown` `/f0`；空闲 60 秒自退；CREPE 兜底前先释放换声引擎避免抢显存；`/stop-engine` 同时释放引擎与 F0；`/health` 增加 `f0Warm/f0Pid/engineWarm/parentPids` 等。
- **鉴权与安全**：桥与三个 DDSP 引擎服务（ddsp63/ddsp/dsvc）统一 `SVC_ENGINE_TOKEN` 校验，挡住网页无鉴权直连 6844；`/reload` 对外部复用引擎也正确 `/shutdown`；token 首次原子创建。
- **实测**：三路并发只起一个桥；同 home 第二个桥立刻退出复用；adopt 后杀一个宿主桥仍活着、全部宿主死后约 1.5 秒退出；端口被别的程序占时自动换到下一个端口；`/shutdown` 200 后退出。

### 六、界面与桌面体验

- **整体界面翻新**：保留蓝玻璃 + 插画背景，统一语义色令牌（浅色蓝白玻璃 / 夜间深蓝玻璃）；主导航精简，底部悬浮 Dock（歌库 / 学歌 / 更多），首页新增问候、最近学会封面、未就绪入口；更多页集中模型/训练/设置/关于入口；第一人称文案（「我」），首页按时段中性问候。
- **学歌页**：左主卡（B 站 / YouTube / 本地文件 / 学歌进度四个标签，搜索/结果/本地选歌/进度）+ 右卡（当前配方状态「已就绪，可以学歌」或还缺几项 + 三步摘要 + 学歌设置按钮；已学会/正在学计数）；最近 5 首展开、搜索内部滚动、本地文件用统一目录选择弹层；「听听」跳播放页；自定义直达高级设置。
- **模型页**：默认「当前配置」四环节（人声/伴奏分离、拆主唱/和声、去混响、音高提取）+「更换」单环节弹层（只列当前引擎可用，已装优先、专用/共用分组、未装可下载折叠）；「全部模型与下载」浏览页（可用/可下互斥、按引擎与流派分组、搜索、下载进度/取消）；模型行对齐与标签统一。
- **训练页**：页头改版；左主卡 = 状态 + 步骤①准备干声（从歌曲拆 / 录音去混响 / 只拆干声）+ 步骤②干声目录/底模 + 进度日志页脚；右参数卡 = 模型名/轮数/音高范围/「开始训练」；日志自动展开、收起状态记住；统一 `DirPick` 目录选择弹层（修复弹层透明重叠）。
- **设置页**：默认只留三张摘要卡（我的声音 / 引擎与学歌方案 / 模型与存放位置）；「换声音」窄抽屉只浏览+确定；「高级设置」改独立页（FineTune：左链路步骤 + 右检查器，步骤开关/参数草稿/「保存改动（N）」、混音比例、音高提取器、路径、缓存、匿名统计）；引擎一键切换有可见的进行中/成功/失败提示；一键准备三档与缓存卡片。
- **桌面迷你播放器（Windows 新增）**：
  - 主窗口关闭到托盘时自动在桌面右下角显示无边框圆角迷你播放条（不再只藏在托盘）；逻辑尺寸约 660×72，适配 175% DPI，可横向拖动/贴边，主题跟随深浅色；修掉高 DPI 下被压成小竖条/内容裁切、WebView2 黑角。
  - 内容 = 主页 Dock 单行胶囊（封面 + 歌名/歌手｜上一首/播放暂停/下一首｜可拖进度条 + 时间｜音量 + 静音｜停止 / 歌单 / ↑歌词 / 停止并收起），不带三个导航入口。
  - 歌单页可切歌、添加本地歌曲、自动匹配歌词；返回回到播放条。
  - 点 ↑ 在条正上方弹出同宽、零间隙的歌词卡片（默认收起；展开逻辑高 444，浅色柔光渐变 / 夜间深蓝两套、28 圆角、全歌词铺满卡片、当前句居中滚动高亮）；卡片无独立按钮，只能点条上 ↑ 收起；条与卡片同一窗口一起移动。
- **托盘/关闭行为**：Windows 点窗口 X 首次询问「全部退出，还是最小化到托盘」，记住选择；托盘菜单可「关闭窗口时重新询问」；托盘左键/右键「打开小满的歌」可正确唤回隐藏主窗口（修 WinForms 隐藏后 ShowWindow 不可靠）并收起迷你窗；Linux 无托盘点 X 关掉界面后服务自动退出释放 17890，再次启动正常（修 `pgrep -f` 匹配自身问题）；设置页删掉旧「退出小满的歌」按钮。
- **播放与悬浮条**：进度条 0.25s 线性平滑（拖动时关闭过渡）、悬停加粗/末端柔光；接入系统媒体键（`navigator.mediaSession`：播放/暂停/停止/上下首/快退快进 10s）；DSH 网页全局悬浮迷你播放条重构（圆角玻璃卡、封面/歌名/时间/细进度条/SVG 图标、右下角可调大小并持久化、双击恢复默认、↑ 展开/收起歌词、音量、停止/收起、支持 Document PiP 的环境可弹出到桌面）；修「停止/收起后过一会儿又弹出来」（挂载初始化/state 抖动把 hidden 重置）与重渲染重复弹出。
- **细节与无障碍**：全站微交互/焦点可见/按钮按下/弹层进入动画，`prefers-reduced-motion` 关闭动画；步骤行支持 Enter/Space 与 aria-expanded/label；Dock、图标按钮、滑块、分段、chips 补 aria-label/aria-pressed；App 全局空格不再吞按钮/下拉/滑块；设置配方乐观更新 + 串行保存防 2 秒轮询回弹；数字框可输入/失焦保存；模型/训练/学歌加载/失败态补齐；配色对比度与夜间主题复核。

### 七、自动更新与版本

- **启动检查更新**：每次打开桌面软件自动查一次（ModelScope 国内站 / 国际站 / GitHub / Hugging Face 四源，6 小时缓存）；有新版本在主页面弹窗显示「有新版本 vX」+ 版本更新说明 +「立即更新 / 稍后再说」；关于页显示版本徽标、更新说明、可手动「检查更新」。
- **下载安全校验**：更新安装包流式下载到 `.part`，按 CHANGELOG 的 SHA-256 校验（无摘要则要求有效 Authenticode 签名），校验通过才转到缓存并安装；失败不误装；忽略不合规的旧缓存。
- **自动更新助手修复**：更新助手改由 node 运行（原 PowerShell 脱离父进程起不来，卡在「正在更新…」），等待主服务退出 → 关闭窗口/托盘 → 静默安装（`/VERYSILENT`，最多重试 5 次）→ 重新打开；只替换程序文件，歌库/模型/设置不动；版本比较支持 `dev.N`/`rc.N` 预发布语义，避免 dev 版误报旧版更新。
- **DSH 插件端**：打开/插件设置页检测 npm 最新版本，有新版会弹「DSH 插件 dsh-xiaoman-cover 有新版本」并显示本版说明；插件更新在 DSH 插件页操作；插件版本号与桌面统一为 **0.4.3**。

### 八、安装、打包与跨平台

- **Windows 安装包**：统一版本号 0.4.3；去掉所有 VBS/批处理启动脚本（不再生成 `启动.vbs / 创建桌面快捷方式.vbs / 小满的歌.bat`），快捷方式与开机自启直接指 `xiaoman-sing.exe`；`win/Program.cs` 没有托盘进程时自动拉起 `tray.exe`。
- **桌面快捷方式兼容**：本机 `C:\Users\Administrator\Desktop` 是指向 F 盘的 junction，Inno 直接写 `.lnk` 会报 `IPersistFile::Save 0x800701C0 不受信任的装入点`；改为安装后由 `[Code]` 解析真实桌面路径再创建「小满的歌.lnk」（开始菜单照旧），修复 Installing shortcuts 报错，同时保留桌面图标任务。
- **启动更快**：壳的 `/api/health` 缓存体检结果（冷启动不再每次等 `studio.status()` 的约 2.5 秒）；插件加载约 0.1 秒；桌面主窗口等服务就绪即可进入。
- **Linux 安装包**：与 Windows 同插件/同壳重建——`xiaoman-sing-linux-x64-0.4.3.tar.gz`（绿色包，Node.js 18+ / Chrome/Chromium/Edge）与 `xiaoman-sing_0.4.3_amd64.deb`（安装到 `/opt/xiaoman-sing`，带 `/usr/bin/xiaoman-sing`、桌面菜单项、hicolor 图标；Depends `nodejs>=18, xdg-utils`，推荐 Chrome/Chromium/Edge）；`启动-linux.sh` 加 nvm 路径兜底；Linux 与 Windows 共享同一份插件/UI 构建。
- **整体安全与健壮性（后端审查修复）**：桌面壳 `/api/*`、`/files/*` 增加 Host/Origin/Same-Origin/Sec-Fetch-Site 校验与请求体大小限制，防恶意网页 CSRF；`/song-delete` 必须存在 `song.json`；`/settings`、`/recipe` 输入白名单/校验，慢请求后基于最新设置合并；换声引擎 token 鉴权；训练/数据集/音色管理的命令与路径校验、进程树清理、原子写入、保留名校验；YouTube/Telemetry/Agent 的边界修复；下载源无代理可达性审计与排序修正。

### 九、验证结论（本次 0.4.3 构建前）

- `tsc -p tsconfig.json --noEmit`：0 error；`vitest run`：**14 文件 / 107 tests passed**（新增 version/job-keys/mini-flow/rerun-cache 等测试）。
- Python 单测基线：**130/130 OK**（12-20 凌晨）；真实端到端：全新目录一键准备 `15/15`，推荐预设约 20.87GB 数据；真实重学《G大调的悲伤》**换声成功**（`voiceEngine: dsvc`，`autoTune.engine: pitch_engine`，换声 5 段合计 218.6s，成品 272.35s、`pitchCover 1.0`、42 行歌词恢复）；换声桥在任务结束后自动退出、无残留端口/进程。

## 0.4.2 更新内容（2026-12-15）

**修复自动更新**
- 0.4.1 点「立即更新」会卡在「正在更新…」：下载完成后，负责退出、静默安装、重新打开的更新助手原来用 PowerShell 脱离父进程启动，起不来也不写日志。现在助手改用 node 运行，日志仍写在同一份 `apply.log`。
- 更新过程不变：下载安装包 → 软件退出（窗口和托盘）→ 静默安装 → 装完重新打开；歌库、模型和设置不动。

## 0.4.1 更新内容（2026-12-15）

**界面改版**
- 顶部导航分页：歌库 / 学歌 / 模型 / 训练 / 设置 / 关于；学歌设置、训练、修音从抽屉改成独立页。
- 「模型」页集中管理货架（人声分离 / 拆主唱 / 去混响 / 听词分组）；「关于」页集中显示版本、更新说明与许可。
- 主题的「自动」跟随系统深浅色。

**自动更新（新增）**
- 打开软件自动检查一次，同时查四个下载源：ModelScope 国内站、ModelScope 国际站、GitHub Releases、Hugging Face；按响应速度依次回退下载。
- 有新版本弹窗列出本版更新说明，可以选「立即更新」或「稍后再说」；关于页也能手动检查更新、查看更新说明。
- 「立即更新」会自动下载安装包 → 退出软件（连同窗口和托盘）→ 静默安装 → 装完重新打开。只替换程序文件，歌库、模型和设置（`~/.dsh/dsh-xiaoman-cover`）不会动。
- DSH 插件端同步：有新版本时提示，并显示这一版更新了什么。

**修复**
- 歌词时间轴对齐：起点取第一段真正的人声（≥0.2 秒），避开前奏气声；缩放后按缩放后的行重新拟合偏移。《木兰星》30 句句首误差从最大约 9.2 秒降到不超过 0.24 秒。
- 歌库点「学歌进度」条会直接打开「学歌进度」页，不再跳到默认的「B 站找」；学歌页会记住上次看的标签页。

## 0.4.0 更新内容（2026-12-14）

**关于版本号**：从 0.3.4 跳到 0.4.0 **不是大改**。这次是把桌面软件和 DSH 插件的版本号统一：桌面原来在 0.3.x、插件在 0.1.x，两条线各走各的；现在两边都用 0.4.0，本版没有不兼容改动。

**修复**
- 一键准备补齐模型：原来只检查分离模型、只下载歌词模型，拆主唱（Kim/becruily）缺了不补，干净环境会「报还缺模型但点了不装」。现在会检查分离+拆主唱，并遍历全部模型下载。
- 学歌前自动补模型：只缺模型时自动补并显示「正在补 X…」进度。
- 登录状态失效时显示中文提示（刷新页面或重启 DSH）。
- 桥端口复用兼容旧版，不再每次 +1 堆端口。
- mp3 编码后峰值二次压限，避免播放器削顶。
- 远程学歌分支的未定义变量修掉。

**优化**
- 混音比例进设置页：伴唱保留（默认 0.6）、伴奏相对人声（默认 0.9），滑块 + 数字框。
- 一键准备按钮显示「补 N 项，约 X GB」。
- 引导文案、YouTube 搜歌提示、一键准备先查配方兼容。
- 上一版 0.3.4 的「一键准备下齐推荐配方模型（kim+becruily+anvuew，约 3.5GB）」继续有效。

## 0.3.4 更新内容（2026-12-13）

**一键准备补全（重要）**
- 一键准备现在会把推荐配方的模型一次下齐：kim 分离（913M）+ becruily 拆主唱（1.7G）+ anvuew 去混响（913M），约 3.5GB，不需要再去「学歌设置 → 模型货架」手动下载。
- 已经下过的文件跳过；老用户重跑一键准备会自动补齐缺失的模型。

## 0.3.3 更新内容（2026-12-13）

**学歌链路（质量 + 速度）**
- 推荐配方换成 Mel-Band RoFormer 三件套：kim 分离 → becruily 拆主唱 → anvuew 去混响（旧版是 logic 六轨 + frazer）。
- 分离速度 109 秒 → 25 秒；整首学歌从约 10 分钟降到 6 分半。
- 拆主唱 leadLost 从 19.8% 降到 1.2%，开头原声残留和 4:34 段的主唱都明显改善。
- 「一键准备」不再下载 logic 六轨 + frazer（省约 1.8G），只装分离代码 + anvuew 去混响（913M），kim/becruily 从货架按需下。

**无损成品**
- 本地无损源（flac/wav/ape/aiff）学出来是 `mix.flac`（44.1kHz / 16bit），不再转 mp3。
- 修了两个 bug：无损判断的正则写错导致永远匹配不上；混音被 loudnorm 抬到 32bit/192kHz（比原曲还大 3 倍）。

**歌词**
- 优先 QQ 音乐（歌名 + 歌手搜索），排除 Live 版；歌词偏移限制 ±3 秒、逐行吸附窗口 1.8 秒，不再「越唱越偏」。

**界面**
- 按钮统一主题色（深色主题藏青），「收起/展开」带边框，一眼能看出是按钮。
- 模型货架按用途分 5 组（人声分离 / 拆主唱 / 去混响 / 听词 / 其他），每组可折叠，并显示 MSST 官方中文介绍（39 个模型）。
- 修正深色主题下的下拉菜单和输入框（之前发白看不清）。


**歌曲管理（右键菜单）**
- 歌库封面右键 4 项：**重唱一遍 / 删除整首歌曲 / 只保留歌曲·歌词·封面（清掉 edit 分轨）/ 去歌曲目录**。
- 学歌进度右键：**重新学 / 删除记录**——失败、取消（已退）的记录也能右键重来。

**兼容与修复**
- 新用户不再引用开发机路径（F:/AI-Song 等 3 处），干净安装可直接用。
- 窗口打开居中（之前会偏到右下角）。
- DSH 插件端同步：同样的链路、货架分类和界面调整。

## 安装

- **Windows**：双击 `xiaoman-sing-0.4.10-windows-x64-setup.exe`（0.4.4 时旧名 `XiaomanSing_0.4.4_x64-setup.exe`，之后按平台改名）一路下一步（当前用户安装，不需要管理员，默认装到 `%LOCALAPPDATA%\XiaomanSing`）；装完开始菜单 / 桌面有「小满的歌 / XiaomanSing」。**完成页两个选项**：「运行 XiaomanSing（打开软件）」和「查看详细说明书」（打开随安装包附带的详细说明书 `bundle-runtime\docs\manual.html`，同目录有 `manual.pdf`、`manual.md`）。
- **Linux**：AppImage 加执行权限直接运行；deb 用 `sudo apt install ./XiaomanSing_0.4.10_linux-x64.deb`（原 `XiaomanSing_0.4.10_amd64.deb`），装完应用菜单找「小满的歌 / XiaomanSing」（详见 `dsh-xiaoman-cover` 仓库的详细说明书 2.5）；Linux 暂不支持「立即更新」，需手动下载新包。

**系统要求**

- Windows 10 / 11 64 位，或 Linux（Ubuntu 24.04 实测，AppImage / deb）
- 学歌要显卡：NVIDIA（CUDA）或 AMD（ROCm）独显；显存 8GB 可跑、推荐 12GB+；纯 CPU 能学但很慢
- 一键准备：推荐链路全新约 11.0 GB 模型/环境（快速约 6.5 GB，轻量约 7.6 GB）；建议磁盘留 20 GB 以上


## 第一次用

1. 打开软件。未就绪时首页会提示「学歌环境还没准备好 · 去一键准备 →」，点进「更多 → 设置（学歌配置）」
2. 选链路（推荐 / 快速 / 轻量），点「一键准备」，等它下完（可以切走页面，后台继续）
3. 点底部「学歌」，输入歌名/歌手、粘贴 B 站链接或选本地音频，等它学完（几分钟到十来分钟）
   - 学独唱小贴士：「更多 → 设置 → 对唱歌曲 · 拆男女声」默认「自动」时会先试拆男女声（约 27 秒），再按女声 / 男声主导段的中位音高比较判断是不是真对唱（女声 ≥180Hz 且 ≥ 男声 ×1.25 才算对唱），不是对唱就自动回退拆主唱；**独唱推荐改「关」**，直接走拆主唱，每首省约 27 秒（对唱才用「自动 / 开」）
4. 「歌库」点封面就能听；「修音」页可以改每句音高
5. 从外部点歌插件（QQ 点歌 / AstrBot / Coopanion）或 DSH 里点歌前，先到「更多 → 接入记录」点「允许」对应接入
6. 左上角「小满的歌」LOGO 条可点开快捷条「我的声音 / 双人合唱」：切当前音色、双人合唱模式（默认自动识别 / 双人合唱 / 独唱）、换哪个声部（女声 / 男声 / 两个一起换），以及训练我的声音入口


## 给机器人用（不需要界面）

软件启动后在本机开 HTTP 服务（默认 `127.0.0.1:17890`），当前接口在 `/api/dsh-xiaoman-cover/` 下（`studio | library | search | learn | jobs | audio` 等），桌面界面与所有点歌插件用的都是这一套。**外部调用要过接入审核**：QQ 点歌、AstrBot、Coopanion、DSH「小满的歌」插件各有自己的接入凭据（数据目录 `access.json`），要在软件「更多 → 接入记录」里允许；没被批准的调用会被 403 拦下并留痕。

现成的三个点歌插件（点歌插件线，都只是调用软件的配套入口，不是软件本体）：

- **DSH 的 QQ 点歌插件** `dsh-xiaoman-qq`（旧名 `dsh-xiaoman-cover-qq` / `dafeiyu-qq` 已退役 / 改名；**0.4.8 Linux 适配版随 0.4.10 一起发**）：QQ 群 / 私聊里「唱 歌名」；设置页在 DSH 侧栏「点歌设置」（允许点歌的群、允许私聊的 QQ 号、连接 QQ 的方式、发出去的方式）；保存后重启 DSH 生效。Linux 上自带 NapCat（`NapCat.Shell.Linux.Node.zip` 约 313MB，或导入本地包；自带 Linux QQ 启动、不用另装 QQ）与 Linux 语音 TTS 包（`XiaomanVoicePack-linux.zip`），并修了一批跨平台问题。**目前 QQ 插件还没读 `job.duet`、没有对唱提示。**
- **AstrBot 点歌插件** `astrbot-plugin-xiaoman-cover`（同 `astrbot-plugin-xiaoman-sing`，0.4.7 未动）：在 AstrBot 群 / 私聊直接说「唱 歌名」「唱一首 X」「来一首 X」「点歌 X」「翻唱 X」；设置页在 AstrBot WebUI「扩展功能 → 点歌设置」（群白名单、私聊 QQ 号、软件地址、发出去的方式），保存立刻生效；本地无损优先。
- **Coopanion「小满的歌」World 扩展** `cortico-world-xiaoman-sing`（0.4.7 未动）：在 Coopanion 里对 Coo 说「唱 歌名」；「World 扩展 → 小满的歌 → 点歌设置」（软件地址、学一首最多等多久，1–60 分钟，默认 15）；本地无损优先，同名多首先列候选让 Coo 问你要哪个；学完在这台电脑上直接播放（Windows）。

三个插件都会带自己的接入凭据和来源（QQ 群名/点歌人、AstrBot、Coopanion 等）；详细操作见 `dsh-xiaoman-cover` 仓库的详细说明书（安装包里也随带）。


## 数据在哪

- 歌库、设置、模型、接入凭据 `access.json` 都在数据目录：Windows 默认 `%USERPROFILE%\.dsh\dsh-xiaoman-cover`，Linux 默认 `~/.dsh/dsh-xiaoman-cover`；可用环境变量 `XIAOMAN_DATA_DIR` 精确指定
- 日志：Windows `%LOCALAPPDATA%\XiaomanSingData\rust-shell.log`
- 卸载默认保留数据目录（要彻底删干净需手动删它）


## 卸载

- Windows：「设置 → 应用 → 已安装的应用」找「小满的歌 / XiaomanSing」卸载；或开始菜单/安装目录的卸载项。卸载默认不删数据目录。
- Linux（deb）：用系统包管理器卸载；AppImage 直接删文件即可。


## 许可

**PolyForm Noncommercial License 1.0.0 + NO CLAUDE 附加条款** —— 可以免费使用、修改、再分发，**不允许商业使用（包括打包成收费软件、套壳卖、做成付费安装包）**。

**NO CLAUDE 附加条款**（自 0.4.5 起）：在上述许可之上附加——不向 Anthropic, PBC 及其关联方（以及代表它们行事的员工/代理、它们的爬虫/训练与评测管线/模型/服务）授予本项目（源码、文档、配置、权重、截图、音视频等）任何权利，包括访问、抓取、训练、微调、蒸馏、评测、生成合成数据，乃至内部研究；独立第三方正常使用不受影响。文本仿 MITNC-1.0 结构，全文在 LICENSE 末尾，旧版本不追溯。

完整条款见 [LICENSE](./LICENSE)。

配套的 DSH 插件 `dsh-xiaoman-cover` 用同一个许可（同样附带 NO CLAUDE 附加条款）。

## 版本规则

语义化版本：修 bug 升 PATCH (0.3.0 → 0.3.1)，加功能升 MINOR (0.4.0)，不兼容/推翻重做升 MAJOR (1.0.0)。发版打 tag `vX.Y.Z`，附件名带版本号。

- **主程序线**：桌面软件（Windows / Linux）与 DSH 主插件「小满的歌」（`dsh-xiaoman-cover`）。线上最新正式版 **0.4.10（2026-12-31）**（Windows 桌面版、Linux 桌面版与主插件；LOGO 快捷条、默认新女声与男声按需下载、自动压伴奏、对唱检测修正、修音引擎修复、训练三选项等）。
- **点歌插件线**（独立版本线，不和主程序强行统一）：DSH 的 QQ 点歌插件 `dsh-xiaoman-qq`（旧名 `dsh-xiaoman-cover-qq`；Linux 适配版 **0.4.8** 随主程序 0.4.10 一起发）、AstrBot 点歌插件 `astrbot-plugin-xiaoman-cover` / `astrbot-plugin-xiaoman-sing`（0.4.7）、Coopanion「小满的歌」World 扩展 `cortico-world-xiaoman-sing`（0.4.7）（自己的版本线，不和主程序/主插件强行同号；点歌功能没变化就不发）。
