# Phase 3 · Batch 7g 报告：声音列表与换声桥模型路由迁入 Rust（voice-sync / voice-check / voice-import / voice-use / voice-remove / voice-rename / svc-model）（2026-12-22）

## 结论

声音相关的 7 条路由从 Node 切到 Rust：新增 `src/voices_svc.rs`（370 行），`shell_http.rs`（2,326 → 2,367 行）直答 POST `voice-sync` / `voice-check` / `voice-import` / `voice-use` / `voice-remove` / `voice-rename` / `svc-model`，dirty 豁免名单补上这 7 个；`training_svc.rs` 的 `new_voice_id`/`import_voice`/`to_bridge_exp` 改为 `pub(crate)` 复用。假 home2（`F:/Xiaoman/tmp/b7f-fake-home`，不动真实/回归数据）真机跑通全部 7 条：svc-model 上传新模型 → 约 6.14s 返回 `{ckpt:…\\voice-import\\new-model\\model.pth, ok:true, warm:false}`、自动导入 `voices/new-model-mxxr63un`、settings.voice/paths.svcCkpt 更新；voice-import 返回 `{id:"voice-mxxr68la", kind:"unknown", ok:true}`；voice-rename 改 voice.json name；voice-use 切回并返回 ckpt；voice-remove 校验非法 id（train、../x）与非音色目录拒绝、删除导入的音色、删除当前选中后 settings voice=null/svcCkpt=""；voice-check 缺 path 400、假模型返回 unknown；voice-sync 桥未起 false、起桥后 true。已装 release 在确认 17890/17891 都是回归 home 后 `verify_b5a.py --release` **14/14**、`verify_m1.ps1` **5/5 PASS**；`cargo test` **36 passed / 0 failed / 2 ignored**，编译 0 警告；真实 home mtime 未变。

## 改了什么

- 新增 `src/voices_svc.rs`（370 行，`mod voices_svc;`）：
  - `voice_path(root,id)`：id 仅 `[A-Za-z0-9_.-]` 1–60 字符、非 `.`/`..`、非保留名 `train`（大小写不敏感）；`is_voice_dir`：`voice.json` 与 `model.pth` 都在；`voices(data_dir)` 复用 `studio::voices_list`。
  - `save_settings`：`studio::normalize_settings` → pretty JSON 写 `<dataDir>/settings.json`。
  - `voice_check`：`path` 空/缺 → 400「模型文件在哪？」；`inspect_ckpt` 用 `<dataDir>/engine/venv/Scripts/python.exe -u <runtime>/plugin/assets/inspect_ckpt.py <file>`（隐藏窗口、stdout piped、stderr null；90 秒超时 kill；读 stdout 最后一行 JSON 的 `kind`，否则 `unknown`；python/脚本缺失 → unknown）→ 200 `{ok:true,kind}`。
  - `voice_sync`：同 Studio.syncBridgeVoice —— 自己数据目录的 `bridge/port` 或 `bridge/server.mjs` 都不存在 → false；GET `resolved_svc_url` 的 `/health`（1.5s，自写 TcpStream HTTP）→ ckpt trim 空 → false；`name=basename(ckpt)`；声音列表里已有同名 `name` → true；有任一 voice 的 `model` 文件大小与 ckpt 相同 → true（同 TS 防重复）；否则 `import_voice(ckpt,name)` → true；任何错误 → false；返回 `{ok:bool}`。
  - `voice_import`：path 缺 → 400「模型文件在哪？」；name 缺省 stem；`import_voice`（错 → 500 `{ok:false,error}`）；找新 voice.model → 失败保留原 `paths.svcCkpt`，成功 `to_bridge_exp(model,id)`；settings.voice=id、paths.svcCkpt=ckpt；保存；ckpt 非空则 `sync_svc_model(base,token,ckpt)`；`inspect_ckpt(path)`；200 `{ok:true,id,kind}`。
  - `voice_use`：id 为真值（非空字符串）→ 找 voice.model → `to_bridge_exp(model,id)` 得 ckpt（失败 500）；否则 ckpt=""；settings.voice=id 或 null、paths.svcCkpt=ckpt；保存；ckpt 非空 sync_svc_model；200 `{ok:true,ckpt}`。
  - `voice_remove`：id 非空时 `voice_path` 不合法 → 400「声音 id 不合法」；`is_voice_dir` 不通过 → 400「这个目录不是音色」；否则 `fs::remove_dir_all`（只删真正音色目录）；若删的是 settings.voice → settings.voice=null、paths.svcCkpt="" 并保存；200 `{ok:true}`。id 缺省 → 仅清理？
  - `voice_rename`：id/name 任一空 → 200 ok 不做事；voicePath 无效 → 500 `{ok:false,error:"声音 id 不合法"}`；读 voice.json 合并 `name=name[:40 字符]` 写 pretty → 200 `{ok:true}`。
  - `svc_model`：path trim 空 → 400「要填一个 .pt 文件的绝对路径」；先尝试认领：找 voices 里 model 文件大小相同且 `canonicalize` 路径相同的 → matched=该 id；找不到 → `import_voice(ckpt, basename(ckpt))`（错忽略，matched=新 id 或原 settings.voice）；错误忽略同 TS。`to_bridge_exp(ckpt, stem)` 得 safe（失败退回原 ckpt）；settings.voice=matched、paths.svcCkpt=safe；保存；`ensure_bridge`；POST `{base}/reload` JSON `{ckpt:safe}` 带 `x-svc-token`（20s，自写 TcpStream，返回体 JSON 与 `ok:(2xx)` 合并，始终 HTTP 200 同 TS）；连不上 → 200 `{ok:false,error:"桥没连上（<base> → <err>）。先把桥起来（见 INSTALL 第 3 节），再点一次「换上」"}`。
