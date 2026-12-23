# Phase 3 · Batch 10d/10e 报告：补歌词 `POST /lyrics-fill` 与封面 `GET /cover` 直答（2026-12-22 06:5x）

一句话：把 `lyrics-fill`（后台 `prepare.py --lyrics-only`）与 `cover`（B站封面缓存 / 在线搜专辑封面 / 生成标题图 / 默认封面兜底）搬到 Rust——新增 `lyrics_fill.rs`（205 行）与 `covers_svc.rs`（446 行）；`cargo test` **83 passed / 0 failed / 2 ignored**、0 警告；已重打包安装并在假 home 真网实测（cover 在线搜到 93,504 B JPEG 并写缓存、Node 复用同一缓存字节一致；bvid 路径真实取到 B站封面 87,217 B；未知 id 兜底默认封面与资产文件一致；lyrics-fill 各校验/失败路径与标记清理通过）；回归 home verify_b5a **14/14**、verify_m1 **5/5**。

## 一、代码改了什么
### 1. 新增 `src/lyrics_fill.rs`（205 行，`mod lyrics_fill;`）
- `handle_lyrics_fill(runtime_dir, data_dir, body)`（同 index.ts lyrics-fill 780–800 + learner.ts fillLyrics 702–730）：
  - `id` 走 `valid_id` 否则 400「bad id」；`songsDir/<id>/song.json` 读不到 → 404「这首不在本机歌库」；
  - `song.lyrics` 是非空数组 → `200 {ok:true, filling:false, lines:<数量>}`；
  - 同一 id 正在补（全局 `HashSet<String>`）→ `200 {ok:true, filling:true}`；否则加入集合；
  - 无 `<dir>/recipe.json` → 清集合、`400 {ok:false, error:"没有学歌配方，补不了"}`；
  - `fill_lyrics_async`：建 `%TEMP%/xm-lyrics-<pid>-<ns>` → `plan::build_plan(runtime_dir, data_dir, plan_dir)`（同 studio.plan(out)，**不** ensureBridge）→ 取 `plan.python`（同目录有 `pythonw.exe` 就用它）→ spawn `[plugin/assets/sing/prepare.py, --lyrics-only, --config <plan.config>, --audio <edit/dry.flac 存在则它否则 orig.mp3>, --out <dir>, --title <title>, --artist <artist>]`（`env_clear` + `plan.env`、隐藏窗口 + 新进程组、stdio 忽略）→ 后台线程等子进程退出：删临时目录、清进行中标记；spawn 成功即返回 `200 {ok:true, filling:true}`；
  - plan 构建 / spawn 失败 → 删临时目录、清标记、`500 {ok:false, error:<末 160 字符>}`。
- 单测 2 个：`lyrics_fill_validation_and_failure_paths`（bad id 400、不存在 404、有歌词 filling:false lines:2、无 recipe 400 且标记已清可重复、有 recipe 但假 runtime 缺 catalog → 500 且 error 含原因 ≤160 字符、再次请求仍 500 而非误报 filling）；`fill_lyrics_async_without_recipe_is_false`。

