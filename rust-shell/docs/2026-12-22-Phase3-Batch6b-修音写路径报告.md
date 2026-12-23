# Phase 3 · Batch 6b 报告：修音写路径接线（EditWorker + pitch_engine + 换声桥联动）（2026-12-22）

## 结论

修音写路径切到 Rust：GET `edit-spec`、`edit-audio?accomp`、GET `edit`（raw 缺失 measuring / 有 raw 时后台 warm）、POST `edit-phrase` / `edit-save` / `edit-auto` 全部由 `editor.rs` 的常驻 EditWorker + `pitch_engine.py` + `bridge.rs` 直答。**真机实测通过**（回归 home《Rust自测30秒》）：`edit-spec` PNG 366,758 B（6.41s）；`edit-auto` 200（3.75s，plan 16,056 b64）；`edit-phrase` 200（首次 47.44s 含桥加载引擎，renderSec 1.54，phrase.wav 740,920 B RIFF）；`edit-save` 200（11.3s，mix.flac 3,135,058→3,115,401 B，/audio 立刻给新大小）；修音页 UI 正常打开且显示「修音 · Rust自测30秒」。`cargo test` **25 passed / 0 failed / 1 ignored**；已装 release `verify_b5a.py --release` **14 passed / 0 failed**、`verify_m1.ps1` **5/5 PASS**；真实 home 未动。

## 改了什么

- `src/shell_http.rs`（1,959 → 2,234 行）：
  - `EDIT_WORKER: OnceLock<Arc<EditWorker>>`：`start` 里用 `<runtime>/plugin/assets/sing/edit_worker.py` 建单例并 `spawn_idle_reaper()`。
  - `edit_runtime(ctx, dir, settings)`：同 `studio.editRuntime` —— `songDir/recipe.json` 存在为 managed；否则用 settings.config；读配置（去 BOM）；python=`cfg.python || cfg.rvcPython || (managed?<dataDir>/engine/venv/Scripts/python.exe : settings.python)`；env=`plan::process_env(settings, data_dir, managed)`；返回 `WorkerRuntime{python, env, cfg: cfgPath}`。找不到配置 → GET edit 返回 409 `{ok:false,error,relearn:false}`。
  - GET `edit`：raw.npy 缺失 → 用 `measuring_set` 去重（每 id 同时只测一次），后台线程 `worker.call({cmd:info,dir:edit,cfg:rt.cfg})` 测音高，立即 202 `{ok:false,measuring:true,error:"正在测这首歌的音高，第一次要一两分钟"}`；raw 存在 → 组装原响应后后台线程 `worker.call({cmd:warm,dir:edit,cfg:rt.cfg,key:state.key})` 预加载（不阻塞）。
  - GET `edit-spec`：layer 默认 vocals，非 6 个分轨 key → 400 `bad layer`；`worker.call({cmd:spec,dir,layer})` → 读 `out.file` PNG → 200 `image/png` + `Cache-Control: private, max-age=600`；worker 错 → 500 `{ok:false,error}`。
  - GET `edit-audio?name=accomp`：`worker.call({cmd:accomp,dir,key:Number(key)||0})` → 按 out.file 流式 `audio/mpeg` cache `private, max-age=3600`（Range 沿用 serve_file_range）；不再代理 Node。
  - POST `edit-phrase`：`editable_gate` → `ensure_bridge_for_edit`（`bridge::ensure_bridge` + `ensure_voice_ckpt` + `sync_svc_model`）→ f0 取 body.f0（字符串长度 <4,000,000）或 ops 数组经 `editor::apply_ops_with_engine`（最多 2000 条，raw 缺 → 400「这首的音高读不到」）；f0 缺或 `!(end > start)` → 400「要渲染哪一段？」；end 截到 start+60；`worker.call({cmd:phrase,dir,cfg,start,end,f0,key})` → `{ok:true,start,end,renderSec}`；worker 错 500。
  - POST `edit-save`：同 ensureBridge/f0；key=round(Number(key)||0) clamp ±24；读 edit state（缺则默认）→ 写 `edit.json`（key、body.ops 为数组时取前 2000 条否则保留旧 ops）→ `worker.call({cmd:save,dir,cfg,f0,key})` → 后台线程 `bridge::stop_bridge` → `{ok:true,sec,editedAt}`。
  - POST `edit-auto`：`params`（object/array 才传）→ `editor::auto_tune_with_engine` → `{ok:true,plan:b64,report}`；错误 500 `{ok:false,error}`。
  - **关键修复**：`ensure_bridge_for_edit` 除起桥外还 `ensure_voice_ckpt` + `sync_svc_model`。第一版只 `ensure_bridge`，实测 `edit-phrase` 500 `HTTPError: HTTP Error 500`——桥日志显示 convert 时 engine 仍用默认 `exp/xiaoman63/model_3000.pt`，启动失败 `FileNotFoundError: exp/xiaoman63\config.yaml`；加上模型同步后桥日志出现 switch model → 指向 `svc/exp/voice-import/xiaoman-dsvc/model.pth`，再测 phrase 200。
- `src/editor.rs`：`WorkerRuntime` 加 `cfg: String` 字段并 derive Clone。
- `src/plan.rs`：公开 `process_env(settings, data_dir, managed)`（managed=false 给 manual 模式）。

## 验证（2026-12-22 03:5x–04:0x，XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home）

