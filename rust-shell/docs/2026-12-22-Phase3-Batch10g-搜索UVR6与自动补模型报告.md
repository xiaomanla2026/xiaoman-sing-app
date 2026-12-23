# Phase 3 · Batch 10f/10g 报告：`POST /search` 直答、学歌缺模型自动 prepare、UVR6 分离后端接入（2026-12-22 07:0x）

一句话：Node 插件侧剩下的功能路由全部有了 Rust 直答——新增 `search_svc.rs`（269 行：B 站搜索 / B 站链接解析 / YouTube yt-dlp 搜索）、新增 `uvr6.rs`（568 行：UVR6 运行时安装、`list-models`、需求计算、`uvr6Plan`）、`plan.rs` 的 `separatorEngine=uvr6` 配置生成、`studio.rs` 的 uvr6 needs / uvrModels 直答、`setup_run.rs` 的 uvr6 prepare 与学歌缺模型自动 `prepare_blocking`、`settings_svc.rs` 的 uvr6 切换确保运行时；`/prepare`、`/settings`、`/studio`、`/settings` 不再排除或代理 Node。`cargo test` **91 passed / 0 failed / 2 ignored**、0 警告；回归 home verify_b5a **14/14**、verify_m1 **5/5**。

## 一、代码改了什么
### 1. `search_svc.rs`（269 行，`mod search_svc;`）——`POST /search` 直答（对照 index.ts search + youtube.ts）
- `q = body.q.trim()` 取前 80 字符；空 → 400「要搜什么？」。`source === "youtube"` → `search_youtube(python, q, 6)`：`<dataDir>/engine/venv/Scripts/python.exe -m yt_dlp --flat-playlist --dump-single-json --no-warnings ytsearch6:<q>`（隐藏窗口，stdout/stderr piped）；退出码非 0 时按 stderr 末 400 分类：
  - 匹配 `(?i)No module named '?yt_dlp'?` →「学歌环境里没有 yt-dlp（YouTube 搜索组件）。打开设置 → 一键准备，它会补装；或先改用「B 站找」。」
  - 匹配 `(?i)URL open error|timed out|getaddrinfo|Name or service not known|Connection refused|Unable to download|proxy` →「连不上 YouTube。国内网络访问 YouTube 需要代理：请先开代理再搜，或改用「B 站找」。」
  - 否则「YouTube 搜索失败：<stderr 末 200>」；成功但非 JSON →「YouTube 搜索结果解析失败（返回不是 JSON）」；entries → `{id,title,duration?,thumbs[]}`（`js_str` 近似 JS String；thumbs 去空；id 空跳过）；
  - 成功 200 `{ok:true,hits:[{ytId,title,up:"YouTube",durationSec:duration??0,views:0,cover:thumbs[0]??"",guess:guess_title(title,q)}]}`；出错 502 `{ok:false,error:"YouTube 搜不到"+hint+"："+raw 末 160}`（raw 含 `yt-dlp|not found|not recognized|ENOENT`（忽略大小写）→ hint「（这台机器没装 yt-dlp，装了才能搜 YouTube）」，否则「（网络或 yt-dlp 的问题）」）。
- 非 YouTube：`bili::parse_video_ref(q)` 命中 → `bili::info(bvid)`；None → 404「找不到这个视频」；Some → 一条 hit `{bvid, page（parts 中 page==ref.page 否则第一项，缺省 1）, title, up, durationSec（该分P时长否则视频时长）, views:0, cover, guess:guess_title(title,"")}`；
- 否则 `bili::search(q, 1, true)`：None → 502「B 站搜索暂时用不了，过一会儿再试」；Some → 200 hits 每项加 `page:1` 与 `guess:guess_title(title,q)`。
- 单测 3 个：YouTube 错误分类与路由 body（含长串截 160）、`parse_yt_dump`（正常 entries/空 id/数字 id/非 JSON）、路由校验与假 home 缺 python（502 走「网络或 yt-dlp 的问题」）。
- `shell_http.rs` POST `search` 直答；`STUDIO_NODE_DIRTY` 豁免补 `search`。

