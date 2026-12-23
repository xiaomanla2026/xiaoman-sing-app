# Phase 3 · Batch 5b-3 报告：prepare.py 子进程运行器（事件解析/取消/超时/内存看门狗/kill 进程树，未切路由）（2026-12-22）

## 结论

学歌编排的执行层 `runPrepare` 已移植到 `rust-shell/src/learner_run.rs`（488 行）：起子进程、逐行解析 prepare.py JSON 事件并更新 job.nodes/progress/label、取消（taskkill /T /F）、25 分钟超时、Windows 内存看门狗、退出码/失败原因归因。用回归环境的 Python 跑假脚本实测：`cargo test` **12 passed / 0 failed**（新增 3 个运行器测试：正常事件链、失败原因与 stderr 尾部、取消杀进程树并快速返回）。本轮**没有切任何路由**，学歌仍由 Node 执行。

## 改了什么

- 新增 `src/learner_run.rs`（488 行，`mod learner_run;`），对照 `learner.ts`：
  - `start_prepare(command,args,env)`：`stdin` 忽略、`stdout/stderr` 管道、清空继承环境后只用传入 env、Windows `CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS`；返回 `Prepared` + `Arc<RunControl>`（含 pid 与停止标记）。
  - `RunControl::cancel()`：置停止标记并 `taskkill /pid <pid> /T /F`（非 Windows 用 kill -9）；同 killTree。
  - `wait_prepare(prepared, job, control, on_patch)`：
    - stdout 用 `read_until('\n')` 累积 buffer 切行（忽略 `\r`），逐行 `serde_json::from_str`（非 JSON 行忽略）；`state=="failed"` 时记 reason（任意事件，含 error 行——同 TS，reason 优先于退出码/stderr）；`apply_job_event(job.nodes,line)` 有变化就写 `nodes` 并回调；`step_progress` 更新 progress（**单调不减**）与 label；`mix`+`done` → label「成品出来了，正在补歌词」、progress 0.99。每次 patch 调用 `on_patch(&job)`（未来 Learner 在这里写 jobs.json）。
    - stderr 独立线程保留末尾 500 字符；退出码 0 → Ok；否则顺序：memOver > 0 → 「内存超限：学歌程序占用 N GB，已自动停下（这个配方不适合这台显卡，换「推荐」配方）」→ timedOut → 「学得太久，停了（超过 25 分钟）」→ reason 非空 → reason → stderr 尾部非空 → 「学歌程序出错（code）：tail 末 200 字符」→ 否则显存不足提示原文；code 为 None → 「学歌进程意外结束」。
    - 25 分钟超时线程（100ms 轮询 done 标志，到点置 timedOut 并 kill 树）；Windows 内存看门狗线程每 10s 跑 `tasklist /FI PID eq <pid> /FO CSV /NH` 解析 `"([0-9,]+) K"` → MB，超过 `learn_mem_limit_mb()`（物理内存 60%，clamp 6–24 GB；本机约 24 GB 上限）记 `memOver=round(mb/1024)` 并 kill 树；`GlobalMemoryStatusEx` 取物理内存。结束后 done=true 并 join 三个辅助线程。
- `src/main.rs` 加 `mod learner_run;`；`shell_http.rs` 未改；模块暂未被路由引用（`#![allow(dead_code)]`），release 链接后 exe 大小未变。

## 验证（2026-12-22）

- `cargo test`：**12 passed / 0 failed**（7 learner 纯逻辑 + cmpVer + plan 配置 + 3 个运行器测试）：
  - `events_update_nodes_progress_and_mix_done_label`：假脚本发 chain start(load,separate,mix)/load start/done(sec .1)/separate start/done(.2)/mix start/done(.3) → 退出 0 Ok；nodes 3 个全 done、load.sec=0.1、mix.sec=0.3；progress=0.99、label「成品出来了，正在补歌词」；patch 回调 >5 次。
  - `failed_event_reason_wins_and_nonzero_exit_without_reason_uses_stderr_tail`：脚本发 error failed「stage separate 失败: oom」+ stderr + exit 3 → Err 恰为「stage separate 失败: oom」（实测第一版测试期望写成 stderr 文案，按 TS reason 优先规则改正）；nodes[1]=failed reason 保留；另一脚本无 failed 事件、stderr「only tail」、exit 2 → Err「学歌程序出错（2）：only tail」。
  - `cancel_kills_child_tree_and_returns_quickly`：假脚本 `sleep(30)`，400ms 后 `RunControl::cancel()` → wait_prepare 返回 Err 且耗时 <10s（实测 ~0.5s），无残留 python。
- 已装 release 回归：`verify_b5a.py --release` **14 passed / 0 failed**；`verify_m1.ps1` **5/5 PASS**。
- 退出无 `xiaoman-rust-shell.exe`、无 `edit_worker.py`、无 `node.exe shell.mjs`；17890/17891 closed；`close-pref=tray`；真实 home `settings.json`（02:03:24，2,731 B）/`jobs.json`（12-21 03:00:27，18,323 B）未变。

## 体积

- 安装包 **32,377,556 B = 32.38 MB（30.88 MiB）**（5b-2 32,389,091 B，−11,535 B，NSIS 压缩/布局波动）；exe **12,518,400 B**（未接线被裁，同前）；安装目录 **127,862,029 B = 127.86 MB（121.94 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 未验到 / 未迁（不虚报）

- 测试只覆盖：正常事件链、error failed 事件 + stderr 尾部、取消杀进程（<10s 返回、无残留）。**未实测**：真实 prepare.py 长跑（GPU 150–400s）、25 分钟超时到点杀进程、内存看门狗超限触发（只跑了正常小进程路径，看门狗未误杀）、跨平台非 Windows 分支。
- 学歌编排本体仍全部在 Node：Rust 还没有 Learner 单例（jobs.json 读取/保存/队列/next/work/rerun/prepare 远端/学完换目录+后台补歌词+prune/slim 收尾/onIdle 收桥）、所有 learn/jobs/cancel/rerun/job-remove/player/command/SSE 路由仍代理 Node；plan 的副作用（ensureBridge/ensureVoiceCkpt/restSvc/syncSvcModel）未接线。
- 下一步 5b-4：用 plan.rs + learner.rs + learner_run.rs 组装 Rust Learner 状态机（jobs.json 持久化、队列/next、本地文件路径、学完换目录/收尾、cancel/rerun），切 learner 相关路由 + `/api/events` SSE，做 Node 对照与真机学歌回归；之后 Batch 6/7/8。
