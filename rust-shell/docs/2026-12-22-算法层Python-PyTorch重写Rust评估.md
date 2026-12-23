# 算法层 Python/PyTorch 重写 Rust：难度与必要性评估（2026-12-22）

> 只评估，没改业务代码、没打安装包。实测数据和代码位置都写在下面，没验到的单独列在第七节。
> 长期路线：`docs/plans/2026-12-22-Rust化长期路线-计划.md`；Phase 3.2 已把「外壳 + 服务 + 编排」迁成 Rust（20,013 行，安装目录 32 MB，无 node.exe），本次评估的是它下面那一层——真正算音频的 Python/PyTorch 算法。

## 一句话结论

**不建议全量重写。算法层继续用 Python/PyTorch 是理性选择；Rust 的边界停在 Day 1 迁完的「外壳 + 服务 + 编排」正好。**
- 性能上没有账算：5 分 24 秒的《爱就爱》一次学歌 448 s 里，GPU 神经模型推理约 412 s（92%），纯 numpy 的信号处理只有约 37 s（8%）；把纯算法全换成 Rust、假设快一倍，也只省不到 20 秒，体感不变。
- 依赖上也省不了大钱：算法层不占安装包（安装包已是 6.2 MB 的 Rust 壳）；去掉 Python 能省首次准备的 6.4 GB 环境（其中 ROCm 运行时 4.1 GB + torch 1.0 GB），但权重（本机 msst 8.95 GB + svc/pretrain 1.84 GB + 多模型货架 14.2 GB + asr 3.7 GB）一个都省不掉。而在 Windows + AMD 上，「用 Rust 跑模型」目前没有现成的 ROCm 路：ORT 的 ROCm EP 只给 Linux、1.23 起已移除，Windows 只能走 DirectML；tch-rs/libtorch 的 Windows 官方包只有 CPU/CUDA。ONNX/DirectML 能不能跑得又快又等价，**没验过，只是可能**。
- 如果将来还是要试，顺序应该是：先纯 numpy 的修音引擎（低风险练手）→ F0 裁判的 ONNX 试点 → DDSP-SVC 的 ONNX → MSST 最后；**手写 Rust 重写神经网络前向（RoFormer / RectifiedFlow / vocoder）不做**——等价工作量数千行模型代码 + 算子库，听感风险最大，速度还未必更好。

## 一、算法层全景（现状，2026-12-22 晚实测）

- 运行环境：Windows + AMD RX 7900 XTX；引擎 venv 里是 `torch 2.10.0+rocm7.13.0`（`torch.cuda.is_available() == True`）；`onnxruntime 1.22.1` 只有 `AzureExecutionProvider / CPUExecutionProvider`（没有 DirectML/ROCm EP 的普通版）。
- 本机引擎目录占用：`engine/venv` 6.36 GB（42721 文件）、`engine/python` 0.08 GB、`msst/pretrain` 8.95 GB、`models` 14.22 GB、`svc/pretrain` 1.84 GB（另有 `svc/exp` 7.24 GB 是历史训练产物，不算必需）、`asr` 3.70 GB、`opentune` 0.20 GB。
- 学歌实际链路（真实 home 的 settings）：`separate=sep-kimmel-bleedless`（MSST，KIM Mel-RoFormer）→ `karaoke=karabecruily`（MSST，拆主唱/和声）→ `dereverb=derev-anvuew`（MSST）→ `pitch`（judge 三裁判 F0 + `pitch_engine.py` 纯 numpy）→ `convert`（DDSP-SVC 6.3，`svc/exp/voice-import/xiaoman-dsvc/config.yaml`）→ `denoise`/`deess`（ffmpeg 滤镜）→ `analyze`（librosa）→ `mix`（ffmpeg）→ `lyrics`（Qwen3-ASR GGUF CLI + forced aligner，缺歌词时才跑）。

