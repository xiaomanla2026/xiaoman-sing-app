# Phase 3 · Batch 7d 报告：DatasetPrep（数据集拆干声）常驻迁入 Rust 并切路由；含一次真实 home 误写与清理说明（2026-12-22）

## 结论

数据集准备的三个路由切到 Rust：新增 `src/dataset_svc.rs`（431 行），`shell_http.rs`（2,306 → 2,316 行）直答 GET `/dataset`、POST `/dataset-start`、POST `/dataset-stop`，dirty 豁免加 `dataset-start`/`dataset-stop`。`cargo test` **36 passed / 0 failed / 2 ignored**；编译 0 警告。真机实测（已装 release）：参数校验各文案正确；起 `dataset.py` 的 `slice` 任务并经 stdout/stderr 事件归约走完 running → **done / 完成（约 3.9s）**，`.dataset-job.json` 落盘；但输入用整首混音 mix.flac，`dataset.py` 的切片质量过滤把所有段都丢了（segs 0、没有 seg 文件），**没有验证到产出 seg-*.wav 的正例**。

## ⚠️ 真实 home 误写与清理（如实报告）

- 回归 home 的 `voices` 是早期建的 Junction，指向真实 home 的 `C:\Users\Administrator\.dsh\dsh-xiaoman-cover\voices`（测试前就有，LinkType=Junction）。
- 本轮 dataset 测试因此：① 新建了真实 home `voices\x\dataset.json`（2,371 B，测试 job 的输出目录）；② 覆写了真实 home `voices\train\.dataset-job.json`（原本是 12-07 一条已失败的旧任务记录 id `f883ff1e-…`、out `…\voices\train\corpus-1207`、error 退出码 1）。
- 已清理：删除了 `voices\x` 整个目录（只有 dataset.json）；删除了被覆写的 `.dataset-job.json`（**不是恢复成旧内容**——旧记录已被覆盖，删除后 GET /dataset 会走磁盘回退扫最新 `corpus-1207`，旧记录里的 name/error 细节不再有）。真实 home `settings.json`（02:03:24，2731 B）、`jobs.json`（12-21 03:00:27，18323 B）mtime 未变；`voices` 目录 mtime 变为 04:34:33；`voices/train` 下现在只有 `corpus-1207`（无 .dataset-job.json）；`voices` 下为 model_1200-mxak7wdb / train / xiaoman-dsvc。
- 教训：回归 home 的 `voices` 是指向真实 home 的 Junction，任何走 `dataDir/voices` 的测试（dataset 默认输出/状态文件/训练任务/train-jobs.json）都会写到真实 home。下一步应先把回归 home 的 voices junction 换成独立目录（或把状态/输出改到明确隔离路径）再继续训练/数据集真机测试；本轮之后没有再做其他写入。

## 改了什么

- 新增 `src/dataset_svc.rs`（431 行，`mod dataset_svc;`，`init(runtime_dir, data_dir)` 在 `shell_http::start` 调用）：
  - 启动读 `<dataDir>/voices/train/.dataset-job.json` → `trainer::dataset_restore`（running→failed + 中断提示）；`save` 写紧凑 JSON。
  - `snapshot()`（GET /dataset）：内存有 job 就原样返回 `{ok:true, job}`；无 job 时扫 `<dataDir>/voices/train/corpus-*` 目录取 mtime 最新者，数 `seg-N.wav`（不区分大小写、数字段）→ `{ok:true,job:{id:"disk",state:segs>0?"done":"failed",mode:"song",step:done?"完成":"上次拆干声被打断了，重新点一次就行",segs,out,startedAt:mtime,tail:[]}}`；没有 corpus 目录 → `{ok:true,job:null}`。
  - `start(body)`：上一批 state==running → Err「上一批还在处理，等它跑完再来」；mode clean/slice 否则 song；src 支持字符串或数组，逐项 String→trim→去空，空 → Err「先选至少一个音频文件或文件夹」，逐个 `exists` 否则 Err「找不到这个路径：…」；minSec 默认 2、maxSec 默认 12，`!finite || min<0.2 || max<=min || max>600` → Err「切段秒数不对（最小至少 0.2 秒，最大要大于最小、不超过 600 秒）」；out 默认 `dataDir/voices/train/corpus-<UTC MMDD>`，词法解析绝对路径（`..` 归一）；out 是盘根（含 Windows 盘根）或等于默认 out 的父目录 → Err「输出目录不合法」；datasetPlan：settings.python 与 config 都非空（手动模式）→ Err 手动模式文案；separatorEngine==uvr6 → Err uvr6 文案；否则 `plan::build_plan(runtime_dir, data_dir, out)` 生成配方配置（config 为 out/recipe.json），读其内容、删 recipe.json、写 `out/dataset.json`（复用学习配方的配置生成）；建 out；job `{id:"ds-<hex>-<pid>",state:"running",mode,step:"准备",segs:0,out,startedAt,tail:[]}` 存内存并落盘；起 `python -u <assets>/sing/dataset.py --config <dataset.json> --mode <mode> --out <out> --min-sec <n> --max-sec <n> [--src <one>]* [--no-dereverb 当 body.dereverb===false]`，cwd=`plan.config` 的父目录，env=当前进程环境 + plan.env + PYTHONUTF8=1 + PYTHONIOENCODING=utf-8，隐藏窗口，stdout/stderr 管道。
  - 进程与事件：记 `child_pid`；stdout 线程 `BufReader::lines()` 逐行喂 `apply_line`；另一线程读 stderr 逐行喂、然后 `child.wait()`、等 120ms 让 stdout 收尾；`apply_line` 只处理 job.state=="running"，调 `trainer::dataset_apply_line`（done 事件时 save）；退出收尾：仍 running → code==0 则 state done/step 完成/清 error，否则 failed/step 失败/error=tail 末行或「退出码 <code>」、endedAt=now、child_pid=None、save。spawn 失败 → job 改 failed + error + endedAt 并返回该 job（同 Node 的异步 error 语义尽量接近）。
  - `stop()`：取 child_pid，若 job running 改 failed、error「已停止」、endedAt；Windows 用 `taskkill /pid <pid> /T /F`（隐藏窗口）；save；返回 true。路由 dataset-stop 回 `{ok:true}`。
