# 小满的歌（Cortico World）点歌扩展 0.4.4

让 Coopanion 的桌宠 Coo 接入「小满的歌」桌面软件：对话里说「唱 晴天」，软件在后台学歌（或直接从歌库取），学完把成品发回来。

## 安装

1. 先装好「小满的歌」（Windows 安装包或 Linux 版都行），它默认在 `127.0.0.1:17890` 提供服务：
   下载地址 <https://github.com/xiaomanla2026/xiaoman-sing-app/releases/latest>
2. 在 Coopanion 的扩展市场安装本扩展
3. 对 Coo 说「唱 暗恋」即可

## 依赖

- 需要「小满的歌」软件在运行（它会自动发现 DSH 里已有的歌库）
- Windows 10/11 或 Linux（Windows 版用安装包，Linux 版是绿色压缩包）

## 许可

AGPL-3.0。成品分发遵循软件本体与上游模型的许可。

## 0.4.4 同步（2026-12-20，点歌插件独立版本线）

- 点歌插件（QQ 层 / AstrBot / Coopanion）统一版本 **0.4.4**，与软件主程序 0.4.3 分开计版本；npm 包名 `cortico-world-xiaoman-sing`（带 `cortico-world-` 前缀）。

- 与软件端 0.4.3 同步接口/参数：改走 `/api/dsh-xiaoman-cover/studio | library | search | learn | jobs | audio`（旧独立服务 `/api/sing`、`/api/job/:id`、`/api/file/:id` 已不再依赖）。
- 点歌前先查 `/studio`：软件没开、没就绪时直接告知缺哪些（不再把请求丢给旧接口）；学歌/重学仍完全按软件当前设置执行（配方与步数、和声/伴奏混音比例、音高/分离/听词引擎、音色）。
- 回复文字会带上「软件当前参数」；`maxWaitMinutes` 配置 1–60 分钟生效（旧代码数学上限写死 10 分钟，默认 15 却只等 10 分钟）。
- 成品兼容 0.4.3 默认无损 FLAC：有 ffmpeg 转 320k mp3 再返回，没有 ffmpeg 就按 `.flac` + `audio/flac` 如实返回（不再把 flac 字节标成 mp3）；支持 mp3/wav。
- 歌库已有直接发；没有时用 `/search` 挑最像的原唱版本再 `/learn`，轮询 `/jobs` 使用 `reason`（旧代码读 `job.error` 永远显示未知错误），完成用 `/audio?id=` 取成品。
- 修正旧文案「本机正在放」——实际并没有自动播放；工具说明里的 `hear` 改为兼容参数（无论是否填都附带成品音频供 `qq_send` 发送）。
