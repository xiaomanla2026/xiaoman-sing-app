# 小满的歌（Cortico World）点歌扩展 0.4.8

让 Coopanion 的桌宠 Coo 接入「小满的歌」桌面软件：对话里说「唱 晴天」，软件在后台学歌（或直接从歌库取），学完把成品发回来。

## 0.4.8（2026-12-31，点歌插件线）

- 与 DSH「小满的 QQ」`dsh-xiaoman-qq` 0.4.8、AstrBot 点歌插件 0.4.8 同号发布；本扩展功能/代码沿用 0.4.7，无改动。配套桌面软件「小满的歌」0.4.10（点歌调用接口未变）。

## 0.4.7（2026-12-29，点歌插件线）

- 与 DSH「小满的 QQ」`dsh-xiaoman-qq` 0.4.7、AstrBot 点歌插件 0.4.7 同号发布；本扩展功能/代码沿用 0.4.6，无改动。

## 0.4.6（2026-12-28，点歌插件线）

- 去掉重复的自定义「点歌设置」面板，只保留 Coopanion 原生「配置」页 5 项：小满的歌软件地址 / 学一首最多等多久 / 本地无损曲库目录（可选）/ 同一首冷却（分钟，默认 30）/ 搜到多个版本时最多列几个（默认 4）。改完重启 Coopanion 生效。
- Coopanion 的 QQ 点歌同步 DSH 规则：自然语言触发（唱 / 点歌 / 我想听你唱 / 来一首 / 翻唱）；放原曲 `original=true`（本地无损 → 软件歌库原曲 → 提示先学）；同一首冷却 30 分钟（候选期间不记）；搜到多个版本先列候选、带 choice 再定；本地无损曲库只读本扩展自己的配置（`worlds.xiaoman-sing.localDirs`）。
- ffmpeg 自动查找同时认 Windows 的 `engine/bin/ffmpeg.exe` 与 Linux 的 `engine/bin/ffmpeg`（无后缀，平台对应的排前面），找不到再退回 PATH。
- 版本号统一回点歌插件线 0.4.6（与 DSH `dsh-xiaoman-qq`、AstrBot 插件同号；不升大版本）。

## 升级须知（0.4.5）

- 要配合「小满的歌」0.4.4 使用：把本扩展更新到 0.4.5（Coopanion 的扩展/市场里更新，npm 包 `cortico-world-xiaoman-sing@0.4.5`）。
- 0.4.5 起调软件接口会带 Coopanion 接入凭据。更新后第一次用，打开软件 **更多 → 接入记录**，把「Coopanion」点「允许」；不点会被软件拦下并留痕。
- 旧版 0.4.4 不带凭据，在 0.4.4 主插件 + 新软件上会被拒（403）。
- 新版本 World 页面里有「点歌设置」面板（软件地址、学一首最多等多久）。
- Windows 桌面版 0.4.4 换了新安装器：先卸载旧版「小满的歌」再手动装新包（别点旧版的「立即更新」）；数据在 `%USERPROFILE%\.dsh\dsh-xiaoman-cover` 不动。

## 安装

1. 先装好「小满的歌」（线上最新正式版 0.4.4；Windows 桌面版是 Rust 壳安装包、不用 Node.js；Linux 0.4.4 也有 AppImage / deb），它默认在 `127.0.0.1:17890` 提供服务：
   下载地址 <https://github.com/xiaomanla2026/xiaoman-sing-app/releases/latest>
2. 在 Coopanion 的扩展市场安装本扩展
3. 对 Coo 说「唱 暗恋」即可

## 依赖

- 需要「小满的歌」软件在运行（它会自动发现 DSH 里已有的歌库）
- Windows 10/11 或 Linux（Windows 版用 NSIS 安装包；Linux 版 0.4.4 Rust 壳用 AppImage / deb）

## 许可

PolyForm-Noncommercial-1.0.0（与主程序一致；见 package.json 与 LICENSE）。成品分发遵循软件本体与上游模型的许可。

## 0.4.4 同步（2026-12-20，点歌插件独立版本线）

- 点歌插件（QQ 层 / AstrBot / Coopanion）统一版本 **0.4.4**，与软件主程序 0.4.3 分开计版本；npm 包名 `cortico-world-xiaoman-sing`（带 `cortico-world-` 前缀）。

