# 小满的歌

在 Windows 或 Linux 上装一个软件，就能点歌、学歌、听翻唱；任何机器人（QQ、AstrBot、NoneBot、DSH……）都能调它。

## 下载（Windows 安装包，29MB）

- **ModelScope**（国内直连）：https://www.modelscope.cn/models/xiaomanla2026/xiaoman-sing-app/resolve/master/xiaoman-sing-0.3.4-setup.exe
- **Hugging Face**：https://huggingface.co/datasets/mmsljy/xiaoman-sing-app/resolve/main/xiaoman-sing-0.3.4-setup.exe
- **GitHub Releases**：https://github.com/xiaomanla2026/xiaoman-sing-app/releases
- **Gitee**：https://gitee.com/xiaomanla2026/xiaoman-sing-app/releases （需登录 Gitee）

## 下载（Linux 版）

Linux 版是绿色压缩包（约 2MB，需要 **Node.js 18+** 和 **Chrome/Chromium**）：

- **GitHub Releases**：https://github.com/xiaomanla2026/xiaoman-sing-app/releases/latest （找 `xiaoman-sing-linux-x64-0.3.4.tar.gz`）
- **Gitee Releases**：https://gitee.com/xiaomanla2026/xiaoman-sing-app/releases

1. 解压 `xiaoman-sing-linux-x64-0.3.4.tar.gz`
2. 首次：`chmod +x 启动-linux.sh`
3. 运行 `./启动-linux.sh`——自动开窗口、起本地服务（默认 `127.0.0.1:17890`）

壳会自动找系统里的 Chrome / Chromium / Edge；如果都没有，先装一个（Debian/Ubuntu：`sudo apt install chromium`）。学歌环境和模型跟 Windows 版一样，在「一键准备」里下载。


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

1. 双击 `xiaoman-sing-0.3.4-setup.exe`
2. 一路下一步（不需要管理员，装到用户目录）
3. 开始菜单 / 桌面会有「小满的歌」

**系统要求**

- Windows 10 / 11，64 位
- 学歌要显卡：NVIDIA（CUDA）或 AMD（ROCm）；纯集显能装、能开界面，但学一首要几小时
- 窗口用系统自带的 Edge（Win10/11 都有）；没有 Edge 会自动用默认浏览器打开
- 首次「一键准备」要下载约 11.4 GB 模型（学歌环境 5G + 分离 1.8G + 听词 3.6G + 音色 1G）

## 第一次用

1. 打开软件 → 右上角「设置」（或第一次自动弹出「学歌设置」）
2. 点「一键准备」，等它下完（可以关掉页面，后台继续）
3. 点「＋ 学一首」，粘贴 B 站链接或歌名，等它学完（几分钟）
4. 歌库点开就能听；「修音」页可以改某句的音高

## 给机器人用（不需要界面）

软件启动后开一个本地 HTTP 服务（默认 `127.0.0.1:17890`），任何能发 HTTP 的程序都能调：

| 接口 | 说明 |
|---|---|
| `GET /api/health` | 服务在不在、环境就绪没、歌库几首 |
| `GET /api/songs` | 歌库列表 |
| `POST /api/sing {"query":"晴天"}` | 点一首（搜歌 + 学歌一步到位），返回 `jobId` |
| `GET /api/job/<id>` | 学习进度（state: queued/running/done/failed） |
| `GET /api/file/<id>` | 成品 mp3 |
| `GET /api/events` | SSE：学歌状态变化主动推送 |

也可以传 `file` 用本地音频：`POST /api/sing {"file":"D:\\歌.flac"}`。

AstrBot 用户直接装「小满的歌」插件（astrbot_plugin_xiaoman_sing），它是这个软件的客户端。

## 数据在哪

- 歌库、设置、模型都在安装目录的 `data\` 下
- 卸载走 Windows 设置 → 应用；卸载时可选保留 `data`

## 卸载

控制面板 → 程序和功能 → 小满的歌。

## 许可

**PolyForm Noncommercial License 1.0.0** —— 可以免费使用、修改、再分发，**不允许商业使用（包括打包成收费软件、套壳卖、做成付费安装包）**。

完整条款见 [LICENSE](./LICENSE)。

配套的 DSH 插件 `dsh-xiaoman-cover` 用同一个许可。

## 版本规则

语义化版本：修 bug 升 PATCH（0.3.0 → 0.3.1），加功能升 MINOR（0.4.0），不兼容/推翻重做升 MAJOR（1.0.0）。发版打 tag `vX.Y.Z`，附件名带版本号；桌面软件和插件共用同一个版本号（从 0.4.0 起统一）；QQ 层 / AstrBot 插件 / Coopanion 扩展三个也共用同一个号。