| 块 | 正本位置 | 语言/依赖 | 体量（实测） | 关键模型 / 库 |
|---|---|---|---|---|
| 修音引擎 | `assets/sing/pitch_engine.py`、`auto_pitch.py`、`auto_tune.py`、`quality.py`、`crepe_refine.py` | numpy/math（librosa 仅读能量/定调回退），**不依赖 torch、无神经网络** | 1071+637+288+72+75 = 2143 行 | — |
| F0 提取（三裁判） | `svc/f0_server.py`（254 行）+ `svc/ddsp/vocoder.py` 的 `F0_Extractor` + `encoder/rmvpe` | torch（GPU）+ onnxruntime | 服务 254 行 + RMVPE/FCPE 封装 | RMVPE（368 MB torch）、FCPE（torchfcpe）、SwiftF0（ONNX 135 KB）、Pitchy-Sing（ONNX 19.6 MB）、PESTO（torch） |
| 分离 / 拆主唱 / 去混响 | `assets/msst/inference.py`（163）+ `utils/model_utils.py`（803）+ `models/bs_roformer/mel_band_roformer.py`（747）+ conformer（737） | PyTorch（ROCm） | 模型代码约 2.4k 行 Python | 3 个 Mel-Band RoFormer ckpt：KIM 913 MB、becruily 1719 MB、anvuew 913 MB |
| 换声 | `svc/reflow/vocoder.py`（219）、`reflow.py`、`lynxnet2.py`、`solver.py`、`ddsp/vocoder.py`（442）、`model_conformer_naive.py`、`core.py`、`nsf_hifigan/*`、`encoder/hubert/model.py`（293）、`ddsp63_server.py`（322） | PyTorch（ROCm） | 核心推理相关约 2.0k+ 行 Python | contentvec768l12tta2x 编码器（768 通道特征）；RectifiedFlow：LYNXNet2 10 层 / n_chans 2048 / aux 512×6（config），block 是 depthwise Conv1d(kernel 31) + SwiGLU MLP；euler 25 步；CombSubSuperFast + NSF-HiFiGAN；单模型 `model.pth` 1037 MB |
| 后处理 / 混音 | `stages/postfx.py`（119）、`stages/mix.py`（87）、`prepare.py` 的 `mix_song` / `_ff_filter` | 外部 `ffmpeg.exe` + soundfile/numpy | 薄适配 | afftdn / deesser / loudnorm / amix / alimiter |
| 歌词 / ASR | `assets/sing/lyrics.py`（767 行，LRC 抓取+解析+对齐打分+调 CLI） | Python 胶水 + 原生 exe | 777 行胶水 | `asr/audiocpp_cli.exe` + `qwen3-asr-1.7b-q8_0.gguf`（1.7B）、`qwen3-forced-aligner-0.6b-q8_0.gguf`；另有 whisper-cli 备选 |
| 训练 | `svc/train_reflow.py`、`reflow/solver.py`、`preprocess.py` / `preprocess_one.py`、`assets/sing/dataset.py` | PyTorch autograd + `optimizer/muon.py` | 训练逻辑另算 | `train_reflow.py` 走 `from reflow.solver import train`；Rust `training_svc.rs`/`dataset_svc.rs` 只负责起进程、播日志 |

## 二、时间账（实测，不是估）

数据来源：真实 home `jobs.json` 里《爱就爱》（`local-张靓颖-爱就爱-d8857df0`，Batch 28 重跑完成）的节点耗时；pitch 引擎部分为本次实测。

