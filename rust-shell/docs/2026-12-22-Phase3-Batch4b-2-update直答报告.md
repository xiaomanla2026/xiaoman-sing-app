# Phase 3 · Batch 4b-2 报告：GET update 版本检查迁入 Rust（2026-12-22）

## 结论

`GET /api/dsh-xiaoman-cover/update` 现在由 Rust 直答（含 `?force=1` 与 6 小时内存缓存）。回归 home 上与 Node 17891 对照：状态 200、headers 相同、JSON 去掉各自时间戳 `at` 后完全一致（`local 0.4.3 / latest 0.4.3 / notes [] / update false`）；`cargo test` **8 passed / 0 failed**（含 cmpVer 单测）。真机关于页显示「v0.4.3 · 已是最新 · 上次检查 02:54:51」。

## 改了什么

- 新增 `rust-shell/src/version.rs`（234 行，`mod version;`），对照 `version.ts` + `index.ts` GET update：
  - `cmp_ver(a,b)`：同 `version.ts cmpVer`——去 `v` 前缀、去 `+build`、按 `-` 拆预发布；核版本按数字段补 0 比较（至少 3 段）；正式版 > 预发布；预发布逐段：数字段数值比较、纯数字 < 非数字、否则字典序；一短一长短者小。
  - `update_response(runtime_dir, force)`：本地版本读 `<runtime>/plugin/package.json` 的 `version`；非 force 且缓存 6 小时内且 local 未变 → 直接返回缓存；否则依次问 `registry.npmmirror.com/dsh-xiaoman-cover/latest` 与 `registry.npmjs.org/dsh-xiaoman-cover/latest`（各 5s 超时），取更高版本；`latest > local` 时才抓更新说明 `fetch_changelog_notes(version)`：ModelScope .cn / .ai、HuggingFace、GitHub raw 四源 CHANGELOG.json（各 5s），条目为数组 → `String(x)`；对象取 `notes` 数组；拿不到返回 []；结果写缓存 `{at 毫秒, local, latest|null, notes}`；响应 `{ok:true, at, local, latest, notes, update}`。
  - 网络层：用系统自带 `curl.exe` 子进程（`-sS -L --fail --max-time N`，CREATE_NO_WINDOW），不新增 crate/依赖；`latest` 缺失或全失败时返回 `latest:null, notes:[], update:false`（同 Node 行为）。
- `shell_http.rs`（1,283 → 1,299 行）：GET 匹配新增 `/api/dsh-xiaoman-cover/update` → `handle_update` 直答（`Content-Type: application/json`、`Cache-Control: no-store` 同 Node `json()`；debug 构建带 `X-Rust-Direct: update` 头，release 不带）。

## 验证（2026-12-22，XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home）

1. `cargo test`：**8 passed / 0 failed**——原 7 个 learner 单测 + `cmp_ver_core_and_prerelease`（0.4.3>0.4.2、v 前缀/`+build` 相等、0.4.4 > 0.4.4-dev.2、dev.10 > dev.2、dev < dev.1、alpha<beta<rc、1.0=1.0.0、0.10>0.9.9、空/非数字=0）。
2. debug 直答证据（`XIAOMAN_SING_APP_DIR` 指安装目录 bundle-runtime、XIAOMAN_HOME=回归 home）：`GET update?force=1` Rust 200 (1.36s) `X-Rust-Direct=update`、Node 200 (1.72s)；两边 `Content-Type: application/json`、`Cache-Control: no-store`；去 `at` 后 JSON 相等；第二次不带 force Rust 命中缓存（0.0s，`at` 与第一次相同）。
3. 已装 release：`GET update?force=1` Rust 200 / Node 200，headers 同 Node（release 无 debug 头），去 `at` 后语义相等；第二次调用缓存命中 `at` 不变。`verify_b5a.py --release` **14 passed 0 failed**（studio 59,327B / settings 2,084B deep-equal 等）；`tests/verify_m1.ps1` **5/5 PASS**。
4. 真机 UI：更多 → 关于页显示「关于 / 小满的歌 · 版本、更新与许可信息。」「版本 v0.4.3」「已是最新」「上次检查 02:54:51」「检查更新」按钮（页面版本数据来自 Rust 直答）。
5. 退出清理：无 `xiaoman-rust-shell.exe`、无 `edit_worker.py`、无 `node.exe shell.mjs`；17890/17891 closed；`close-pref=tray`。
6. 真实 home 未动：`settings.json` mtime 仍 2026/12/22 02:03:24（2,731 B）、`jobs.json` 仍 2026/12/21 03:00:27（18,323 B）。

## 体积

- 安装包 **32,376,070 B = 32.38 MB（30.88 MiB）**（5b-1 32,364,960 B，+11,110 B）；exe **12,537,344 B**；安装目录 **127,880,941 B = 127.88 MB（121.96 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 未迁 / 仍留 Node（不虚报）

- 4b 仍留 Node：`POST /telemetry`（写 telemetry.json + 匿名上报，当前 GET 已迁）、`POST /tour`（写 settings.json 的 tourSeen，与 Node 内存 settings 一致性绑定）、`GET /dataset` 与 `GET /train`（Node 内存状态，随 Batch 7 训练）；`GET update` 备注：Changelog 解析只在「有新版」时抓取，当前 0.4.3 已是最新所以 notes=[] 两边一致，有新版分支未用真实新版触发验证（逻辑按 TS 逐行复刻）。
- Batch 5b 学歌编排本体仍全部在 Node（见 5b-1 报告）；Batch 6/7/8 未动。
- 回退：删 `shell_http.rs` GET 匹配的 update 分支与 `mod version;` 即回代理 Node。