### 2. 新增 `src/covers_svc.rs`（446 行，`mod covers_svc;`）
- `bvid_of(id, source)`（同 library.ts：id 前缀 `^BV[0-9A-Za-z]{10}`，否则 source 里第一个 BV+10 位字母数字）；`bvid_part_re` = `^(BV[0-9A-Za-z]{10})-p\d+$`。
- `norm_cover`（去空白与 `-_·.,，。!！?？'"“”‘’()（）[]【】`、小写）、`same_duration(online, local)`（任一时长缺失/≤0 → 一致；否则 |online−local| ≤ max(5s, local×2%)）、`is_same_song(name, singer, title, artist)`（同 covers.ts：跳过 `伴奏|纯音乐|instrumental|karaoke|off\s*vocal`；归一化后相等，或候选名含目标且目标 ≥3 字符，或目标含候选名且候选名 ≥4 字符；artist 空 → 通过；否则候选歌手空或互相包含才通过）、`clean_for_search`（括号换空格 → 去 `- 《…》…` / `- 主题曲|插曲|…|OST|原声` / `《…》…` → 压空白；清空回退原 trim）。
- `covers_get(data_dir, bvid)`（同 Covers.get）：读 `<dataDir>/covers/<BV>.jpg` → 失败记录 1 小时内不重试 → `GET https://api.bilibili.com/x/web-interface/view?bvid=`（curl，Chrome UA，Referer bilibili，10s；`code===0` 取 `data.pic`，`http:`→`https:`，加 `@960w_600h_1c.jpg`）→ 下载（15s）→ 写缓存；失败记 `failedAt`。
- `search_cover(title, artist, dur)`（同 Covers.search）：`q = "title artist"`（trim、非空）→ QQ 优先：`GET https://c.y.qq.com/soso/fcgi-bin/client_search_cp?w=<enc>&format=json&n=5&cr=1&p=1&new_json=1`（8s）→ 遍历 `data.song.list`：`albummid || albumMid || album.mid`；`name ?? title`；`singer[].name` 用 `/` 拼；`is_same_song`；线上 `interval`（秒）`same_duration` → `https://y.gtimg.cn/music/photo_new/T002R500x500M000<mid>.jpg`（15s）下载；网易云兜底：`GET https://music.163.com/api/search/get?s=<enc>&type=1&limit=5`（8s）→ `result.songs`：`al.picUrl`；`al.name+name` 含 `公众号|QQ群|群号|微信号|加群` 跳过；`name`、`artists[].name`、`duration/1000` 秒 → 同样校验 → 下载 pic。HTTP 全走 `curl.exe`（Chrome UA，未用 `--compressed`）。
- `handle_cover(stream, runtime_dir, data_dir, target, head_only)`（同 index.ts cover 1279–1355）：
  - `valid_id` 否则 400 `{"ok":false,"error":"bad id"}`；`song` = 在 `libraryDirs` 里找 `<id>/song.json` 并 summarize（title=`d.title ?? id`、artist、durationSec、source）；
  - `bvid = song?.bvid ?? 正则从 id 取`；有 bvid → `covers_get` → 200 `image/jpeg`、`Cache-Control: private, max-age=86400`；
  - `ownCoverDir = <songsDir>/<id>`；`readOnlyLib = 有 song 且 ownCoverDir 不存在`；`coverDir = readOnlyLib ? <dataDir>/cover-cache/<id> : ownCoverDir`；
  - `coverDir/cover.online.jpg` 存在 → 200 `image/jpeg`、`private, max-age=60`；
  - 有 song 且（coverDir 存在或 readOnlyLib）：`parseArtistTitle(song.title)` → `cArtist = artist || parsed.artist`；`cTitle = clean_for_search(parsed.title || title)`；`dur = song.durationSec > 0 ? Some : None` → `search_cover` → 有则写 `cover.online.jpg`（忽略写错）并返回（max-age=60）；
  - 否则读 `cover.gen.jpg` 有就返回；否则若 `<dataDir>/engine/venv/Scripts/python.exe` 存在 → 跑 `plugin/assets/sing/cover_gen.py --title <title> --artist <artist> --out <cover.gen.jpg>`（cwd=`plugin/assets`，隐藏窗口，30 秒超时 kill；失败忽略）→ 有产出返回；
  - 兜底 `plugin/assets/default-cover.jpg` → 200（max-age=60）；都没有 → 404 空 + `no-store`。
- 简化：未做 covers.ts 的 3 并发槽与同 BV inflight 去重（每请求直接查，失败记 1 小时）。
- 单测 1 个：`bvid_and_norm_rules`（bvid 前缀/来源匹配/必须前缀、norm 去标点空白连字符小写、isSameSong 各规则含「目标 2 字时候选带括号不通过」「候选歌手空放行（同 TS !sg）」「伴奏/Instrumental 拒绝」「歌手不符拒绝」「无歌手只认同名」「归一化大小写」、sameDuration 边界、clean_for_search 各例与清空回退、bvid PART 正则）。

### 3. 接线
- `main.rs`：`mod lyrics_fill; mod covers_svc;`。
- `shell_http.rs`（2,596 行）：POST `lyrics-fill` → `lyrics_fill::handle_lyrics_fill`（400 Bad Request / 404 Not Found / 500 Internal Server Error / 200 OK）；GET `cover` → `covers_svc::handle_cover(&mut stream, &ctx.runtime_dir, &dd, &target, head_only)`；`STUDIO_NODE_DIRTY` 豁免补 `lyrics-fill`。