| 阶段 | 实测耗时 | 性质 |
|---|---|---|
| separate（KIM） | 73.681 s | GPU 前向 + 起进程加载 913 MB ckpt |
| karaoke（becruily） | 74.224 s | GPU 前向 + 加载 1719 MB ckpt |
| dereverb（anvuew） | 66.59 s | GPU 前向 + 加载 913 MB ckpt |
| pitch（judge F0 + 修音引擎） | 59.396 s | 其中**修音引擎本身 7.75 s**（本次实测：带 cProfile、含 librosa 导入 3.0 s），余约 51.6 s 为 F0 模型推理 + 进程启动 |
| convert（DDSP 6.3） | 145.058 s | 6 段 × 60 s，约 24 s/段，reflow 25 步 × 6 段 |
| denoise + deess | 0.757 + 0.259 s | ffmpeg 滤镜 |
| analyze | 2.578 s | librosa 信号分析 |
| mix | 25.644 s | ffmpeg（混音 + loudnorm 等） |
| lyrics | 0.001 s | 本首已缓存，没真跑 ASR |
| **合计（节点 sec 之和）** | **448.2 s ≈ 7 分 28 秒** | 另有 load 缓存命中 |

- 神经模型相关（separate + karaoke + dereverb + pitch 的 F0 约 51.6 + convert）≈ **412 s，占 92%**。
- 非神经部分（修音引擎 7.75 + analyze 2.58 + mix 25.6 + denoise/deess 1.0）≈ **37 s，占 8%**。
- 结论：**纯算法重写的上限就是这 37 秒**；换成 Rust 再快一倍也就省 18 秒左右（4%）。真正的大头是「PyTorch ROCm 在这张卡上跑模型前向」，语言换成 Rust 不会让算子在 7900 XTX 上更快——PyTorch ROCm 已经走的是 AMD 的 MIOpen/rocBLAS。

（本次修音引擎实测：《爱就爱》`work/raw.npy` 32489 帧，`pitch_engine.py auto --raw … --dry …` 默认参数，`out_report.json` 的 fixes：deepDip 7 / glitch 256，其余 0，与交接的 Batch 31 离线结果一致。cProfile 输出显示 `_energy_from_dry` 累计 4.07 s，其中 librosa 懒加载导入 3.01 s；`numpy.median` 被调 10.5 万次累计 2.74 s——这就是纯 numpy 引擎里最重的热点。临时脚本在 `F:/Xiaoman/tmp/rewrite-eval/`。）

## 三、逐块：难度 × 必要性

### 1. 修音引擎（pitch_engine + auto_pitch + auto_tune + quality + crepe_refine）
- **是什么**：F0 目标规划、音符切分、调性估计、十几种修复规则（glitch / fastRebound / quietLow / deepDip / 气泡音保护 / octaveDip 保留但默认关）、轮廓平滑、修音页 base-plan。纯 numpy/math，约 2.1k 行，无神经网络、无权重、无 GPU。
- **难点**：中低。计算本身都是数组运算（中位、插值、平滑、相关、音符切分与修复规则）；`auto_pitch`/`auto_tune` 零第三方依赖，librosa 只在 `pitch_engine._energy_from_dry` 读干声能量时懒加载（3.0 s）。Rust 需要 `ndarray` + 自己实现中位滤波/平滑等，不需要 FFT、不需要神经网络。最大的风险是**逐值等价**：数组边界、NaN/排序、`np.median` 在偶数长度的取值、舍入方式都要逐一对齐，否则同一段 `raw.npy` 出来的 `plan.npy` 会差几个音分。验收要拿 3–5 份真实 `raw.npy`（《爱就爱》《我的模样》《伴你月落星沉》+ 模拟升降调）做 golden 比对。
- **必要性**：低。**只占整首 1.7% 的时间**；砍不掉 numpy（其他阶段还在用）；它已经稳定工作（12-22 刚修过默认规则）。唯一价值是「纯 CPU、无模型、最好迁」，适合当试点或长期洁癖。
- **建议**：可选、排后。真要做预计 2–3 批（对照现有 Rust 节奏），收益「省 5–7 秒/首 + 去掉一处 numpy 依赖」，不改变首次准备体积。