- 与软件端 0.4.3 同步接口/参数：改走 `/api/dsh-xiaoman-cover/studio | library | search | learn | jobs | audio`（旧独立服务 `/api/sing`、`/api/job/:id`、`/api/file/:id` 已不再依赖）。
- 点歌前先查 `/studio`：软件没开、没就绪时直接告知缺哪些（不再把请求丢给旧接口）；学歌/重学仍完全按软件当前设置执行（配方与步数、和声/伴奏混音比例、音高/分离/听词引擎、音色）。
- 回复文字会带上「软件当前参数」；`maxWaitMinutes` 配置 1–60 分钟生效（旧代码数学上限写死 10 分钟，默认 15 却只等 10 分钟）。
- 成品兼容 0.4.3 默认无损 FLAC：有 ffmpeg 转 320k mp3 再返回，没有 ffmpeg 就按 `.flac` + `audio/flac` 如实返回（不再把 flac 字节标成 mp3）；支持 mp3/wav。
- 歌库已有直接发；没有时用 `/search` 挑最像的原唱版本再 `/learn`，轮询 `/jobs` 使用 `reason`（旧代码读 `job.error` 永远显示未知错误），完成用 `/audio?id=` 取成品。
- 修正旧文案「本机正在放」——实际并没有自动播放；工具说明里的 `hear` 改为兼容参数（无论是否填都附带成品音频供 `qq_send` 发送）。

## 2026-12-23 兼容性更新（v0.4.4 点歌层）

- 新版「小满的歌」0.4.4-dev（Rust 壳桌面版 / 新版 DSH 插件）沿用 `/api/dsh-xiaoman-cover/studio | library | search | learn | jobs | audio` 接口和字段，本扩展**无需改代码/配置**即可继续用；默认学歌链路自动跟随软件当前设置（当前推荐：Kim Mel-RoFormer 分离 + 轻修 10/0.2/30 不移调 + 三裁判 F0 + 25 步换声，默认不开降噪/去齿音）。
- 已实测新版接口：`/studio` 返回 `recipe.use.steps`（9 步）、`voices/voice`、混音比例与 `pitchEngine/separatorEngine`；`/search` 返回 `bvid/title/up/durationSec/page`；`/jobs` 终态带 `state/label`，`/audio?id=` 可直接取到 `flac`/`mp3`（本扩展已有 flac→mp3 兜底）。
- 提示：新版任务 `job.warning` 或 label 中「注意：…」（换声失败成品是原唱、多人/双人合唱拆不干净等）会由本扩展的 `warn` 逻辑附带在回复里（label 含「原唱/失败」时）；完整建议文案见 `job.warning`，本扩展目前只带 label 摘要，属可选增强。

## 0.4.5 新增：点歌设置面板（2026-12-24）

Coopanion 里「World 扩展 → 小满的歌」页现在有「点歌设置」面板（`dist/webui.js` + `dist/webui.css`，package.json 的 `cortico.webUiClient` / `webUiStyle`）：和 DSH 的 QQ 点歌设置页同一套观感（深蓝渐变 + 圆角卡片）。可改两项（Coopanion 扩展自己的配置，存在 Coopanion 的 `config.json` 的 `worlds.xiaoman-sing` 段）：
- 小满的歌软件地址（`serverUrl`）
- 学一首最多等多久（`maxWaitMinutes`，1–60 分钟）
保存走 Coopanion 的配置面（`ctx.setConfig('world:xiaoman-sing', ...)`），立刻生效。

## 0.4.5：点歌体验、接入与本地优先（2026-12-24）

- **本地无损优先**：读 `~/.dsh/dsh-xiaoman-sing-qq/settings.json` 的 `localDirs`（如 `F:/张靓颖`、`F:/YINYUE`），按歌名匹配本地音频；找不到才走 B 站搜索。
- **本地同名多首不擅自挑**：列候选让 Coo 先问用户要哪一个；用户选定后带 `choice`（编号 / 歌手 / 文件名关键字）重新调用才开始学。匹配忽略 `-` 等分隔符，带歌手的说法（「唱 张靓颖 光芒」）也能直接命中本地文件。
- **学完在这台电脑上直接播放**：用软件自带 ffmpeg 把成品转 320k mp3，再用 Windows MCI 播放（点新歌先停上一首）；没有 ffmpeg 或非 Windows 时把音频放进回执附件并如实说明。歌库已有 → 直接播放成品。
- **接入凭据与来源**：调用软件带 Coopanion 接入凭据（`x-xiaoman-client: coopanion` + `x-xiaoman-token`）和 `origin: {via:'coopanion'}`；需要在软件「更多 → 接入记录」里允许「Coopanion 扩展」，否则会收到「接入没有获批准」。
- **World 页面**：`panels: [{ id: 'settings', title: '点歌设置' }]` + 自带客户端面板 `dist/webui.js` / `dist/webui.css`（见上一节）；之前那条「打开小满的歌界面」链接已去掉。
- 本地源学的歌，封面按歌手匹配（《光芒》F.I.R. 不再配成别的同名歌封面；软件侧修复）。