### 2. 学歌缺模型自动 prepare（`learner_svc.rs` + `setup_run.rs`）
- 新增 `setup_run::prepare_blocking(runtime_dir, data_dir) -> Option<String>`：同步跑 `run_prepare`（复用 15 步安装主控与 RUN/BUSY 状态，页面 `preparing`/steps 可见）；BUSY 已置 → 直接返回 None（同 TS `if (this.preparing) return`）；panic 捕获成「一键准备异常中断（看 setup-prepare.log）」；结束写 `setup-prepare.log`（「自动补模型 prepare 完成 / 结束：<err>」）、`RUN.error` 记录、清 BUSY。
- `learner_svc::work` 开头：`check_missing()` 非空时取 `studio::recipe_and_needs` 的 needs：
  - `should_auto_prepare(needs)`（新纯函数：needs 非空且全部 `kind != "env"`，本移植 TS 的 `needs.length && needs.every(kind !== 'env')`）为真 → 任务 label 改「正在补<names>…」、progress 0.02 → `setup_run::prepare_blocking`；随后再 `check_missing()`，仍缺 → 以新 lack 失败；
  - 含 `env`（5GB 环境）或缺环境 → 不自动装，仍直接以 lack 失败（同 TS 注释：只缺模型才自动补）。
- 单测：`should_auto_prepare_rules`（空/含 env/只有 model/voice/msst/asr → 对应 false/true）；`prepare_blocking_without_catalog_fails_cleanly_and_resets_busy`（假 runtime 无 catalog.json → 返回「读不到插件模型清单（catalog.json），没法准备」，不进安装步骤、不触网；steps=15；BUSY 复位；再次调用仍同错）。

### 3. UVR6 分离后端（`uvr6.rs` 568 行 + `plan.rs` + `studio.rs` + `setup_run.rs` + `settings_svc.rs` + `shell_http.rs`）
- `uvr6.rs`（`mod uvr6;`）：
  - 纯逻辑：`norm_uvr6_name`（trim/小写/去 `.ckpt|.pth|.pt|.onnx|.safetensors|.bin`/只留 a-z0-9）、`normalize_uvr6_ensemble`（去重；<2 个 → 空；每个 `Arch: 名称` 必须 Arch∈VR Arc/MDX-Net/Demucs/Apollo 且冒号后一个空格；算法默认「Max Spec/Min Spec」，两段都在 8 个合法算法里；错误文案同 TS「UVR6 合奏模型格式不对：…」「UVR6 合奏算法不认识：…」）、`parse_ensemble`、`uvr6_requirements`（合奏 ≥2 用合奏项否则主分离；拆主唱/去混响按配方加；名称归一化为空剔除）、`is_uvr6_installed`（名归一化相等且双方已知 method 时一致）、`find_uvr6_catalog_model`（catalog.models 的 uvr6Model 归一化匹配）、`parse_uvr6_model_list`（段头 `VR Arc/MDX-Net/Demucs/Apollo (n):` 定 method；缩进+非空白行去 ` [known]`/` [needs setup]`；use：`dereverb|de-?echo|reverb`→dereverb、`karaoke|kara`→karaoke、`denoise|de-noise`→other、否则 separate）。
  - `probe_uvr6_runtime(home)`：python 存在且 `importlib.util.find_spec` 对 natsort/samplerate/onnx/onnx2pytorch/torchvision 都不缺 → true；只探测不装。
  - `ensure_uvr6_runtime(home)`：缺 uv/python → Err「学歌环境还没装好：先在设置页点「一键准备」」；探缺（python -c 一行 JSON；失败回退逐个 `import m`）；缺小依赖 → `uv pip install --python <py> … --index-url 清华`；缺 torchvision → AMD：`torchvision==0.25.0+rocm7.13.0 torch==2.10.0+rocm7.13.0 torchaudio==2.10.0+rocm7.13.0` 先 NJU 镜像（`amd_channel` 通道）带 `--extra-index-url 清华 --index-strategy unsafe-best-match`，失败换 AMD 官方源；其它：`torchvision torch==2.11.0+<cu128|cu126|cpu> torchaudio==…`（N 卡驱动主版本 ≥570 → cu128，否则 cu126；非 N 卡 → cpu）`--index-url https://download.pytorch.org/whl/<flavor>`；成功后清 list-models 缓存。
  - `list_uvr6_models(runtime_dir, home, models_dir)`：`<plugin>/assets/uvr6/uvr6/cli.py` 与 python 都在时 `python -m uvr6.cli [--models-dir <dir>] list-models`（PYTHONPATH=assets/uvr6），解析成 `[{name,method,use}]`；10 秒缓存（key 含 runtime/home/models_dir）；失败/前置不满足 → 空列表（也缓存，ensure 成功后清）。
  - `uvr6_plan(settings, data_dir, runtime_dir)`：`separatorEngine != uvr6` → None；否则 `{cli, modelsDir, model, method, karaokeModel, karaokeMethod, dereverbModel, dereverbMethod, ensembleModels, ensembleAlgorithm}`（各名 trim 为空回退默认 Kim Vocal 2 / UVR-MDX-NET Karaoke / UVR-DeEcho-DeReverb；modelsDir = settings.paths.uvr6ModelsDir 否则 pathDefaults().uvr6ModelsDir）。
  - 单测 6 个：norm/合奏规则、requirements/installed、list-models 解析与 catalog 查找、uvr6_plan 默认与覆盖、缺环境时 ensure/probe/list 的失败路径。
