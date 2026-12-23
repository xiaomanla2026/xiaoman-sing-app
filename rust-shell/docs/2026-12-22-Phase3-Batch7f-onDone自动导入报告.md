# Phase 3 · Batch 7f 报告：onDone 自动导入她的声音 / 改 settings / 桥 reload 迁完；修掉 Rust 桥 ckpt 白名单的 `\\?\` 前缀 bug（2026-12-22）

## 结论

训练完成后的自动动作补上了：`training_svc.rs`（606 → 768 行）新增 `DEFAULT_SVC_CONFIG`、`new_voice_id`、`import_voice`、`to_bridge_exp`、`TrainingSvc::auto_import_voice`；`run_inner` 在 state done 且找到新 ckpt 时调用。假 home（`F:/Xiaoman/tmp/b7f-fake-home`，4 占位 wav + 假训练脚本产出 `model_8.pt` 16 字节内容 `fake-model-bytes`）真机验证：训练完成后自动生成 `voices/model_8-<base36>/model.pth` + `voice.json`、把模型硬链接/复制进 `svc/exp/voice-import/<id>/model.pth` 并带 `config.yaml`、写 `settings.json` 的 `voice=<newid>` 与 `paths.svcCkpt=<safe>`、起 Rust 桥并 `/reload`；桥 `/health` 显示 `ckpt` 等于新 safe 路径、`model:"model.pth"`，桥日志有 `switch model，stopping engine`。过程中发现并修掉一个 Rust 桥 bug：`BridgeConfig::from_home` 的 `canonicalize` 在 Windows 带出 `\\?\` 前缀，导致 `/reload` 的 `ckpt_allowed` 把它与普通盘符路径比较失败（400「ckpt 只能是模型目录下的 .pt/.pth：\\?\F:\…\svc\exp」）——去掉前缀后通过。`cargo test` **36 passed / 0 failed / 2 ignored**，编译 0 警告；已装 release 清除一次启动期波动后 `verify_b5a.py --release` **14/14**、`verify_m1.ps1` **5/5 PASS**；真实 home 数据 mtime 均未变。

## 改了什么

- `src/training_svc.rs`（+162 行）：
  - `DEFAULT_SVC_CONFIG`：照搬 index.ts 的 2048×10 默认换声配置模板。
  - `new_voice_id(name)`：同 Voices.newId —— 去 `.pth/.pt/.index` 后缀 → 非 `[\w.-]` 连续段折成一个 `-` → 去首尾 `-` → 取前 40 字（空则 `voice`）→ `-<Date.now() base36>`。
  - `import_voice(data_dir, ckpt, name)`：同 Voices.importPath —— 校验 `.pt/.pth`；新建 `<dataDir>/voices/<vid>/`；复制 ckpt 到 `model.pth.part-<pid>-<ms>` 再改名 `model.pth`；扫描 ckpt 同目录 `*.index`（大小写不敏感）：有则找完全同名 `<stem>.index`，否则唯一一个，否则包含 stem 的；多 index 无匹配 → Err「这个目录里有多个 .index，找不到与模型同名的那个」；复制为 `model.index.part-…` 再改名；写 `voice.json`（pretty 2 空格：name=name 或 stem、addedAt=now_ms）。
  - `to_bridge_exp(data_dir, src, name)`：同 toBridgeExp —— `<dataDir>/svc/exp/voice-import/<name>/model.pth` 不存在则 mkdir 并硬链接（失败复制）src；`config.yaml` 不存在则先找源同目录 config.yaml 复制，否则遍历 `svc/exp`（跳过 voice-import）借第一个存在的 config.yaml，否则写 `DEFAULT_SVC_CONFIG`；返回 `norm_path(dst)`。
  - `auto_import_voice(ckpt)`：name=文件名去 `.pth/.pt`；import_voice 得 id → 校验 → to_bridge_exp 得 safe → 读 settings，`voice=id`、`paths` 保留其余字段并设 `svcCkpt=safe` → `studio::normalize_settings` → pretty JSON 写 `<dataDir>/settings.json` → `bridge::ensure_bridge` → base=`studio::resolved_svc_url`、token=`read_bridge_token` → `bridge::sync_svc_model(base, token, safe)`（health ckpt 不同才 POST /reload）。任何一步 Err 被忽略（同 Node onDone 的 catch 语义）。
  - `run_inner` 在 patch state done 后：有 ckpt 就 `let _ = self.auto_import_voice(c);`。
- `src/svc_bridge.rs`：`BridgeConfig::from_home` 的 `home_abs` 在 `fs::canonicalize` 后去掉 `\\?\` 前缀（Windows canonicalize 会加；Node 侧 ckpt/exp 路径都是普通盘符路径）。修前 `/reload` 返回 400，错误里白名单根显示 `\\?\F:\...\svc\exp`；修后 `/reload` 成功。

## 验证（2026-12-22 04:4x–04:5x）

- `cargo test`：**36 passed / 0 failed / 2 ignored**；编译 0 警告。
- 假 home2（`XIAOMAN_HOME=F:/Xiaoman/tmp/b7f-fake-home`，debug 壳，settings 手动模式 python=回归引擎 venv python + config:"x"；假 svc 有占位 `pretrain/ddsp6.3_6x512_10x2048.pt`、假 `preprocess_one.py`/`train_reflow.py` 产出 `model_8.pt`、`bridge/server.mjs` 占位；4 占位 wav）：
  - 修前缀前第一次：`train-start {name:"我的声音", epochs:5}` → done「练好了：model_8.pt」；`voices/` 出现 `model_8-mxxquh5y`（model.pth 16 B `fake-model-bytes`、voice.json `{name:"model_8", addedAt:1797885902952}`）；`settings.voice=model_8-mxxquh5y`、`paths.svcCkpt=…\svc\exp\voice-import\model_8-mxxquh5y\model.pth`（存在，16 B；旁边 config.yaml 存在）；Rust 桥起在 9881（version 4，engineWarm false）；但 health `ckpt` 仍 null → 手动 POST /reload 得 400（白名单根 `\\?\F:\Xiaoman\tmp\b7f-fake-home\dsh-xiaoman-cover\svc\exp`）→ 定位前缀 bug。**说明 onDone 前半段已工作，reload 被白名单拒。**
  - 修后第二次：`train-start {name:"我的声音2", epochs:5}` → done「练好了：model_8.pt」；`voices/` 为 `model_8-mxxquh5y`、`model_8-mxxqvm14`、`train`；`settings.voice=model_8-mxxqvm14`、`paths.svcCkpt=…\svc\exp\voice-import\model_8-mxxqvm14\model.pth`（存在）；桥 9881 `/health`：**`ckpt` 匹配 true、`model:"model.pth"`、`bridgeVersion:4`、`engineWarm:false`**；桥日志 `20:45:58.005 listening on 127.0.0.1:9881` → `20:45:58.578 switch model，stopping engine`。
- 已装 release（`XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home`）：
  - 第一次 `verify_b5a.py --release` **11 passed / 3 failed**（如 edit Rust 200 len 33445 vs Node 409 len 60），关闭后残留 Node 宿主 `node.exe shell.mjs --no-window`（PID 19776，17891 监听）；手动 `Stop-Process` 结束该测试壳残留（只杀本次测试 Node），未深查根因（疑启动/关闭时序或 Node 插件未就绪）。
  - 清理后重新启动同一安装包：`verify_b5a.py --release` **14 passed / 0 failed**（studio 59244/59244 deep-equal、settings 2084/2084 deep-equal、library、pretrain、telemetry、asset、edit 200/200 全 PASS）；`verify_m1.ps1` **5/5 PASS**；退出后无壳/worker/桥/Node shell.mjs 残留，17890/17891/9881/6844/6845 全关，`close-pref=tray`。
- 真实 home 核对：`settings.json`（02:03:24，2731 B）、`jobs.json`（12-21 03:00:27，18323 B）、`voices`（04:34:33）、`svc/train-jobs.json`（12-6 00:09:24，6162 B）均未变；本轮没有写真实 home。

## 体积

- 安装包 **32,718,520 B = 32.72 MB（31.20 MiB）**（7e 32,712,927 B，+5,593 B）；exe **13,902,336 B**（7e 13,932,544 B，−30,208 B）；安装目录 **129,245,928 B = 123.26 MiB / 839 文件**；`node.exe` 100.1 MB 仍在。

## 未做 / 未验 / 边界（不虚报）

- **仍然没有跑真实 DDSP 训练**：onDone 只在假 16 B `model_8.pt` 上验证了导入/链接/settings/reload，不是可加载的真实模型；真实训练产物是否被引擎接受未验。
- onDone 分支未验：ckpt 目录带 `.index`（同名/唯一/包含/多个无匹配报错）、源同目录 config.yaml 复制、`svc/exp` 无可借配置时写 `DEFAULT_SVC_CONFIG`、settings.json 规范化保留真实完整设置（假 home 只验 voice/paths；真 settings 字段多，normalize 后写回可能格式/字段排序不同）、真桥+真模型上的 onDone。
- `svc_bridge` 去前缀改动对真实 home 学歌/修音 reload 也应生效，但本轮没重跑整首学歌/修音回归（仅假 home2 桥 reload 验证）。
- 第一次 release 回归 11/14 与残留 Node 宿主未定位根因；重启后 14/14。以后 verify 前建议等 `/api/dsh-xiaoman-cover/status` 200 再跑并确保关闭干净。
- 回归 home `svc`/`engine`/`voices` 模型仍是 Junction→真实 home；真实训练测试不要直接在回归 home 跑。
- 其它未迁照旧：setup.install / pretrain-download / voice-* / svc-model / model / import / prepare；缺模型自动 prepare、`/api/version*`、bridge 文件刷新、uvr6、远程学歌、旧 Node v4 桥复用、`ensure_bridge` 仍要求 `server.mjs` 存在；Batch 8 去 `node.exe`/`server.mjs`/`shell.mjs` 未动。
