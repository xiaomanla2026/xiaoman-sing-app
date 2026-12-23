# Phase 3 · Batch 9b/9c 报告：`POST /recipe`、`POST /settings`、`POST /tour` 直答（2026-12-22 06:0x）

一句话：选配方、保存设置、首次引导标记三个写路由从 Node 搬到 Rust——新增 `recipe_svc.rs`（420 行：配方校验 + `normalizeUse`/`chainOf`/`validateStepParams` 的 Rust 版）与 `settings_svc.rs`（374 行：设置合并/校验/音高提取器准备/原子写盘 + tour），并顺手处理了「uvr6 分支仍代理 Node」时 Node 内存旧值覆盖磁盘的风险（代理前把磁盘当前 settings + 本次 body 合成完整请求体）；`cargo test` **64 passed / 0 failed / 2 ignored**，0 警告；已重打包安装并实测（假 home 跑通 recipe/settings/tour 与各错误分支；回归 home verify_b5a **14/14**、verify_m1 **5/5**）。

## 一、代码改了什么

### 1. 新增 `src/recipe_svc.rs`（420 行，`mod recipe_svc;`）
- `handle_recipe_post(runtime_dir, data_dir, body)`，对照 index.ts POST /recipe（1663–1676）：
  - `body.id` 非字符串 → `400 {"ok":false,"error":"要哪个配方？"}`；
  - `studio::valid_recipe_choice(body)` 不通过 → 400（`custom` →「自定义配方结构不对」，其它 →「没有这个配方」）；
  - 内置配方不在 `catalog.recipes` → 400「没有这个配方」；
  - `custom` 带 `custom` → `normalize_use`（失败 → 400 + 中文消息，空消息回退「自定义配方参数不对」）；
  - 读当前 settings → 覆盖 `recipe` → `normalize_settings` → 先写 `settings.json.tmp` 再 `rename` 到 `settings.json`；
  - 返回 `200 {ok:true, recipe: resolveRecipe(catalog, settings.recipe), needs: studio.needs()}`（从磁盘重新读，needs 与 GET studio/settings 的同一套 `studio_needs`）。
- `normalize_use(runtime_dir, use)`：`steps` 非空数组 → `{...use, steps: chain_of(...)}`；否则原样返回（浅拷贝），同 TS `normalizeUse`。
- `chain_of(steps_schema, use)`：已知步骤 14 个（load/separate/karaoke/dereverb/opentune/lyrics/pitch/convert/analyze/mix/denoise/deess/enhance/loudnorm）之外的列进错误「链路里有不认识的步骤：…（可用的见 assets/steps.json）」；必选 load/separate/pitch/convert/mix（顺序报第一个缺的「链路缺少必选步骤「x」——后面的步骤要用它的结果」）；链里有 karaoke 但 use.karaoke 空 →「链路里有「拆主唱」，但配方没选拆主唱模型」；dereverb 同理；每个 step 输出 `{id, params?, backend?}`（空 params 去掉；backend 给了就校验该步 schema.backends，支持则保留原值，不支持 →「步骤「名」不支持后端「x」」）。
- `validate_step_params(steps, step_id, raw)`：schema 来自 `assets/steps.json`（`studio::load_step_schemas`，与 TS STEP_SCHEMAS 同样补默认）；raw null/缺省 → 空；非对象 →「步骤「名」的参数要是对象」；键不在 schema →「步骤「名」没有参数「k」」；`LEGACY_LIFT_KEYS`（separator/karaoke/dereverb/whisperModel）忽略；支持类型：
  - `number`：boolean 或非数字/空串/其它类型 →「步骤「名」的参数「标签」（key）要是数字」；字符串 `trim()` 后 `parse::<f64>` 失败或非有限 →「…要是有限数字」；按 `min`/`max` 钳制；整数结果输出整数（同 JSON.stringify，12.0 → 12）；
  - `switch`：非 boolean →「…要是 true/false」；
  - `select`：`String(value)` 不在 options →「…只能是：a、b」；通过则存字符串；
  - 其它（text 等）：`String(value)`（对象 → "[object Object]"，数组逗号连接，null → "null"）。