## 二、release 实测（最终包 10de）
### 1. 假 home `F:/Xiaoman/tmp/b10e-fake-home`（测完已删）
- 双端 dataDir = `F:\Xiaoman\tmp\b10e-fake-home\dsh-xiaoman-cover`。
- **lyrics-fill**：`{"id":"../x"}` → 400 `{"error":"bad id","ok":false}`；`{"id":"nope"}` → 404 `{"error":"这首不在本机歌库","ok":false}`；`orig-has`（2 行歌词）→ 200 `{"filling":false,"lines":2,"ok":true}`；`orig-norec`（无歌词、无 recipe.json）→ 400 `{"error":"没有学歌配方，补不了","ok":false}`；`orig-rec`（无歌词、有 recipe.json，假 home 无学歌环境）→ 500 `{"error":"还没装分离模型：找不到 F:\\Xiaoman\\tmp\\b10e-fake-home\\dsh-xiaoman-cover\\engine\\venv\\Scripts\\python.exe。去学歌页点一次「一键准备」","ok":false}`；再次同请求 → 仍同样 500（进行中标记已清，不是误报 filling true）。
- **cover**：
  - `id=../x` → 400 JSON（29 字节）。
  - 在线搜索（假 home `songs/orig-cover-test/song.json`：title `张靓颖 - 玲珑`、artist 空、durationSec 0）：`GET cover?id=orig-cover-test` → **200 `image/jpeg`、`Cache-Control: private, max-age=60`、93,504 字节、`ffd8ffe0` 开头**（0.0s 返回）；`songs/orig-cover-test/cover.online.jpg` 已写入（93,504 字节）；再请求 → 0.00s 同字节；Node 17891 对同一 id 的请求（读同一缓存）→ 200 93,504 字节 `ffd8ffe0`，**字节与 Rust 返回完全一致**。
  - bvid 路径：`GET cover?id=BV1dNU9zEEnX-p1`（假 home 无此 song，bvid 由 id 正则提取）→ **200 `image/jpeg`、`private, max-age=86400`、87,217 字节、`ffd8ffe0`**（0.5s 真网查了 `api.bilibili.com` 并下载）；`<dataDir>/covers/BV1dNU9zEEnX.jpg` 写入 87,217 字节。
  - 未知 id `nosuchsong`：Rust → 200 `image/jpeg`、`private, max-age=60`、16,739 字节，**字节等于安装目录 `plugin/assets/default-cover.jpg`**（0.02s）；Node 17891 同 id → 200、16,739 字节同开头。
- 回归 home 最终包：17890/17891 dataDir 一致；`verify_b5a --release` **14/14**；`verify_m1.ps1` **5/5**；退出 closed=1、端口 17890/17891/9881/6844/6845 全关、`close-pref=tray`；真实 home `settings.json` mtime `1797876204`、`jobs.json` mtime `1797793227` 未变。

### 2. 体积
- 安装包 **32,958,331 B = 32.96 MB（31.43 MiB）**（10c 32,921,291 B，+37,040 B）；exe **14,923,264 B**（+176,128 B）；安装目录 130,263,715 B；node.exe 100.1 MB 仍在；`rust-shell/src` 18,831 行。

## 三、未验 / 边界（如实）
1. **lyrics-fill 的成功后台路径没有端到端真跑**：假 home 没有学歌环境，只验到「有 recipe.json → plan 失败 → 500 且标记清理」；真正 spawn `prepare.py --lyrics-only`（pythonw 后台写歌词、退出后删临时目录）依赖完整学歌环境，在回归 home 上跑会写真实 home（Junction）所以未跑。代码对照 learner.ts fillLyrics；`plan::build_plan` 本身是已迁移且被学歌流程使用过的组件。
2. **cover 未真网触发网易云兜底**（QQ 搜到了封面）；QQ 的 `new_json=1` 驼峰 `albumMid` 字段读取按 TS 注释写，本次真实响应命中了（拿到了封面）；`covers.ts` 的 3 并发槽 / 同 BV inflight 去重 / 1 小时 failedAt 只在单进程内以「每请求直查 + failedAt 记录」近似，未做并发压测。
3. **cover 的生成标题图分支（cover_gen.py）未跑**：假 home 无 `engine/venv/Scripts/python.exe`，走了默认封面兜底；在线搜索命中时也不会到生成分支。其命令/超时/失败忽略按 TS 对照。
4. cover 的 `isSameSong` 中「候选歌手空（`!sg`）放行」与歌词的 `acceptLyricCandidate`（候选歌手空不通过）不同——两处都照各自 TS 实现，单测注明。
5. 写缓存位置：`<dataDir>/covers/<BV>.jpg`（bvid）、`<songsDir>/<id>/cover.online.jpg`（在线搜到）、`<dataDir>/cover-cache/<id>/…`（只读库歌曲）；实测都会写假 home，未在只读真实 home 上触发；`GET cover` 是 GET 不计入 `STUDIO_NODE_DIRTY`。
6. 仍留 Node（下一批）：`search` 的 YouTube 分支、旧 `/api/version*`、web 上传音色（`voice-*` 上传）、缺模型自动 prepare、uvr6 相关（`separatorEngine=uvr6` 的 prepare/settings/studio 直答、UVR6 运行时/模型清单、plan 的 uvr6 配置）；Batch 8（3.3）去 `node.exe`/`shell.mjs`/`update-verify.mjs`/`plugin/lib` 未动；9bc 的「Node 内存 settings 不同步」边界照旧。

## 四、下一步
- `search` 的 YouTube 分支（`searchYoutube`：python yt-dlp 调用）、旧 `/api/version*`、`voice-*` 上传；`缺模型自动 prepare`；`uvr6` 相关；最后 Batch 8（3.3）去 `node.exe` 并重测安装包/冷启动/内存。