### 2. F0 提取 + 三裁判（f0_server.py / _PitchTracker）
- **是什么**：judge 档对整首干声跑 RMVPE + FCPE，两路差 >300 音分才让 SwiftF0/Pitchy-Sing/PESTO 投票，选 FCPE 或 RMVPE；输出交回 numpy 网格对齐。**这是哥哥 12-22 听感拍板的默认**（《爱就爱》281 s 那个掉音高因此正常）。
- **难点**：中。SwiftF0 和 Pitchy-Sing 已经是 ONNX（本机 `onnxruntime` 可跑 CPU）；RMVPE/FCPE 是 torch 模型，社区已有 ONNX 版，Rust 有 `ort` crate（含 `ort::ep::directml`）以及社区 `pitch-core`（纯 DSP + ONNX 后端 SwiftF0/CREPE/RMVPE/FCPE/PESTO）；三裁判投票本身 ~150 行纯 numpy 逻辑，容易搬。真正的未知：本机 7900 XTX 上 DirectML 跑这些模型的**速度和数值一致性**（现在 onnxruntime 1.22.1 是 CPU 版；DirectML 需要另装 `onnxruntime-directml` 或 Rust 侧带 DirectML 的 ORT 动态库）。
- **必要性**：低到中。模型推理占 pitch 阶段 ~52 s / 59 s，就算 ORT DirectML 更快也只是十几秒级别；而且 judge 是听感敏感档，换后端引入的数值差异要重新 A/B。
- **建议**：不主动换默认。若做 ONNX 试点，这里是第一站（已有两个 ONNX 模型现成可用）。

### 3. 音源分离：MSST 的 KIM + becruily + anvuew 三个 Mel-Band RoFormer
- **是什么**：学歌里最贵的固定成本：三阶段 214.5 s（73.7 + 74.2 + 66.6）= 48%。每个阶段都是 `prepare.msst()` 起一次 `run_msst.py → inference.py`，import torch、加载 0.9–1.7 GB ckpt、跑整首歌、写 wav。
- **难点**：手写 Rust 前向 = **极高**。要复刻 Mel-Band RoFormer 的频带切分、RoPE/注意、STFT/iSTFT（复数）、分块 overlap-add、权重加载，模型代码本身 2.4k 行 Python，还要自研高效 GPU 算子。ONNX 导出 + `ort` DirectML = **中高**：动态长度与复数 STFT 导出容易踩算子坑；DirectML 对算子覆盖与性能没有保证（有实测报告 DirectML 对某些算子/大张量不友好）；导出后还要和 torch 输出逐帧比对 STFT 相位/幅度。
- **必要性**：低（除非目标就是「去掉 Python」）。性能上重写不会胜过同卡 ROCm PyTorch。**真正能省时间的是「模型常驻/预热」**（见下 P2），那是服务形态问题，不需要重写算法。
- **建议**：保留 Python。三阶段耗时里有多少是冷启动加载、多少是前向，**没测**（要测只需看 inference.py 日志时间戳）。