### 2. 新增 `src/settings_svc.rs`（374 行，`mod settings_svc;`）
- `handle_settings_post(runtime_dir, data_dir, body)`，对照 index.ts settings POST（1390–1436）：
  - `body.recipe` 存在但不合法 → 400「配方不对（id 或自定义结构不合法）」（`recipe:null` 也 400，同 TS `!== undefined`）；`custom` → `normalize_use` 失败 → 400 具体消息；归一化后 `body.recipe = {id:'custom', custom: 归一化}`；
  - 合并：`{...当前 settings, ...body, paths: {...settings.paths, ...bodyPaths}}`（`bodyPaths` 只在 body.paths 是对象时取）→ `normalize_settings` 得 preview；
  - 音高提取器：`body.pitchEngine` 存在且 `preview.pitchEngine != 当前值` → 目标为 `pitchy-sing`/`judge` 先 `shelf_svc::download_sync(..., "pitchy-sing")`；再 `ensure_pitch_backend(home, 目标)`（swiftf0→swift_f0/swift-f0；pesto→pesto/pesto-pitch；pitchy-sing→onnxruntime；judge→三者；逐个 `python -c "import 模块"`，缺的 `uv pip install --python <py> <pkg…> --index-url 清华`；uv/python 不存在 →「换声引擎还没装好：先在设置页点「一键准备」」）；任一步失败 → `500 {"ok":false,"error":"这个音高提取器没准备成：<末 240 字符>"}`，不改盘；
  - `body.separatorEngine` 存在且 preview 为 uvr6 → **不在这里处理**：路由层用 `must_proxy_node` 判断后整条代理 Node（含 TS 的 `ensureUvr6Runtime`）；handle 内若被直接调用命中则返回 500 提示未迁；
  - `next = 再 merge 一次 → normalize`；`body.uvr6Model` 给出且 `body.uvr6EnsembleModels` 没给 → `next.uvr6EnsembleModels = []`；原子写盘（`.tmp` → `rename`）；
  - `next.pitchEngine != prev` → 向桥 `POST /stop-engine`（`studio::resolved_svc_url` + `bridge::read_bridge_token` + `bridge::rest_svc`；桥不在/失败忽略）；
  - 返回 `200` 即 `studio::settings_body`（`{ok, settings, dataDir, missing}`，从磁盘重读，含本次修改）。`library.setDirs` 不需要：Rust 侧曲库按 settings 动态算（`shell_http::library_dirs`）。
- `must_proxy_node(runtime_dir, data_dir, body)`：`body.separatorEngine` 存在且合并 normalize 后是 `uvr6` → true（其余一律 Rust 直答）。
- `merged_body_for_node(runtime_dir, data_dir, body)`：代理前的完整请求体 = 磁盘当前 settings（normalize 后）+ 本次 body（paths 合并）。原因：Node 的 settings POST 是 `normalize({...Node 内存旧 settings, ...body})`；如果只转原始 body，Node 成功处理 uvr6 分支写盘时会把 Rust 之前保存的其它字段覆盖回 Node 启动时的旧值；转完整 body 则合并结果与磁盘一致，同时把 Node 内存同步到最新。`shell_http` 在 uvr6 分支里用它替换转发 body（`proxy` 按新 body 长度重算 Content-Length，头里的旧长度不会带过去）。
- `handle_tour(runtime_dir, data_dir)`：tourSeen 不是 true → 置 true 并原子写盘，返回 `{ok:true}`；已是 true 不重写。同 index.ts POST /tour。

### 3. `src/studio.rs`（1,199 行）
- 新增 `pub fn recipe_and_needs(runtime_dir, data_dir) -> Option<(Value, Vec<Value>)>`：基于磁盘 settings 算 `resolve_recipe` 与 `studio_needs`（POST /recipe 的响应数据）。

