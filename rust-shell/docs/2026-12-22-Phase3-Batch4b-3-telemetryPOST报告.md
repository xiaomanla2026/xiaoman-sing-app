# Phase 3 · Batch 4b-3 报告：POST telemetry 迁入 Rust（2026-12-22）

## 结论

`POST /api/dsh-xiaoman-cover/telemetry` 现在由 Rust 直答（写 `telemetry.json` + 同 `reportInstallOnce` 语义的匿名上报逻辑），已装 release 与 Node 17891 对照：三组 body 状态 200、headers 相同、JSON 解析后完全相等、两边写出的 `telemetry.json` 字节一致（**3 passed / 0 failed**）。回归 home 的 `telemetry.json` 测后恢复原状（原本不存在）；真实 home 未动。

## 改了什么

- `rust-shell/src/shell_http.rs`（1,299 → 1,428 行）：
  - `handle_conn` 新增：`POST /api/dsh-xiaoman-cover/telemetry` → `handle_telemetry_post`（不置 `STUDIO_NODE_DIRTY`，故 settings/studio 仍可直答）。
  - 语义同 `index.ts` POST 分支 + `telemetry.ts`：`asked = body.asked === undefined ? prev.asked : body.asked === true`、`enabled = body.enabled === true`、`sentAt` 保留 prev；`writeTelemetry` 写紧凑 JSON（无空格）；响应 `{ok:true, telemetry: readTelemetry(), reported: reportInstallOnce().sent}`（**reported 是布尔 `.sent`，不是对象**——第一版写成对象，实测 Node 回 `false` 后改对）。
  - `report_install_once`：`enabled=false` → `{sent:false,reason:"disabled"}`；有 `sentAt` → `{sent:false,reason:"already"}`；否则 `curl.exe -sS -L --fail --max-time 8` GET 公共计数端点；成功后重读，仍 enabled 且无 `sentAt` 才写 `sentAt`（ISO 8601 UTC 毫秒，手写 civil_from_days，格式同 `new Date().toISOString()`）；失败吞错不重试；`Mutex` 串行化并发调用避免重复 +1。
  - 响应 headers 同 Node `json()`：`Content-Type: application/json`、`Cache-Control: no-store`；debug 构建带 `X-Rust-Direct: telemetry-post`。
- 仍保留的 Node 行为：插件启动时后台 `reportInstallOnce` 兜底（Node 进程里跑；Rust 尚未接手启动补偿）；`tour` 仍 Node。

## 验证（回归 home，XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home）

- 已装 release 对照 Node 17891，三组 body：
  - `{"asked":true,"enabled":false}` → 两边 `{"ok":true,"telemetry":{"asked":true,"enabled":false},"reported":false}`，文件 `{"asked":true,"enabled":false}`；
  - `{"enabled":false}`（asked 沿用上次 true）→ 同上；文件一致；
  - `{"asked":false,"enabled":false}` → 两边 `{"ok":true,"telemetry":{"asked":false,"enabled":false},"reported":false}`，文件 `{"asked":false,"enabled":false}`；
  - 三次两边状态 200、`Content-Type: application/json`、`Cache-Control: no-store`、JSON 相等、写出文件字节一致 → **3 passed / 0 failed**；空 body 也写 `{asked:false,enabled:false}`。
  - 测后回归 home 的 `telemetry.json` 恢复为原本不存在（清理 `.bak-test-4b3`），`GET telemetry` 两边仍相等 `{asked:false,enabled:false}`。
- `verify_b5a.py --release` **14 passed / 0 failed**；`tests/verify_m1.ps1` **5/5 PASS**。
- 退出无 `xiaoman-rust-shell.exe`/`edit_worker.py`/`node.exe shell.mjs`，17890/17891 closed，`close-pref=tray`；真实 home `settings.json`（02:03:24，2,731 B）、`jobs.json`（12-21 03:00:27，18,323 B）、`telemetry.json`（12-4 19:14:28，65 B）mtime/大小未变。
- 未 live 测：`enabled=true` 且未 `sentAt` 时的真实匿名上报 + 写 `sentAt` 分支（会对外发一次计数请求，本轮没触发；逻辑按 telemetry.ts 复刻，失败 reason 文案为 `curl HTTP <code>`/curl 错误串，与 Node `String(e)` 文案不完全一致）。

## 体积

- 安装包 **32,384,746 B = 32.38 MB（30.88 MiB）**（4b-2 32,376,070 B，+8,676 B）；exe **12,518,400 B**；安装目录 **127,861,997 B = 127.86 MB（121.94 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 仍留 Node（不虚报）

- `POST /tour`（写 settings.json 的 tourSeen，与 Node 内存 settings 一致性绑定，仍代理）、`GET /dataset` `/train`（Node 内存状态，随 Batch 7）；`GET /update` 已在 4b-2 迁入。
- Batch 5b 学歌编排本体仍全部在 Node（仅 5b-1 纯逻辑基础件已落 Rust）；Batch 6/7/8 未动。
- 回退：删 `handle_conn` 里 POST telemetry 分支与新增函数即回代理 Node。
