# Batch 28 报告：默认链路改为 MSST + KIM 分离 + 三裁判 F0（judge）重跑《爱就爱》（2026-12-22 14:56–15:06）

哥哥纠正 & 指示：原来默认链路是 **MSST 引擎、分离是 KIM**；听了 FCPE 版——**281 秒那个地方对了**，但前面又出现了 RMVPE 没出现的问题；用**三裁判版**音高提取器试试。

## 改了什么
- 默认分离改回 KIM：`settings.recipe.custom.separate = "sep-kimmel-bleedless"`（msst 引擎；catalog 条目「Mel-RoFormer 人声分离（kimmel bleedless）」msst `{config: config_kimmel_unwa_ft.yaml, checkpoint: kimmel_unwa_ft2_bleedless.ckpt}`）。本地 `msst/pretrain/config_kimmel_unwa_ft.yaml` 复制到 `msst/configs/config_kimmel_unwa_ft.yaml`（catalog 期望路径；原 configs 只有 logic）。本歌 `recipe.json separator` 同步改写为 kimmel（checkpoint `...msst\pretrain\kimmel_unwa_ft2_bleedless.ckpt`、config `...msst\configs\config_kimmel_unwa_ft.yaml`、type mel_band_roformer）。
- 音高提取器改三裁判：`settings.pitchEngine = "judge"`（catalog `judge`：三裁判 F0（SwiftF0+Pitchy-Sing+PESTO，实验））。
- 备份：`F:/Xiaoman/tmp/rust-install/fcpe-kim-test-backup/`（settings-before-judge.json、recipe.json 等）。
- 三裁判实现（`svc/f0_server.py` 149–185 行）：RMVPE 与 FCPE 都跑；`diff = |log2(r/c)|*1200`；**只有 diff > 300 音分的帧才投票**：SwiftF0 必投，Pitchy-Sing（`models/pitchy-sing/pitchy.onnx` 存在）、PESTO 可选也投 → `votes*2 > n_voters` 选 FCPE 否则用 RMVPE；其余帧直接用 RMVPE。本地 swift_f0 / pesto（engine venv）+ pitchy.onnx 均就绪。

## 重跑结果（`POST /rerun {id:'local-张靓颖-爱就爱-d8857df0', step:'separate'}`，14:56:58 separate → 15:04:29 完成）
- 15:04:29 done（separate 78s → karaoke 72s → dereverb 66s → **pitch 60s**（三裁判比 RMVPE 多约 20s）→ convert 144s → analyze → mix）。
- 新 raw（judge）：与 logic+rmvpe raw 比（32489 帧 both voiced）：|d|>50c 5156 帧、>100c 3648、**>300c 2319 帧**、>600c 1157 帧、中位 2.8 音分（说明三裁判确实改了一批帧，不是 fallback rmvpe；>300c 的 149 段，前段如 5.50–8.16、8.94–9.49、12.08–22.34、24.5…等）。
- 281 段（三裁判 raw）：281.19 **56.71**、281.21 57.45、281.23 57.62、281.25 57.62、281.27 57.22、281.29 56.99、281.31 57.33、281.33 59.06、281.35 61.54、281.37 64.65、281.39 67.52、281.41 68.51 → 三裁判这里**仍跟 RMVPE 的 57**（因为 RMVPE 与 FCPE 在这段都≈57，差 <300 音分 → 不触发投票 → 用 RMVPE）；之后 deepDip 填平。
- 报告（15:01:31）：autoKeyShift 0、mode none、comfort `{skipped comfortable, fromMeanPct 9.8, outHighPct 5.28, outLowPct 3.34}`；fixes `{deepDip: 7, glitch: 256, octaveDip: 0, quietLow: 0, extremeGlide: 0, fastRebound: 0}`；deepDip secs [158.94, 176.92, 179.14, 275.69, **281.18**, **281.94**, 299.89]。
- plan 281 段（edit/plan.npy 15:04:16 == work/pitch.npy）：65.27→65.64→**65.87**(281.19)→66.10→66.46→66.87→67.29→67.66→67.81→67.59→66.58→66.42→67.55→68.31→68.44 —— 平滑上升（起点比 rmvpe 版略高、更贴前值 65.1）。
- 成品：work/lead.wav 14:59:25、dry.wav 15:00:32、cover.wav 15:03:58（换声 28,655,670 B）、inst.wav 15:04:00；**mix.flac 29,269,202 B（15:04:26）**；song keyShift 0、36 行歌词、voiceEngine dsvc。
- 当前生效设置（保留，未还原）：`separatorEngine msst` + `recipe.custom.separate sep-kimmel-bleedless`（KIM）+ `pitchEngine judge`（三裁判）。实例（我起的）还在运行（17890 pid 2144 / 桥 9902 pid 7760），哥哥重开或刷新软件点《爱就爱》听这版。
- 备注：三裁判版 281 处「是否听感好」由哥哥听（数据：三裁判 raw 在这里仍 57，靠 deepDip 填平 → plan 65.9→67.8 平滑）；FCPE 版（14:35:24，mix 28,863,742 B）与三裁判版（15:04:26，mix 29,269,202 B）差别在：分离（FCPE 版是 logic，这次 KIM）与全曲 2319 帧（差 >300c）的取舍。之前 Batch 27 恢复默认（rmvpe+logic）那版（14:51:34，28,852,424 B）已被本次覆盖。

## 哥哥反馈（15:11）+ 确认
- 听感：**前面“RMVPE 正常、FCPE 出问题”的地方正常了**；4:41「我的」没有 FCPE 那么完美，但**不突兀了、可以接受**。→ KIM 分离 + 三裁判（judge）这组作为当前默认保留（settings：separatorEngine msst、recipe.custom.separate sep-kimmel-bleedless、pitchEngine judge）。
- 问「这次是 KIM 分离的吗？也是没有分出来伴唱？」
  - 是 KIM：本歌 recipe.separator = `...msst\pretrain\kimmel_unwa_ft2_bleedless.ckpt` + `...msst\configs\config_kimmel_unwa_ft.yaml`（type mel_band_roformer）；本次 separate 14:57:05–14:58:16（78 s，比 Logic 113 s 快）重写 work/vocals.wav 等。
  - 伴唱还是没分出来（与 Logic 分离时几乎一样）：work/back.wav 段 RMS（20–40 / 100–140 / 240–280 s）= **−41.7 / −33.2 / −24.9 dBFS**，lead = −21.9 / −19.2 / −16.2 dBFS，vocals（KIM 出的人声）= −21.6 / −18.9 / −15.6 dBFS；240–280 s `corr(back, vocals−lead) = 0.9966`、两者 rms 都是 −26.7 dB。→ 拆主唱这一步（`kara-*` 的 msst becruily karaoke，输入 = KIM 的 vocals 整轨人声）把这首歌绝大部分人声（主唱+和声）都分进 Vocals（lead），Instrumental（back）只剩很少残差。**伴唱跟前面的分离模型（KIM/Logic）无关，是拆主唱模型的问题**；要分伴唱得换「拆主唱」的 kara 模型（货架：kara-kim-mel、kara-frazer、kara-anvuew、kara-aufr33-viperx、kar_gabox 等），按之前说的不好找就不折腾、不特调。
  - 另外 Batch 23 的修复保留：msst karaoke 对 2-stem 模型不再传 `--extract_instrumental`（不再用相减残差覆盖模型自己的 Instrumental），这次 back 是模型自己的输出。