### 4. `src/shell_http.rs`（2,533 行）
- `POST /recipe` → `recipe_svc::handle_recipe_post`（400/500/200 对应 Bad Request / Internal Server Error / OK）。
- `POST /settings` → `must_proxy_node` 为真：用 `merged_body_for_node` 替换 body 后 fall through 代理 Node；否则 `settings_svc::handle_settings_post` 直答。
- `POST /tour` → `settings_svc::handle_tour` 直答。
- `STUDIO_NODE_DIRTY` 豁免补 `recipe`、`settings`（`tour` 原本就在豁免里）。

### 5. `src/main.rs`
- `mod recipe_svc; mod settings_svc;`。

## 二、单测（`cargo test`：64 passed / 0 failed / 2 ignored，编译 0 警告；新增 8 个）
- `recipe_svc`：
  - `recipe_validation_and_builtin_switch`：`{}`/`{id:123}` → 400「要哪个配方？」；`nope` → 400「没有这个配方」；`custom` 无 custom → 400「自定义配方结构不对」；内置带多余 custom → 200。
  - `recipe_builtin_and_custom_steps`：切 fast → 200（recipe.id/name/use.separate、needs 数组）并落盘 `{id:"fast"}`；catalog 没有的内置 → 400「没有这个配方」且不改盘；custom 无 steps 原样保留并落盘；custom 带 steps → maxSec "3600"→3600、toleranceCents 150→clamp 100、strength 0.25、preserveVibrato false、mode "b"、note 7→"7"、separator（LEGACY）忽略、convert step 60.0→60、空 params 去掉、highpassHz 5→clamp 20、backend "msst" 保留。
  - `recipe_custom_step_errors`：未知步骤、缺必选（pitch、load）、karaoke/dereverb 前提（配模型后 200）、未知参数、非数字字符串「要是有限数字」、空白/布尔/null「要是数字」、「Infinity」→「要是有限数字」、switch 非布尔、select 越界「只能是：a、b」、params 为数组/字符串「要是对象」、backend 不支持；失败均不改盘。
- `settings_svc`：
  - `must_proxy_node_only_for_uvr6_switch`：`{}`/`msst`/`bogus`/`null` → false；`separatorEngine:"uvr6"` → true；settings 已是 uvr6 但 body 没带 separatorEngine → false（同 TS 不跑 ensureUvr6Runtime）。
  - `settings_merge_paths_validation_and_ensemble`：非法 recipe、`recipe:null`、custom steps 缺必选 → 400 且不改盘；合法修改合并保存（libraries 过滤空白、maxSec 1234.4→1234、paths 旧键保留、body 给的空白 msstHome 被 normalize 成空串、uvr6Model 单选清空 uvr6EnsembleModels、custom recipe 落盘）；uvr6Model 与 uvr6EnsembleModels 同时给 → 不清空；空 body → 200 不变。
  - `pitch_engine_switch_errors_and_fcpe_ok`：假 home 无 python/uv → 切 swiftf0 返回 500「这个音高提取器没准备成：换声引擎还没装好：先在设置页点「一键准备」」且不改盘；切 fcpe（无需额外依赖）→ 200 保存；同值再发 200；未知值 normalize 成 rmvpe 保存。
  - `tour_sets_once_and_preserves_other_settings`：第一次置 true 且保留 libraries/maxSec；第二次不再重写（文件文本不变）。
  - `merged_body_for_node_carries_current_disk_settings`：完整 body 包含磁盘 maxSec/libraries/recipe/paths，本次 body 覆盖同名字段、paths 合并。

