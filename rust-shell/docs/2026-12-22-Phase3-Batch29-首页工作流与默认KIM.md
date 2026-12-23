# Batch 29：查记忆（伴唱旧案）+ 默认改 KIM 分离 + 首页只读工作流 / 翻唱开始跳首页（2026-12-22 15:20–15:35）

哥哥：以前遇到过这个问题（伴唱），查查记忆，找不到就算了；默认 KIM 分离，不用六轨；翻唱时主页也加一个像学歌进度里那样只读的工作流，翻唱开始就跳主页，完成就消失（临时出现在主页「已经会唱 N 首」那里）。

## 一、记忆查到的旧案（soul_recall）
- **2026-12-13 前后（session-89d24783…）**：KIM 分出的人声轨是完整的，但 karaoke（becruily）把约 15–35 秒那段「原唱主唱/延迟叠唱」误分进了 back（20–30 s：back≈vocals corr 0.949，lead 很轻；40–200 s：lead=vocals，back 静）。当时加的兜底：**检测到 back 异常偏响（长时间接近人声）→ 判拆主唱不可靠 → 改用整轨 KIM 人声做干声、丢弃原唱 back**（日志「检测到 back 在 10.4% 的时段带原唱主唱/延迟叠唱，已改用整轨 KIM 人声做干声并丢弃原唱 back」）→ 结果整轨人声（含伴唱）一起去换声（伴唱变她的声音）。
- **另一会话（session-e0b5fb12…）**：根因是「拆主唱后的质检回退把原始拆主唱结果丢了、改用整轨人声当干声（lead 带着伴唱）」→ 后来 **2026-12-20 把回退条件改严**：只有「主唱明显缺席（lead < −35 dB）且 back 正常响、比 lead 大 18 dB 以上」的帧 >3% 才回退（当前 `stages/karaoke.py` 第 44–70 行就是这段）。
- 相关文档：『UVR-BVE-4B 去伴唱/延迟回声实测否决：《爱就爱》33 秒片段（2026-12-16）』、『《爱就爱》33 秒试听反馈：疑似主唱延迟回声，derev-bs-anvuew 听感最佳』、『唱歌链路排障：拆主唱误拆（leadLost）与软件端右键菜单（2026-12-13）』、『学歌链路定版（12-13 午间）：kim + anvuew + harmony 0.4，aufr33 淘汰』。
- 结论：**以前也没有真正把伴唱分离出来**——靠「误拆到 back → 检测 back 异常 → 回退用整轨 KIM 人声（伴唱一起换声）」兜底；UVR-BVE 去伴唱实测被否决。这次 34 秒段是模型直接把伴唱算进 Vocals（不是回退：lead≠vocals 逐样本、back_orig.wav 在、karaoke 无回退提示）→ 效果一样（那段伴唱一起换成小满声音）；后段伴唱被分到 back 但很轻（−23~−31 dBFS），达不到回退条件（要 back 比 lead 大声 18 dB）→ 留在 back × harmonyMix 0.4 里被淹没。

## 二、默认 KIM 分离（不用六轨）
- `settings.recipe.custom.separate = sep-kimmel-bleedless`（settings.separatorEngine=msst、pitchEngine=judge 保留）；/studio 返回 settings：recipe.id custom、custom.separate sep-kimmel-bleedless、pitchEngine judge。
- `assets/catalog.json`：recipes 里 recommended（推荐/默认）：`use.separate: logic-roformer → sep-kimmel-bleedless`；note → 「质量最好，推荐：KIM 分离（Mel-RoFormer，人声/伴奏）+ becruily 拆主唱 + anvuew 去混响。」已同步三处：plugin 正本、`rust-shell/bundle-runtime/plugin/assets/catalog.json`、安装目录 `bundle-runtime/plugin/assets/catalog.json`。重启实例后实测 `GET /api/dsh-xiaoman-cover/studio` 200：recipes recommended = sep-kimmel-bleedless + 新文案 ✓。
- 前端 `ui2/App.tsx` 的新手巡览文案：「推荐：质量最好（Logic 六轨分离 + …）」→「KIM 分离（Mel-RoFormer）+ becruily 拆主唱 + anvuew 去混响 + 听词」。logic-roformer 仍留在模型货架（特殊用途），不做默认。

## 三、首页只读工作流 + 翻唱开始跳首页
- `web/src/ui2/Home.tsx`：import `MiniWorkflow`（和「学歌进度」任务卡同一套只读节点图，纯展示、无按钮）；`resingJob = (s.jobs ?? []).find(j => j.kind === 'resing' && j.state === 'running')`（engine 一直在轮询 /jobs，Home 已订阅 engine state）；在「已经会唱 N 首 · 随时可以学新的」note 下、「最近学会」上面渲染：
  `<div className="xm-home-resing" data-home-resing-flow="1">` 标题「正在翻唱《title》…（只读工作流 · 完成自动消失）」+ `<MiniWorkflow nodes={resingJob.nodes} title={resingJob.title} />`。**state 变 done/failed（翻唱完成/失败）→ 条件不满足，自动消失**。
- `web/src/ui2/Edit.tsx` `save()`：整首重唱 started 后由 `window.dispatchEvent(new CustomEvent('xm:open-learn-jobs'))`（跳学歌进度页 jobs）改为 **`xm:open-home`（跳首页）**；提示文案改为「…回到首页能看到只读工作流（完成自动消失）；完成后点「听听」就是新成品」。
- `web/src/ui2/App.tsx`：新增监听 `xm:open-home` → `setNav('home')`（同 effect 里保留旧的 xm:open-learn-jobs → 学歌进度页，兼容不删）。
- 前端构建：`check-ui2-sync --fix` → vite build → 新 UI `index-DtA4-Vj2.js`（673,695 B；含 `xm:open-home`、`data-home-resing-flow`）→ 复制 `rust-shell/bundle-runtime/ui/app` → 打包 **Batch 29：6,226,551 B（5.94 MiB）** → 安装并启动新实例（17890 在跑）。

## 四、边界 / 未验
- 没有在窗口里实际点一遍「修音 → 保存并重唱 → 跳首页 → 看只读工作流 → 约 3 分钟完成后消失」（构建/安装/静态检查过：新 js 含两个标记；/studio recipes 生效）。哥哥点一次即可确认。
- 重唱任务（resing）的 nodes 目前只有 `convert`（换声）+ `mix`（混音）两节点（Rust `resing_start` 设定；`resing_progress` 只更新估算 progress 0.02→0.92，不切节点，因为 edit_worker 整首 save 是一个长调用、没有中间事件）→ 首页工作流会显示「换声 进行中 / 混音 等待」，不像学歌那样有 11 个真实阶段。要更细可以在 resing_progress 里按估算进度切节点（未做）。
- 记忆中的旧会话 id 只作线索；结论以当前实测（Batch 28 的 back/lead 数据）为准。