- `plan.rs`：`BuildCtx` 加 `uvr6: Option<Value>`（构造时 `uvr6::uvr6_plan(&settings, data_dir, runtime_dir)`）；删除「uvr6 分离后端的 plan 配置本批未迁」报错；`build_config` 加 uvr6 分支——校验 cli 文件（非空且不存在 →「UVR_CLI.exe 不存在：…（留空则用插件内置 UVR6 推理代码）」）、modelsDir（非空且不存在 →「UVR6 模型目录不存在：…」）、model/karaokeModel/dereverbModel 为空报错；`separator = {engine:"uvr6", cli, modelsDir, model, method(默认 mdx), ensembleModels+ensembleAlgorithm（合奏 ≥2）}`；`karaoke = {…uvrBase, model: karaokeModel, method: karaokeMethod||"mdx", leadStem:"vocals", backStem:"instrumental"}`；`dereverb = {…uvrBase, model: dereverbModel, method: dereverbMethod||"vr", dryStem:"no reverb"}`；uvr6 时跳过 MSST 的 GPU python/home 存在性检查与 msst 文件检查；`separateInstrumental = !uvr6 && sep-deux`；顶层 `separator` uvr6 版本（同 TS 的 5 个键 + 合奏可选）。
- `studio.rs`：`Env` 加 `runtime_dir`；`studio_needs` 在 `uvr && env_ok` 时按 uvr6 检查：`list_uvr6_models` 为空且 `probe_uvr6_runtime` 假 → 一条 `{kind:"uvr6", id:"runtime", name:"UVR6 运行环境（natsort / onnx / torchvision 等小依赖）"}`；否则对 `uvr6_requirements(plan, use.karaoke, use.dereverb)` 中未装项 → `{kind:"uvr6", id?(catalog id), name:"UVR6 <label>「<uvr6Model||name>」", bytes?}`；`studio_body` 的 `uvrModels`：separatorEngine=uvr6 时 `list_uvr6_models(pathDefaults.uvr6ModelsDir)` 否则 []；删除 `direct_allowed`（不再排除 uvr6）。
- `setup_run.rs`：`run_prepare` 末尾（货架模型补齐之后）加 uvr6 块：`uvr6_plan` 存在 → `ensure_uvr6_runtime`（Err → `err = "UVR6 运行环境：<msg>"` 拼进 prepareError）→ `list_uvr6_models` → 对 `uvr6_requirements` 未装项：`find_uvr6_catalog_model` 无 → `UVR6 <label>「<name>」找不到下载源，请手动放进 UVR6 模型目录`；有 → `setup_svc::shelf_download(id)` 失败 → `UVR6 <label>「<name>」没下成：<e>`；TORCH/TORCH_AMD/AMD_FLAVOR/AMD_INDEX/AMD_MIRROR 改为 `pub(crate)` 供 uvr6 复用。
- `settings_svc.rs`：删除 `must_proxy_node` / `merged_body_for_node` 及对应测试；`POST /settings` 中 body 带 `separatorEngine` 且合并 normalize 后为 uvr6 → `uvr6::ensure_uvr6_runtime(data_dir)`，Err → 500 `{ok:false, error:"UVR6 推理环境没准备成：<末 240 字符>"}`（不写盘）。
- `shell_http.rs`：`POST prepare` 无条件直答（删 direct_allowed 判断）；`POST settings` 无条件直答（删 must_proxy_node 分支）；`studio_direct` 仅看 `STUDIO_NODE_DIRTY`（不再看 separatorEngine）。`POST settings` 仍保留 dirty 豁免（uvr6 安装可能耗时，但直答已不依赖 Node）。