## 三、release 实测
### 1. 假 home `F:/Xiaoman/tmp/b9c-fake-home`（全新目录，测完已删）
- 17890 / 17891 dataDir 都是 `F:\Xiaoman\tmp\b9c-fake-home\dsh-xiaoman-cover`；初始 settings：recipe `recommended`、maxSec 600。
- **recipe**：`{}` 与 `{"id":123}` → 400「要哪个配方？」；`{"id":"nope"}` → 400「没有这个配方」；`{"id":"custom"}` → 400「自定义配方结构不对」；`{"id":"fast"}` → 200，id `fast`、name `快速`、use.separate `sep-deux`，needs = `[env, model(sep-deux), voice]`；`settings.json` 的 recipe 变 `{id:"fast"}`，Rust `GET settings` 立即反映 `fast`，**Node 直连 17891 的 GET settings 仍返回旧内存 `recommended`**（过渡期边界，见下）。
- **recipe custom**：steps 含 `warp` → 400「链路里有不认识的步骤：warp（可用的见 assets/steps.json）」；合法 custom 链路 `[load{maxSec:"1500"}, separate, pitch{toleranceCents:999}, convert{step:55}, mix]` → 200，steps 中 `maxSec:1500`、`toleranceCents:50`（clamp）、`step:55`。
- **settings 校验**：`{"recipe":{"id":"bad"}}` → 400「配方不对（id 或自定义结构不合法）」。
- **settings 保存**：`{"maxSec":777,"libraries":["F:/fake-lib",""],"paths":{"modelsDir":"F:/fake-models"}}` → 200，返回 `settings.maxSec=777`、`libraries=["F:/fake-lib"]`、`paths.modelsDir="F:/fake-models"`、其它 paths 键保留（`svcUrl` 仍空=默认）、`dataDir` 与 `missing` 字段在；磁盘 `settings.json` 一致。`paths.msstEntry` 仍默认指向运行时 `…/plugin/assets/sing/run_msst.py`。
- **pitchEngine**：`{"pitchEngine":"swiftf0"}` → 500「这个音高提取器没准备成：换声引擎还没装好：先在设置页点「一键准备」」，磁盘 pitchEngine 仍 `rmvpe`；`{"pitchEngine":"fcpe"}` → 200，`settings.pitchEngine=fcpe` 且磁盘为 `fcpe`（桥不在 9881，stop-engine 忽略）。
- **separatorEngine=uvr6（代理 Node）**：`{"separatorEngine":"uvr6"}` → 500 `{"ok":false,"error":"UVR6 推理环境没准备成：学歌环境还没装好：先在设置页点「一键准备」"}`（Node 的文案，假 home 无 uv/python 时 Node `ensureUvr6Runtime` 失败），磁盘 separatorEngine 仍 `msst`。
- **tour**：`{}` → 200 `{"ok":true}`，磁盘 `tourSeen=true`，同文件里 `maxSec=777`、`libraries=["F:/fake-lib"]`、`recipe={id:"fast"}`（及后续 custom 的字段）、`pitchEngine=fcpe`、`paths.modelsDir=F:/fake-models` 全部保留；再发一次仍 200。
- **第二次打包（含 uvr6 代理完整 body）后复测**：recipe fast → 200；settings 保存 → 200（777 / ["F:/fake-lib"] / F:/fake-models / recipe 保留 fast）；fcpe → 200；uvr6 代理 → 仍返回 Node 的 500 文案（说明合并后的完整 JSON body 被 Node 正常解析并走到 ensureUvr6Runtime）；tour → 200，磁盘字段保留；Node 17891 的 GET settings `maxSec` 仍 600（旧内存）。

### 2. 回归 home（最终安装包）
- 17890 / 17891 dataDir 都是 `F:\Xiaoman\xiaoman-regression-home\dsh-xiaoman-cover`。
- `verify_b5a.py --release`：**14 passed, 0 failed**（studio JSON deep-equal 59,244 B；settings 2,084 B；pretrain 484 B；asset catalog 135,951 B 两端一致）。
- `verify_m1.ps1`：**5/5 PASS**。
- 退出：`closed=1`、17890/17891/9881/6844/6845 无监听、`close-pref=tray`；真实 home `settings.json` mtime `1797876204`、`jobs.json` mtime `1797793227` 前后未变。