### 4. 换声：DDSP-SVC 6.3（contentvec → RectifiedFlow 25 步 → CombSubSuperFast / NSF-HiFiGAN）
- **是什么**：`convert` 145.1 s/首（占 32%），单模型 `model.pth` 1037.3 MB，config 是 `encoder: contentvec768l12tta2x`、`RectifiedFlow`、n_layers 10 / n_chans 2048 / n_aux_layers 6 / n_aux_chans 512、euler 25 步、nsf-hifigan vocoder、f0_min 65 / f0_max 1400、44100 Hz / block 512；LYNXNet2 的 block 是 `LayerNorm → depthwise Conv1d(k=31) → SwiGLU MLP`，不是注意力。
- **难点**：手写 Rust = **极高**。推理栈横跨 5 个模型组件（contentvec 编码器、F0/Volume 提取、控制网络 + CombSubSuperFast 谐波/噪声合成、LYNXNet2 速度场 25 步迭代、NSF-HiFiGAN），代码合计 ~2k+ 行且大量自定义算子（复数 iSTFT、cumsum/相位累加、weight_norm、layernorm 等）。ONNX 化 = **中高到高**：上游 `svc/export_onnx.py`（835 行）是现成参考（脚本自带一份旧版 `Unit2Wav` 类，导出 `encoder.onnx` + `velocity.onnx`，再迭代调用 velocity），但 ①脚本里的模型类跟 6.3 的 `reflow/vocoder.py` 结构是否是同一套**没验**；②vocoder / contentvec / F0 不在导出范围；③25 步循环在 Rust 侧可写，但每步一个 ONNX 会话调用，DirectML 的启动/拷贝开销未知；④**听感 A/B 风险最高**：reflow 25 步对数值极敏感，误差累积可能直接变哑/变电音。
- **必要性**：低到中。它是最大的耗时块，也是「彻底去 Python」绕不开的骨头；但单这一块可能就要数周（含导出、对齐、性能、A/B），且没有任何把握比现有 ROCm PyTorch 更好。
- **建议**：这一轮不做；若未来做 ONNX 试点，放最后。**训练路径根本不考虑 Rust 重写**（autograd + 优化器 + 显存，生态里没有、收益为 0）。

### 5. 训练（音色训练 / 数据集拆段）
- **是什么**：`train_reflow.py` → `reflow.solver.train`（PyTorch 训练循环、Muon_AdamW、fp16）；`preprocess.py` / `dataset.py` 做切片、重采样、F0 与特征预处理。
- **难度**：手写 Rust 训练框架 = 不现实（自动微分、优化器、混合精度、checkpoint 生态）。
- **必要性**：无。训练是用户低频操作，Rust `training_svc.rs` 已经只负责起进程和解析日志，够用。
- **建议**：**永久保留 Python**。

### 6. 歌词 / ASR
- **是什么**：`lyrics.py` 767 行——网络抓 LRC、解析、align、调 `asr/audiocpp_cli.exe`（Qwen3-ASR 1.7B GGUF）和 `qwen3-forced-aligner-0.6b` GGUF、清洗标题/制作信息。识别和对齐本身已经是原生可执行程序 + GGUF。
- **难度**：低。全是字符串/JSON/HTTP 胶水 + 起子进程；Rust 化 1 批左右。
- **必要性**：低。只在缺歌词时跑（本首缓存命中 0.001 s）；和性能无关。
- **建议**：以后顺手可迁，不急。

### 7. 后处理 / 混音（ffmpeg 滤镜 + 少量 numpy）
- **是什么**：denoise/deess/enhance/loudnorm 全是 `ffmpeg -af` 滤镜；混音是 ffmpeg filter_complex（loudnorm、volume、amix、alimiter、libmp3lame/flac）；`stages/mix.py` 有 numpy 的拼轨与 `keep_edit`。
- **难度**：低。Rust 侧 `std::process::Command` 调同一个 ffmpeg 即可；numpy 拼轨用 `hound`/`symphonia`/`rubato` 可替。
- **必要性**：低。唯一值得顺手做的是 mix 的 numpy 部分（如果换声后还保留 Python 就没必要）。

### 8. FastAPI 壳（ddsp63_server.py / f0_server.py / dsvc_server.py / ddsp_server.py）
- **是什么**：三四个 ~150–322 行的 FastAPI/uvicorn 服务，只做反序列化、调模型、返回 wav。
- **难度**：低（Rust axum/tiny_http 都能替）。**必要性：几乎没有**——只要 torch 模型还在 Python，就不能去掉 Python 运行时和 FastAPI 那几 MB；换成 Rust 只是多一份要维护的东西。
- **建议**：不动；除非哪天做成「Python 只负责加载模型的常驻计算进程 + Rust 管 HTTP」，但那属于 P2 的进程架构优化。

## 四、三条路线对比