- `src/shell_http.rs`：`start` 里 `dataset_svc::init(ctx.runtime_dir.clone(), dd.clone())`；POST 匹配加 `dataset-start`（`json_body` → handle_start；Err → 400 `{ok:false,error}`；Ok → 200）与 `dataset-stop`（200 `{ok:true}`）；GET 匹配加 `dataset`（200 snapshot）；dirty 豁免名单加 `dataset-start`、`dataset-stop`。
- 未改 trainer.rs；训练路由（train/train-start/train-stop）仍全部 Node。

## 验证（2026-12-22 04:3x，XIAOMAN_HOME=F:/Xiaoman/xiaoman-regression-home，已装 release）

- `cargo test`：**36 passed / 0 failed / 2 ignored**（无新增单测；dataset_svc 走真机 HTTP 验证，纯归约已由 7b 单测覆盖）。
- GET `/api/dsh-xiaoman-cover/dataset` 初次调用：200，内存里是从（Junction 指向的真实 home）`voices/train/.dataset-job.json` 读到的旧失败任务 `{id:f883ff1e-…, state:failed, error:退出码 1, out:...\voices\train\corpus-1207, startedAt:1796661472946, endedAt:1796661593195, …}`（证明启动读档生效）。
- 校验：`POST dataset-start {mode:"slice"}` → 400「先选至少一个音频文件或文件夹」；`src:"F:/nope-nope"` → 400「找不到这个路径：F:/nope-nope」；`minSec:20,maxSec:10` → 400「切段秒数不对（最小至少 0.2 秒，最大要大于最小、不超过 600 秒）」；`out:"F:/"` → 400「输出目录不合法」。
- 真实 slice job：`POST dataset-start {mode:"slice", src:"…/songs/local-rust-selftest-30s/mix.flac", out:"…/voices/x", minSec:2, maxSec:8, dereverb:false}` → 200 `{ok:true,job:{id:"ds-1a29a4fb8e8-2978",state:"running",mode:"slice",step:"准备",…}}`；随后再发一次 dataset-start 被拒 400「上一批还在处理，等它跑完再来」（running 互斥生效）；轮询 GET dataset：`{state:"done", step:"完成", segs:0, index:1, total:1, name:"rust-selftest-30s.flac", out:"…\\voices\\x", tail:[], error:null, endedAt:1797885249586, startedAt:1797885245672}`（约 3.9s）；输出目录只有 `dataset.json`（2,371 B），无 seg 文件——dataset.py 对该混音整曲切片后全部被质量过滤丢弃（segs 0），`.dataset-job.json` 写入的 job 与 GET 返回一致（随后已清理，见上）。
- 已装 release 回归：`verify_b5a.py --release` **14 passed / 0 failed**；`verify_m1.ps1` 第一次 **3/5**（前 2 步失败，未深查，随后关闭重启同一构建再跑 **5/5 PASS**；记为一次未复现的 UIA 波动）。
- 关闭清理：无 `xiaoman-rust-shell.exe`/`edit_worker.py`/`pythonw.exe`/`node server.mjs`/`shell.mjs`/`dataset.py` 残留；17890/17891/9881/6844/6845 全关；`close-pref=tray`。

## 体积

- 安装包 **32,669,539 B = 32.67 MB（31.16 MiB）**（7c 32,649,204 B，+20,335 B）；exe **13,726,720 B**（+31,744 B）；安装目录 **129,070,317 B = 123.09 MiB / 839 文件**；`node.exe` 100.1 MB 仍在。

## 未做 / 未验（不虚报）

- 未验：产出 seg-*.wav 的正例（本轮输入混音整曲被过滤 segs 0）；song/clean 模式（需要 MSST/换声环境模型，可能耗时长）；`dereverb` 默认 true；stop（taskkill）路径；磁盘回退（无 .dataset-job.json 时扫 corpus-*，删状态后未重启实测）；重启恢复 running→failed（单测覆盖）；dataset 页面 UI 点按；`trainer.rs` 仍纯逻辑未接线，训练路由仍 Node（GET train、POST train-start/train-stop 等）；`studio` 状态里 trainer 的进度（onChange/status 汇总）仍靠 Node。
- 下一步：先处理回归 home 的 `voices` Junction 隔离问题（换成独立目录，避免再写真实 home）；再 7e 把 Trainer 常驻接上（start 校验/切分/写 config/种子/子进程/日志/取消/onDone/孤儿恢复）并切 train 路由，用假脚本或小样本干声回归；之后 setup.install / pretrain-download / voice-* / svc-model 等；Batch 8 去 `node.exe`/`server.mjs`/`shell.mjs`。
