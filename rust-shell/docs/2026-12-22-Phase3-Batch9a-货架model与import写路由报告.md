# Phase 3 · Batch 9a 报告：货架写路径 `POST /model`、`POST /import` 与货架内存态（2026-12-22 05:4x）

一句话：货架的两个写路由从 Node 的 `index.ts` + `shelf.ts` 搬到 Rust——新增 `shelf_svc.rs`（670 行：串行 FIFO 下载队列、curl `.part` 续传 + 进度、大小/SHA-256 校验与换源、目录导入、共享模型 `ensureShared`），并让 `GET studio` 的 `models[].downloading` / `models[].error` 由 Rust 提供；`cargo test` **56 passed / 0 failed / 2 ignored**，0 警告；已重打包安装并实测（假 home 真实下载 `pitchy-sing` 19.6 MB + 本地目录导入；回归 home verify_b5a **14/14**、verify_m1 **5/5**）。

## 一、代码改了什么

### 1. 新增 `src/shelf_svc.rs`（670 行，`mod shelf_svc;`）
- **内存态**：`State { queue: VecDeque<Job>, busy: HashMap<id,{done,total,file}>, errors: HashMap<id,String>, worker: bool }`（`OnceLock<Mutex<State>>`）。`busy_progress(id)` / `error_of(id)` 供 `studio::shelf_status` 读取。
- **`POST /model` 的 `handle_model(runtime_dir, data_dir, body)`**：`body.id` 缺失 / 非字符串 / 空串 / 不在 catalog → `(404, {"ok":false,"error":"货架上没有这个模型"})`（同 index.ts）；否则读 settings、入队后台（`enqueue` + 单 worker 线程串行 FIFO），立即 `(200, {"ok":true,"started":true})`。已装模型照常返回 started，worker 内短路不重下。
- **下载核心 `download_core(job)`（同 `Shelf.downloadNow` 语义）**：
  - 读 `<runtime>/plugin/assets/catalog.json`；`studio::shelf_installed`（msst 权重认 `msst/pretrain/<name>` 或旧 `models/<id>/<name>`；uvr6 认 `models/uvr6/<uvrDir>/<name>`；共享 msst+uvrDir 走 `ensureShared`）已装 → 直接 Ok（不清 error）；
  - 否则 `errors.remove(id)`、建目标目录（msst → `pretrain_dir`；uvr6 → `models/uvr6/<uvrDir>`；其他 → `models/<id>`；这些与 `studio::shelf_dir` / `pretrain_dir` 一致，遵守 settings.paths.modelsDir / msstHome）；
  - 逐文件：目标已有且大小 == 清单 size → 跳过；共享模型 yaml 且 `msst/configs/<name>` 存在 → 复制过去跳过（同 TS）；否则按 `sources` 顺序（`{mirror}` 用 settings.mirror 或 catalog.mirror 替换；过滤非 http(s) 与无镜像的 `/…` 源）逐个 `fetch_file`，失败换下一个源，全部失败返回 `<最后一个 host>：<错误>`；
  - 初始 busy `{done:0,total,file}`；全部完成后若共享模型（msst + uvrDir）再调 `studio::shelf_installed` 触发 `ensureShared`（把权重硬链接/复制到 pretrain 与 models/uvr6 两处，失败忽略同 TS）。
- **`fetch_file(...)`（同 `fetchFile`/`curlToPart` 单连接路径）**：`curl.exe -L --fail --retry 3 --retry-delay 2 --retry-all-errors --connect-timeout 20 --speed-limit 50000 --speed-time 60 -s -o <target>.part <url>`；已有 `.part`（大小 ≤ size）时加 `-C -` 续传，续传失败（退出码非零）删 part 从零重下一次；每 200ms stat `.part` 更新 busy `{done: base+min(part,size), total, file}`；完成后：大小必须等于 size（否则 Err「大小不对（got / size）」，保留 part 供续传）；`sha256` 非空则 `setup_base::verify_file`（流式哈希），不符删 part 并 Err「校验不对（文件内容和预期的不一样）」；通过后删旧 target、rename `.part` → target。
- **`download_sync(runtime_dir, home, settings, id)`**：给 prepare 的货架补齐复用（`setup_svc::shelf_download` 现在直接调它）；同一套 `download_core` + 错误写 `errors`、进度写 `busy`。
- **`POST /import` 的 `handle_import(runtime_dir, data_dir, body)`**：`dirs` 只留非空字符串（`d.trim()` 非空）→ 空则 `(400, {"ok":false,"error":"要从哪个文件夹导入？"})`；否则同步 `import_from` 返回 `(200, {"ok":true,"imported":[...]})`。
- **`import_from`（同 `Shelf.importFrom`）**：在 dirs 里（根 depth=0，最多下钻 3 层）收集 `文件名|大小 → 路径`（HashMap，后出现覆盖，同 TS Map.set）；按 catalog 顺序：`studio::shelf_installed` 已装跳过；所有文件都按「name|size」命中且带 sha256 的文件哈希一致才导入；建目标目录并 `link_or_copy_force`（先删已有目标，硬链接失败复制；源与目标同路径跳过保护）；共享模型 ensureShared；返回导入成功的 id 列表。空 files 的模型跳过（TS 会当作命中，catalog 中无此情况）。

