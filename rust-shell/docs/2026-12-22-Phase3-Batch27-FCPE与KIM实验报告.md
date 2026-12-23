# Batch 27 实验报告：换 FCPE 音高提取器 + 换 KIM 分离模型试《爱就爱》281.18–281.36 s——都不变；结论不是分离/提取器问题，已恢复默认（2026-12-22 14:30–14:53）

哥哥：还是没修好这个音；可以换默认的 KIM 模型分离试试；也试试 FCPE 提取器；再不行就不试，不能为一首歌特调引擎。

## 试了什么、结果
### A) FCPE 音高提取器（settings.pitchEngine = fcpe）
- 改前备份：`F:/Xiaoman/tmp/rust-install/fcpe-kim-test-backup/`（settings.json、recipe.json、raw.npy、plan.npy、mix.flac）。
- settings.pitchEngine rmvpe→fcpe，重启实例（14:30…，fcpe 由桥 f0_server 读取 DSVC_PITCH），`POST /rerun {id:'local-张靓颖-爱就爱-d8857df0', step:'pitch'}` → 14:31:56 pitch（raw 14:32:24 新提取）→ 14:32:31 convert → 14:34:57 analyze → 14:35:02 mix → **14:35:27 完成**；mix.flac 28,863,742 B（14:35:24）。
- 新 raw（FCPE）在 281 段：midi 281.19 **59.51**、281.21 **57.50**、281.23 57.69、281.25 57.61、281.27 57.25、281.29 **57.00**、281.31 57.40、281.33 59.25、281.35 61.68、281.39 67.63、281.41 68.59 —— 与 RMVPE raw（281.19 57.05…281.29 56.90…281.41 68.54）**同样掉到 ~57**（不是 RMVPE 提取错）。
- 全曲 FCPE vs RMVPE（32489 帧 both voiced）：|差|>100音分 4283 帧、>300音分（八度级）**2450 帧**、中位 |差| 7 音分 —— 两者差异不小（FCPE 不一定更好）。
- 新引擎（deepDip）在 FCPE raw 上：fixes `{deepDip: 6, glitch: 190, octaveDip: 0, extremeGlide: 0, fastRebound: 0}`；deepDip 281 处 a=28119–28136（281.19）、281.93–282.12；plan 281 段 65.0→67.5 平滑、68.0；comfort hoarse 10.12 / outHigh 5.7 / outLow 2.72 → comfortable、autoKeyShift 0。

### B) KIM 分离模型（+ FCPE）
- 本地可用 Kim：`msst/pretrain/kimmel_unwa_ft2_bleedless.ckpt`（913,101,368 B）+ `msst/pretrain/config_kimmel_unwa_ft.yaml`（Mel-RoFormer Kim 去串音版；货架 sep-kim-ft2-bleedless 的 catalog 文件名不同 `mel_band_roformer_kim_ft2_bleedless_unwa.ckpt`/`config_melband_roformer_kim_ft_unwa.yaml`，未下载；UVR6 的 Kim Vocal 2（Kim_Vocal_2.onnx 64MB）本地也没有 → 用本地这个 Kim msst 模型试）。
- 只改这首歌 recipe.json 的 separator → `{checkpoint: ...msst\pretrain\kimmel_unwa_ft2_bleedless.ckpt, config: ...msst\pretrain\config_kimmel_unwa_ft.yaml, type: mel_band_roformer}`（原 recipe 备份 `recipe-logic-backup.json`）；`POST /rerun {step:'separate'}` → 14:35:47 separate（KIM）→ 14:37:05 karaoke → 14:38:17 dereverb → 14:39:23 pitch（raw 14:39:50）→ 14:40:00 convert → 14:42:24 mix → **14:42:54 done**；mix.flac 29,273,570 B（14:42:48）。
- KIM raw（FCPE 提取）：voiced 32489/32489；281 段 midi 281.19 **59.33**、281.21 **57.43**、281.23 57.63、281.25 57.60、281.27 57.23、281.29 **57.03**、281.31 57.45、281.33 59.11、281.35 61.73、281.39 67.48、281.41 68.51 —— **分音后同样掉到 ~57**（与 logic 分离 raw 该段一致；KIM raw vs logic(rmvpe) raw 全曲 |差|>300c 2690 帧主要是 FCPE/RMVPE 差别）。
- KIM+FCPE 版报告：fixes `{deepDip: 12, glitch: 216, octaveDip: 0, extremeGlide: 0, fastRebound: 2}`；comfort hoarse 9.95 / outHigh 5.5 / outLow 2.66 → comfortable；autoKeyShift 0；plan 281 段 63.23(281.19)→64.15→65.43→66.28→66.85→67.27→67.45→67.25→66.26→66.08→67.16→67.96→68.19（平滑）。

### 结论
- 三个提取器（RMVPE、FCPE）＋ 两种分离（Logic、KIM）都在同一位置（281.19–281.35 s）测到 ~57 的低频（比前后 ~65/68 低 8 个半音）→ **不是提取器错、也不是分离模型错**：原唱在这个字尾确实有一个 ~0.15–0.2 s 的低沉滑落（气声/喉音尾）；引擎的 plan 经过 deepDip 已是 65→68 平滑坡。若换声后听感还是怪，剩下的是 DDSP-SVC 换声模型在低音气声尾的音色/咬字转换，不是音高提取/修音的 bug，靠通用规则治不了，也不该为一首歌继续特调。
- 已全部还原实验改动：`settings.pitchEngine → rmvpe`、这首歌 `recipe.separator → logic_roformer`（备份在 fcpe-kim-test-backup/ 与 recipe-logic-backup.json）；`POST /rerun {step:'separate'}`（默认配置）→ 14:43:53 separate → 14:45:47 karaoke → 14:46:59 dereverb → 14:48:06 pitch → 14:48:42 convert → 14:51:06 analyze → 14:51:12 mix → **14:51:36 重跑完成**。
- 恢复后的成品（默认配置）：work/raw.npy 14:48:35 == 备份 rmvpe raw（逐值相同）；report（14:48:39）autoKeyShift 0、mode none、comfort `{skipped comfortable, fromMeanPct 9.93, outHighPct 5.36, outLowPct 3.07}`、fixes `{deepDip: 10, glitch: 166, octaveDip: 0, quietLow: 0, extremeGlide: 0, fastRebound: 6}`、deepDip secs [26.36, 35.11, 143.39, 158.17, 158.94, 173.37, 183.5, 275.69, **281.18**, **281.94**]；edit/plan.npy（14:51:23）== work/pitch.npy；plan 281 段 65.0→65.2→65.4→65.8→66.3→66.8→67.2→66.7→66.7→67.6→68.0；cover.wav 14:51:05（换声）；**mix.flac 28,852,424 B（14:51:34）**；song keyShift 0、lyrics 36、voiceEngine dsvc、editedAt 无（重跑后）。实例已关闭、端口全关。
- 保留的通用修复（非特调）：deepDip（0.06–0.45 s、掉≥5 半音、两侧中位差≤4 半音的孤立深坑 → 线性坡填平；所有歌通用）、comfort 偏高/偏低、f0 校验/容错、phrase postfx、save 尾长、resing 独立 job、voice-profile/range API。
