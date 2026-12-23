# Phase 3 · Batch 5b-5 报告：B 站取歌客户端（info / audio / 下载 / WBI 签名，未切路由）（2026-12-22）

## 结论

学歌编排的 B 站取歌依赖已移植到 `rust-shell/src/bili.rs`（391 行）：WBI 签名（纯 Rust MD5 + encodeURIComponent 语义）、parseVideoRef、guest 会话（finger/spi + nav wbi_img → mixin key 缓存 30 分钟）、`info(bvid)`、`audio(bvid,cid)`、`download(url,headers,dest)`。`cargo test` **20 passed / 0 failed / 1 ignored**；另外单独跑 ignored 的 live 测试 **1 passed**：用真 BV `BV11HVhz1ErQ` 调 info 得到标题/UP/时长 294s/parts cid 29840442452，再调 playurl 拿到音频 URL（playurl code=0）。本轮**没有切任何路由**，学歌仍由 Node 执行。

## 改了什么

- 新增 `src/bili.rs`（391 行，`mod bili;`），对照 `bili.ts`：
  - `md5_hex`：纯 Rust MD5（标准 K/S 表、小端填充），单测覆盖空串/abc/message digest/中文长度。
  - `sign_wbi(params, mixin_key, now_sec)`：追加 `wts` → 按 key 排序 → key/value 按 JS encodeURIComponent 语义编码（保留 `-_.!~*'()`，随后 value 去掉 `!'()*` 同 TS replace）→ `md5(query + mixinKey)` 得 `&w_rid=`。
  - `parse_video_ref(text)`：第一个 `BV`+10 位字母数字；`[?&]p=N` 且 N!=0 才带 page。
  - `auth()`：`/x/frontend/finger/spi` 取 buvid3/buvid4（b_4 encodeURIComponent）→ `/x/web-interface/nav` 取 wbi_img.img_url/sub_url → 文件名去扩展名拼接 → MIXIN_TABLE 取前 32 位；`Mutex<Option<Session>>` 缓存 30 分钟。
  - HTTP 统一用 `curl.exe -sS -L --fail --max-time 10` + UA/Referer/Cookie 头（无新 crate）。
  - `info(bvid)`：`view?bvid=`，code!=0 或无 bvid → None；返回 `{bvid,title(clean 100),up(owner.name clean 30),durationSec,cover(https 化),parts:[{cid,page,title(part clean 60),durationSec}]}`；`clean` 去 HTML 标签、反转义常见实体、控制字符→空格、压空白、超长截断加 `…`。
  - `audio(bvid,cid)`：签名 `playurl`（bvid,cid,fnval=16,fourk=0），`data.dash.audio` 取 `baseUrl/base_url` 按 bandwidth 降序取最高 → `{url, headers:{Referer,User-Agent}}`；code!=0/无可用流 → None。
  - `download(url, headers, dest)`：curl `-o dest.part --max-time 120` + headers → 成功后 rename dest；失败删 .part 返回 `音频下载失败（HTTP code）`。
- `src/main.rs` 加 `mod bili;`；`shell_http.rs` 未改；模块暂未被路由引用（`#![allow(dead_code)]`），release 链接后 exe 大小不变。

## 验证（2026-12-22）

- `cargo test`：**20 passed / 0 failed / 1 ignored**（原 17 + bili 3 个纯单测：MD5 向量、parseVideoRef + signWbi 结构与 md5 复算、clean/https；live 测试标 `#[ignore]`）。
- `cargo test live_info_and_audio_for_known_bv -- --ignored --nocapture`：**1 passed**（1.04s）——真 B 站 API 返回：
  - `info`：`bvid=BV11HVhz1ErQ`、`title=《终于等到你》-张靓颖 百万录音棚4K完整版`、`up=可乐音乐电台`、`durationSec=294`、`cover=https://i1.hdslb.com/...jpg`、`parts[0]={cid:29840442452,page:1,title:...,durationSec:294}`；
  - `audio(BV11HVhz1ErQ, 29840442452)` 返回以 `http` 开头的音频 URL（WBI 签名被 B 站接受，code=0）。
- 未 live 测：`download()` 真正下载音频文件（只验证到拿到 playurl URL，未下载落盘）；`search()` / `guessTitle()` 仍留 Node 的 `/search` 路由（不在学歌路径）。
- 已装 release 回归：`verify_b5a.py --release` **14 passed / 0 failed**；`verify_m1.ps1` **5/5 PASS**。
- 退出无 `xiaoman-rust-shell.exe`、无 `edit_worker.py`、无 `node.exe shell.mjs`；17890/17891 closed；`close-pref=tray`；真实 home `settings.json`（02:03:24，2,731 B）/`jobs.json`（12-21 03:00:27，18,323 B）未变。
- 注：bili 模块未接线，没有 Node HTTP 对照；live 测试只证明 Rust 直接调 B 站 API 能取到 info/音频 URL，未比较与 Node 返回字段的逐项一致（字段构造按 TS 源码复刻）。

## 体积

- 安装包 **32,388,085 B = 32.39 MB（30.89 MiB）**（5b-4 32,384,699 B，+3,386 B）；exe **12,518,400 B**（未接线被裁，同前）；安装目录 **127,862,029 B = 127.86 MB（121.94 MiB）/ 839 文件**；`node.exe` 100.1 MB 仍在。

## 未迁 / 下一步（不虚报）

- B 站客户端只落了函数：`Learner` 单例/worker 线程尚未把 `info/audio/download` 接进 `work()`；YouTube `searchYoutube/downloadYoutube`（yt-dlp 子进程）未迁；`bili.search` 未迁。
- 仍缺：Rust Learner 单例（全局 jobs/commands 锁 + 后台 worker + `next()`/`work()`：check/补模型 prepare、建目录、plan、本地复制/YouTube/B 站下载、起 prepare.py 接事件、学完换 `.relearn-` 目录 + 后台 `--lyrics-only` 补歌词 + prune/slim 收尾 + onIdle 收桥）、`rerunWork --from`、bridge 副作用（ensureBridge 起 bridge 进程/ensureVoiceCkpt/restSvc/syncSvcModel）、路由 learn/jobs/cancel/rerun/job-remove/player/command/cache-clear/tidy/SSE 切换；Batch 6/7/8 未动。