### 2. `src/setup_svc.rs`（1,189 行，-113 行）
- 删除 8k 里重复的 `shelf_installed`/`shelf_download` 实现，改为薄包装：`shelf_installed` → `studio::shelf_installed(&catalog, shelf, pre, id)`；`shelf_download` → `crate::shelf_svc::download_sync(...)`。`setup_run::run_prepare` 的调用与 `setup_svc` 既有单测语义保持（已装 Ok、未知 id「货架上没有 nope」、无可用源「没有能用的下载地址（国内镜像还没配置）」）。

### 3. `src/studio.rs`（1,190 行）
- `shelf_status` 在每个模型条目上按需追加 `downloading`（`shelf_svc::busy_progress(id)`）与 `error`（`shelf_svc::error_of(id)`）——同 `Shelf.status()` 的 `...(busy.has ? {downloading} : {})`、`...(errors.has ? {error} : {})`；这两个字段会随 `models` 一起进入 `GET studio` 直答。

### 4. `src/shell_http.rs`（2,504 行）
- `POST /api/dsh-xiaoman-cover/model` → `shelf_svc::handle_model`（404 用 `Not Found`，200 用 `OK`）。
- `POST /api/dsh-xiaoman-cover/import` → `shelf_svc::handle_import`（400 用 `Bad Request`）。
- `STUDIO_NODE_DIRTY` 豁免列表补 `model`、`import`（这两个写请求不再让 GET studio/settings 回退 Node）。

## 二、单测（`cargo test`：56 passed / 0 failed / 2 ignored，编译 0 警告；新增 3 个）
- `handle_model_rejects_missing_or_unknown_and_enqueues_installed`：`{}`、`{id:""}`、`{id:"nope"}`、`{id:123}` → 404 同文案；已装模型 → 200 `{ok:true,started:true}`，worker 短路，不触网、不留 busy/error。
- `model_download_http_success_then_sha_mismatch_then_retry`（本机 `TcpListener` 起 HTTP 服务，curl 真访问 127.0.0.1）：模型 net1 第一个文件 sha 正确 → 落地；第二个文件 sha 错 → `error` 记为 `127.0.0.1:<port>：校验不对（文件内容和预期的不一样）`，坏文件与 `.part` 被删；第一个文件仍在。模型 net2 第一个源 404 → 换第二个源成功、无 error。
- `import_from_matches_name_size_sha_and_handles_shared`：空 dirs/空白 → 400；4 个模型：msst 模型 imp1（名字+大小+sha 命中 → 写入 msst/pretrain/w.bin）、普通模型 imp2（子目录里的 x.bin，无 sha 只验大小 → models/imp2/x.bin）、imp3（大小对但 sha 不符 → 不导入、目录不存在）、共享模型 sh1（msst + uvrDir → 导入后 msst/pretrain/s.bin 与 models/uvr6/U/s.bin 两处都有）；再导一次 → `imported:[]`。
- 另外 `setup_svc` 的 `shelf_installed_and_download_offline_behavior` 改了委托实现后仍通过（已装识别、未知 id、无可用源不触网）。

## 三、release 实测
### 1. 假 home `F:/Xiaoman/tmp/b9a-fake-home`（全新目录，测完已删）
- 17890 / 17891 `/status` 的 `dataDir` 都是 `F:\Xiaoman\tmp\b9a-fake-home\dsh-xiaoman-cover`。
- `POST /model`：`{}` → 404 `{"error":"货架上没有这个模型","ok":false}`；`{"id":"nope"}` → 404；`{"id":""}` → 404。
- `POST /model {"id":"pitchy-sing"}` → 200 `{"ok":true,"started":true}`；轮询 `GET /studio` 的 `models[pitchy-sing]`：
  - 0.01 s：`installed:false, downloading:{done:0, total:19620886, file:"pitchy.onnx"}`；
  - 3.97 s：`downloading:{done:19620086, total:19620886, file:"config.json"}`（第一个文件 19,620,086 B 已完成）；
  - 5.40 s：`installed:true, downloading:None, error:None`。
  - 落地文件：`models/pitchy-sing/pitchy.onnx` 19,620,086 B、`config.json` 800 B（catalog 声明的 SHA-256 均通过）。