### 4. 检查过但不需要迁的
- **旧 `/api/version`、`/api/version/install`**：是旧桌面壳（shell.mjs + Inno/update-verify/Authenticode 的旧更新线）的接口，Rust 壳的 Tauri 线走 `/api/dsh-xiaoman-cover/update`；打包后的 UI 里 `/api/version` 只做可选探测（`if (n.ok && content-type json && i.ok && typeof i.local === 'string')`，否则忽略），在 Rust 壳下现在拿不到 JSON 也不影响；随 shell.mjs 在 Batch 8 一起删除，不迁。
- **「web 上传音色」**：核对 index.ts 全部路由与前端调用——只有 `voice-import {path, name?}`（JSON 本地路径导入，Rust 早已直答），没有 multipart/文件上传路由；此项从待办移除。

## 二、release 实测（最终包 10g）
### 1. 假 home `F:/Xiaoman/tmp/b10g-fake-home`（测完已删）
- dataDir = `F:\Xiaoman\tmp\b10g-fake-home\dsh-xiaoman-cover`。
- **search**：`{}` / `{"q":"   "}` → 400 `{"error":"要搜什么？","ok":false}`；`{"q":"x","source":"youtube"}`（假 home 无 python）→ 502 `{"error":"YouTube 搜不到（网络或 yt-dlp 的问题）：YouTube 搜索失败：系统找不到指定的路径。 (os error 3)","ok":false}`；`{"q":"BV1dNU9zEEnX"}` 与 `{"q":"BV1dNU9zEEnX-p1"}` → Rust 与 Node 17891 都 200、hits 1 条、`bvid=BV1dNU9zEEnX, page=1, title="小满的歌 3.0：全新界面｜全自动学歌、精细调节，12G 显存也能整首翻唱…"`，**两边 JSON 完全相等**；`{"q":"张靓颖 玲珑"}` → Rust 200 hits 20 条（0.5s）首条 `BV1TP411C7KW`「張靚穎 - 玲瓏 (官方歌詞版) - 電視劇《醉…」guess「醉玲瓏」；Node 200 hits 20 条（0.4s）首条同；**bvid 列表完全相等**。
- **settings uvr6 切换（代理已去掉）**：`POST /settings {"separatorEngine":"uvr6"}`（假 home 无 uv/python）→ 500 `{"error":"UVR6 推理环境没准备成：学歌环境还没装好：先在设置页点「一键准备」","ok":false}`，`settings.json` 未写。
- **uvr6 设置下 GET studio/settings 直答**：手动把假 home `settings.json` 写成 `{"separatorEngine":"uvr6"}` 并重启壳（让 Node 启动时也读入 uvr6；第一次不重启时 Node 内存仍是旧 msst，属既有「Node 内存 settings 不同步」边界）→ Rust 与 Node 直连 **deep-equal: True**（两接口都是）：studio `separatorEngine=uvr6`、`uvrModels=[]`、`needs=[env 学歌环境（约5GB）, voice 默认音色小满（约1.0GB）]`；settings `missing="学歌还没准备好：还缺学歌环境（Python + PyTorch，约 5 GB）、默认音色小满（约 1.0 GB）。在「学歌设置」点「一键准备」就行"`（uvr6 时不列 msst/karaoke/dereverb 货架模型，同 TS 分支）。
- 回归 home 最终包：17890/17891 dataDir 一致；`verify_b5a --release` **14/14**；`verify_m1.ps1` **5/5**；退出 closed=1、端口 17890/17891/9881/6844/6845 全关、`close-pref=tray`；真实 home `settings.json` mtime `1797876204`、`jobs.json` mtime `1797793227` 未变。

