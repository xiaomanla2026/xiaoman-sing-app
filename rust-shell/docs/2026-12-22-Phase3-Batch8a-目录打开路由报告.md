# Phase 3 · Batch 8a 报告：reveal / open-dir / open-song-dir（打开插件目录/歌目录）迁入 Rust（2026-12-22）

## 结论

开始啃 setup/目录类长流程的外围：`shell_http.rs`（2,367 → 2,475 行）新增 POST `/api/dsh-xiaoman-cover/reveal`、`/open-dir`、`/open-song-dir` 直答，dirty 豁免加这三个。release 真机验证了安全边界：reveal 越界（`F:/Windows/System32`）与 `../` 穿越（`…/dsh-xiaoman-cover/../../..`）均 **403「只能打开插件自己的数据目录」**；open-song-dir `../x` → 400「歌曲 id 不对」、不存在歌曲 → 404「这首歌的目录不存在」。`verify_b5a.py --release` **14/14**、`verify_m1.ps1` **5/5 PASS**、`cargo test` **36 passed / 0 failed / 2 ignored**，编译 0 警告；真实 home `settings.json`/`jobs.json` mtime 未变。**成功路径（真的拉起 explorer.exe 打开窗口）没有点开验证**（避免在桌面弹一堆资源管理器窗口），只验证了错误分支与编译/回归。`setup.install` 本体（setup.ts 374 行 + setup/bridge.ts 338 + installers.ts 206 + runtime.ts 316 等）尚未开始迁。

## 改了什么

- `src/shell_http.rs` 新增：
  - `lex_abs(p)`：词法绝对路径（current_dir 拼接相对路径，消 `.`/`..`，不访问磁盘）。
  - `open_in_explorer(dir)`：Windows `explorer.exe <dir>`（隐藏窗口标志、stdio null、spawn 后不等待）；非 Windows open/xdg-open。
  - `handle_reveal(dd, body)`：`path` trim，空则目标=dataDir；root=lex_abs(norm(dataDir))；target=lex_abs(want)；小写字符串比较：target==root 或以 `root + 分隔符` 开头才允许，否则 403 `{ok:false,error:"只能打开插件自己的数据目录"}`；允许则 `create_dir_all(target)`、spawn explorer、返回 `{ok:true,path:norm(target)}`。
  - `handle_open_dir(dd, body)`：读 settings.paths 的 msstHome/modelsDir（空则 dataDir/msst、dataDir/models）；`which`：models→modelsDir、pretrain→msstHome/pretrain、configs→msstHome/configs、asr→dataDir/asr、其余→msstHome；不存在 → 404 `{ok:false,error:"目录不存在：<dir>"}`；存在则 explorer 并返回 `{ok:true,dir}`。
  - `handle_open_song_dir(dd, body)`：id trim；空/含 `/` 或 `\` / `.` / `..` → 400 `{ok:false,error:"歌曲 id 不对"}`；dir=songsDir（library_dirs[0]）/id；不存在 → 404 `{ok:false,error:"这首歌的目录不存在"}`；存在则 explorer 并返回 `{ok:true,dir}`。
  - 路由 POST 匹配加三条，调用上述 handler；`STUDIO_NODE_DIRTY` 豁免名单补 `reveal`、`open-dir`、`open-song-dir`。

## 验证（2026-12-22 05:0x，已装 release，回归 home）

- 确认 17890 与 17891 的 `/status dataDir` 均为 `F:\Xiaoman\xiaoman-regression-home\dsh-xiaoman-cover`（避免之前假 home 残留 Node 污染对照）。
- `POST reveal {"path":"F:/Windows/System32"}` → **403** `{"ok":false,"error":"只能打开插件自己的数据目录"}`；`{"path":"…/dsh-xiaoman-cover/../../.."}` → **403** 同文案（词法归一后越界被拦）。
- `POST open-song-dir {"id":"../x"}` → **400** `{"ok":false,"error":"歌曲 id 不对"}`；`{"id":"no-such-song-xyz"}` → **404** `{"ok":false,"error":"这首歌的目录不存在"}`。
- `verify_b5a.py --release` **14 passed / 0 failed**（studio/settings deep-equal、sanity 全 PASS）；`verify_m1.ps1` **5/5 PASS**；`cargo test` **36 passed / 0 failed / 2 ignored**；编译 0 警告。
- 退出后无壳/worker/桥/Node `shell.mjs` 残留；17890/17891/9881/6844/6845 全关；`close-pref=tray`。
- 真实 home 未动：`settings.json`（02:03:24，2731 B）、`jobs.json`（12-21 03:00:27，18323 B）mtime 未变；本轮未写回归 home。

## 体积

- 安装包 **32,744,261 B = 32.74 MB（31.23 MiB）**（7g 32,738,227 B，+6,034 B）；exe **14,064,640 B**（+25,088 B）；安装目录 **129,408,237 B = 123.41 MiB / 839 文件**；`node.exe` 100.1 MB 仍在。

## 未做 / 未验 / 下一步

- 未实测成功路径：explorer 实际弹出目录窗口（reveal 合法路径、open-dir 各 which、open-song-dir 合法 id 的 200 分支只写未点开，避免弹窗干扰）；reveal 的 create_dir_all 未 live；open-dir 的 models/pretrain/configs/asr 目录映射未逐个调。
- **setup.install 长流程未开始**：`GET /setup`（步骤状态）由 GET studio 携带？安装步骤运行、`POST /setup`（install/step）、`setup/bridge.ts`（装 uv/python/venv/torch/deps/sep/asr/svc/bridge/pretrain/opentune/voice/check 各步骤 + 下载/解压/校验）、`pretrain-download`（installPretrain 下载底模）、`prepare`（studio.prepare 预下载核心组件）等仍全在 Node/setup.ts；`model`（货架下载）、`import`（货架导入）、`recipe` POST、`settings` POST 仍 Node。
- 仍未迁/未验照旧：缺模型自动 prepare、`/api/version*`、bridge 文件刷新、uvr6、远程学歌、旧 Node v4 桥复用、`ensure_bridge` 仍要求 `server.mjs` 存在；真实 DDSP 训练/真实模型 onDone 未验；Batch 8 去 `node.exe`/`server.mjs`/`shell.mjs` 未动。
- 下一步：读 `setup.ts` + `setup/runtime.ts` + `setup/installers.ts` + `setup/bridge.ts`，把 setup 的步骤状态机、运行开关、下载/解压/校验基础件逐步搬到 Rust（先只读/状态/开关，再长流程），并顺手把货架 `model`/`import` 与 `pretrain-download` 迁过来。
