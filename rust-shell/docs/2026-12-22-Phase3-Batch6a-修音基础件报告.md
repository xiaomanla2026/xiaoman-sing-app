# Phase 3 · Batch 6a 报告：修音基础件移植（EditWorker + pitch_engine 调用 + npy/edit.json；未切路由）（2026-12-22）

## 结论

Batch 6 的修音基础件已移植到 `rust-shell/src/editor.rs`（633 行）：EditWorker 常驻进程管理（串行/超时/idle 回收/重启/runtimeKey）、pitch_engine 子进程调用、`apply_ops_with_engine`、`auto_tune_with_engine`、npy f4/f8 读写、edit.json 读写。`cargo test` **25 passed / 0 failed / 1 ignored**（新增 3 个 editor 测试：npy/edit.json、pitch_engine 解析与错误/超时、EditWorker 串行/错误/换 runtime 重启）。本轮**未切任何路由**，修音写路径（edit-spec / edit-phrase / edit-save / edit-auto / edit-audio?accomp / edit GET measuring·warm）仍代理 Node。

## 改了什么

- 新增 `src/editor.rs`（633 行，`mod editor;`），对照 `editor.ts` / `pitchEngine.ts`：
  - `write_npy_f32` / `read_npy_f32`：1-D '<f4' .npy（10 字节前缀 + dict + 64 字节对齐 + f32 小端 body）；读 f4/f8（f8 转 f32）；`read_edit_state` / `write_edit_state`：归一化 `{format:1, autoKey, key, keyScores?, ops}`（key null 回退 autoKey、字符串数字 Number 化、缺 ops 补 []），写紧凑 JSON。
  - `run_pitch_engine(python, script, args, env, timeout_ms=300s)`：spawn `python script ...args`（env 加 PYTHONUTF8/PYTHONIOENCODING，隐藏窗口），stdout 后台线程保留末 200k 字符、stderr 末 8000；30ms 轮询 try_wait 到超时 kill；stdout 从后往前找最后一行可解析 JSON；失败信息优先级 `data.error || stderr 末 3 行 || 修音引擎退出码 code` 截 500；超时「修音引擎超时」；spawn 失败「修音引擎起不来：…」。
  - `apply_ops_with_engine`：临时目录 `xm-pitch-ops-*` 写 raw.npy / ops.json / 可选 plan.npy / 可选 params.json，`apply-ops --raw --ops --out [--plan] [--params]`，读回 f0.npy（无 →「修音引擎没有写出 F0」），finally 删临时目录。
  - `auto_tune_with_engine`：临时目录 `xm-pitch-auto-*`；缺 edit/raw.npy 先 `analyze --audio dry --out rawTmp` 并原子 copy 回 edit/raw.npy（缺干声 →「缺干声和 raw.npy，无法修音」）；`auto --raw … --out-plan … --out-report … [--dry dry][--params params.json 仅非空对象]`；读 plan.npy（无 →「修音引擎没有写出目标 F0」）与 report.json；原子 copy 回 edit/plan.npy 并原子写 edit/pitch-report.json；返回 (plan f32 字节, report)。
  - `EditWorker`：`Mutex<WorkerInner>` 串行队列；`call(rt, msg)` 给 msg 加 `id`（从 1 递增）写 stdin 一行 JSON；stdout 线程逐行解析 JSON 发 mpsc；按 id 匹配回复（忽略其他 id/非 JSON 行）；reply.ok→Ok(reply)，否则 Err(reply.error ?? 「修音进程出错了」)；runtimeKey=`[python, DSH_SING_SVC, DSH_SING_SVC_TOKEN, XIAOMAN_SING_HOME]` 变或 python 变 → close 旧的再起；stderr 线程留末 2000 字符；spawn 带 PYTHONUNBUFFERED=1 + 隐藏窗口；单次调用超时 15 分钟（recv_timeout 到点 close + 「修音进程太久没回话」）；成功后更新 last_used，`spawn_idle_reaper` 后台每 30s 检查 5 分钟无调用 close（释放显存）；子进程退出/管道断 → 「修音进程退出了（code）[：stderr 末 3 行截 300]」；`close()` kill+wait。
- `src/main.rs` 加 `mod editor;`；`shell_http.rs` 未改；模块暂未接线（`#![allow(dead_code)]`），release 链接优化后 exe 大小不变。

## 验证（2026-12-22）

- `cargo test`：**25 passed / 0 failed / 1 ignored**（原 22 + editor 3）：
  - `npy_roundtrip_and_edit_state_normalize`：f32 数组写/读回逐字节一致（头部 `\x93NUMPY` v1.0、64 字节对齐）；f8 文件读回转 f32 值一致（1.5/-3.25）；带 BOM edit.json `autoKey:"3", key:null` → `{format:1,autoKey:3,key:3,ops:[…]}`，写回再读一致。
  - `run_pitch_engine_parses_last_json_and_errors`：假脚本输出噪声行 + 最后 JSON → 取到 `{ok:true,v:1}`；`{ok:false,error:"bad params"}`+exit 2 → Err「bad params」；无 JSON + stderr「boom tail」+exit 3 → Err「boom tail」；sleep(5) 超时 300ms → Err「修音引擎超时」。
  - `edit_worker_serial_calls_error_and_restart`：假 edit_worker.py（逐行读 JSON，`cmd:"fail"` 回 `{ok:false,error:"boom"}`，否则回 id/pid/echo）——两次 ping 同 pid、id 递增 1→2；fail 返回 Err「boom」；改 runtime env `XIAOMAN_SING_HOME` 后 ping 得到新 pid（重启生效）；close 后无残留进程。
- 已装 release 回归：`verify_b5a.py --release` **14 passed / 0 failed**；`verify_m1.ps1` **5/5 PASS**。
- 退出无 `xiaoman-rust-shell.exe` / `edit_worker.py` / `pythonw.exe`；17890/17891/9881 无监听；`close-pref=tray`；真实 home `settings.json`（02:03:24，2,731 B）/`jobs.json`（12-21 03:00:27，18,323 B）未变。
- 注：测试用假脚本 + 回归引擎 Python，**未**用真 `assets/sing/edit_worker.py` / `pitch_engine.py` 跑过（这两个要在接线后真机修音测试）。

## 体积

- 安装包 **32,554,448 B = 32.55 MB（31.05 MiB）**（5b-8 32,558,251 B，−3,803 B，NSIS 压缩波动）；exe **13,255,680 B**（未接线被链接器裁掉，同前）；安装目录 **128,599,309 B = 128.60 MB（122.64 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 未迁 / 下一步 6b（不虚报）

- 修音路由仍全部 Node 代理：GET `edit`（raw 缺失 measuring / warm 后台）、GET `edit-spec`、POST `edit-phrase` / `edit-save` / `edit-auto`、GET `edit-audio?accomp`；`studio.editRuntime`（歌曲 recipe.json 取 python + managed env，manual 模式 settings.config）与 `studio.ensureBridge`（已有 bridge.rs 可复用）在路由接线时补；旧 read_npy_f32/read_edit_state 在 shell_http 里的重复实现待接线时合并到 editor.rs。
- 换声桥本身 `bridge/server.mjs`（567 行 Node）→ Rust 未开始（Batch 6 的另一半：路由/health/adopt/stop-engine/reload/shutdown/engine 子进程管理/ddsp63_server.py 代理等）。
- Batch 7 训练/两轨、Batch 8 去 node.exe 未动。