### 2. 体积
- 安装包 **32,982,425 B = 32.98 MB（31.45 MiB）**（10de 32,958,331 B，+24,094 B）；exe **15,065,600 B**（+142,336 B）；安装目录 130,406,051 B；node.exe 100.1 MB 仍在；`rust-shell/src` 19,841 行。

## 三、未验 / 边界（如实）
1. **YouTube 搜索成功路径未真跑**：假 home 无 python 只验了 502 分支；`search_youtube` 的 yt-dlp 调用/解析/错误分类由单测（`parse_yt_dump`、`map_yt_error`、`youtube_error_body`）覆盖，真实 yt-dlp 搜索（需代理网络）未验。
2. **UVR6 的运行时安装 / prepare / 学歌成功路径未真网真跑**：假 home 没有 uv/python/UVR6 模型；实测覆盖 `ensure_uvr6_runtime` 缺环境报错、uvr6 设置下 studio/settings 与 Node 一致、uvr6 plan 生成未在 release 里走完整 prepare.py（单测覆盖 `uvr6_plan` 字段与 `normalize_uvr6_ensemble`；`build_config` 的 uvr6 分支只编译过、未与 Node 的 uvr6 recipe.json 做 deep-equal——回归 home 是 msst 配方）。`ensure_uvr6_runtime` 的 pip 安装命令、AMD/NVIDIA 分支按 TS 逐行移植，未在真实卡上跑过。UVR6 模型下载（`shelf_download`）在 prepare 里走已有货架逻辑，未真下。uvr6 的 `--models-dir`/`list-models` 解析在假 home 无 cli.py 时返回 []（未真跑 uvr6.cli）。
3. **学歌缺模型自动 prepare 只对「非 env 才补」的条件与 `prepare_blocking` 失败路径做了单测**；真实学歌任务缺模型 → 自动下载 → 再 check → 继续学歌的整链路未端到端跑（假 home 无环境会先缺 env → 不自动装，同 TS）。
4. **search 的 `guess_title`** 与 Rust `bili::guess_title` 共用（已单测），实测命中一致；`bili::info` 的 `parts[].durationSec` 字段对照 TS 使用，假 home 无 parts 多 P 视频的实测（BV1dNU9zEEnX 单 P）。
5. **旧 `/api/version*`** 不迁（旧桌面壳专用，随 shell.mjs 删除）；Rust 壳自身的 `/api/dsh-xiaoman-cover/update` 已是直答。
6. **仍留 Node 的**：Batch 8（3.3）阶段去掉 `node.exe`（100.1 MB）/`shell.mjs`/`update-verify.mjs`/`plugin/lib`（Node 插件宿主 17891）本身；在删宿主前，所有 Node 代理回退路径（STUDIO_NODE_DIRTY 之后的代理、uvr6 之外的 manual 模式等）都还在。9bc 的「Node 内存 settings 不同步」边界随 Node 宿主删除消失。

## 四、下一步（Batch 8 / 3.3）
- 去 `node.exe`、`shell.mjs`、`update-verify.mjs`、`plugin/lib`：改 `main.rs`/壳启动逻辑（不再起 Node 宿主、不再等 NODE_READY、`/api/alive` 只反映 Rust）、清理代理回退、改打包配置与安装目录、重测安装包体积 / exe 大小 / 冷启动 / 内存，更新 verify 脚本（不再依赖 Node 17891 对照）与文档。