### 3. 体积
- 安装包 **32,851,527 B = 32.85 MB（31.33 MiB）**（9a 32,831,060 B，+20,467 B）。
- exe **14,453,760 B**（9a 14,381,568 B，+72,192 B）。
- 安装目录 129,794,179 B；node.exe 100.1 MB 仍在。`rust-shell/src` 合计 16,355 行。

## 四、未验 / 边界（如实）
1. **混合过渡期 Node 内存 settings 不同步**：Rust 的 recipe/settings POST 直接改 `settings.json`；Node 进程内的 `settings` 变量仍是启动时读的旧值（实测假 home：Rust 已保存 fast/777，17891 的 GET settings 仍显示 recommended/600）。仍由 Node 代理的读/写路由（song-delete、song-slim、lyrics-fill、local-scan、local-audio、local-lyrics、lyrics-match、song-import、browse、cover、img、search、旧 `/api/version*` 等）会按 Node 旧 settings（libraries/songsDir/python 等）工作，直到重启。本轮把「uvr6 切换代理」的 body 变成「磁盘当前 settings + 本次修改」的完整合并体——Node 处理该请求时会把内存同步成最新值，不会把 Rust 的其它字段覆盖回旧值；但其它代理路由不会触发同步。彻底解决需把剩余路由迁完或去 Node。
2. **uvr6 切换分支仍整条代理 Node**（`separatorEngine` 变成 `uvr6` 时 `ensureUvr6Runtime` 在 Node 跑；`separatorEngine=uvr6` 下的 GET studio/settings 也仍回退 Node）。假 home 上只验了失败路径（返回 Node 的 500 文案），uvr6 成功路径（装 torchvision 等）没验。
3. **音高提取器切换的成功安装路径没真装**：假 home 没 python/uv，只验了 swiftf0 的 500 提示不写盘、fcpe（无需额外依赖）成功保存；`ensure_pitch_backend` 的 `uv pip install` 命令与 cwd 按 TS 对照（TS 代码里把 cwd 放在 env 对象里其实没传给 spawn 的 options；Rust 用默认 cwd）；pitchy-sing/judge 触发的货架同步下载复用 9a 已真下过的 `download_sync`。**切 pitchEngine 后向桥发 `/stop-engine`** 只验了「桥不在」时被忽略，没有在桥存活时验证引擎被停掉。
4. **JSON 键序**：Rust serde_json 的 Map 按键排序；recipe custom 的 `params` 与 settings.json 里 custom 字段的键序与 Node 的插入顺序不同（语义/值一致）。`recipe` 响应里的 needs 顺序按 `studio_needs`（与 GET studio 同一实现）。
5. `POST /settings` 的 `body` 若不是 JSON 对象（数组/字符串/null）Rust 按 `{}` 处理（Node 会抛出 500 或展开数组）；`body.paths` 非对象时按 TS 忽略。`maxSec` 为 1234.4 等小数按 `clampMaxSec` 四舍五入（`Math.round` 对 .5 向上；Rust `clamp_max_sec` 用既有实现，5a 验证过）。
6. 仍留 Node：上述曲库/本地导入/歌词/browse/cover/img/search 系列、旧 `/api/version*`、web 上传音色（`voice-*` 的 PUT/上传）、缺模型自动 prepare、uvr6 相关；Batch 8（3.3）去 `node.exe`/`shell.mjs`/`update-verify.mjs`/`plugin/lib` 未动；`model`/`import` 的并行分片下载、断点续传单测等 9a 遗留边界照旧。

## 五、下一步
- 迁移曲库类路由（最大一批，Node 内存 `library` 与 settings 耦合的根源）：`local-scan`/`local-audio`/`local-lyrics`/`lyrics-fill`/`lyrics-match`/`song-import`/`song-delete`/`song-slim`/`browse`/`cover`/`img`/`search` → 迁完后 Node 只剩 uvr6 与 `/api/version*`，再进 Batch 8（3.3）去 `node.exe`。