- 已装后再 `POST /model {"id":"pitchy-sing"}` → 200 started；`installed` 仍 true、无 downloading/error。
- `POST /import`：`{"dirs":[]}` 与 `{"dirs":["","  "]} → 400 `{"error":"要从哪个文件夹导入？","ok":false}`；不存在的目录 → 200 `{"imported":[],"ok":true}`。
- 真导入：把上面两个文件复制到 `F:/Xiaoman/tmp/b9a-import-src/sub/deeper/`，删掉假 home 的 `models/pitchy-sing/` → `POST /import {"dirs":["F:/Xiaoman/tmp/b9a-import-src"]}` → 200 `{"imported":["pitchy-sing"],"ok":true}`（0.08 s；深 2 层子目录找到、sha 匹配），`models/pitchy-sing/` 两文件回到 19,620,086 / 800 B，studio 状态 `installed:true`；再次同请求 → `{"imported":[],"ok":true}`。

### 2. 回归 home（最终安装包）
- 17890 / 17891 dataDir 都是 `F:\Xiaoman\xiaoman-regression-home\dsh-xiaoman-cover`。
- `verify_b5a.py --release`：**14 passed, 0 failed**（studio JSON deep-equal 59,244 B；settings 2,084 B；pretrain 484 B；asset catalog 135,951 B 两端一致）。
- `verify_m1.ps1`：**5/5 PASS**。
- 退出：`closed=1`、17890/17891/9881/6844/6845 无监听、`close-pref=tray`；真实 home `settings.json` mtime `1797876204`、`jobs.json` mtime `1797793227` 前后未变。
- 体积：安装包 **32,831,060 B = 32.83 MB（31.31 MiB）**（8k 为 32,823,163 B，+7,897 B）；exe 14,381,568 B（8k 为 14,411,264 B，−29,696 B）；安装目录 129,721,987 B；node.exe 100.1 MB 仍在。

## 四、未验 / 边界（如实）
1. **未迁并行分片**（TS `fetchFileParallel`：≥64 MB 文件 2–6 路 Range 并行 + 合并 + 进度聚合）与 **Node fetch 兜底**；Rust 走单连接 curl（`--retry 3`、低速超时 60 s、`-C -` 续传）。实测 19.6 MB 用 5.4 s；大文件速度未在本批重测（上一批 8k 的同步下载曾实测 ~30 MB/s）。
2. **断点续传路径未单独构造测试**：单测的本机 HTTP 服务支持 Range/206，但下载都是从零开始（没有先放半截 `.part` 再走 `-C -` 的断言）；`.part` 续传与续传失败重下一次仅代码对照 TS。
3. **共享模型（msst + uvr6）下载路径**没有在 9a 的 `download_core` 下真下大权重：import 路径的 ensureShared 已在单测覆盖（两处副本）；9a 只真下了普通模型 `pitchy-sing`（19.6 MB，两个文件）。错误/换源/校验不符换源由单测覆盖；错误文案以 `<host>：…` 前缀记录在 `models[].error`。
4. **GET studio 的 downloading/error 只在 Rust 直答时可见**：若先发生过仍代理到 Node 的写请求（`settings`/`recipe`/`voice-*` 上传等）把 `STUDIO_NODE_DIRTY` 置脏，GET studio 回退 Node，那边内存里的 shelf busy/errors 不会包含 Rust 的下载（且 Node 的 Shelf 队列里也没有这些任务）；`model`/`import` 本身已豁免，不再触发回退。等剩余写路由迁完、去 Node 后消失。
5. `import_from` 对 `files` 为空的模型跳过（TS 会当作命中并建目录；catalog 无此类模型）；同路径 `from == to` 跳过保护（TS 会 unlink 再 link，可能删源）；两者实际数据都遇不到。
6. 仍留 Node：`recipe` POST、`settings` POST、web 上传音色（`voice-*` 上传）、`/api/version*`、缺模型自动 prepare、`separatorEngine=uvr6` 的 prepare/studio 直答、培训/其它已迁路由之外的零散项；Batch 8（3.3）去 `node.exe`/`shell.mjs`/`update-verify.mjs`/`plugin/lib` 未动。

## 五、下一步
- `recipe` POST（选配方/自定义校验/写 settings + 返回 recipe/needs）与 `settings` POST（涉及 shelf.download、ensurePitchBackend、library.setDirs、learner 联动等副作用，较大）——搬完这两块后 `STUDIO_NODE_DIRTY` 的置脏范围可缩到几乎没有；再处理 web 上传音色与剩余只读 `model` 相关状态；最后 Batch 8 去 `node.exe`。