- `src/shell_http.rs`：POST 匹配加 7 条路由（调用 voices_svc）；dirty 豁免加 `voice-sync`/`voice-check`/`voice-import`/`voice-use`/`voice-remove`/`voice-rename`/`svc-model`；无状态，无需 init。
- `src/training_svc.rs`：三个共享函数 `pub(crate)` 暴露（逻辑未变）。

## 验证（2026-12-22 04:5x–05:0x）

- `cargo test`：**36 passed / 0 failed / 2 ignored**；编译 0 警告。
- **假 home2 真机（debug 壳，`XIAOMAN_HOME=F:/Xiaoman/tmp/b7f-fake-home`；新文件 `new-model.pt` 16 B 与之前 `model_8.pt` 同大小）**：
  - `voice-sync {}`（桥未运行）→ `{ok:false}`。
  - `voice-check {}` → 400 `{ok:false,error:"模型文件在哪？"}`；`svc-model {}` → 400 `{ok:false,error:"要填一个 .pt 文件的绝对路径"}`。
  - `svc-model {path:"…/new-model.pt"}` → **200，6.14s**，`{ckpt:"F:\\Xiaoman\\tmp\\b7f-fake-home\\dsh-xiaoman-cover\\svc\\exp\\voice-import\\new-model\\model.pth", ok:true, warm:false}`；`voices/` 出现 `new-model-mxxr63un`（连同旧 `model_8-mxxquh5y`、`model_8-mxxqvm14`、`train`）；settings.voice=`new-model-mxxr63un`、paths.svcCkpt=上面的 safe 路径；桥被 ensureBridge 拉起并 `/reload` 成功（返回 ok+warm false）。
  - `voice-check {path:new-model.pt}` → 200 `{ok:true,kind:"unknown"}`（假 16 B 文件不是真 ckpt；inspect_ckpt.py 真执行了）。
  - `voice-sync {}`（桥已运行、ckpt 为 voice-import/new-model/model.pth）→ `{ok:true}`（列表里 voice 文件名/大小匹配已有声音 → true）。
  - `voice-import {path:new-model.pt,name:"导入名"}` → 200 `{id:"voice-mxxr68la",kind:"unknown",ok:true}`（id 前缀 voice-：newId 按 TS 规则剥掉非 ASCII 字符后为空 → voice-<时间>）。
  - `voice-rename {id:voice-mxxr68la,name:"新名字超长"×10}` → `{ok:true}`；`voice.json` 的 name 被截到 40 字。
  - `voice-use {id:"new-model-mxxr63un"}`（切换回旧 id）→ `{ok:true,ckpt:"…\\voice-import\\new-model-mxxr63un\\model.pth"}`；settings 仍 voice=new-model-mxxr63un、svcCkpt=该路径（同一模型，toBridgeExp 幂等）。
  - `voice-remove {id:"train"}` / `{id:"../x"}` → 400 `{"ok":false,"error":"声音 id 不合法"}`；在 voices 下建空目录 `notvoice` 后 remove → 400 `{"ok":false,"error":"这个目录不是音色"}`；remove 导入的 `voice-mxxr68la` → `{ok:true}` 且目录已删；remove 当前选中的 `new-model-mxxr63un` → `{ok:true}` 后 settings.voice=`None`、paths.svcCkpt=`""`；`voices/` 剩 `model_8-mxxquh5y`、`model_8-mxxqvm14`、`notvoice`、`train`。
