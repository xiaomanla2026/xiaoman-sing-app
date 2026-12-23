# Phase 3 · Batch 8d–8k 报告：setup 安装基础件、换声引擎安装、Setup 主控与 `POST /prepare` 接线（2026-12-22 05:3x）

一句话：setup 这一块从「Node 的 setup.ts / setup/*.ts」搬到了 Rust——下载校验/安装基础件（默认音色、OpenTune、分离模型、听词组件、换声桥、uv、换声引擎、底模同步、货架模型下载）+ 十五步 Setup 主控 + `POST /api/dsh-xiaoman-cover/prepare` 直答；`cargo test` **53 passed / 0 failed / 2 ignored**，编译 0 警告；已重打包安装，release 回归 **verify_b5a 14/14、verify_m1 5/5**，并在独立假 home 上把 `prepare` 真跑到 PyTorch 步骤（uv 0.9.9 真实下载解压、Python 3.11 真实安装成功；torch 因假 python 如期失败）。

## 一、代码改了什么

### 1. `src/setup_base.rs`（Batch 8d，405 行；本轮接入）
- `SETUP_STEPS` 15 步、`PRETRAIN_SIZES`/`pretrain_urls`/`pretrain_size_for`/`pretrain_size_ok`（±64 KiB）/`pretrain_state`、`initial_steps`/`step_begin`/`step_ok`/`step_failed`/`reset_steps`、`setup_python`、`ready_state`、`gpu_detail`。
- 纯 Rust SHA-256（`Sha256`/`sha256_hex`/`sha256_file`，流式读 4MB 块）与 `verify_file(path, size, Option<sha>)`：大小严格相等 + 可选十六进制摘要（大小写不敏感）。

### 2. `src/setup_svc.rs`（8c–8k）
已有并接线：`handle_pretrain_download`（后台 `install_pretrain_once`：curl 逐源 → ±64KiB → 学歌环境 torch 解 `.sf_dlc` → staged 校验 → rename；日志 `setup-pretrain.log`）。

新增基础件（全部 `pub`，供 Setup 主控/后续路由用）：
- `SetupOutcome { Done, Skipped, Failed }`、`run_command(cmd,args,envs,cwd)`（隐藏窗口；失败消息 `<exe> 失败（<code>）：<stderr|stdout 末 6 行，行间 " / ">`，同 `setup/runtime.ts run`）。
- `install_default_voice(home)` / `default_voice_ready(home)`：模搭国内→国际源，模型 1,037,295,771 B / 配置 1178 B 严格 SHA-256，硬链接（失败复制）到 `voices/xiaoman-dsvc/model.pth` + 写 `voice.json`；已就位 `「默认音色已经在（小满）」`。
- `install_opentune(home)`：仅 Windows；`opentune/OpenTune.exe` 校验过 → `已经装好了`；5 个文件逐个大小+SHA-256（EXE 39,339,520 B 等）。
- `install_sep(home, assets_msst, want_weights, picked_dir, user_dir)`：用户自有 MSST 目录短路；补 configs（不覆盖已有）；复制 `assets/msst` 代码；6 个文件（logic_roformer.pt / anvuew 去混响 / MelBandRoformer / becruily karaoke / 2 个 yaml）严格校验；成功/失败文案同 TS。
- `install_asr(home, opts_dir, asr_paths_configured)`：已配好听词三件套 → Done；否则 audio.cpp 运行包（87,148,788 B，SHA 94c6…，5 源）严格校验 → PowerShell Expand-Archive → 两个 gguf（2,473,017,600 B / 1,142,622,368 B，各 4 源）严格校验；失败 → Skipped「没装成：…（不影响学歌，会回落 whisper）」。
- `install_bridge(home, runtime_dir, start)`：把插件 `bridge/` 的 `ddsp63_server.py`、`f0_server.py` 覆盖进 `<home>/svc/`、`assets/pitch` 递归覆盖 `svc/pitch`；复制 `server.mjs` 等 5 文件到 `<home>/bridge/`（内容相同不重写，EBUSY 重试 8×80ms）；有变化先 `stop_bridge`；`start=false` 只放文件回「换声桥文件就位（学歌/修音重唱时才启动）」；`start=true` 调 `bridge::ensure_bridge`。
- `install_uv(root)`：`root/uv.exe` 存在 → 「已经有了」；否则 curl 清华 `simple/uv/` 索引，取最后一个含 `win_amd64` 的 `uv-<ver>-py3-none-*.whl`，下载（21,316,052 B）→ **复制为 `.zip` 再 PowerShell Expand-Archive**（`.whl` 会报「不是支持的存档文件格式」，本轮实测踩到并修）→ 递归找 `uv.exe` 复制到 `root/uv.exe` → 清理；返回「uv 0.9.9」。
- **`install_svc(home, runtime_dir)` / `install_svc_with(...)`（Batch 8k，本轮新写）**：对照 `setup/bridge.ts installSvcCtx`：
  - 先 `python -c "import fastapi, uvicorn, multipart, torchcrepe, torchfcpe, pyworld, parselmouth, soundfile, resampy, sklearn, transformers, yaml"`（cwd=`svc`）；若已存在 `svc/ddsp/vocoder.py` 且依赖齐全 → 旧安装短路：补 `preprocess_one.py`（缺才补）、覆盖 `ddsp63_server.py`/`f0_server.py` → `ensure_rmvpe`（失败 → Failed）→ Done「换声引擎源码已经在（…），模型要你自己训」。
  - 否则：下载 `DDSP_SRC_URLS`（3 源，gh-proxy→ghfast→github）到 `ddsp-svc-63.zip` → 解压 `_svc_unzip` → 找一级目录含 `ddsp/vocoder.py` → 复制到 `svc/`；校验 `ddsp/vocoder.py` 19,228 B / SHA d213…（失败删 zip 并 Err）；复制起引擎脚本；ContentVec `pytorch_model.bin` 378,342,945 B / SHA d8dd…（2 源 https，严格校验）+ 硬链接别名 `checkpoint_best_legacy_500.pt`；`ensure_rmvpe`（368,492,925 B / SHA 19dc…；先魔搭镜像，再官方 `rmvpe.zip`×3 解出 `model.pt`，复验）；NSF-HiFiGAN 解码器（zip 3 源解压出 `model.ckpt` → 重命名 `model`，56,663,267 B / SHA d6dd…复验）；复制 `ddsp_server.py`、`preprocess_one.py`；二探依赖（加 `yt_dlp, natsort`）缺则 `uv pip install --python <py> fastapi uvicorn python-multipart torchcrepe torchfcpe pyworld praat-parselmouth soundfile resampy scikit-learn transformers PyYAML yt-dlp natsort --index-url 清华`；最后 `PYTHONPATH=svc python -c "import ddsp.vocoder, reflow.vocoder"`；成功 Done「DDSP-SVC 6.3 引擎（…）：源码 + 官方预训练 + 我们的 ddsp_server.py；音色模型要你自己训」；任何 Err → Skipped「没装成：<末 220 字符>（不影响学歌，只是没换成你唱的音色）」。
- **`install_pretrain_sync(home, id)`（Batch 8k）**：供主控同步等待；未知 id → Skipped「不认识的底模：…」；缺 `svc/ddsp/vocoder.py` → Skipped「换声引擎没装，底模先跳过（学歌不受影响）」；已就位 → Done「<id> 已经在了」；缺学歌 python → Failed「底模要先装好学歌环境（PyTorch）再装；可以再点一次一键准备」；否则逐源 curl 到 `<home>/<id>.<pid>-<ts>.sf_dlc`（|大小−期望| ≤ 64 KiB）→ `torch.load(..., weights_only=False)` 取 `d["files"]["model_0.pt"]` → staged 校验 → 原子 rename → Done「底模就位（DDSP 6.3 2048×10，约 1 GB）：以后训练从它起，不从零训」；失败 Failed「底模没下成或校验失败：<末 240 字符>」。
- **`shelf_installed(runtime_dir, home, settings, id)` / `shelf_download(runtime_dir, home, settings, id)`（Batch 8k，`shelf.ts` 的精简同步版）**：读 `plugin/assets/catalog.json`；msst 模型权重认 `msst/pretrain/<name>`（yaml 跳过）或旧 `models/<id>/<name>`；uvr6 模型在 `models/uvr6/<uvrDir>/<name>`；其他在 `models/<id>/<name>`（大小 == 清单即算已装）；共享 msst+uvr6 先硬链接（失败复制）回收 pretrain/models/uvr6 两边；逐个文件 `{mirror}` 替换、只取 http(s) 源、curl 到 `<target>.part` → 大小（及非空 sha256）校验 → rename；失败换源；错误文案含 host。

### 3. `src/setup_run.rs`（新增，Batch 8k）
- 全局 `RunState { steps, error }` + `BUSY: AtomicBool`；`running()`、`steps()`、`prepare_error()`。
- `start_prepare(runtime_dir, data_dir)`：已在跑直接返回 true；重置 `steps = setup_base::initial_steps()`、error=null；后台线程 `catch_unwind(run_prepare)`，结束写 `setup-prepare.log`、error、`BUSY=false`。
- `run_prepare`：`studio::prepare_plan` → 配方兼容（`recipe_compat`）不合直接 prepareError 并返回（同 TS 不安装）→ `run_install` 15 步 → 汇总所有 failed 步骤为 prepareError（`名字：detail；…`，同 TS `bad.map(...).join('；')`）→ **无论安装是否失败**都按 `plan.model_ids`（`needs()` 里 kind=model 且有 id、排除 whisper-large-v3）逐个 `shelf_download` 补齐，失败追加「模型「id」没下成：…」。
- `run_install(engine_root, runtime_dir, home, opts)` 十五步（顺序/文案同 `setup.ts Setup.install`，失败即中止后续保持 pending）：
  1. `gpu`：重新 `studio::detect_gpu()`（每次重装，不读缓存）→ `gpu_detail` 文案。
  2. `uv`：`install_svc::install_uv(engine_root)`。
  3. `python`：`uv python install 3.11`（env：`UV_PYTHON_INSTALL_MIRROR`、`UV_PYTHON_INSTALL_DIR=<engine>/python`、`UV_CACHE_DIR=<engine>/uv-cache`、`UV_LINK_MODE=copy`、`UV_HTTP_TIMEOUT=120`、`PYTHONUTF8=1`），失败重试一次 → Done「Python 3.11」。
  4. `venv`：python 存在 → 「已经有了」；否则 `uv venv <engine>/venv --python 3.11`。
  5. `torch`：先 `python -c "import torch; print(torch.__version__)"`；AMD → 已有 `2.10.0…+rocm` 短路「PyTorch <版本>（AMD ROCm，已经有了）」，否则 `uv pip install --python <py> torch==2.10.0+rocm7.13.0 torchaudio==2.10.0+rocm7.13.0 [--reinstall-package torch --reinstall-package torchaudio] --extra-index-url 清华 --index-strategy unsafe-best-match`，先 `AMD_MIRROR/<gfx通道>/`（9070/9060/9050→gfx120X-all；7\d{3}→gfx110X-all；6\d{3}→gfx103X-all；否则 gfx110X-all）→ 「…（AMD ROCm，国内镜像）」，失败换 `AMD_INDEX` →「…（AMD ROCm，官方源）」；NVIDIA → flavor = 驱动主版本 ≥570 ? cu128 : cu126，CPU → cpu；已是 `2.11.0+<flavor>` 短路「PyTorch <版本>（已经有了）」；否则 `--index-url https://download.pytorch.org/whl/<flavor>`，失败再 `--index-url 清华 --find-links https://mirrors.aliyun.com/pytorch-wheels/<flavor>/` → 「PyTorch 2.11.0（<flavor>）」。
  6. `deps`：`python -c DEPS_CHECK`（librosa, soundfile, torchcrepe, faiss, faster_whisper, resampy, numpy, scipy, transformers, pedalboard, loralib）失败才 `uv pip install -r <plugin>/engine/requirements.txt --index-url 清华`；然后 `import imageio_ffmpeg; print(get_ffmpeg_exe())` 末行 → 复制到 `<engine>/bin/ffmpeg.exe`；本次装过才 `uv cache clean`。
  7. `code`：删 `<engine>/code`，递归复制 `<plugin>/engine` 过去。
  8. `sep`：`install_sep(home, <plugin>/assets/msst, opts.sep, opts.dir, opts.msst_home)`。
  9. `asr`：`!opts.asr` → skipped「当前配方不用听词组件」；否则 `install_asr(home, opts.dir, opts.asr_configured)`。
  10. `svc`：`install_svc(home, runtime_dir)`。
  11. `bridge`：`install_bridge(home, runtime_dir, false)`（只放脚本）。
  12. `pretrain`：`!opts.pretrain` → skipped「当前配方不装底模（训练时在训练页自己选、自己下）」；否则 `install_pretrain_sync(home, "ddsp6.3_6x512_10x2048")`。
  13. `opentune`：`!opts.opentune` → skipped「当前配方不装修音软件」；非 Windows → skipped「OpenTune 只提供 Windows 版本，这台机器跳过」；否则 `install_opentune`（Err → failed）。
  14. `voice`：`!opts.default_voice` → skipped「当前配方不装默认音色」；否则 `install_default_voice`（Err → skipped「默认音色没下下来（…），可以之后在「她的声音」里自己导入」）。
  15. `check`：`python -c CHECK` 末行 JSON → 写 `<engine>/ready.json`（`{…info, "at": ms}`，两空格缩进）→ cuda ?「能用显卡：<device>」:「只能用 CPU（会很慢）」。

### 4. `src/studio.rs`
- `setup_ready` 改调 `setup_base::ready_state(<dataDir>/engine)`；`pretrain_state` 改调 `setup_base::pretrain_state`；`setup_steps()` 改调 `setup_run::steps()`；`detect_gpu` 改 `pub(crate)`。
- 新增 `PreparePlan` + `prepare_plan(runtime_dir, data_dir)`：读 catalog/settings/recipe（`resolve_recipe`）→ `compat = recipe_compat`；`sep = asr = (use.separate == "logic-roformer")`；`pretrain = opentune = (recipe.id == "recommended")`；`default_voice = true`；`dir = settings.paths.installDir` 非空；`msst_home = settings.paths.msstHome`；`asr_configured` 按 TS `asrPaths`：`paths.asrCli/asrModel/asrAligner` 非空用填的，否则 `dataDir/asr/<默认文件名>`，三个文件都在；`model_ids` = `studio_needs` 里 kind=="model" 且有 id 排除 `whisper-large-v3`。
- `studio_body`：`"preparing": setup_run::running()`、`"prepareError": setup_run::prepare_error()`、`"env".steps = setup_run::steps()`；`env.ready` 由 `setup_base::ready_state` 算。

### 5. `src/shell_http.rs`
- `POST /api/dsh-xiaoman-cover/prepare` 直答：`studio::direct_allowed(runtime_dir, dataDir)`（settings.separatorEngine != "uvr6"）→ `setup_run::start_prepare` → `200 {"ok":true,"started":true}`；否则落入代理 Node（uvr6 仍走 Node 的 prepare）。
- `STUDIO_NODE_DIRTY` 豁免列表补 `prepare`（Rust 自己维护 preparing/steps，不再因此回退 Node 读状态）。
- `GET /pretrain` 经 `studio::pretrain_state` → `setup_base::pretrain_state`（输出不变，verify 中仍 484 B）。

### 6. 数据修复：`catalog.json`（插件源 + `rust-shell/bundle-runtime/plugin/assets/` 两处）
- `derev-anvuew` 的 `dereverb_mel_band_roformer_anvuew.yaml`（1846 B）原 `sha256` 写的是 `efcff195…`，实际从 hf-mirror/huggingface 下到的同一文件是 `66963a9d60756076506a230b4e503c553a3beb7b4e9a10e6bcc73dee9dbd4866`；已改正两处 catalog（并扫描了 catalog 内全部 6 个「小文件且带 sha256」的条目，其余 5 个一致）。

## 二、单测
`cargo test`：**53 passed / 0 failed / 2 ignored**，编译 0 警告。本轮新增 8 个：
- `setup_svc`: `install_svc_existing_short_circuit_refreshes_scripts_and_checks_rmvpe`（旧安装短路：覆盖 ddsp63_server/f0、保留已有 preprocess_one、不复制 ddsp_server.py、rmvpe 回调被调；ensureRmvpe Err → Failed；缺 preprocess_one 会被补）、`install_pretrain_sync_offline_shortcuts`（未知 id Skipped、缺 svc Skipped、已就位 sparse 文件 Done、缺 python Failed）、`shelf_installed_and_download_offline_behavior`（msst→msst/pretrain、models/<id>、uvr6/<uvrDir> 三种布局的大小判定；已装 Ok；镜像空且只有 `{mirror}` 源时 Err「没有能用的下载地址」不触网；未知 id 报「货架上没有 …」）。
- `setup_run`: `amd_channel_matches_ts`（9070/9060→gfx120X-all、7900/7800→gfx110X-all、6800→gfx103X-all、未知/核显回退 gfx110X-all）、`steps_initially_pending_and_error_null`、`uv_env_and_check_script_constants`、`skip_marks_steps_and_failure_aborts_later_steps`（run_step Err → failed 且后续 pending；Ok(skipped) 与 mark_skip 落 detail/sec）、`prepare_plan_recommended_and_fast`（fast → 仅默认音色、model_ids=[sep-deux]；recommended → sep/asr/pretrain/opentune、installDir、model_ids 不含 whisper 含 kara-becruily；放好听词三件套后 asr_configured=true）。

## 三、release 实测
### 1. 假 home（`XIAOMAN_HOME=F:/Xiaoman/tmp/b8k-fake-home`，全新目录；测完已删）
**第一次**（旧 `install_uv`）暴露 2 个真问题：① `Expand-Archive` 不认 `.whl` 扩展名 → uv 步骤 failed「解压 uv wheel 失败」；② `prepare` 仍继续补模型：`shelf_download` 真实把 becruily karaoke 1,719,139,254 B 与 anvuew 913,107,578 B（约 2.5 GB，~30 MB/s）下到假 home 的 `msst/pretrain` 并硬链接到 `models/uvr6/MDX_Net_Models/`，随后在 anvuew 的 1846 B yaml 上撞到 catalog sha 错 → 报「下载大小不对（1846 / 1846）」（实际 sha 不符）。

**修复重打包后第二次**（同一个假 home；预置 `engine/venv/Scripts/python.exe` 为 0 字节文件，让流程停在 torch）：
- `POST /api/dsh-xiaoman-cover/prepare {}` → `200 {"ok":true,"started":true}`
- `GET /api/dsh-xiaoman-cover/studio`：`preparing=true` → 约 10.2 s 后 `false`
- `gpu` done 3s：`AMD Radeon RX 7900 XTX（AMD）：会装 AMD 官方 ROCm 版 torch（2.10+rocm7.13），分离/修音/训练都走显卡`
- `uv` done 3s：`uv 0.9.9`（uv.exe 实际落地 60,101,632 B；wheel 21,316,052 B）
- `python` done 4s：`Python 3.11`（`engine/python/cpython-3.11.14-windows-x86_64-none` 真实装出）
- `venv` done 0s：`已经有了`（0 字节假 python 触发存在短路）
- `torch` failed 0s：`uv.exe 失败（2）：error: Failed to inspect Python interpreter from provided path at …\engine\venv\Scripts\python.exe / Caused by: … %1 不是有效的 Win32 应用程序。 (os error 193)`
- `prepareError` 最终 = `安装 PyTorch（约 3 GB）：uv.exe 失败（2）：error: Failed to inspect Python interpreter…`；`deps/code/sep/asr/svc/bridge/pretrain/opentune/voice/check` 全部保持 `pending`
- 已装的 kara-becruily、derev-anvuew（上一轮下载的）被 `shelf_installed` 识为已装并跳过，无重复下载。

### 2. 回归 home（`F:/Xiaoman/xiaoman-regression-home`）最终安装包
- 17890 与 17891 的 `/status` `dataDir` 都是 `F:\Xiaoman\xiaoman-regression-home\dsh-xiaoman-cover`。
- `verify_b5a.py --release`：**14 passed, 0 failed**（studio JSON deep-equal rust/node 59244 B；settings 2084 B；pretrain 484 B；asset catalog 135951 B 两边一致）。
- `verify_m1.ps1`：**5/5 PASS**（首页可交互 → 歌库全部 36 首 → 学歌页 → 学歌进度 → 返回首页）。
- 关闭：写 `close-pref=exit` → `close_xiaoman.ps1`（closed=1）→ 写回 `tray`；端口 17890/17891/9881/6844/6845 无监听；无 fake-home/regression-home 壳或 Node 残留。
- 真实 home 只读：`settings.json` mtime `1797876204`、`jobs.json` mtime `1797793227` 前后一致。

### 3. 体积
- 安装包 `target/release/bundle/nsis/小满的歌 RustShell 实验_0.1.0_x64-setup.exe` = **32,823,163 B = 32.82 MB（31.30 MiB）**（比 8bc 的 32,751,600 B 只 +71,563 B）。
- exe `14,411,264 B`（8bc 为 14,072,320 B，+338,944 B）。
- 安装目录 129,751,678 B；node.exe 100.1 MB 仍在。

## 四、未验 / 边界（如实）
1. **没有在回归/真实 home 跑过 `POST /prepare`**：回归 home 的 `engine`/`svc`/`msst` 等是指向真实 home 的 Junction，跑 prepare 会写真实 home；只在独立假 home 实测（并清理了那个 2.5 GB+ 的假 home）。因此 `torch` 安装、`deps`、`code`、`sep`、`asr`、`svc`、`bridge`、`pretrain`、`opentune`、`voice`、`check` 各步在本轮主控路径下没有完整真机跑通——它们的主体函数已有之前 8d–8j 的基础件单测或离线短路验证；`gpu/uv/python/venv`（及 torch 失败分支）是实跑过的。
2. **`install_svc` 的「全新下载」分支没有真实下载验证**（DDSP 源码 zip、ContentVec ~378 MB、RMVPE ~368 MB、NSF zip、缺依赖 `uv pip install`、import 自检）：本轮只有旧安装短路路径的单测（假 rmvep 回调）+ 代码对照；真实网络分支的 URL、校验常量、错误文案照 `setup/bridge.ts` 逐行搬，未实际触发。RMVPE 官方 zip 兜底路径同样未实测。
3. **`shelf_download` 是精简同步版**：没有分片多连接/断点续传/进度回调/busy/errors 内存态（Node 端 Shelf 的内存状态未接 Rust，GET studio 在 dirty 回退 Node 时仍读 Node 的状态）；不支持 `place` 字段（catalog 无模型使用）；uvr6 模型补货仍在 `separatorEngine=uvr6` 时整体交给 Node 的 prepare。大权重下载路径（两个 ckpt）在「第一次」里真实跑过，但当时因 catalog sha 错在 yaml 上收了 Err；修复后没有重新从零下载一次整套 2.5 GB（已装被跳过）。
4. **`prepare` 期间若其它仍代理到 Node 的写请求被发出**（model/import/recipe/settings/voice-* 上传等）会置 `STUDIO_NODE_DIRTY`，之后 GET studio/settings 回退 Node，页面会看到 Node 内存里的旧 setup.steps/preparing；等这些写路由都迁完、或去 Node 后消失。目前 `POST prepare` 本身已豁免 dirty，Rust 的 steps 在 GET studio 持续可见（uvr6 配方除外，仍代理 Node）。
5. 少量文案差异：`install_sep` 下载失败时 `download_verified` 不带文件 label（TS 带「文件名 下载/校验失败：…」）；`install_opentune` 出错前缀略不同；`install_svc` 旧安装短路若 `ensureRmvpe` 失败按 TS 走 Failed（不包 Skipped）。`install_uv` 仅 Windows。`studio` 的 `env.gpu` 仍走 `studio::ensure_gpu()` 的进程内缓存，`run_install` 的 gpu 步骤单独实时探测（重装后 env.gpu 不会刷新，同进程内）。
6. 仍留 Node：缺模型自动 prepare（Rust Learner 未做）；`model`/`import` 货架路由、`recipe` POST、`settings` POST、web 上传音色、`/api/version*`、UVR6 的 list-models/runtime 探测；`DEFAULT_SVC_CONFIG` 模板、bridge 文件刷新历史逻辑等未变；Batch 8 去 `node.exe`/`shell.mjs`/`lib` 未动。
7. 另：第一次假 home 的「意外下载」说明 `shelf_download` 确实会按需求下载大模型（当时约 30 MB/s > 5 MB/s，所以没停）；它不是真实 home 的写入，测试目录已整体删除。

## 五、下一步建议
- 迁 `model` / `import` 货架写路由（把 `shelf_download` 的进度/状态/错误与 Node `Shelf` 对齐，或直接把 `GET studio` 的 `models[].downloading/error` 改为 Rust 维护），再迁 `recipe` POST / `settings` POST。
- 在「差不多完工」后做一次独立测试 home 的完整 `一键准备`（或至少 svc 下载分支、pretrain-download 1GB 解包、torch/deps 真装）验证——不在真实 home 上跑。
- 全部路由迁完后进 Batch 8（3.3）去 `node.exe`/`shell.mjs`/`update-verify.mjs`/`plugin/lib`，再测安装包/冷启动/内存。