| 路线 | 内容 | 预计量 | 风险/收益 | 建议 |
|---|---|---|---|---|
| **A. 保持现状（推荐）** | Rust 负责外壳/编排/路由；Python/PyTorch 负责算法；马上做回移 0.4.4 | 已完成 | 零额外风险；学歌 7.5 分钟不变 | **选它**。这一轮 Phase 3 已经拿到去 node.exe 的 100 MB 收益，算法层不再折腾 |
| **B. 渐进 ONNX / Rust（可选试点）** | 修音引擎 Rust 化 → F0 ONNX 试点 → DDSP ONNX → MSST ONNX；每步先证明数值等价 + 速度不差于现有 | 试点每项约 1–3 天（含对照）；全落地数周 | 听感/回归风险由低到高；能验证「Windows+AMD 的 DirectML 到底行不行」 | 若哥哥的长期目标是「彻底去 Python」，先做 2 个试点再决定；不投全量 |
| **C. 手写 Rust 全量推理栈** | 用 Rust 重写 RoFormer / RectifiedFlow / vocoder 全部前向 | 仅模型代码就 ~5k+ 行 Python 等价 + 算子/权重/FFT 库，数周到数月 | 极高风险、性能未必更好、长期跟不上上游模型 | **不做** |

### 如果注定要动，值不值得先做的一件事（不需要重写算法）
**P2 模型常驻/预热**：三个 MSST 阶段（214.5 s）和 convert（145.1 s）目前每个阶段都新起 python、重新 import torch、重新加载 ckpt。把 MSST 的 `inference.py` 跑成常驻 worker（加载一次模型，换 checkpoint 时才重载），能把每首的冷启动重复加载省掉。这个属于 Python 服务形态改动，改动小、无听感风险，比 Rust 重写神经模型划算得多。收益要等测出冷启动占比再定（本次没测）。

## 五、体积与依赖账（细节）

- **安装包**：Batch 31 的 Rust 实验版安装包 6,227,771 B，安装目录 32 MB（`xiaoman-rust-shell.exe` 15.1 MB + `bundle-runtime/` 16.9 MB），已无 node.exe。算法层 Python 从不进安装包，首次「准备学歌」才装 → **算法层重写不会让安装包变小**。
- **首次准备（本机实测目录大小）**：`engine/venv` 6.36 GB，其中 `_rocm_sdk_core` 2,135 MB、`_rocm_sdk_libraries_gfx110X_all` 1,975 MB、`torch` 1,015 MB、llvmlite 121 MB、scipy 102 MB、torchcrepe 91 MB、imageio_ffmpeg 88 MB、transformers 51 MB、torchfcpe 44 MB、onnxruntime 37 MB；加 `engine/python` 78 MB。Rust 化若彻底成功，能省的就是这 ~6.4 GB 环境下载与安装时间。
- **省不掉的**：权重仍要下——本机 msst/pretrain 8.95 GB（17 个文件，含 3 个现用模型共 3.5 GB）、models 14.22 GB（货架多模型）、svc/pretrain 1.84 GB、asr 3.70 GB；`svc/exp` 7.24 GB 是训练历史产物，与本次无关。权重格式（torch `state_dict` / ckpt）若 Rust 直接读还要走 `tch`（需要 libtorch 动态库，Windows 官方只有 CPU/CUDA 包）或自己解析 zip/pickle 再搬进 ndarray/onnx。
- **生态约束**：ONNX Runtime 官方文档写明 ROCm EP 只为 Ubuntu/Linux 提供 manylinux 轮子，且 **1.23 起移除**，建议迁 MIGraphX（也是 Linux）；Windows 上的 AMD GPU 加速 EP 是 **DirectML**（`ort` 2.0 提供 `ort::ep::directml`）。PyTorch 这边 AMD 提供了 Windows ROCm 轮子（`torch==2.10.0+rocm7.13.0`，`setup_run.rs` 里写死了此路线），这正是现在能跑的原因；Rust 里没有等价的「Windows ROCm」直接替代品（candle 的 rocm 特性、tch-rs 的 ROCm 都依赖 Linux/自编译 HIP 工具链）。