- **已装 release（回归 home）**：
  - 背景：之前 release 回归两次出现 11/14、且关闭后残留 `node.exe shell.mjs --no-window`——**本次定位到根因**：残留在 17891 的 Node 是更早 **假 home2 的 debug 实例留下的 Node 宿主**（`Get port 17891 /status` 显示 dataDir=`F:\\Xiaoman\\tmp\\b7f-fake-home\\dsh-xiaoman-cover`），release 的 Node 因为端口被占没起来，verify 直接对比的是假 home 的 Node（edit 返回「歌库里没有这首」409、settings 长度 1281 而非 2084）→ 3 项失败。我收尾时只杀了 debug 壳主进程和桥，没杀它的 Node 宿主；不是发布版回归。
  - 清掉假 home 的 Node PID 18884 后重启 release：确认 17890 与 17891 的 `/status` dataDir 都是 `F:\\Xiaoman\\xiaoman-regression-home\\dsh-xiaoman-cover`；`verify_b5a.py --release` **14 passed / 0 failed**（studio 59244/59244 deep-equal、settings 2084/2084、sanity 全 PASS）；`verify_m1.ps1` **5/5 PASS**；关闭后无壳/worker/桥/Node shell.mjs 残留，17890/17891/9881/6844/6845 全关，`close-pref=tray`。
  - 教训：以后用假 home 跑 debug 壳后，Stop-Process 必须连它的 `node.exe shell.mjs` 子进程一起按命令行清理，并确认 17891 的 `/status dataDir` 正确再跑 release 对照。
- 真实 home 核对：`settings.json`（2:03:24，2731 B）、`jobs.json`（12-21 3:00:27，18323 B）、`voices`（4:34:33）、`svc/train-jobs.json`（12-6 0:09:24，6162 B）均未变；本轮写入只在假 home2。

## 体积

- 安装包 **32,738,227 B = 32.74 MB（31.22 MiB）**（7f 32,718,520 B，+19,707 B）；exe **14,039,552 B**（+137,216 B）；安装目录 **129,383,144 B = 123.39 MiB / 839 文件**；`node.exe` 100.1 MB 仍在。

## 未做 / 未验 / 边界（不虚报）

- `svc-model` 的「认出已在声音列表里的同一个文件」用 canonicalize 路径相等 + 大小相同实现，**没有实现 Node 的 inode 比较**：同一文件硬链接到不同路径时会被当作新文件再导一份副本（行为差异，功能仍可用）。
- 假模型 `inspect_ckpt.py` 返回 `unknown`；未用真 `.pt/.pth` 验证 `voice-check` 返回真实框架类型；`voice-import` 带 `.index` 同目录的行为复用 `import_voice`（本轮假文件目录无 .index）；voice-remove 只对假 home 目录做了真删除测试，真实声音未删；voice-sync 的桥 health/导入分支只用假桥验证了 true/false 两态。
- 测试 `new-model.pt` 与已有 fake model 同大小 16 B，voice-sync 的「同大小视为已收」分支可能先命中；svc-model 的 matched 路径匹配在假 home 下：new-model.pt 路径不在 voices 中 → 走了 import 分支；切回旧 id 的 voice-use 走 toBridgeExp 成功。
- 本轮未迁仍 Node：`model`（货架模型下载）、`import`（货架导入）、`reveal`、`open-dir`、`open-song-dir`、`prepare`、`pretrain`（GET 仍 Rust? 注：pretrain GET 由只读路由；`pretrain-download` Node）、`recipe`、`settings` POST、`voice-*` 上传（web put）等；`setup.install` 长流程与 `setup` 步骤状态仍未迁；`DEFAULT_SVC_CONFIG` 只用于 toBridgeExp；Batch 8 去 node.exe 未动。
- 其它未迁照旧：缺模型自动 prepare、`/api/version*`、bridge 文件刷新、uvr6、远程学歌、旧 Node v4 桥复用、`ensure_bridge` 仍要求 `server.mjs` 存在；真实 DDSP 训练与真实模型 onDone 未验。