- debug 实测（Rust 17890，对象 `local-rust-selftest-30s`，走真 `assets/sing/edit_worker.py` / `pitch_engine.py` / 真换声桥）：
  - GET `edit?id=local-rust-selftest-30s`：200，0.01s，ok true，frames 3010，raw/plan base64 各 16,056 字符，layers `[orig,inst,vocals,lead,back,dry]`，state.key 0。
  - GET `edit-spec?layer=vocals`：200 `image/png` `private, max-age=600`，366,758 B，PNG 魔数开头，首次 6.41s（启动 edit_worker 加载依赖），md5 0a0c8fc9dc729697f63329f1e5ffdebf。
  - GET `edit-audio?name=accomp&key=0`：200 `audio/mpeg`，751,939 B，ID3 开头，0.43s。
  - POST `edit-auto {id}`：200，3.75s，响应 27,271 B，`ok:true`，plan base64 16,056 字符，report 含 autoKeyShift/contourSmooth/decisions/engine/engineParams/fixes/keyTimeline/params 等键。
  - POST `edit-phrase {id,start:1,end:4,f0:raw_b64,key:0}`：首版 500（桥用错默认 ckpt，见上）→ 修复后 **200，47.44s**（首次含换声桥加载引擎），响应 `{ok:true,start:0.4,end:4.6,renderSec:1.54}`；GET `edit-audio?name=phrase` → 200 `audio/wav` 740,920 B，RIFF 开头，md5 6685051f5f70ee6a35ccef69f4b91ca7。
  - POST `edit-save {id,f0:raw_b64,key:0,ops:[]}`：**200，11.3s**，`{ok:true,sec:10.8,editedAt:1797882857725}`；`mix.flac` 3,135,058→3,115,401 B（mtime 更新），随后 GET `/api/audio?id=…` → 200 `audio/flac` 3,115,401 B（新大小）；`edit/edit.json` 写为 `{"autoKey":0,"format":1,"key":0,"keyScores":{},"ops":[]}`；后台 stopBridge 收桥（退出后 9881/9902 无监听）。
  - 修音页 UI（debug 实例，UIA）：首页点《Rust自测30秒》→ 点「修音」→ 页面显示「修音 · Rust自测30秒」「整首升降调 0 半音」「一键自动修音」「保存并重唱」「音高编辑画布」「选择/画线/擦除」「背景显示声音频谱图 · 频谱 · ComboBox 背景频谱图层」「歌词句列表（备选逐句选择）」等控件正常。
- 已装 release：`verify_b5a.py --release` **14 passed / 0 failed**（edit sanity 200 frames 3010；studio/settings deep-equal 等）；`GET edit-spec?layer=dry` 200 `image/png` 320,268 B md5 92b6b844bf59732e0560614385082c74（6.7s）；POST `edit-phrase` 缺 f0 → 400 `要渲染哪一段？`；`verify_m1.ps1` **5/5 PASS**。
- `cargo test`：**25 passed / 0 failed / 1 ignored**。
- 退出清理：无 `xiaoman-rust-shell.exe`/`edit_worker.py`/`pythonw.exe`/`node.exe shell.mjs`/`server.mjs`；17890/17891/9881/9902 无监听；close-pref=tray。
- 真实 home 未动：`settings.json` 仍 2026/12/22 02:03:24（2,731 B）、`jobs.json` 仍 2026/12/21 03:00:27（18,323 B）。回归 home 副作用（仅回归 home）：`local-rust-selftest-30s` 的 `edit/plan.npy`、`pitch-report.json` 被 edit-auto 更新；`edit/edit.json` 被 edit-save 重写；`mix.flac` 重新混音为 3,115,401 B；新增 `edit/phrase.wav`；bridge 日志/端口文件更新。

## 体积

- 安装包 **32,582,740 B = 32.58 MB（31.07 MiB）**（6a 32,554,448 B，+28,292 B）；exe **13,309,440 B**（+53,760 B）；安装目录 **128,653,037 B = 128.65 MB（122.69 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 未迁 / 未验（不虚报）

- **Node 对照未做写路由逐项比对**：修音写路径会改同一首歌的 edit/mix 文件，Node 与 Rust 各自起 edit_worker/桥同时跑会互相覆盖，本轮以 Rust 真机端到端 + `verify_b5a` 里 Rust↔Node 的只读 `edit` 状态/sanity 对照为准；`edit-spec` PNG / `accomp` / `phrase` / `save` 没有做 Node 输出的 md5 对比。
- 未实测：GET `edit` 的 raw 缺失 measuring 路径（202 + 后台 info 生成 raw.npy 后再取）；`edit-auto` 带 params 参数；`edit-phrase`/`edit-save` 走 `ops` 数组算 f0 的分支（本轮用 body.f0=raw base64）；非零 key/移调；manual 模式（无 recipe.json 用 settings.config）；worker 15 分钟超时/5 分钟 idle 自动关（仅有单测假脚本）。
- **换声桥本身仍是 Node `bridge/server.mjs`**（567 行，Batch 6 的另一半没开始）：Rust 只是经 `bridge.rs` 启动/同步/收桥；桥的 `/health` `/adopt` `/stop-engine` `/reload` `/shutdown` `/convert` 等仍 Node。
- 其它未迁照旧：缺模型自动 prepare；settings/recipe/model/import/voice-*/prepare/pretrain-download/svc-model/voice-sync/train*/dataset*、tour、dataset/train；`/api/version*` 旧更新；`/api/sing` 按歌名搜索仍调 Node `/search`；plan DEFAULT_SVC_CONFIG、bridge 文件刷新、uvr6、远程学歌；Batch 7 训练/两轨、Batch 8 去 node.exe 未动。