## 六、建议的下一步（等哥哥拍板）

1. **P0（现在）**：算法层不动。把精力放回 0.4.4 的修复回移（12-22 那批通用修复，0.4.3 正式版还在误改观众的歌）。
2. **P1（可选，纯算试点）**：把修音引擎 5 个文件（2143 行）搬 Rust，`cargo` 放 `rust-shell` 或独立 crate；验收 = 同一 `raw.npy` 的 `plan.npy` 逐值一致（容差 ≤0.01 音分）+ pitch 阶段实测对比（当前修音引擎 7.75 s）。预计省 5–7 s/首。
3. **P2（更值）**：先测三个 MSST 阶段的模型加载占比，再做常驻 worker 预热。
4. **P3（ONNX 可行性，1–2 天小实验）**：用现有 SwiftF0/Pitchy 的 `.onnx`（以及社区 RMVPE/FCPE ONNX 导出）在 DirectML 上跑《爱就爱》同一段，和 torch 版比数值（F0 差 >20 音分占比）与耗时；结论拿回来再决定要不要碰 DDSP-SVC / MSST。
5. **P4**：手写 Rust 神经前向 —— 不做。

## 七、本次做过的验证 / 没验到的

**做过：**
- 读交接、审计文档、3.1 评估、Batch 4 依赖分析，读 `pitch_engine.py` 等 23 个 Python 文件的 import/函数结构。
- 读真实 home 的 `svc/f0_server.py`、`svc/ddsp63_server.py`、`svc/export_onnx.py`、`reflow/vocoder.py`、`ddsp/vocoder.py`、`svc/exp/voice-import/xiaoman-dsvc/config.yaml`；读 `jobs.json` 的《爱就爱》分阶段耗时。
- 实测本机 torch 后端（2.10.0+rocm7.13.0，RX 7900 XTX）、onnxruntime 的 EP 列表、目录体积、msst/pretrain 文件大小。
- 实测修音引擎《爱就爱》auto：7.75 s（带 cProfile），报告 fixes 与交接一致。
- 上网核对 ORT ROCm EP（Linux-only、1.23 移除）、ORT DirectML EP、ort crate 的 DirectML API、社区 pitch-core。

**没验到（不编）：**
- 没有导出或运行任何 ONNX 模型，**DirectML 的速度、显存、算子兼容性全是未知**；也没测 `onnxruntime-directml` 在本机的表现。
- 三个 MSST 阶段与 convert 的耗时里，冷启动加载权重占多少没测。
- `export_onnx.py` 能否直接导出 DDSP-SVC 6.3 的 xiaoman-dsvc 权重没试（脚本自带旧版类，需要适配的可能性很大）。
- 没跑 `cargo test`/构建、没改任何 `.rs`/`.py`、没打安装包；只新增本评估文档和 `F:/Xiaoman/tmp/rewrite-eval/` 下的临时 profile 脚本/out_plan/out_report。

## 八、参考

- ONNX Runtime ROCm EP 文档（Linux manylinux；1.23 起移除）：https://onnxruntime.ai/docs/execution-providers/ROCm-ExecutionProvider.html
- ONNX Runtime DirectML EP 文档：https://onnxruntime.ai/docs/execution-providers/DirectML-ExecutionProvider.html
- `ort` crate DirectML API：https://docs.rs/ort/2.0.0-rc.15/ort/ep/directml/index.html
- 社区 Rust F0 库 `pitch-core`（纯 DSP + ONNX 后端）：https://github.com/gzivdo/pitch-core
- `burn-tch` / `tch-rs` 需要 libtorch（Windows 官方包 CPU/CUDA）：https://lib.rs/crates/burn-tch
