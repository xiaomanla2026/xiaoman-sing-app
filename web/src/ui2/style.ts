/**
 * 新框架样式（ui2）：不继承任何 sl- 类，整套独立。
 * 命名前缀 xm-；颜色变量只在 .xm-root 上定义，靠 .xm-night 覆盖。
 */
export const CSS = `
.xm-root {
  --ink: #1e3466;
  /* 2026-12-17: 浅色主题次要文字对比度偏低（.62≈3.6:1、.38≈2.1:1 < 4.5:1）；调深到 .78（≈5.5:1）/ .72（≈4.7:1） */
  --ink-2: rgba(30, 52, 102, .78);
  --ink-3: rgba(30, 52, 102, .72);
  --sky: #3d8bff;
  --sky-2: #79c6ff;
  --accent: #25306e;
  --accent-2: #3c4a9c;
  --accent-glow: rgba(37, 48, 110, .5);
  --glass: rgba(255, 255, 255, .58);
  --line: rgba(30, 52, 102, .12);
  --panel: rgba(248, 251, 255, .68);
  --panel-2: rgba(236, 244, 255, .52);
  --panel-hover: rgba(255, 255, 255, .84);
  --accent-soft: rgba(61, 139, 255, .12);
  --ok: #1f7a52;
  --ease: cubic-bezier(.22, 1, .36, 1);
  position: relative; height: 100%; width: 100%; overflow: hidden; overflow: clip; isolation: isolate;
  color: var(--ink); background: #dcebfb;
  font-family: "HarmonyOS Sans SC", "PingFang SC", "Microsoft YaHei UI", "Microsoft YaHei", system-ui, sans-serif;
  -webkit-font-smoothing: antialiased; container-type: inline-size;
}
.xm-root *, .xm-root *::before, .xm-root *::after { box-sizing: border-box; corner-shape: round; }
:where(.xm-root) button { font: inherit; color: inherit; background: none; border: 0; padding: 0; cursor: pointer; }
:where(.xm-root) input { font: inherit; color: inherit; }

.xm-night {
  --ink: #e9f1ff;
  --ink-2: rgba(222, 234, 255, .66);
  --ink-3: rgba(222, 234, 255, .64);
  --sky: #7cc4ff;
  --sky-2: #a8e0ff;
  --accent: #4a5f9e;
  --accent-2: #5f74b8;
  --accent-glow: rgba(74, 95, 158, .55);
  --glass: rgba(255, 255, 255, .07);
  --line: rgba(160, 200, 255, .16);
  --panel: rgba(26, 40, 78, .64);
  --panel-2: rgba(20, 32, 64, .48);
  --panel-hover: rgba(38, 56, 104, .72);
  --accent-soft: rgba(124, 196, 255, .14);
  --ok: #84d9a8;
  background: #0b1226;
}

/* 背景：模糊场景 */
.xm-bg { position: absolute; inset: -4%; z-index: -1; background-color: #dcebfb; background-position: center; background-size: cover; }
.xm-view-library .xm-bg { filter: brightness(.6) saturate(1.06); transform: none; }
.xm-bg::after { content: ''; position: absolute; inset: 0; background: linear-gradient(180deg, rgba(246,250,255,.10) 0%, rgba(246,250,255,0) 42%, rgba(238,246,255,.42) 100%); }
.xm-night .xm-bg { background-color: #0b1226; }
/* 深色主题下原生下拉/输入框的 option 别发白 */
.xm-night select, .xm-night input, .xm-night textarea { color-scheme: dark; }
.xm-night option { background: #1a2340; color: #e9f1ff; }
.xm-night .xm-bg::after { background: linear-gradient(180deg, rgba(6,10,26,.12) 0%, rgba(6,10,26,0) 40%, rgba(6,10,26,.58) 100%); }

/* 页面堆叠 */
.xm-views { position: absolute; inset: 0; }
.xm-pane { position: absolute; inset: 0; transition: transform .8s var(--ease), opacity .6s var(--ease); }
.xm-view-library .xm-pane-now { transform: scale(1.03); opacity: 0; pointer-events: none; }
.xm-view-now .xm-pane-lib { transform: scale(.98); opacity: 0; pointer-events: none; }

/* 通用按钮 */
.xm-btn {
  display: inline-flex; align-items: center; justify-content: center; gap: 6px;
  height: 36px; padding: 0 16px; border-radius: 999px;
  color: var(--ink); background: color-mix(in srgb, var(--accent) 20%, var(--glass));
  border: 1.5px solid var(--accent); box-sizing: border-box;
  backdrop-filter: blur(10px); font-size: 13px; font-weight: 600; white-space: nowrap;
  transition: background .2s var(--ease), transform .2s var(--ease);
}
.xm-btn:hover:not(:disabled) { background: color-mix(in srgb, var(--accent) 30%, var(--glass)); }
.xm-btn:active:not(:disabled) { transform: scale(.97); }
.xm-btn:disabled, .xm-vchip-main:disabled, .xm-vchip-x:disabled, .xm-seg button:disabled { opacity: .5; cursor: default; }
.xm-btn-primary { color: #fff; background: var(--accent); box-shadow: 0 8px 18px -12px var(--accent-glow); }
.xm-btn-sm { height: 30px; padding: 0 12px; font-size: 12px; }
.xm-btn-ghost { background: transparent; box-shadow: none; }
.xm-btn-ghost:hover { background: color-mix(in srgb, var(--glass) 60%, transparent); }
/* 收起/展开这类文字按钮也用主题色，别用灰色说明字 */
.xm-toggle {
  color: var(--ink); font-weight: 600; cursor: pointer;
  display: inline-flex; align-items: center; height: 26px; padding: 0 12px; border-radius: 999px;
  background: color-mix(in srgb, var(--accent) 18%, var(--glass));
  box-shadow: inset 0 0 0 1px var(--accent);
}
.xm-toggle:hover { background: color-mix(in srgb, var(--accent) 18%, transparent); }

/* 输入 */
.xm-input {
  height: 36px; padding: 0 14px; border-radius: 999px;
  background: var(--glass); box-shadow: 0 0 0 1px var(--line); backdrop-filter: blur(10px);
  color: var(--ink); font-size: 13px; outline: none; min-width: 0;
}
.xm-input::placeholder { color: var(--ink-3); }
.xm-input:focus { box-shadow: 0 0 0 1px var(--sky), 0 0 0 4px color-mix(in srgb, var(--sky) 20%, transparent); }

/* 歌库页 */
.xm-lib { position: absolute; inset: 0; overflow-y: auto; padding-bottom: 132px; }
.xm-lib-hero {
  position: relative; height: 34vh; min-height: 210px; max-height: 340px; margin: 14px 22px 0;
  border-radius: 28px; overflow: hidden; background: #cfe4fa right center / cover no-repeat;
  box-shadow: 0 16px 40px -34px rgba(0,0,0,.45), inset 0 0 0 1px var(--line);
}
.xm-night .xm-lib-hero { background-color: #0b1226; box-shadow: inset 0 0 0 1px rgba(160,200,255,.14); }
.xm-lib-hero::before { content: ''; position: absolute; inset: 0; background: linear-gradient(270deg, rgba(10,16,38,0) 48%, rgba(10,16,38,.52) 66%, rgba(10,16,38,.86) 86%); }
.xm-hero-copy { position: absolute; left: 5%; top: 50%; transform: translateY(-50%); text-align: left; color: #fff; max-width: 54%; }
.xm-hero-kicker { font-size: 12px; letter-spacing: .14em; opacity: .8; }
.xm-hero-title { margin: 10px 0 6px; font-size: clamp(20px, 2.5vw, 33px); font-weight: 800; letter-spacing: -.02em; line-height: 1.22; }
.xm-hero-sub { font-size: 13px; opacity: .82; }
.xm-hero-actions { margin-top: 16px; display: flex; gap: 10px; justify-content: flex-end; flex-wrap: wrap; }

.xm-lib-head { position: relative; z-index: 2; display: flex; align-items: center; gap: 10px; flex-wrap: wrap; padding: 18px 26px 12px; }
.xm-lib-title { font-size: 20px; font-weight: 800; letter-spacing: -.01em; margin-right: auto; }
.xm-lib-count { font-size: 13px; font-weight: 500; color: var(--ink-2); }
.xm-sort { padding: 6px 10px; border-radius: 999px; font-size: 12px; color: var(--ink-2); background: var(--glass); border: 1px solid var(--line); cursor: pointer; flex: none; }
.xm-lib-search { flex: 0 1 260px; min-width: 160px; max-width: 260px; margin-left: auto; padding: 7px 12px; border-radius: 999px; font-size: 13px; }
.xm-seg { display: inline-flex; padding: 3px; border-radius: 999px; background: var(--glass); box-shadow: inset 0 0 0 1px var(--line); }
.xm-seg button { height: 28px; padding: 0 14px; border-radius: 999px; font-size: 12px; font-weight: 600; color: var(--ink-2); }
.xm-seg button.is-on { background: var(--ink); color: #fff; }
.xm-night .xm-seg button.is-on { background: #e9f1ff; color: #10162a; }

.xm-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(148px, 1fr)); gap: 18px 16px; padding: 4px 26px 30px; }
.xm-card { position: relative; text-align: left; }
.xm-card-cover {
  display: block; width: 100%; position: relative; aspect-ratio: 1; border-radius: 16px; overflow: hidden; background: #e7f1ff center / cover no-repeat;
  box-shadow: 0 16px 30px -18px rgba(0,0,0,.5), 0 0 0 1px var(--line);
  transition: transform .3s var(--ease);
}
.xm-night .xm-card-cover { background-color: #131d3a; box-shadow: 0 16px 30px -18px rgba(0,0,0,.8), 0 0 0 1px rgba(160,200,255,.14); }
.xm-card:hover .xm-card-cover { transform: translateY(-3px) scale(1.02); }
.xm-card-title { margin-top: 9px; font-size: 13px; font-weight: 700; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-card-sub { margin-top: 3px; font-size: 11px; color: var(--ink-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-card-tag { position: absolute; left: 8px; top: 8px; padding: 2px 8px; border-radius: 999px; background: rgba(10,16,38,.55); color: #dbe9ff; font-size: 10px; font-weight: 600; backdrop-filter: blur(6px); }
.xm-card-del {
  position: absolute; right: 8px; top: 8px; width: 32px; height: 32px; border-radius: 50%;
  display: grid; place-items: center; font-size: 15px; line-height: 1;
  background: rgba(10,16,38,.62); color: #fff; backdrop-filter: blur(6px);
}
.xm-card-del:hover, .xm-card-del:focus-visible { background: #e5484d; }
.xm-card-redo {
  position: absolute; right: 46px; top: 8px; width: 32px; height: 32px; border-radius: 50%;
  display: grid; place-items: center; font-size: 15px; line-height: 1;
  background: rgba(10,16,38,.62); color: #fff; backdrop-filter: blur(6px);
}
.xm-card-redo:hover, .xm-card-redo:focus-visible { background: var(--accent); }
.xm-play {
  position: absolute; right: 8px; bottom: 8px; width: 34px; height: 34px; border-radius: 50%;
  display: grid; place-items: center; color: #fff; background: rgba(10,16,38,.55); backdrop-filter: blur(8px);
  opacity: 0; transform: translateY(4px); transition: opacity .25s var(--ease), transform .25s var(--ease);
}
.xm-card:hover .xm-play, .xm-card:focus-within .xm-play { opacity: 1; transform: none; }

/* 空态 */
.xm-empty { padding: 40px 26px; color: var(--ink-2); font-size: 13px; }
.xm-empty b { color: var(--ink); }

/* 播放页 */
.xm-now { position: absolute; inset: 0; overflow: hidden; }
.xm-scene { position: absolute; inset: 0; background: #cfe4fa 50% 12% / cover no-repeat;  background-position: 100% 50%; }
.xm-night .xm-scene { background-color: #08122a; }
.xm-scene::after { content: ''; position: absolute; inset: 0; background: radial-gradient(120% 80% at 70% 30%, transparent 40%, rgba(0,10,30,.25)); }
.xm-now-top { position: absolute; top: 14px; left: 18px; right: 18px; display: flex; align-items: center; gap: 10px; z-index: 3; }
.xm-now-song { margin-left: auto; text-align: right; color: #fff; }
.xm-now-song b { display: block; font-size: 15px; }
.xm-now-song span { font-size: 12px; opacity: .75; }

/* 歌词 */
.xm-lyrics {
  position: absolute; inset: 0; display: flex; align-items: center; justify-content: flex-start;
  padding: 0 60% 0 7%; pointer-events: none; z-index: 2;
  font-family: "LXGW WenKai", "STKaiti", "KaiTi", "Kaiti SC", "Songti SC", serif;
  letter-spacing: .02em;
}
.xm-lyrics-in { width: 100%; max-width: min(760px, 64vw); max-height: 70%; overflow: hidden; text-align: left; }
.xm-line {
  font-size: clamp(18px, 2.6vw, 44px); font-weight: 700; line-height: 1.55;
  color: rgba(255,255,255,.55); text-shadow: 0 1px 2px rgba(0,10,30,.6);
  transition: color .4s var(--ease), opacity .4s var(--ease), transform .4s var(--ease);
  padding: 2px 0; white-space: pre-wrap;
}
.xm-line.is-current { color: #fff; transform: translateX(4px); text-shadow: 0 0 8px rgba(140,200,255,.9), 0 0 22px rgba(60,150,255,.65); }
.xm-night .xm-line { color: rgba(200,222,255,.5); }
.xm-night .xm-line.is-current { color: #fff; text-shadow: 0 0 6px rgba(120,220,255,.9), 0 0 18px rgba(60,160,255,.75); }

/* 播放控制条 */
.xm-ctl {
  position: absolute; left: 50%; bottom: 22px; transform: translateX(-50%);
  width: min(760px, calc(100% - 40px)); z-index: 4;
  display: flex; align-items: center; gap: 14px;
  padding: 12px 18px; border-radius: 22px;
  background: rgba(12, 20, 44, .42); backdrop-filter: blur(18px); color: #eaf3ff;
  box-shadow: 0 18px 40px -20px rgba(0,0,0,.7), inset 0 0 0 1px rgba(180,210,255,.16);
}
.xm-ctl-btn { width: 36px; height: 36px; border-radius: 50%; display: grid; place-items: center; color: #eaf3ff; }
.xm-ctl-btn:hover { background: rgba(255,255,255,.1); }
.xm-ctl-main { width: 44px; height: 44px; background: var(--accent); }
.xm-ctl-main:hover { background: var(--accent-2); }
.xm-ctl-time { font-size: 11px; opacity: .8; min-width: 36px; text-align: center; font-variant-numeric: tabular-nums; }
.xm-ctl-vol { display: flex; align-items: center; gap: 4px; margin-left: 4px; }
.xm-vol { width: 72px; height: 16px; accent-color: var(--accent); cursor: pointer; }
.xm-bar { flex: 1; height: 22px; display: flex; align-items: center; cursor: pointer; }
.xm-bar-track { position: relative; width: 100%; height: 4px; border-radius: 999px; background: rgba(220,232,255,.22); overflow: hidden; transition: height .18s ease, background .18s ease; }
.xm-bar:hover .xm-bar-track, .xm-bar.is-dragging .xm-bar-track { height: 5px; background: rgba(220,232,255,.30); }
.xm-bar-fill { position: absolute; inset: 0 auto 0 0; width: 0; background: linear-gradient(90deg, var(--accent-2), var(--accent)); border-radius: 999px; transition: width .25s linear; }
.xm-bar-fill::after { content:''; position:absolute; right:0; top:0; bottom:0; width:8px; background: linear-gradient(90deg, transparent, rgba(255,255,255,.55)); border-radius: 999px; }
.xm-bar.is-dragging .xm-bar-fill, .xm-mini-bar.is-dragging .xm-bar-fill { transition: none; }
@media (prefers-reduced-motion: reduce) { .xm-bar-fill { transition: none; } .xm-bar-track { transition: none; } }

/* 歌库还是空的：把「学一首」托起来，别让人不知道从哪开始 */
.xm-learn-hint { animation: xm-hint-pulse 2s ease-in-out infinite; }
@keyframes xm-hint-pulse {
  0%, 100% { box-shadow: 0 0 0 0 rgba(255, 138, 46, .55); transform: scale(1); }
  50% { box-shadow: 0 0 0 9px rgba(255, 138, 46, 0), 0 6px 22px -6px rgba(255, 120, 20, .65); transform: scale(1.04); }
}
.xm-lib-nudge {
  display: flex; align-items: center; gap: 10px; margin: 10px 0 2px;
  padding: 10px 14px; border-radius: 14px;
  background: linear-gradient(90deg, rgba(255, 138, 46, .16), rgba(255, 138, 46, .04));
  border: 1px solid rgba(255, 138, 46, .35); color: inherit; font-size: 13px;
}
.xm-lib-nudge b { color: #e4720f; }
.xm-lib-nudge button { margin-left: auto; }

/* 迷你条（与播放条并行存在，在库页也能看到） */
.xm-mini {
  /* 右边留出桌宠的位置：桌宠常驻右下角，播放条铺满会把它挡住 */
  position: absolute; left: 22px; right: 320px; bottom: 16px; z-index: 5;
  display: flex; align-items: center; gap: 12px; padding: 10px 14px; border-radius: 18px;
  background: rgba(12, 20, 44, .5); backdrop-filter: blur(16px); color: #eaf3ff;
  box-shadow: 0 18px 40px -22px rgba(0,0,0,.7), inset 0 0 0 1px rgba(180,210,255,.14);
}
@media (max-width: 900px) { .xm-mini { right: 22px; } }
.xm-mini-cover { width: 40px; height: 40px; border-radius: 10px; background: #1a2a4f center / cover no-repeat; flex: none; }
.xm-mini-text { min-width: 0; flex: 1 1 auto; overflow: hidden; }
.xm-mini-text b { display: block; font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-mini-text span { display: block; font-size: 11px; opacity: .7; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-mini-bar { flex: 1 1 80px; min-width: 60px; height: 16px; display: flex; align-items: center; cursor: pointer; }
.xm-mini-bar .xm-bar-track { height: 3px; }
/* 窄窗口：先保封面和标题，进度条和多余按钮让位，不要挤成竖排 */
@media (max-width: 660px) {
  .xm-mini { gap: 8px; padding: 8px 10px; }
  .xm-mini-bar { display: none; }
  .xm-mini .xm-ctl-btn { display: none; }
  .xm-mini .xm-ctl-btn.xm-ctl-main { display: inline-flex; }
  .xm-mini-cover { width: 32px; height: 32px; }
}

/* 浮层、面板 */
.xm-overlay { position: absolute; inset: 0; z-index: 20; pointer-events: none; display: flex; align-items: center; justify-content: center; }
.xm-overlay > * { pointer-events: auto; }
.xm-scrim { position: absolute; inset: 0; background: rgba(6, 12, 28, .45); backdrop-filter: blur(2px); }
.xm-drawer {
  position: relative; margin: 16px;
  width: min(720px, calc(100% - 32px)); max-height: calc(100% - 40px); overflow-y: auto;
  padding: 22px 22px 18px; border-radius: 26px;
  background: linear-gradient(180deg, #f8fbff 0%, #eef5ff 100%); color: #1e3466;
  box-shadow: 0 40px 80px -40px rgba(0,0,0,.5), inset 0 0 0 1px rgba(30,52,102,.1);
}
.xm-night .xm-drawer { background: linear-gradient(180deg, #101c3a 0%, #0b1328 100%); color: #e9f1ff; box-shadow: 0 40px 80px -40px rgba(0,0,0,.8), inset 0 0 0 1px rgba(160,200,255,.18); }
.xm-drawer-head { display: flex; align-items: center; gap: 10px; margin-bottom: 6px; }
.xm-drawer-title { font-size: 18px; font-weight: 800; }
.xm-drawer-ver { font-size: 11px; opacity: .5; font-weight: 600; }
.xm-drawer-sub { font-size: 12px; color: var(--ink-2); margin-bottom: 14px; }
.xm-x { margin-left: auto; width: 28px; height: 28px; border-radius: 50%; display: grid; place-items: center; font-size: 15px; color: var(--ink-2); }
.xm-x:hover { background: var(--glass); }

/* 卡片（设置面板内） */
.xm-panel { padding: 14px 16px; border-radius: 18px; background: var(--glass); box-shadow: inset 0 0 0 1px var(--line); margin-bottom: 12px; }
.xm-panel-h { display: flex; align-items: center; gap: 8px; font-size: 14px; font-weight: 700; margin-bottom: 8px; }
.xm-panel-h .xm-link { margin-left: auto; font-size: 12px; font-weight: 600; color: var(--sky); }
.xm-sub { font-size: 12px; color: var(--ink-2); line-height: 1.6; }

/* 提示条 */
.xm-warn { padding: 10px 14px; border-radius: 14px; font-size: 12px; line-height: 1.6; margin-bottom: 12px; background: rgba(240, 160, 60, .14); color: #8a5a10; box-shadow: inset 0 0 0 1px rgba(240,160,60,.28); }
.xm-night .xm-warn { color: #ffd291; background: rgba(240,160,60,.12); }
.xm-warn.is-bad { background: rgba(229, 72, 77, .12); color: #a3262a; box-shadow: inset 0 0 0 1px rgba(229,72,77,.3); }
.xm-tour { position: fixed; inset: 0; z-index: 60; display: flex; align-items: center; justify-content: center; padding: 24px; background: rgba(12, 16, 32, .46); backdrop-filter: blur(6px); }
.xm-tour-card { width: min(720px, 94vw); max-height: 88vh; overflow: auto; padding: 26px 30px 22px; border-radius: 22px; background: #fff; color: #24304a; box-shadow: 0 24px 60px rgba(10, 16, 32, .28); line-height: 1.75; }
.xm-tour-h { font-size: 20px; font-weight: 700; letter-spacing: .3px; }
.xm-tour-lead { margin: 6px 0 4px; font-size: 13px; color: #5a6784; }
.xm-tour-sec { margin: 18px 0 6px; font-size: 14px; font-weight: 700; color: #2f3f74; }
.xm-tour-p { margin: 0; font-size: 13px; color: #3d4863; }
.xm-tour-list { margin: 0; padding-left: 20px; font-size: 13px; color: #3d4863; }
.xm-tour-list li { margin: 4px 0; }
.xm-tour-list code { padding: 1px 6px; border-radius: 6px; background: rgba(47, 63, 116, .09); font-size: 12px; }
.xm-tour-ok { margin-top: 22px; width: 100%; padding: 12px; border: 0; border-radius: 14px; background: var(--accent, #2f3f74); color: #fff; font-size: 14px; font-weight: 600; cursor: pointer; }
.xm-tour-ok:hover { filter: brightness(1.06); }
.xm-tour-list { font-size: 13px; }
.xm-tour-sec + .xm-tour-p { margin-top: -2px; }
.xm-tour-foot { margin-top: 8px; text-align: center; font-size: 11px; color: #8a94ab; }
.xm-tour-steps { display: flex; align-items: center; gap: 6px; margin-top: 8px; }
.xm-tour-dot { width: 22px; height: 22px; border-radius: 50%; display: inline-flex; align-items: center; justify-content: center; font-size: 12px; font-weight: 700; color: #8a94ab; background: rgba(47, 63, 116, .1); }
.xm-tour-dot.is-on { color: #fff; background: var(--accent, #2f3f74); }
.xm-tour-stepn { margin-left: 8px; font-size: 12px; color: #8a94ab; }
.xm-tour-nav { display: flex; justify-content: space-between; gap: 10px; margin-top: 22px; }
.xm-tour-btn { padding: 10px 18px; border: 1px solid rgba(47, 63, 116, .25); border-radius: 12px; background: transparent; color: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
.xm-tour-btn.is-primary { border: 0; background: var(--accent, #2f3f74); color: #fff; }
.xm-tour-btn:hover { filter: brightness(1.06); }
.xm-night .xm-tour-dot { background: rgba(120, 150, 255, .16); color: #aab6d2; }
.xm-night .xm-tour-dot.is-on { background: var(--accent, #2f3f74); color: #fff; }
.xm-night .xm-tour-btn { border-color: rgba(170, 182, 210, .35); }
.xm-night .xm-tour { background: rgba(4, 7, 16, .62); }
.xm-night .xm-tour-card { background: #141a2b; color: #dfe6f6; box-shadow: 0 24px 60px rgba(0, 0, 0, .55); }
.xm-night .xm-tour-lead, .xm-night .xm-tour-list, .xm-night .xm-tour-p { color: #aab6d2; }
.xm-night .xm-tour-sec { color: #cfe0ff; }
.xm-night .xm-tour-list code { background: rgba(120, 150, 255, .16); }
.xm-warn.is-tip { background: rgba(47, 63, 116, .08); color: #2f3f74; box-shadow: inset 0 0 0 1px rgba(47,63,116,.18); }
.xm-night .xm-warn.is-tip { background: rgba(120, 150, 255, .12); color: #cfe0ff; box-shadow: inset 0 0 0 1px rgba(120,150,255,.25); }
.xm-night .xm-warn.is-bad { color: #ffb4b6; }

/* toast */
.xm-toast {
  position: absolute; left: 50%; bottom: 92px; transform: translateX(-50%);
  max-width: min(620px, calc(100% - 40px)); padding: 10px 16px; border-radius: 999px;
  background: rgba(12,20,44,.82); color: #eaf3ff; font-size: 12px; text-align: center;
  box-shadow: 0 16px 32px -18px rgba(0,0,0,.7); z-index: 30;
}

/* 滚动条 */
.xm-root ::-webkit-scrollbar { width: 10px; height: 10px; }
.xm-root ::-webkit-scrollbar-thumb { border-radius: 999px; background: color-mix(in srgb, var(--ink) 18%, transparent); }
.xm-root ::-webkit-scrollbar-thumb:hover { background: color-mix(in srgb, var(--ink) 30%, transparent); }
.xm-root ::-webkit-scrollbar-track { background: transparent; }
/* 学歌抽屉 */
.xm-learn { width: min(780px, calc(100% - 32px)); }
.xm-tabs { margin-bottom: 14px; }
.xm-searchrow { display: flex; gap: 8px; margin-bottom: 14px; }
.xm-searchrow .xm-input { flex: 1; min-width: 0; }
.xm-hits { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 12px; }
.xm-hit-cover { position: relative; height: 88px; border-radius: 12px; background: #dfeaf8 center / cover no-repeat; overflow: hidden; box-shadow: inset 0 0 0 1px var(--line); }
.xm-night .xm-hit-cover { background-color: #131d3a; }
.xm-hit-cover span { position: absolute; left: 6px; bottom: 6px; padding: 1px 7px; border-radius: 999px; font-size: 10px; background: rgba(10,16,38,.6); color: #dbe9ff; backdrop-filter: blur(6px); }
.xm-hit-title { margin-top: 7px; font-size: 12px; font-weight: 700; line-height: 1.35; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
.xm-hit-sub { margin-top: 2px; font-size: 11px; color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.xm-hit-btn { width: 100%; margin-top: 6px; }
.xm-browse-dir { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--ink-2); margin-bottom: 8px; }
.xm-browse-dir span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-browse-list { display: flex; flex-direction: column; gap: 2px; max-height: min(54vh, 520px); overflow-y: auto; padding: 6px; background: #ffffff; border-radius: 14px; box-shadow: inset 0 0 0 1px var(--line); }
.xm-night .xm-browse-list { background: #0d1730; }
.xm-browse-item { text-align: left; min-height: 44px; padding: 10px 14px; border-radius: 9px; font-size: 15px; font-weight: 500; line-height: 1.6; font-family: "Microsoft YaHei UI", "Microsoft YaHei", system-ui, sans-serif; color: var(--ink); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-browse-item:hover { background: rgba(61, 139, 255, .1); }
.xm-night .xm-browse-item { color: #e9f1ff; }
.xm-night .xm-browse-item:hover { background: rgba(124, 196, 255, .12); }
.xm-jobs { display: flex; flex-direction: column; gap: 8px; }
.xm-job { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: 14px; background: var(--glass); box-shadow: inset 0 0 0 1px var(--line); }
.xm-job-cover { width: 40px; height: 40px; border-radius: 10px; flex: none; background: #dfeaf8 center / cover no-repeat; }
.xm-night .xm-job-cover { background-color: #131d3a; }
.xm-job-text { flex: 1; min-width: 0; }
.xm-job-title { font-size: 13px; font-weight: 700; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-job-sub { font-size: 11px; color: var(--ink-2); margin-top: 2px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-job-bar { margin-top: 6px; height: 4px; border-radius: 999px; background: rgba(128,160,220,.25); overflow: hidden; }
.xm-job-bar i { display: block; height: 100%; border-radius: 999px; background: linear-gradient(90deg, var(--accent-2), var(--accent)); transition: width .3s var(--ease); }
.xm-field { display: block; margin-bottom: 12px; }
.xm-field span { display: block; font-size: 11px; color: var(--ink-2); margin-bottom: 5px; }
.xm-field .xm-input { width: 100%; }
.xm-modal-actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 4px; }
.xm-learnbar { display: flex; align-items: center; gap: 12px; margin: 10px 26px 0; padding: 9px 14px; border: none; border-radius: 12px; background: rgba(255,255,255,.86); backdrop-filter: blur(8px); box-shadow: inset 0 0 0 1px rgba(40,90,190,.14); cursor: pointer; text-align: left; width: calc(100% - 52px); position: sticky; top: 8px; z-index: 6; }
.xm-night .xm-learnbar { background: rgba(16,24,54,.72); box-shadow: inset 0 0 0 1px rgba(160,200,255,.18); }
.xm-learnbar-text { font-size: 12.5px; font-weight: 600; color: var(--ink); white-space: nowrap; }
.xm-learnbar-track { flex: 1; height: 5px; border-radius: 999px; background: rgba(120,160,230,.25); overflow: hidden; }
.xm-learnbar-track i { display: block; height: 100%; border-radius: 999px; background: linear-gradient(90deg,#3b74e8,#6ea8ff); transition: width .4s ease; }
.xm-pill { position: absolute; top: 14px; right: 18px; z-index: 8; padding: 7px 14px; border-radius: 999px; background: rgba(12,20,44,.62); color: #eaf3ff; font-size: 11px; font-weight: 600; backdrop-filter: blur(10px); box-shadow: inset 0 0 0 1px rgba(180,210,255,.16); }
.xm-pill:hover { background: rgba(20,34,70,.8); }
/* 学歌设置 */
.xm-studio { width: min(780px, calc(100% - 32px)); }
.xm-big { width: 100%; margin-top: 10px; padding: 12px 16px; font-size: 14px; }
.xm-needs { display: flex; flex-direction: column; gap: 6px; margin-bottom: 4px; }
.xm-need { display: flex; align-items: center; gap: 8px; font-size: 13px; }
.xm-need i { width: 8px; height: 8px; border-radius: 50%; background: #f0a03c; flex: none; }
.xm-need em { font-style: normal; color: var(--ink-3); font-size: 11px; margin-left: auto; }
.xm-steps { margin-top: 12px; display: flex; flex-direction: column; gap: 6px; }
.xm-step { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--ink-2); flex-wrap: wrap; }
.xm-step i { width: 7px; height: 7px; border-radius: 50%; background: #b9c8e2; flex: none; }
.xm-step i.is-running { background: var(--accent); animation: xm-pulse 1.2s infinite; }
.xm-step i.is-done { background: #2fbf71; }
.xm-step i.is-failed { background: #e5484d; }
.xm-step span { color: var(--ink-3); font-size: 11px; }
@keyframes xm-pulse { 50% { opacity: .4; } }
.xm-voices { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 4px; }
.xm-voice { padding: 7px 12px; border-radius: 999px; font-size: 12px; background: var(--glass); box-shadow: inset 0 0 0 1px var(--line); }
.xm-voice.is-on { background: var(--sky); color: #fff; }
.xm-pathrow { display: flex; gap: 8px; margin-top: 8px; align-items: center; }
.xm-pathrow .xm-input { flex: 1; min-width: 0; }
.xm-pathrow .xm-btn { flex: none; }
.xm-drop { display: block; margin-top: 10px; padding: 10px 14px; border-radius: 14px; border: 1px dashed var(--line); text-align: center; font-size: 12px; color: var(--ink-2); cursor: pointer; }
.xm-drop:hover { border-color: var(--sky); color: var(--sky); }
.xm-drop input { display: none; }
/* 货架按用途分组 */
.xm-model-group { margin-bottom: 16px; }
.xm-model-group-h { display: flex; align-items: baseline; gap: 8px; margin: 4px 0 8px; }
.xm-model-group-h b { font-size: 13px; color: var(--ink); font-weight: 700; }
.xm-models { display: flex; flex-direction: column; gap: 8px; margin-top: 10px; }
.xm-model { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: 12px; background: var(--glass); box-shadow: inset 0 0 0 1px var(--line); }
.xm-model-text { flex: 1; min-width: 0; }
.xm-model-name { font-size: 13px; font-weight: 700; }
.xm-model-name em { font-style: normal; font-weight: 400; font-size: 11px; color: var(--ink-3); }
.xm-model-name em.xm-model-size { font-size: 12px; color: var(--ink-2); }
.xm-model-note { font-size: 11px; color: var(--ink-2); margin-top: 2px; }
.xm-model-ok { font-size: 11px; color: #2f9e5f; flex: none; }
.xm-train-head { display: flex; justify-content: space-between; align-items: center; cursor: pointer; }
.xm-corpus { margin-top: 12px; padding: 10px 12px; border: 1px solid rgba(61,139,255,.22); border-radius: 12px; }
.xm-night .xm-corpus { border-color: rgba(124,196,255,.18); background: rgba(10,18,40,.5); }
.xm-corpus-h { font-size: 12px; font-weight: 600; margin-bottom: 8px; }
.xm-corpus-tabs { display: flex; gap: 6px; flex-wrap: wrap; }
.xm-corpus-src { margin-top: 8px; min-height: 40px; resize: vertical; line-height: 1.5; font-size: 12px; }
.xm-row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
.xm-path { margin: 0; flex: 1; min-width: 120px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; opacity: .85; }
.xm-pick { width: min(560px, 92vw); max-height: 82vh; display: flex; flex-direction: column; }
.xm-pick-bar { display: flex; gap: 8px; align-items: center; margin: 8px 0; }
.xm-pick-list { border: 1px solid rgba(127,127,127,.28); border-radius: 10px; max-height: 46vh; overflow: auto; padding: 4px; }
.xm-pick-item.is-on { background: color-mix(in srgb, var(--accent) 22%, transparent); border-color: color-mix(in srgb, var(--accent) 45%, transparent); }
.xm-pick-item { display: flex; gap: 8px; align-items: center; width: 100%; text-align: left; background: none; border: 0; padding: 7px 8px; border-radius: 8px; color: inherit; cursor: pointer; font: inherit; }
.xm-pick-item:hover { background: rgba(127,127,127,.16); }
.xm-pick-foot { display: flex; gap: 8px; justify-content: flex-end; margin-top: 10px; }
/* 选歌器：常用位置卡片 + 文件夹卡片 */
.xm-place-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; max-height: 46vh; overflow: auto; padding: 2px; }
.xm-place-card { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; padding: 12px 14px; border-radius: 12px; background: var(--glass); box-shadow: inset 0 0 0 1px var(--line); border: 0; cursor: pointer; color: inherit; font: inherit; text-align: left; min-width: 0; }
.xm-place-card:hover { background: rgba(61,139,255,.08); }
.xm-place-ico { font-size: 18px; }
.xm-place-name { font-size: 14px; font-weight: 600; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-place-sub { font-size: 12px; color: var(--ink-3); }
.xm-crumb-bar { display: flex; align-items: center; gap: 8px; margin: 8px 0; }
.xm-crumb-now { font-size: 13px; color: var(--ink-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-pick-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
.xm-pick-card { display: flex; align-items: center; gap: 8px; padding: 10px 12px; border-radius: 10px; background: var(--glass); box-shadow: inset 0 0 0 1px var(--line); border: 0; cursor: pointer; color: inherit; font: inherit; text-align: left; min-width: 0; }
.xm-pick-card:hover { background: rgba(61,139,255,.08); }
.xm-pick-card-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-btn.is-on { background: rgba(61,139,255,.18); border-color: rgba(61,139,255,.45); }
/* 高级设置 */
.xm-chain { display: flex; flex-direction: column; gap: 6px; margin-top: 10px; }
.xm-link { display: flex; align-items: center; gap: 8px; padding: 8px 10px; border-radius: 10px; background: var(--glass); box-shadow: inset 0 0 0 1px var(--line); cursor: pointer; }
.xm-link-now { margin-left: auto; font-size: 12px; color: var(--ink-2); }
.xm-link-n { width: 18px; height: 18px; border-radius: 50%; background: var(--sky); color: #fff; font-size: 11px; display: flex; align-items: center; justify-content: center; flex: none; }
.xm-link-name { font-size: 13px; font-weight: 600; flex: none; }
.xm-link-ctl { margin-left: auto; }
.xm-link-fixed { font-size: 12px; color: var(--ink-3); }
.xm-link-ops { display: flex; gap: 4px; }
.xm-mini-btn { width: 24px; height: 24px; border-radius: 7px; font-size: 12px; background: transparent; color: var(--ink-2); }
.xm-mini-btn:hover { background: var(--glass); }
.xm-link-ctl select, .xm-key select { padding: 5px 8px; border-radius: 8px; font-size: 12px; background: #fff; color: var(--ink); border: 1px solid var(--line); }
.xm-num { width: 64px !important; padding: 5px 8px; }
.xm-chain-add { margin-top: 4px; }
.xm-chain-add select { padding: 7px 10px; border-radius: 9px; font-size: 12px; border: 1px dashed var(--line); background: transparent; color: var(--ink-2); }
.xm-path-row { display: flex; align-items: center; gap: 10px; margin-top: 8px; }
.xm-path-row > span { width: 120px; flex: none; font-size: 12px; color: var(--ink-2); }
.xm-path-row > input { flex: 1; }
.xm-switch { position: relative; display: inline-block; width: 34px; height: 20px; }
.xm-switch input { display: none; }
.xm-switch i { position: absolute; inset: 0; border-radius: 999px; background: #cfd9ea; transition: .15s; }
.xm-switch i::after { content: ''; position: absolute; top: 2px; left: 2px; width: 16px; height: 16px; border-radius: 50%; background: #fff; transition: .15s; }
.xm-switch input:checked + i { background: var(--sky); }
.xm-switch input:checked + i::after { left: 16px; }
.xm-link { cursor: pointer; }
.xm-link:focus-visible { outline: 2px solid var(--sky); outline-offset: 2px; border-radius: 10px; }
.xm-resing { position: absolute; left: 50%; bottom: 88px; transform: translateX(-50%); z-index: 40; max-width: min(680px, calc(100% - 32px)); padding: 10px 16px; border-radius: 999px; font-size: 12px; font-weight: 700; color: #2f3f74; background: color-mix(in srgb, var(--glass) 90%, transparent); backdrop-filter: blur(18px); box-shadow: 0 10px 30px -14px rgba(10,16,32,.45), inset 0 0 0 1px var(--line); pointer-events: none; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.xm-night .xm-resing { color: #dfe9ff; }
@media (prefers-reduced-motion: reduce) { .xm-resing { transition: none; } }
/* 修音页 */
.xm-edit { width: min(820px, calc(100% - 32px)); }
.xm-edit-bar { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.xm-edit-key { min-width: 34px; text-align: center; font-size: 14px; }
.xm-edit-list { display: flex; flex-direction: column; gap: 2px; margin-top: 10px; max-height: min(56vh, 560px); overflow-y: auto; padding: 6px; background: var(--glass); backdrop-filter: blur(18px) saturate(1.15); -webkit-backdrop-filter: blur(18px) saturate(1.15); border-radius: 14px; box-shadow: inset 0 0 0 1px var(--line); }
.xm-night .xm-edit-list { background: var(--glass); }
.xm-edit-row { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: 9px; cursor: pointer; font-size: 13px; }
.xm-edit-row:hover { background: rgba(61,139,255,.08); }
.xm-edit-row.is-on { background: rgba(61,139,255,.1); flex-wrap: wrap; }
.xm-edit-time { font-size: 11px; color: var(--ink-3); width: 40px; flex: none; }
.xm-edit-line { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 0 1 40%; }
.xm-edit-notes { margin-left: auto; font-size: 12px; color: var(--ink-2); font-family: "Microsoft YaHei UI", system-ui, sans-serif; }
.xm-edit-notes.is-out { color: #d9480f; }
.xm-edit-badge { font-size: 10px; padding: 2px 6px; border-radius: 999px; background: rgba(217,72,15,.12); color: #d9480f; flex: none; }
.xm-edit-ops { display: flex; gap: 6px; flex-wrap: wrap; width: 100%; margin-top: 4px; }
.xm-spark { width: 168px; height: 30px; flex: none; border-radius: 8px; background: rgba(61,139,255,.04); }
.xm-spark-band { fill: rgba(61,139,255,.12); }
.xm-spark-cap { stroke: rgba(61,139,255,.4); stroke-width: .7; stroke-dasharray: 2 2; }
.xm-spark-line { fill: none; stroke: rgba(30,60,120,.55); stroke-width: 1.2; }
.xm-spark-bad { fill: none; stroke: #e5484d; stroke-width: 1.6; }
/* 修音页 · 钢琴卷帘（2026-12-20 重做；参考 Vovious/Melodyne 的偏差着色与音符块，颜色全部走主题变量） */
.xm-edit { width: min(920px, calc(100% - 32px)); --roll-warn: #c47a12; --roll-bad: #d9480f; }
.xm-night .xm-edit { --roll-warn: #ffcf87; --roll-bad: #ff8c8c; }
.xm-edit-spacer { margin-left: auto; }
.xm-edit-bar .xm-btn-sm { min-height: 30px; }
.xm-roll-card { margin-top: 10px; padding: 10px 10px 8px; border-radius: 16px; background: var(--glass); box-shadow: inset 0 0 0 1px var(--line), 0 10px 28px rgba(30, 52, 102, .08); backdrop-filter: blur(18px) saturate(1.15); -webkit-backdrop-filter: blur(18px) saturate(1.15); }
.xm-night .xm-roll-card { box-shadow: inset 0 0 0 1px var(--line), 0 12px 30px rgba(0, 0, 0, .28); }
.xm-roll-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; flex-wrap: wrap; margin-bottom: 8px; }
.xm-roll-tools { display: flex; gap: 4px; padding: 3px; border-radius: 10px; background: var(--panel-2); box-shadow: inset 0 0 0 1px var(--line); }
.xm-tool { display: inline-flex; align-items: center; gap: 5px; padding: 5px 10px; border-radius: 8px; font-size: 12px; color: var(--ink-2); cursor: pointer; min-height: 30px; transition: background .16s ease, color .16s ease; }
.xm-tool:hover { color: var(--ink); background: var(--accent-soft); }
.xm-tool[aria-pressed="true"] { background: var(--accent); color: #fff; box-shadow: 0 2px 8px var(--accent-glow); }
.xm-tool:focus-visible { outline: 2px solid var(--sky); outline-offset: 1px; }
.xm-roll-legend { display: flex; gap: 10px; flex-wrap: wrap; font-size: 11px; color: var(--ink-3); align-items: center; }
.xm-roll-legend span { display: inline-flex; align-items: center; gap: 4px; }
.xm-roll-legend .lg { width: 9px; height: 9px; border-radius: 3px; display: inline-block; }
.xm-roll-legend .lg-good { background: var(--ok); }
.xm-roll-legend .lg-warn { background: var(--roll-warn); }
.xm-roll-legend .lg-bad { background: var(--roll-bad); }
.xm-roll-legend .lg-raw { width: 12px; height: 0; border-top: 1.5px dashed var(--ink-3); border-radius: 0; }
.xm-roll-wrap { border-radius: 14px; overflow: hidden; background: linear-gradient(180deg, rgba(61, 139, 255, .05), rgba(61, 139, 255, 0) 45%), var(--panel); box-shadow: inset 0 0 0 1px var(--line); }
.xm-roll { display: block; width: 100%; height: auto; touch-action: none; user-select: none; -webkit-user-select: none; cursor: default; outline: none; }
.xm-roll:focus-visible { box-shadow: inset 0 0 0 2px var(--sky); border-radius: 14px; }
.xm-roll-bg { fill: transparent; }
.xm-roll.tool-draw { cursor: crosshair; }
.xm-roll.tool-erase { cursor: cell; }
.xm-roll-key.is-white { fill: var(--glass); stroke: var(--line); }
.xm-roll-key.is-black { fill: rgba(30, 52, 102, .12); stroke: transparent; }
.xm-night .xm-roll-key.is-white { fill: rgba(255, 255, 255, .06); }
.xm-night .xm-roll-key.is-black { fill: rgba(0, 0, 0, .28); }
.xm-roll-keylabel { font-size: 8px; font-weight: 600; fill: var(--ink-2); font-family: system-ui, sans-serif; }
.xm-roll-keylabel.is-black { fill: var(--ink); }
.xm-roll-grid { stroke: var(--line); stroke-width: .5; opacity: .55; }
.xm-roll-grid.is-c { stroke: var(--ink-3); opacity: .35; stroke-dasharray: 2 3; }
.xm-roll-band { fill: rgba(61, 139, 255, .08); }
.xm-night .xm-roll-band { fill: rgba(124, 196, 255, .09); }
.xm-roll-raw { fill: none; stroke: var(--ink-3); stroke-width: 1.1; stroke-dasharray: 3 3; opacity: .6; }
.xm-roll-curve { fill: none; stroke: var(--sky); stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; filter: drop-shadow(0 0 3px rgba(61, 139, 255, .25)); }
.xm-roll-note { fill: var(--sky); fill-opacity: .28; stroke: var(--sky); stroke-width: 1.1; cursor: grab; transition: fill-opacity .12s ease; }
.xm-roll-note.is-good { fill: var(--ok); fill-opacity: .26; stroke: var(--ok); }
.xm-roll-note.is-warn { fill: var(--roll-warn); fill-opacity: .3; stroke: var(--roll-warn); }
.xm-roll-note.is-bad, .xm-roll-note.is-out { fill: var(--roll-bad); fill-opacity: .34; stroke: var(--roll-bad); }
.xm-roll-note.is-sel { stroke-width: 2; fill-opacity: .44; }
.xm-roll.tool-select .xm-roll-note:hover { fill-opacity: .52; }
.xm-roll.tool-draw .xm-roll-note { cursor: crosshair; }
.xm-roll-notetext { font-size: 8.5px; font-weight: 600; fill: var(--ink); pointer-events: none; opacity: .9; }
.xm-roll-drawline { fill: none; stroke: var(--roll-warn); stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; stroke-dasharray: 4 3; }
.xm-roll-sel { fill: rgba(61, 139, 255, .12); stroke: var(--sky); stroke-width: 1; stroke-dasharray: 4 3; pointer-events: none; }
.xm-roll-sel.is-dragging { fill: rgba(61, 139, 255, .18); }
.xm-roll-playhead { stroke: var(--roll-bad); stroke-width: 1.6; pointer-events: none; }
.xm-roll-tick { stroke: var(--line); stroke-width: 1; }
.xm-roll-time { font-size: 9px; font-weight: 600; fill: var(--ink-2); font-family: ui-monospace, Consolas, monospace; }
.xm-roll-bubble { fill: var(--accent); opacity: .94; }
.xm-roll-bubbletext { font-size: 11px; font-weight: 600; fill: #fff; }
.xm-night .xm-roll-bubbletext { fill: #10162a; }
.xm-roll-caption { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 7px 12px 8px; border-top: 1px solid var(--line); background: var(--panel-2); }
.xm-roll-line { font-size: 13px; font-weight: 600; color: var(--ink); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-roll-hint { font-size: 11px; color: var(--ink-2); flex: none; }
.xm-roll-selbar { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; padding-top: 8px; }
.xm-roll-seltime { font-size: 11px; color: var(--ink-2); margin-right: 2px; font-variant-numeric: tabular-nums; }
.xm-edit-list { max-height: min(28vh, 240px); margin-top: 8px; }
.xm-edit-row { padding: 6px 10px; }
.xm-edit-kind { width: 18px; height: 18px; border-radius: 50%; display: inline-flex; align-items: center; justify-content: center; font-size: 10px; font-weight: 600; background: var(--panel-2); color: var(--ink-3); flex: none; }
.xm-edit-row.is-on .xm-edit-kind { background: var(--accent); color: #fff; }
.xm-night .xm-edit-row.is-on .xm-edit-kind { color: #10162a; background: #e9f1ff; }
.xm-edit-row.is-on { background: var(--accent-soft); }
.xm-edit-row:focus-visible { outline: 2px solid var(--sky); outline-offset: -2px; border-radius: 8px; }
@media (max-width: 620px) {
  .xm-edit { width: calc(100% - 16px); }
  .xm-roll-hint { display: none; }
  .xm-roll-legend { gap: 6px; font-size: 10px; }
}

/* 2026-12-20 修音页精修：整页加实体玻璃面板提对比度；按钮/工具栏/画布统一圆角、层级与主题 token */
.xm-edit { --roll-good: #2f9e7a; --roll-warn: #c98a1c; --roll-bad: #d9534f; }
.xm-night .xm-edit { --roll-good: #7fe0c0; --roll-warn: #ffcf87; --roll-bad: #ff8c8c; }
.xm-overlay.is-embedded > .xm-drawer.xm-edit {
  max-width: 1120px; margin-top: 6px; padding: 22px 26px 36px; border-radius: 26px;
  background: linear-gradient(180deg, rgba(252, 253, 255, .95) 0%, rgba(240, 247, 255, .93) 100%);
  box-shadow: 0 32px 80px -52px rgba(10, 24, 60, .55), inset 0 0 0 1px rgba(30, 52, 102, .09);
  backdrop-filter: blur(22px) saturate(1.12); -webkit-backdrop-filter: blur(22px) saturate(1.12);
}
.xm-night .xm-overlay.is-embedded > .xm-drawer.xm-edit {
  background: linear-gradient(180deg, rgba(17, 29, 60, .96) 0%, rgba(11, 19, 40, .95) 100%);
  box-shadow: 0 32px 80px -44px rgba(0, 0, 0, .72), inset 0 0 0 1px rgba(160, 200, 255, .16);
}
.xm-overlay.is-embedded > .xm-drawer.xm-edit > .xm-btn:first-child {
  height: 32px; padding: 0 14px; margin-bottom: 12px !important; border-radius: 10px;
  background: rgba(255, 255, 255, .72); color: var(--ink); font-weight: 600; font-size: 12px;
  box-shadow: inset 0 0 0 1px rgba(30, 52, 102, .12);
}
.xm-night .xm-overlay.is-embedded > .xm-drawer.xm-edit > .xm-btn:first-child { background: rgba(255, 255, 255, .07); box-shadow: inset 0 0 0 1px rgba(160, 200, 255, .16); }
.xm-edit .xm-drawer-head { margin-bottom: 14px; }
.xm-edit .xm-drawer-title { font-size: 24px; font-weight: 800; letter-spacing: .01em; color: var(--ink); }
.xm-edit .xm-drawer-sub { color: var(--ink-2); font-size: 12.5px; margin-top: 4px !important; }

/* 顶部工具栏：一整条浅色磨砂条，按钮有底、有边、有按压反馈，主操作保持深蓝 accent */
.xm-edit-bar {
  display: flex; align-items: center; gap: 6px; flex-wrap: wrap; padding: 8px 10px; border-radius: 16px;
  background: rgba(255, 255, 255, .66);
  box-shadow: inset 0 0 0 1px rgba(30, 52, 102, .08), 0 10px 26px -26px rgba(15, 30, 70, .5);
  margin-bottom: 10px;
}
.xm-night .xm-edit-bar { background: rgba(255, 255, 255, .055); box-shadow: inset 0 0 0 1px rgba(160, 200, 255, .12), 0 10px 26px -20px rgba(0, 0, 0, .5); }
.xm-edit-bar .xm-sub { color: var(--ink-2); font-weight: 600; font-size: 12px; }
.xm-edit-bar .xm-btn {
  height: 32px; min-height: 32px; padding: 0 12px; border-radius: 10px; font-size: 12px; font-weight: 600;
  color: var(--ink); background: rgba(255, 255, 255, .78);
  box-shadow: inset 0 0 0 1px rgba(30, 52, 102, .11);
  transition: background-color .15s ease, box-shadow .15s ease, transform .12s ease;
}
.xm-edit-bar .xm-btn:hover:not(:disabled) { background: #fff; box-shadow: inset 0 0 0 1px rgba(61, 139, 255, .38), 0 6px 14px -10px rgba(61, 139, 255, .55); }
.xm-edit-bar .xm-btn:active:not(:disabled) { transform: scale(.97); }
.xm-edit-bar .xm-btn:disabled { opacity: .42; cursor: default; }
.xm-edit-bar .xm-btn-primary { color: #fff; background: var(--accent); box-shadow: 0 10px 20px -12px var(--accent-glow); }
.xm-edit-bar .xm-btn-primary:hover:not(:disabled) { color: #fff; background: var(--accent-2); box-shadow: 0 12px 22px -10px var(--accent-glow); }
.xm-edit-bar .xm-btn-primary:disabled { color: #fff; background: var(--accent); opacity: .45; }
.xm-night .xm-edit-bar .xm-btn { background: rgba(255, 255, 255, .07); color: #e9f1ff; box-shadow: inset 0 0 0 1px rgba(160, 200, 255, .16); }
.xm-night .xm-edit-bar .xm-btn:hover:not(:disabled) { background: rgba(255, 255, 255, .14); }
.xm-night .xm-edit-bar .xm-btn-primary { color: #10162a; background: #e9f1ff; box-shadow: 0 10px 22px -12px rgba(0, 0, 0, .6); }
.xm-night .xm-edit-bar .xm-btn-primary:hover:not(:disabled) { color: #10162a; background: #fff; }
.xm-edit-key {
  min-width: 40px; height: 32px; display: inline-flex; align-items: center; justify-content: center;
  border-radius: 10px; background: var(--accent-soft); color: var(--ink);
  font-size: 13px; font-weight: 800; font-variant-numeric: tabular-nums;
}
.xm-edit-spacer { flex: 1 1 8px; }

/* 卷帘卡片与工具栏 */
.xm-roll-card {
  margin-top: 0; padding: 12px 12px 10px; border-radius: 20px;
  background: rgba(255, 255, 255, .7);
  box-shadow: inset 0 0 0 1px rgba(30, 52, 102, .08), 0 18px 42px -36px rgba(15, 30, 70, .45);
  backdrop-filter: blur(20px) saturate(1.12); -webkit-backdrop-filter: blur(20px) saturate(1.12);
}
.xm-night .xm-roll-card { background: rgba(255, 255, 255, .05); box-shadow: inset 0 0 0 1px rgba(160, 200, 255, .12); }
.xm-roll-head { margin-bottom: 10px; }
.xm-roll-tools { padding: 3px; border-radius: 11px; background: rgba(236, 244, 255, .85); box-shadow: inset 0 0 0 1px rgba(30, 52, 102, .08); }
.xm-night .xm-roll-tools { background: rgba(255, 255, 255, .06); box-shadow: inset 0 0 0 1px rgba(160, 200, 255, .12); }
.xm-tool { height: 32px; padding: 0 12px; border-radius: 9px; font-size: 12px; font-weight: 600; color: var(--ink-2); gap: 6px; }
.xm-tool:hover { color: var(--ink); background: rgba(61, 139, 255, .1); }
.xm-tool[aria-pressed="true"] { color: #fff; background: var(--accent); box-shadow: 0 6px 14px -10px var(--accent-glow); }
.xm-night .xm-tool[aria-pressed="true"] { color: #10162a; background: #e9f1ff; box-shadow: none; }
.xm-roll-legend { color: var(--ink-2); font-size: 11px; font-weight: 500; gap: 12px; }
.xm-roll-legend .lg { width: 8px; height: 8px; border-radius: 50%; }
.xm-roll-legend .lg-good { background: var(--roll-good); }
.xm-roll-legend .lg-warn { background: var(--roll-warn); }
.xm-roll-legend .lg-bad { background: var(--roll-bad); }
.xm-roll-wrap {
  border-radius: 16px;
  background: linear-gradient(180deg, #f8fbff 0%, #eef5ff 100%);
  box-shadow: inset 0 0 0 1px rgba(30, 52, 102, .08);
}
.xm-night .xm-roll-wrap { background: linear-gradient(180deg, #15203e 0%, #101a32 100%); box-shadow: inset 0 0 0 1px rgba(160, 200, 255, .12); }
.xm-roll-bg { fill: transparent; }
.xm-roll-key.is-white { fill: rgba(255, 255, 255, .94); stroke: rgba(30, 52, 102, .1); }
.xm-roll-key.is-black { fill: rgba(30, 52, 102, .09); stroke: transparent; }
.xm-night .xm-roll-key.is-white { fill: rgba(255, 255, 255, .08); stroke: rgba(160, 200, 255, .12); }
.xm-night .xm-roll-key.is-black { fill: rgba(0, 0, 0, .3); }
.xm-roll-keylabel { font-size: 8px; font-weight: 700; fill: var(--ink-2); }
.xm-roll-keylabel.is-black { fill: var(--ink); }
.xm-roll-grid { stroke: rgba(30, 52, 102, .07); stroke-width: .6; opacity: 1; }
.xm-roll-grid.is-c { stroke: rgba(30, 52, 102, .18); opacity: 1; stroke-dasharray: 2 3; }
.xm-night .xm-roll-grid { stroke: rgba(160, 200, 255, .1); }
.xm-night .xm-roll-grid.is-c { stroke: rgba(160, 200, 255, .24); }
.xm-roll-band { fill: rgba(61, 139, 255, .07); }
.xm-night .xm-roll-band { fill: rgba(124, 196, 255, .09); }
.xm-roll-raw { stroke: var(--ink-2); stroke-width: 1.1; stroke-dasharray: 2.5 3.5; opacity: .5; fill: none; }
.xm-night .xm-roll-raw { stroke: rgba(190, 215, 255, .55); opacity: .55; }
.xm-roll-curve { stroke: var(--sky); stroke-width: 2.1; stroke-linejoin: round; stroke-linecap: round; filter: drop-shadow(0 1px 2px rgba(61, 139, 255, .22)); }
.xm-night .xm-roll-curve { stroke: #8ecaff; filter: drop-shadow(0 0 3px rgba(142, 202, 255, .3)); }
.xm-roll-note { fill: var(--roll-good); fill-opacity: .2; stroke: var(--roll-good); stroke-width: 1.4; cursor: grab; transition: fill-opacity .12s ease, stroke-width .12s ease; }
.xm-roll-note.is-good { fill: var(--roll-good); fill-opacity: .2; stroke: var(--roll-good); }
.xm-roll-note.is-warn { fill: var(--roll-warn); fill-opacity: .24; stroke: var(--roll-warn); }
.xm-roll-note.is-bad, .xm-roll-note.is-out { fill: var(--roll-bad); fill-opacity: .25; stroke: var(--roll-bad); }
.xm-roll-note.is-sel { stroke-width: 2.2; fill-opacity: .38; }
.xm-roll.tool-select .xm-roll-note:hover { fill-opacity: .42; }
.xm-roll-notetext { font-size: 8.5px; font-weight: 700; fill: var(--ink); opacity: .92; }
.xm-roll-sel { fill: rgba(61, 139, 255, .08); stroke: rgba(61, 139, 255, .75); stroke-width: 1.2; stroke-dasharray: 4 3; }
.xm-roll-sel.is-dragging { fill: rgba(61, 139, 255, .14); }
.xm-roll-bubble { fill: var(--accent); opacity: .96; }
.xm-roll-bubbletext { font-size: 11px; font-weight: 700; fill: #fff; }
.xm-night .xm-roll-bubbletext { fill: #10162a; }
.xm-roll-caption { padding: 9px 12px 10px; background: rgba(255, 255, 255, .55); border-top: 1px solid rgba(30, 52, 102, .08); }
.xm-night .xm-roll-caption { background: rgba(255, 255, 255, .04); border-top-color: rgba(160, 200, 255, .1); }
.xm-roll-line { font-size: 13px; font-weight: 700; color: var(--ink); }
.xm-roll-hint { font-size: 11px; color: var(--ink-2); }
.xm-roll-seltime {
  display: inline-flex; align-items: center; height: 26px; padding: 0 10px; border-radius: 999px;
  background: var(--accent-soft); color: var(--ink); font-size: 11px; font-weight: 700;
  font-variant-numeric: tabular-nums; margin-right: 2px;
}
.xm-roll-selbar { gap: 6px; padding-top: 10px; }
.xm-roll-selbar .xm-btn {
  height: 30px; padding: 0 11px; border-radius: 9px; font-size: 12px; font-weight: 600;
  color: var(--ink); background: rgba(255, 255, 255, .72);
  box-shadow: inset 0 0 0 1px rgba(30, 52, 102, .1);
  transition: background-color .15s ease, box-shadow .15s ease, transform .12s ease;
}
.xm-roll-selbar .xm-btn:hover:not(:disabled) { background: #fff; box-shadow: inset 0 0 0 1px rgba(61, 139, 255, .35); }
.xm-roll-selbar .xm-btn:active:not(:disabled) { transform: scale(.97); }
.xm-roll-selbar .xm-btn:disabled { opacity: .42; cursor: default; }
.xm-night .xm-roll-selbar .xm-btn { background: rgba(255, 255, 255, .07); color: #e9f1ff; box-shadow: inset 0 0 0 1px rgba(160, 200, 255, .16); }

/* 歌词句列表：和卷帘统一圆角/边框/层次 */
.xm-edit-list {
  max-height: min(30vh, 260px); margin-top: 10px; padding: 6px; gap: 1px; border-radius: 16px;
  background: rgba(255, 255, 255, .58); box-shadow: inset 0 0 0 1px rgba(30, 52, 102, .08);
  backdrop-filter: blur(16px); -webkit-backdrop-filter: blur(16px);
}
.xm-night .xm-edit-list { background: rgba(255, 255, 255, .045); box-shadow: inset 0 0 0 1px rgba(160, 200, 255, .12); }
.xm-edit-row { padding: 7px 10px; border-radius: 10px; font-size: 13px; color: var(--ink); gap: 10px; }
.xm-edit-row:hover { background: rgba(61, 139, 255, .08); }
.xm-edit-row.is-on { background: linear-gradient(90deg, rgba(61, 139, 255, .16), rgba(61, 139, 255, .04)); box-shadow: inset 0 0 0 1px rgba(61, 139, 255, .24); }
.xm-night .xm-edit-row.is-on { background: linear-gradient(90deg, rgba(124, 196, 255, .18), rgba(124, 196, 255, .04)); box-shadow: inset 0 0 0 1px rgba(124, 196, 255, .28); }
.xm-edit-kind { width: 20px; height: 20px; font-size: 10px; font-weight: 700; background: rgba(30, 52, 102, .07); color: var(--ink-2); }
.xm-night .xm-edit-kind { background: rgba(255, 255, 255, .08); color: var(--ink-2); }
.xm-edit-row.is-on .xm-edit-kind { background: var(--accent); color: #fff; }
.xm-night .xm-edit-row.is-on .xm-edit-kind { color: #10162a; background: #e9f1ff; }
.xm-edit-time { color: var(--ink-2); font-variant-numeric: tabular-nums; font-weight: 600; }
.xm-edit-notes { color: var(--ink-2); font-weight: 600; }
.xm-edit-notes.is-out { color: var(--roll-bad); }
.xm-edit-badge { background: rgba(217, 83, 79, .12); color: var(--roll-bad); font-weight: 600; }
.xm-edit .xm-sub { color: var(--ink-2); }
.xm-home-top-acts { display: flex; align-items: center; gap: 8px; }

/* 2026-12-20 频谱背景 + 钢琴键盘精修 */
.xm-roll-head-r { display: flex; align-items: center; gap: 14px; flex-wrap: wrap; justify-content: flex-end; }
.xm-roll-spec { display: inline-flex; align-items: center; gap: 6px; font-size: 11px; font-weight: 500; color: var(--ink-2); cursor: pointer; }
.xm-roll-spec select {
  height: 26px; padding: 0 6px; border-radius: 8px; font: inherit; font-weight: 600; color: var(--ink);
  background: rgba(255, 255, 255, .82); border: 1px solid rgba(30, 52, 102, .14); outline: none; cursor: pointer;
}
.xm-roll-spec select:focus-visible { outline: 2px solid var(--sky); outline-offset: 1px; }
.xm-night .xm-roll-spec select { background: rgba(255, 255, 255, .08); border-color: rgba(160, 200, 255, .18); color: #e9f1ff; }
.xm-roll-specimg { opacity: .52; mix-blend-mode: multiply; filter: saturate(.85) contrast(1.08); pointer-events: none; }
.xm-night .xm-roll-specimg { opacity: .7; mix-blend-mode: screen; }
.xm-night .xm-roll-specimg { filter: saturate(.9) contrast(1.06); }
.xm-roll-tint { fill: rgba(255, 255, 255, .22); pointer-events: none; }
.xm-night .xm-roll-tint { fill: rgba(8, 14, 32, .28); }
.xm-roll-key.is-white { fill: rgba(255, 255, 255, .97); stroke: rgba(30, 52, 102, .14); stroke-width: .7; }
.xm-roll-key.is-black { fill: #2b3766; stroke: rgba(15, 24, 52, .35); stroke-width: .5; }
.xm-night .xm-roll-key.is-white { fill: rgba(255, 255, 255, .1); stroke: rgba(160, 200, 255, .16); }
.xm-night .xm-roll-key.is-black { fill: #070d1c; stroke: rgba(160, 200, 255, .18); }
.xm-roll-keylabel { font-size: 7.5px; font-weight: 600; fill: var(--ink-2); letter-spacing: .01em; }
.xm-roll-keylabel.is-c { fill: var(--ink); font-weight: 800; }
.xm-night .xm-roll-keylabel { fill: rgba(200, 220, 255, .72); }
.xm-night .xm-roll-keylabel.is-c { fill: #e9f1ff; }
.xm-roll-keylabel.is-blackkey { font-size: 6.2px; font-weight: 600; fill: rgba(255, 255, 255, .86); letter-spacing: 0; }
.xm-night .xm-roll-keylabel.is-blackkey { fill: rgba(210, 226, 255, .8); }
.xm-ctxmenu button:disabled { opacity: .38; cursor: default; }

/* 2026-12-20 页面质感升级：去掉卡通感 → 干净的桌面工作台 */
.xm-root:has(.xm-drawer.xm-edit) .xm-bg::after {
  content: ''; position: absolute; inset: 0;
  background: linear-gradient(180deg, rgba(243, 247, 254, .97) 0%, rgba(231, 240, 252, .95) 100%);
  backdrop-filter: blur(26px) saturate(.75); -webkit-backdrop-filter: blur(26px) saturate(.75);
}
.xm-root.xm-night:has(.xm-drawer.xm-edit) .xm-bg::after {
  background: linear-gradient(180deg, rgba(10, 16, 32, .98) 0%, rgba(8, 13, 28, .97) 100%);
}
.xm-overlay.is-embedded > .xm-drawer.xm-edit {
  max-width: 1160px; border-radius: 20px; margin-top: 0;
  background: linear-gradient(180deg, rgba(252, 254, 255, .985) 0%, rgba(243, 248, 254, .98) 100%);
  box-shadow: 0 28px 64px -44px rgba(15, 30, 72, .5), inset 0 0 0 1px rgba(30, 52, 102, .1);
  backdrop-filter: none; -webkit-backdrop-filter: none;
}
.xm-night .xm-overlay.is-embedded > .xm-drawer.xm-edit {
  background: linear-gradient(180deg, rgba(16, 27, 54, .985) 0%, rgba(10, 18, 36, .98) 100%);
  box-shadow: 0 28px 64px -40px rgba(0, 0, 0, .75), inset 0 0 0 1px rgba(160, 200, 255, .15);
}
.xm-edit { --roll-good: #2e9c80; --roll-warn: #bf8a2c; --roll-bad: #c96a6a; }
.xm-night .xm-edit { --roll-good: #7fdcc2; --roll-warn: #f0c078; --roll-bad: #f09090; }
.xm-roll-wrap {
  background: linear-gradient(180deg, #fcfdff 0%, #f3f7fd 100%);
  box-shadow: inset 0 0 0 1px rgba(30, 52, 102, .09);
}
.xm-night .xm-roll-wrap { background: linear-gradient(180deg, #131f3a 0%, #0e182e 100%); box-shadow: inset 0 0 0 1px rgba(160, 200, 255, .13); }
.xm-roll-key.is-white { fill: #fbfdff; stroke: rgba(30, 52, 102, .13); stroke-width: .6; rx: 0; }
.xm-roll-key.is-black { fill: #2a375f; stroke: rgba(16, 26, 54, .45); stroke-width: .5; rx: 0; }
.xm-night .xm-roll-key.is-white { fill: rgba(255, 255, 255, .09); stroke: rgba(160, 200, 255, .13); }
.xm-night .xm-roll-key.is-black { fill: #060b18; stroke: rgba(160, 200, 255, .14); }
.xm-roll-keylabel { font-size: 7.2px; font-weight: 500; fill: var(--ink-2); letter-spacing: .02em; opacity: .82; }
.xm-roll-keylabel.is-c { font-weight: 800; fill: var(--ink); opacity: 1; }
.xm-night .xm-roll-keylabel { fill: rgba(200, 220, 255, .62); }
.xm-night .xm-roll-keylabel.is-c { fill: #e9f1ff; }
.xm-roll-vgrid { stroke: rgba(30, 52, 102, .05); stroke-width: .6; }
.xm-roll-vgrid.is-major { stroke: rgba(30, 52, 102, .09); }
.xm-night .xm-roll-vgrid { stroke: rgba(160, 200, 255, .06); }
.xm-night .xm-roll-vgrid.is-major { stroke: rgba(160, 200, 255, .11); }
.xm-roll-specimg { opacity: .42; mix-blend-mode: multiply; filter: saturate(.75) contrast(1.12); }
.xm-night .xm-roll-specimg { opacity: .55; mix-blend-mode: screen; filter: saturate(.95) contrast(1.12); }
.xm-roll-tint { fill: rgba(250, 253, 255, .36); }
.xm-night .xm-roll-tint { fill: rgba(8, 14, 32, .24); }
.xm-roll-curve { stroke-width: 1.8; }
.xm-roll-raw { stroke-width: 1; opacity: .38; }
.xm-roll-note { stroke-width: 1.1; fill-opacity: .15; }
.xm-roll-note.is-good { fill-opacity: .15; }
.xm-roll-note.is-warn { fill-opacity: .18; }
.xm-roll-note.is-bad, .xm-roll-note.is-out { fill-opacity: .18; }
.xm-roll-note.is-sel { stroke-width: 1.8; fill-opacity: .28; }
.xm-roll-notetext { font-size: 8px; font-weight: 600; opacity: .86; }
.xm-roll-grid { stroke: rgba(30, 52, 102, .06); }
.xm-roll-grid.is-c { stroke: rgba(30, 52, 102, .15); }
.xm-night .xm-roll-grid { stroke: rgba(160, 200, 255, .08); }
.xm-night .xm-roll-grid.is-c { stroke: rgba(160, 200, 255, .2); }

/* 2026-12-20 macOS / Apple Native 风格（参考 ui-ux-pro-max: apple-native-experience）
   克制的系统灰白、SF 系系统字体、细分割线、小圆角、单一系统蓝 accent、少阴影 */
.xm-root:has(.xm-drawer.xm-edit) .xm-bg::after {
  background: #e9e9ee !important;
  backdrop-filter: none !important; -webkit-backdrop-filter: none !important;
}
.xm-root.xm-night:has(.xm-drawer.xm-edit) .xm-bg::after { background: #111113 !important; }
.xm-page:has(.xm-drawer.xm-edit) { background: #e9e9ee !important; }
.xm-night .xm-page:has(.xm-drawer.xm-edit) { background: #111113 !important; }
.xm-overlay.is-embedded > .xm-drawer.xm-edit {
  max-width: 1120px; padding: 16px 22px 24px; border-radius: 14px;
  font-family: -apple-system, BlinkMacSystemFont, 'SF Pro Text', 'SF Pro Display', 'PingFang SC', 'Helvetica Neue', 'Microsoft YaHei', sans-serif;
  background: #f5f5f7;
  box-shadow: 0 0 0 .5px rgba(0, 0, 0, .14), 0 28px 70px -22px rgba(0, 0, 0, .22);
}
.xm-night .xm-overlay.is-embedded > .xm-drawer.xm-edit {
  background: #1e1e20;
  box-shadow: 0 0 0 .5px rgba(255, 255, 255, .14), 0 28px 70px -18px rgba(0, 0, 0, .65);
}
.xm-edit {
  --ink: #1d1d1f; --ink-2: rgba(60, 60, 67, .64); --ink-3: rgba(60, 60, 67, .42);
  --line: rgba(60, 60, 67, .14); --glass: rgba(255, 255, 255, .85);
  --accent: #0a84ff; --accent-2: #0071e3; --accent-soft: rgba(10, 132, 255, .10); --accent-glow: rgba(10, 132, 255, .4);
  --sky: #0a84ff;
  --roll-good: #34c759; --roll-warn: #ff9f0a; --roll-bad: #ff3b30;
}
.xm-night .xm-edit {
  --ink: #f5f5f7; --ink-2: rgba(235, 235, 245, .62); --ink-3: rgba(235, 235, 245, .4);
  --line: rgba(255, 255, 255, .13); --glass: rgba(44, 44, 46, .9);
  --accent: #0a84ff; --accent-2: #409cff; --accent-soft: rgba(10, 132, 255, .16); --accent-glow: rgba(10, 132, 255, .45);
  --sky: #64d2ff;
  --roll-good: #30d158; --roll-warn: #ffd60a; --roll-bad: #ff453a;
}
.xm-overlay.is-embedded > .xm-drawer.xm-edit > .xm-btn:first-child {
  height: 26px; padding: 0 9px; margin-bottom: 8px !important; border-radius: 7px;
  background: rgba(0, 0, 0, .045); color: var(--ink); font-size: 12px; font-weight: 500; box-shadow: none;
}
.xm-overlay.is-embedded > .xm-drawer.xm-edit > .xm-btn:first-child:hover { background: rgba(0, 0, 0, .08); }
.xm-night .xm-overlay.is-embedded > .xm-drawer.xm-edit > .xm-btn:first-child { background: rgba(255, 255, 255, .08); }
.xm-night .xm-overlay.is-embedded > .xm-drawer.xm-edit > .xm-btn:first-child:hover { background: rgba(255, 255, 255, .13); }
.xm-edit .xm-drawer-head { margin-bottom: 10px; }
.xm-edit .xm-drawer-title { font-size: 21px; font-weight: 600; letter-spacing: -.015em; color: var(--ink); }
.xm-edit .xm-drawer-sub { font-size: 12px; color: var(--ink-2); margin-top: 1px !important; }

/* macOS 工具栏：无框按钮，hover 浅灰，主操作系统蓝 */
.xm-edit-bar {
  padding: 4px 2px 8px; margin-bottom: 8px; gap: 2px; border-radius: 0;
  background: transparent; box-shadow: none; border-bottom: .5px solid var(--line);
}
.xm-night .xm-edit-bar { background: transparent; box-shadow: none; border-bottom: .5px solid var(--line); }
.xm-edit-bar .xm-btn {
  height: 28px; min-height: 28px; padding: 0 10px; border-radius: 7px; font-size: 12.5px; font-weight: 500;
  color: var(--ink); background: transparent; box-shadow: none;
}
.xm-edit-bar .xm-btn:hover:not(:disabled) { background: rgba(0, 0, 0, .055); box-shadow: none; }
.xm-edit-bar .xm-btn:active:not(:disabled) { transform: none; background: rgba(0, 0, 0, .09); }
.xm-edit-bar .xm-btn:disabled { opacity: .36; }
.xm-edit-bar .xm-btn-primary { color: #fff; background: var(--accent); box-shadow: 0 1px 2px rgba(0, 0, 0, .12); font-weight: 500; }
.xm-edit-bar .xm-btn-primary:hover:not(:disabled) { color: #fff; background: var(--accent-2); box-shadow: 0 1px 2px rgba(0, 0, 0, .14); }
.xm-edit-bar .xm-btn-primary:active:not(:disabled) { background: #0062cc; }
.xm-edit-bar .xm-btn-primary:disabled { color: #fff; background: var(--accent); opacity: .38; }
.xm-night .xm-edit-bar .xm-btn { color: var(--ink); background: transparent; box-shadow: none; }
.xm-night .xm-edit-bar .xm-btn:hover:not(:disabled) { background: rgba(255, 255, 255, .09); }
.xm-night .xm-edit-bar .xm-btn-primary { color: #fff; background: var(--accent); }
.xm-night .xm-edit-bar .xm-btn-primary:hover:not(:disabled) { color: #fff; background: var(--accent-2); }
.xm-edit-bar .xm-sub { color: var(--ink-2); font-weight: 500; }
.xm-edit-key {
  min-width: 34px; height: 28px; border-radius: 6px; background: transparent; color: var(--ink);
  font-size: 13px; font-weight: 600; font-variant-numeric: tabular-nums;
}

/* 卷帘卡片：白底/深灰底 + 0.5px 细线，不再是大玻璃球 */
.xm-roll-card {
  margin-top: 0; padding: 10px 12px 4px; border-radius: 12px;
  background: #fff; box-shadow: 0 0 0 .5px var(--line); backdrop-filter: none; -webkit-backdrop-filter: none;
}
.xm-night .xm-roll-card { background: #2c2c2e; box-shadow: 0 0 0 .5px var(--line); }
.xm-roll-head { margin-bottom: 8px; }
.xm-roll-tools { padding: 2px; gap: 2px; border-radius: 8px; background: rgba(118, 118, 128, .14); box-shadow: none; }
.xm-night .xm-roll-tools { background: rgba(118, 118, 128, .26); box-shadow: none; }
.xm-tool { height: 26px; padding: 0 12px; border-radius: 6px; gap: 5px; font-size: 12px; font-weight: 500; color: var(--ink-2); }
.xm-tool:hover { color: var(--ink); background: transparent; }
.xm-tool[aria-pressed="true"] {
  color: var(--ink); background: #fff;
  box-shadow: 0 1px 2px rgba(0, 0, 0, .14), 0 0 0 .5px rgba(0, 0, 0, .05);
}
.xm-night .xm-tool[aria-pressed="true"] { color: #fff; background: #636366; box-shadow: 0 1px 2px rgba(0, 0, 0, .35); }
.xm-roll-head-r { gap: 12px; }
.xm-roll-spec { font-size: 11.5px; font-weight: 500; color: var(--ink-2); gap: 5px; }
.xm-roll-spec select {
  height: 24px; padding: 0 4px; border-radius: 6px; font-size: 11.5px; font-weight: 500; color: var(--ink);
  background: #fff; border: .5px solid var(--line); box-shadow: 0 1px 1px rgba(0, 0, 0, .05);
}
.xm-night .xm-roll-spec select { background: #3a3a3c; border-color: var(--line); color: var(--ink); }
.xm-roll-legend { gap: 10px; font-size: 11px; font-weight: 500; color: var(--ink-2); }
.xm-roll-legend .lg { width: 7px; height: 7px; }
.xm-roll-wrap {
  background: #fbfbfd; border-radius: 10px; overflow: hidden;
  box-shadow: 0 0 0 .5px var(--line);
}
.xm-night .xm-roll-wrap { background: #1c1c1e; box-shadow: 0 0 0 .5px var(--line); }
.xm-roll-key.is-white { fill: #fff; stroke: rgba(60, 60, 67, .17); stroke-width: .5; rx: 0; }
.xm-roll-key.is-black { fill: #1d1d1f; stroke: transparent; stroke-width: 0; rx: 0; }
.xm-night .xm-roll-key.is-white { fill: #48484a; stroke: rgba(0, 0, 0, .35); }
.xm-night .xm-roll-key.is-black { fill: #111113; stroke: transparent; }
.xm-roll-keylabel { font-size: 7px; font-weight: 500; fill: var(--ink-2); opacity: .75; letter-spacing: 0; }
.xm-roll-keylabel.is-c { font-weight: 700; fill: var(--ink); opacity: .9; }
.xm-night .xm-roll-keylabel { fill: rgba(235, 235, 245, .58); }
.xm-night .xm-roll-keylabel.is-c { fill: rgba(245, 245, 247, .9); }
.xm-roll-grid { stroke: rgba(60, 60, 67, .075); stroke-width: .5; }
.xm-roll-grid.is-c { stroke: rgba(60, 60, 67, .17); stroke-dasharray: 2 3; }
.xm-night .xm-roll-grid { stroke: rgba(255, 255, 255, .065); }
.xm-night .xm-roll-grid.is-c { stroke: rgba(255, 255, 255, .16); }
.xm-roll-vgrid { stroke: rgba(60, 60, 67, .045); stroke-width: .5; }
.xm-roll-vgrid.is-major { stroke: rgba(60, 60, 67, .085); }
.xm-night .xm-roll-vgrid { stroke: rgba(255, 255, 255, .045); }
.xm-night .xm-roll-vgrid.is-major { stroke: rgba(255, 255, 255, .085); }
.xm-roll-band { fill: rgba(10, 132, 255, .035); }
.xm-night .xm-roll-band { fill: rgba(10, 132, 255, .07); }
.xm-roll-specimg { opacity: .32; mix-blend-mode: multiply; filter: saturate(.65) contrast(1.05); }
.xm-night .xm-roll-specimg { opacity: .45; mix-blend-mode: screen; filter: saturate(.85) contrast(1.08); }
.xm-roll-tint { fill: rgba(251, 251, 253, .46); }
.xm-night .xm-roll-tint { fill: rgba(28, 28, 30, .34); }
.xm-roll-raw { stroke: rgba(60, 60, 67, .42); stroke-width: .9; stroke-dasharray: 2 3; opacity: 1; }
.xm-night .xm-roll-raw { stroke: rgba(235, 235, 245, .38); opacity: 1; }
.xm-roll-curve { stroke: var(--accent); stroke-width: 1.7; filter: none; }
.xm-night .xm-roll-curve { stroke: var(--sky); filter: none; }
.xm-roll-note { stroke-width: 1; fill-opacity: .10; }
.xm-roll-note.is-good { fill-opacity: .10; }
.xm-roll-note.is-warn { fill-opacity: .13; }
.xm-roll-note.is-bad, .xm-roll-note.is-out { fill-opacity: .13; }
.xm-roll-note.is-sel { stroke-width: 1.7; fill-opacity: .22; }
.xm-roll-notetext { font-size: 8px; font-weight: 600; opacity: .82; }
.xm-roll-sel { fill: rgba(10, 132, 255, .055); stroke: rgba(10, 132, 255, .55); stroke-width: 1; stroke-dasharray: 3 3; }
.xm-roll-sel.is-dragging { fill: rgba(10, 132, 255, .1); }
.xm-roll.caption, .xm-roll-caption { padding: 8px 4px 8px; background: transparent; border-top: .5px solid var(--line); }
.xm-roll-line { font-size: 12.5px; font-weight: 600; color: var(--ink); }
.xm-roll-hint { font-size: 11px; color: var(--ink-2); }
.xm-roll-selbar { gap: 5px; padding-top: 8px; }
.xm-roll-seltime {
  display: inline-flex; align-items: center; height: 26px; padding: 0 4px; margin-right: 4px;
  border-radius: 0; background: transparent; color: var(--ink-2); font-size: 11.5px; font-weight: 500;
}
.xm-roll-selbar .xm-btn {
  height: 26px; padding: 0 10px; border-radius: 6px; font-size: 12px; font-weight: 500; color: var(--ink);
  background: #fff; box-shadow: 0 0 0 .5px var(--line), 0 1px 1px rgba(0, 0, 0, .04);
}
.xm-roll-selbar .xm-btn:hover:not(:disabled) { background: #f2f2f7; box-shadow: 0 0 0 .5px var(--line); }
.xm-roll-selbar .xm-btn:active:not(:disabled) { transform: none; background: #e5e5ea; }
.xm-night .xm-roll-selbar .xm-btn { background: #3a3a3c; color: var(--ink); box-shadow: 0 0 0 .5px var(--line); }
.xm-night .xm-roll-selbar .xm-btn:hover:not(:disabled) { background: #48484a; }

/* 歌词列表：macOS 列表/表格视图，行间细线，选中淡蓝底 */
.xm-edit-list {
  margin-top: 8px; padding: 0; gap: 0; border-radius: 10px; max-height: min(32vh, 300px);
  background: #fff; box-shadow: 0 0 0 .5px var(--line); backdrop-filter: none; -webkit-backdrop-filter: none;
}
.xm-night .xm-edit-list { background: #2c2c2e; box-shadow: 0 0 0 .5px var(--line); }
.xm-edit-row { padding: 8px 12px; border-radius: 0; border-bottom: .5px solid var(--line); gap: 10px; font-size: 13px; color: var(--ink); }
.xm-edit-row:last-child { border-bottom: none; }
.xm-edit-row:hover { background: rgba(0, 0, 0, .028); }
.xm-night .xm-edit-row:hover { background: rgba(255, 255, 255, .04); }
.xm-edit-row.is-on { background: rgba(10, 132, 255, .085); box-shadow: none; }
.xm-night .xm-edit-row.is-on { background: rgba(10, 132, 255, .16); box-shadow: none; }
.xm-edit-kind { width: 18px; height: 18px; border-radius: 50%; font-size: 10px; font-weight: 600; background: transparent; color: var(--ink-2); }
.xm-night .xm-edit-kind { background: transparent; color: var(--ink-2); }
.xm-edit-row.is-on .xm-edit-kind { background: var(--accent); color: #fff; }
.xm-night .xm-edit-row.is-on .xm-edit-kind { background: var(--accent); color: #fff; }
.xm-edit-time { color: var(--ink-2); font-weight: 500; font-variant-numeric: tabular-nums; }
.xm-edit-notes { color: var(--ink-2); font-weight: 500; }
.xm-edit-notes.is-out { color: var(--roll-bad); }
.xm-edit-badge { background: rgba(255, 59, 48, .12); color: #d70015; font-weight: 500; }
.xm-night .xm-edit-badge { background: rgba(255, 69, 58, .18); color: #ff6961; }
.xm-edit .xm-sub { color: var(--ink-2); font-size: 11.5px; }
.xm-install { display: flex; align-items: center; gap: 8px; margin-top: 6px; }
.xm-install-label { font-size: 12px; color: var(--ink-3); flex: none; }
.xm-install .xm-input { flex: 1; }
.xm-recipe-detail { margin-top: 10px; padding: 10px 12px; border-radius: 10px; background: rgba(61,139,255,.05); box-shadow: inset 0 0 0 1px var(--line); }
.xm-recipe-title { font-size: 12px; color: var(--ink-2); margin-bottom: 6px; }
.xm-recipe-row { display: flex; gap: 10px; font-size: 12px; line-height: 1.8; }
.xm-recipe-row > span { width: 64px; flex: none; color: var(--ink-3); }
.xm-recipe-row > b { font-weight: 600; color: var(--ink); }




.xm-progress { height: 6px; border-radius: 999px; background: rgba(120,140,180,.22); overflow: hidden; }
.xm-progress-in { height: 100%; border-radius: 999px; background: linear-gradient(90deg, #6f8cff, #9b7bff); transition: width .6s ease; }
.xm-tail { font-size: 11px; opacity: .72; white-space: pre-wrap; max-height: 140px; overflow: auto; margin: 6px 0 0; }
.xm-hero-btn {
  height: 44px; padding: 0 22px; border: 0; border-radius: 14px; cursor: pointer;
  display: inline-flex; align-items: center; gap: 8px;
  font-size: 14.5px; font-weight: 600; letter-spacing: .01em; color: #fff;
  background: var(--accent);
  box-shadow: 0 10px 24px -12px var(--accent-glow), inset 0 1px 0 rgba(255,255,255,.22);
  transition: transform .16s ease, filter .16s ease, background .16s ease;
}
.xm-hero-btn:hover { transform: translateY(-1px); filter: brightness(1.06); }
.xm-hero-btn:active { transform: translateY(0); filter: brightness(.95); }
.xm-hero-btn:disabled { opacity: .45; cursor: default; transform: none; }
.xm-hero-btn.ghost {
  /* 跟主题走：白天浅玻璃+深色字，夜里深玻璃+亮字 */
  background: var(--glass); color: var(--ink);
  box-shadow: inset 0 0 0 1px var(--line);
  backdrop-filter: blur(12px);
}
.xm-hero-btn.ghost:hover { background: var(--glass); filter: brightness(1.08); }
/* ── 右键菜单（歌库 / 学歌进度共用，紧凑版） ── */
.xm-ctxmenu { position: fixed; z-index: 41; min-width: 156px; padding: 4px; border-radius: 11px; background: rgba(24, 28, 42, .96); border: 1px solid rgba(255,255,255,.09); box-shadow: 0 12px 32px rgba(0,0,0,.42), 0 2px 8px rgba(0,0,0,.3); backdrop-filter: blur(14px); }
.xm-ctxmenu button { display: flex; align-items: center; gap: 7px; width: 100%; padding: 6px 9px; border: 0; border-radius: 7px; background: transparent; color: #dfe5ef; font: inherit; font-size: 12.5px; line-height: 1.35; text-align: left; cursor: pointer; white-space: nowrap; }
.xm-ctxmenu button:hover { background: rgba(255,255,255,.08); }
.xm-ctxmenu button:active { background: rgba(255,255,255,.13); }
.xm-ctxmenu button.is-danger { color: #ff8f8f; }
.xm-ctxmenu button.is-danger:hover { background: rgba(255,90,90,.14); }
.xm-ctxmenu .xm-ctx-ico { width: 15px; flex: none; text-align: center; font-size: 12px; opacity: .85; }
.xm-ctxmenu .xm-ctx-sep { height: 1px; margin: 3px 5px; background: rgba(255,255,255,.07); }
/* 右键菜单里的就地确认（跟菜单同一个框，不再弹浏览器 confirm） */
.xm-ctx-confirm { padding: 8px 10px 6px; max-width: 250px; }
.xm-ctx-warn { font-size: 12.5px; line-height: 1.55; color: #ffd9a8; margin-bottom: 8px; white-space: normal; }
.xm-ctx-actions { display: flex; gap: 6px; justify-content: flex-end; }
.xm-ctx-actions button { display: inline-flex; width: auto; padding: 4px 10px; border-radius: 6px; border: 1px solid rgba(255,255,255,.14); background: rgba(255,255,255,.06); color: #e8ecf3; font-size: 12px; cursor: pointer; }
.xm-ctx-actions button:hover { background: rgba(255,255,255,.12); }
.xm-ctx-actions .xm-ctx-ok { background: rgba(120,150,255,.25); border-color: rgba(130,160,255,.5); }
.xm-ctx-actions .xm-ctx-ok:hover { background: rgba(120,150,255,.35); }
.xm-ctx-actions .xm-ctx-ok.is-danger { background: rgba(255,90,90,.22); border-color: rgba(255,120,120,.55); color:#ffb3b3; }
.xm-ctx-actions .xm-ctx-ok.is-danger:hover { background: rgba(255,90,90,.34); }
/* 训练底模选择：7 个结构包，像货架一样列出来 */
.xm-pretrain { margin-top: 4px; }
.xm-packs { display: flex; flex-direction: column; gap: 4px; margin-top: 6px; }
.xm-pack { display: flex; align-items: center; gap: 8px; padding: 4px 10px; border-radius: 8px; border: 1px solid rgba(255,255,255,.08); background: rgba(255,255,255,.02); cursor: pointer; transition: border-color .15s, background .15s; }
.xm-pack:hover { border-color: rgba(255,255,255,.2); }
.xm-pack.is-on { border-color: rgba(130,160,255,.65); background: rgba(120,150,255,.1); }
.xm-pack-t { flex: 1; font-size: 12.5px; line-height: 1.5; }
.xm-pack-s { font-size: 11px; opacity: .55; flex: none; }
.xm-pack-dl { margin: 2px 0; padding: 2px 10px; font-size: 11px; }

/* 2026-12-18 结构改造：左侧常驻导航 + 右侧整页主区（借鉴 LocModel 页面结构；配色/玻璃沿用原主题） */
.xm-side { position: absolute; left: 0; top: 0; bottom: 0; width: 196px; z-index: 45; display: flex; flex-direction: column; gap: 8px; padding: 16px 12px 14px; background: color-mix(in srgb, var(--glass) 80%, transparent); backdrop-filter: blur(18px); box-shadow: inset -1px 0 0 var(--line); }
.xm-side-brand { display: flex; align-items: center; gap: 9px; padding: 2px 10px 14px; font-size: 15px; font-weight: 800; letter-spacing: .02em; color: var(--ink); white-space: nowrap; }
.xm-side-brand i { width: 22px; height: 22px; border-radius: 7px; display: grid; place-items: center; font-style: normal; font-size: 13px; font-weight: 800; color: #fff; background: linear-gradient(135deg, var(--accent), var(--sky)); box-shadow: 0 4px 10px -6px var(--accent-glow); }
.xm-side-nav { display: flex; flex-direction: column; gap: 3px; }
.xm-side-btn { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: 12px; font-size: 14px; font-weight: 600; color: var(--ink-2); text-align: left; cursor: pointer; transition: color .15s, background .15s, box-shadow .15s; }
.xm-side-btn:hover { color: var(--ink); background: color-mix(in srgb, var(--ink) 6%, transparent); }
.xm-side-btn.is-on { color: var(--ink); background: var(--glass); box-shadow: inset 0 0 0 1.5px var(--accent); }
.xm-side-btn svg { width: 18px; height: 18px; flex: none; }
.xm-side-foot { margin-top: auto; }
.xm-side-theme { display: flex; align-items: center; gap: 8px; padding: 9px 12px; border-radius: 12px; font-size: 12.5px; font-weight: 600; color: var(--ink-2); text-align: left; background: transparent; cursor: pointer; white-space: nowrap; }
.xm-side-theme:hover { color: var(--ink); background: color-mix(in srgb, var(--ink) 6%, transparent); }
.xm-main { position: absolute; inset: 0; overflow: hidden; }
.xm-page { position: absolute; inset: 0; overflow-y: auto; }
.xm-page-inner { max-width: 1080px; margin: 0 auto; padding: 26px 30px 132px; }
.xm-view-page .xm-bg { filter: brightness(.6) saturate(1.06); transform: none; }
.xm-page-head { display: flex; align-items: flex-start; gap: 12px; margin-bottom: 18px; }
.xm-page-title { font-size: 22px; font-weight: 900; letter-spacing: .02em; }
.xm-page-kicker { font-size: 12px; font-weight: 700; letter-spacing: .12em; color: var(--sky); margin-bottom: 4px; }
.xm-page-sub { margin-top: 5px; font-size: 13px; color: var(--ink-2); }
.xm-page-actions { margin-left: auto; display: flex; align-items: center; gap: 8px; flex: none; }
@media (max-width: 860px) {
  .xm-side { width: 64px; padding: 12px 8px; }
  .xm-side-brand { justify-content: center; padding: 2px 0 10px; }
  .xm-side-brand span, .xm-side-btn span, .xm-side-theme span { display: none; }
  .xm-side-btn { justify-content: center; padding: 10px 0; }
  .xm-side-theme { justify-content: center; }
  .xm-main { left: 64px; }
}
/* 嵌入页面（学歌/设置/训练/修音）不再套抽屉壳：透明容器 + 与模型页一致的宽页 */
.xm-overlay.is-embedded { position: relative; display: block; pointer-events: auto; padding: 0; z-index: auto; }
.xm-overlay.is-embedded > .xm-scrim { display: none; }
.xm-overlay.is-embedded > .xm-drawer { position: relative; width: 100%; max-width: 1080px; margin: 0 auto; max-height: none; height: auto; min-height: 0; border-radius: 0; background: transparent; backdrop-filter: none; box-shadow: none; padding: 26px 30px 132px; }
.xm-overlay.is-embedded > .xm-drawer > .xm-drawer-head { position: static; margin-bottom: 16px; flex-direction: column; align-items: flex-start; gap: 4px; }
.xm-overlay.is-embedded > .xm-drawer > .xm-drawer-title { font-size: 22px; font-weight: 900; letter-spacing: .02em; }
.xm-overlay.is-embedded > .xm-drawer > .xm-drawer-head > .xm-x { display: none; }
/* 2026-12-18 选歌/选目录这类真正的弹层：固定盖在窗口最上层（不受嵌入式页面样式影响），否则会透明、内容重叠 */
.xm-overlay:not(.is-embedded) { position: fixed; z-index: 300; }
/* 2026-12-30：提升到 top layer 的弹层（popover，由 App.tsx 调 showPopover）——重置 popover 的默认居中/边框/背景，
   铺满视口；top layer 不受宿主（DSH 分栏拖拽条等）叠层与裁剪影响 */
.xm-overlay[popover]:not(.is-embedded) { inset: 0; width: 100vw; height: 100vh; max-width: none; max-height: none; margin: 0; padding: 0; border: 0; background: transparent; color: inherit; overflow: visible; }


/* 2026-12-17: 模型页：单一引擎切换条 + 单面抽屉列表（按 frontend-design 审查改） */
.xm-engine-tabs { display:flex; gap:4px; padding:4px; margin:14px 0 10px; border-radius:16px; background:color-mix(in srgb, var(--glass) 55%, transparent); box-shadow:inset 0 0 0 1px var(--line); }
.xm-engine-tab { flex:1 1 0; min-width:0; appearance:none; -webkit-appearance:none; text-align:left; padding:8px 12px 9px; border:0; border-radius:12px; background:transparent; color:var(--ink-2); cursor:pointer; font:inherit; display:flex; flex-direction:column; gap:2px; transition:background .15s, color .15s, box-shadow .15s; }
.xm-engine-tab:hover { background:color-mix(in srgb, var(--ink) 5%, transparent); }
.xm-engine-tab.is-on { background:var(--glass); color:var(--ink); box-shadow:inset 0 0 0 1px var(--line), inset 0 -2px 0 var(--sky); }
.xm-engine-tab-h { display:flex; align-items:center; gap:6px; width:100%; }
.xm-engine-tab-h b { font-size:14px; font-weight:800; color:inherit; }
.xm-engine-pill { margin-left:auto; font-size:10px; font-weight:700; padding:1px 6px; border-radius:999px; color:var(--accent); background:color-mix(in srgb, var(--accent) 14%, transparent); white-space:nowrap; }
.xm-engine-tab-sub { font-size:11.5px; color:var(--ink-2); line-height:1.4; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.xm-engine-tab-count { font-size:11.5px; color:var(--ink-3); font-variant-numeric:tabular-nums; }
.xm-engine-summary { margin:2px 2px 10px; }
.xm-models { display:flex; flex-direction:column; gap:0; margin-top:10px; border-radius:16px; background:color-mix(in srgb, var(--glass) 66%, transparent); box-shadow:inset 0 0 0 1px var(--line); overflow:hidden; }
.xm-mdrawer { border-radius:0; background:transparent; box-shadow:none; overflow:hidden; }
.xm-mdrawer + .xm-mdrawer { border-top:1px solid var(--line); }
.xm-mdrawer-h { width:100%; display:flex; align-items:center; gap:10px; padding:11px 16px; border:0; background:transparent; color:var(--ink); cursor:pointer; font:inherit; text-align:left; transition:background .15s; }
.xm-mdrawer-h:hover { background:color-mix(in srgb, var(--ink) 4%, transparent); }
.xm-mdrawer-t { flex:1; min-width:0; display:flex; flex-direction:column; gap:2px; }
.xm-mdrawer-t b { font-size:14px; font-weight:700; }
.xm-mdrawer-t .xm-sub { margin:0; font-size:12px; }
.xm-mdrawer-meta { font-size:12px; color:var(--ink-2); white-space:nowrap; font-variant-numeric:tabular-nums; }
.xm-mdrawer-meta.is-ok { color:#2f9e5f; }
.xm-mdrawer-toggle { font-size:12px; color:var(--sky); min-width:26px; text-align:right; white-space:nowrap; }
.xm-mdrawer-b { display:flex; flex-direction:column; gap:0; padding:0 8px 8px 12px; }
.xm-mdrawer-b .xm-model { padding:9px 10px; border-radius:10px; background:transparent; box-shadow:none; }
.xm-mdrawer-b .xm-model:hover { background:color-mix(in srgb, var(--ink) 4%, transparent); }
.xm-mdrawer-b .xm-model-name { font-size:13px; }
.xm-mdrawer-b .xm-model-note { font-size:12px; line-height:1.55; display:-webkit-box; -webkit-line-clamp:2; -webkit-box-orient:vertical; overflow:hidden; }
.xm-mdrawer-b .xm-model-ok { font-size:12px; }
/* 2026-12-18: 模型页改为用途 chips 筛选 + 分组平铺（去掉多层折叠抽屉） */
.xm-chips { display:flex; flex-wrap:wrap; gap:6px; margin:2px 0 12px; }
.xm-chip { display:inline-flex; align-items:center; gap:6px; padding:6px 12px; border-radius:999px; border:0; font:inherit; font-size:12.5px; font-weight:600; color:var(--ink-2); background:color-mix(in srgb, var(--glass) 55%, transparent); box-shadow:inset 0 0 0 1px var(--line); cursor:pointer; transition:background .15s, color .15s, box-shadow .15s; }
.xm-chip:hover { color:var(--ink); background:var(--glass); }
.xm-chip.is-on { color:var(--ink); background:var(--glass); box-shadow:inset 0 0 0 1.5px var(--accent); }
.xm-chip small { font-size:11px; font-weight:600; color:var(--ink-3); font-variant-numeric:tabular-nums; }
.xm-mgroup { padding-bottom:4px; }
.xm-mgroup + .xm-mgroup { border-top:1px solid var(--line); }
.xm-mgroup-h { display:flex; align-items:baseline; gap:8px; flex-wrap:wrap; padding:12px 16px 4px; }
.xm-mgroup-h b { font-size:13.5px; font-weight:800; color:var(--ink); }
.xm-mgroup-hint { font-size:12px; color:var(--ink-2); }
.xm-mgroup-meta { margin-left:auto; font-size:11.5px; color:var(--ink-2); white-space:nowrap; font-variant-numeric:tabular-nums; }
.xm-mgroup-meta.is-ok { color:#2f9e5f; }
.xm-mgroup-b { display:flex; flex-direction:column; gap:0; padding:0 8px 8px 12px; }
.xm-mgroup-b .xm-model { padding:9px 10px; border-radius:10px; background:transparent; box-shadow:none; }
.xm-mgroup-b .xm-model:hover { background:color-mix(in srgb, var(--ink) 4%, transparent); }
.xm-mgroup-b .xm-model-name { font-size:13px; }
.xm-mgroup-b .xm-model-note { font-size:12px; line-height:1.55; display:-webkit-box; -webkit-line-clamp:2; -webkit-box-orient:vertical; overflow:hidden; }
.xm-mgroup-b .xm-model-ok { font-size:12px; }
/* 2026-12-18 学歌页：左主卡（来源 / 结果 / 进度）+ 右参数卡（当前配方 / 歌库），借鉴 LocModel 运行页结构 */
.xm-learn-grid { display:grid; grid-template-columns:minmax(0,1fr) 280px; gap:16px; align-items:start; }
.xm-learn-main { min-width:0; padding:16px 18px 20px; border-radius:18px; background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); backdrop-filter:blur(10px); }
.xm-learn-side { display:flex; flex-direction:column; gap:12px; min-width:0; }
.xm-sidecard { padding:14px 16px 16px; border-radius:18px; background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); backdrop-filter:blur(10px); }
.xm-sidecard-h { font-size:12px; font-weight:700; letter-spacing:.08em; color:var(--ink-2); }
.xm-sidecard-name { margin-top:4px; font-size:22px; font-weight:900; letter-spacing:.02em; }
.xm-sidecard-state { margin-top:4px; font-size:12.5px; color:var(--ink-2); }
.xm-sidecard-state.is-ok { color:#2f9e5f; }
.xm-sidecard-flow { margin:10px 0 12px; padding-left:18px; font-size:12.5px; line-height:1.75; color:var(--ink-2); }
.xm-sidecard-btn { width:100%; }
.xm-learn-stats { display:flex; gap:10px; margin:8px 0 12px; }
.xm-learn-stats div { flex:1 1 0; min-width:0; padding:10px 12px; border-radius:12px; background:color-mix(in srgb, var(--ink) 5%, transparent); }
.xm-learn-stats b { display:block; font-size:22px; font-weight:900; line-height:1.15; font-variant-numeric:tabular-nums; }
.xm-learn-stats span { font-size:11.5px; color:var(--ink-2); }
@media (max-width: 980px) { .xm-learn-grid { grid-template-columns:1fr; } .xm-learn-side { flex-direction:row; flex-wrap:wrap; } .xm-learn-side .xm-sidecard { flex:1 1 240px; } }
.xm-model-name { display:flex; align-items:center; gap:6px; flex-wrap:wrap; }
.xm-only-tag { display:inline-flex; align-items:center; padding:1px 7px; border-radius:999px; font-size:11px; font-weight:700; line-height:1.5; white-space:nowrap; letter-spacing:0; }
.xm-only-tag.is-msst { color:#8a4b00; background:rgba(255,166,60,.22); box-shadow:inset 0 0 0 1px rgba(255,166,60,.5); }
.
.xm-only-tag.is-shared { color:#1a7a52; background:rgba(60,190,130,.16); box-shadow:inset 0 0 0 1px rgba(60,190,130,.42); }
.xm-shelf-head { margin:16px 2px 8px; font-size:13px; font-weight:700; color:var(--ink); display:flex; align-items:baseline; gap:8px; }
.xm-shelf-head .xm-sub { font-weight:400; }
.xm-night .xm-only-tag.is-msst { color:#ffc978; background:rgba(255,166,60,.16); }
.xm-night .xm-only-tag.is-uvr6 { color:#9cc8ff; background:rgba(70,140,255,.2); }


.xm-engine-tab:focus-visible, .xm-mdrawer-h:focus-visible, .xm-mdrawer-b .xm-btn:focus-visible { outline:2px solid var(--sky); outline-offset:2px; }
.xm-root button:focus-visible, .xm-root select:focus-visible, .xm-root a:focus-visible { outline:2px solid var(--sky); outline-offset:2px; }
.xm-root .xm-card-cover:focus-visible { outline:2px solid var(--sky); outline-offset:3px; }
.xm-bar:focus-visible, .xm-mini-bar:focus-visible { outline:2px solid var(--sky); outline-offset:4px; }
.xm-edit-row:focus-visible { outline:2px solid var(--sky); outline-offset:-2px; border-radius:8px; }
@media (prefers-reduced-motion: reduce) {
  .xm-root *, .xm-root *::before, .xm-root *::after { animation-duration: .01ms !important; animation-iteration-count: 1 !important; transition-duration: .01ms !important; scroll-behavior: auto !important; }
}
.xm-toasts { position: fixed; left: 50%; bottom: 106px; transform: translateX(-50%); z-index: 80; display: flex; flex-direction: column; align-items: center; gap: 8px; width: min(560px, calc(100vw - 32px)); pointer-events: none; }
.xm-root .xm-toasts .xm-toast { position: static; left: auto; bottom: auto; transform: none; max-width: 100%; pointer-events: auto; display: inline-flex; align-items: center; gap: 8px; animation: none; }
.xm-toast { position: fixed; left: 50%; bottom: 106px; transform: translateX(-50%); z-index: 80; max-width: min(86vw, 560px); padding: 10px 16px; border-radius: 999px; color: #fff; background: var(--accent); box-shadow: 0 14px 30px -14px rgba(0,0,0,.5), inset 0 0 0 1px rgba(255,255,255,.18); font-size: 13px; font-weight: 600; text-align: center; pointer-events: none; }
.xm-night .xm-toast { background: #e9f1ff; color: #10162a; }
.xm-toast.xm-toast-err { background: #b3262c; }
.xm-night .xm-toast.xm-toast-err { background: #ffb4b6; color: #2a0b0d; }
.xm-toast-x { width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center; flex: none; font-size: 12px; line-height: 1; color: inherit; background: rgba(255,255,255,.22); cursor: pointer; pointer-events: auto; }
.xm-toast-x:hover { background: rgba(255,255,255,.34); }
.xm-night .xm-toast-x { background: rgba(0,0,0,.1); }
.xm-night .xm-toast-x:hover { background: rgba(0,0,0,.18); }
@media (max-width: 760px) { .xm-engine-tab-sub { display:none; } .xm-engine-tabs { gap:2px; padding:3px; } .xm-engine-tab { padding:8px 9px; } .xm-engine-tab-count { font-size:11px; } .xm-mdrawer-meta { display:none; } }

/* ===== 2026-12-18 效果图落地：底部 Dock + 极简首页 + 更多页 ===== */
.xm-dock { position:absolute; left:50%; bottom:22px; transform:translateX(-50%); width:900px; max-width:calc(100% - 36px); height:72px; z-index:60; display:flex; align-items:center; gap:14px; padding:0 18px 0 14px; border-radius:28px; background:rgba(255,255,255,.58); backdrop-filter:blur(24px) saturate(1.35); box-shadow:0 26px 50px -26px rgba(12,26,72,.6), inset 0 0 0 1px rgba(255,255,255,.65), inset 0 0 0 1.5px rgba(30,52,102,.1); }
.xm-night .xm-dock { background:rgba(18,30,60,.64); box-shadow:0 26px 50px -26px rgba(0,0,0,.7), inset 0 0 0 1px rgba(160,200,255,.22), inset 0 0 0 1.5px rgba(160,200,255,.14); }
.xm-dock-now { display:flex; align-items:center; gap:10px; width:150px; flex:none; text-align:left; cursor:pointer; }
.xm-dock-cover { width:44px; height:44px; border-radius:12px; background:#1a2a4f center/cover no-repeat; flex:none; box-shadow:0 6px 12px -8px rgba(0,0,0,.5); }
.xm-dock-cover-empty { display:grid; place-items:center; font-size:20px; color:var(--ink-2); background:color-mix(in srgb, var(--glass) 60%, transparent); box-shadow:inset 0 0 0 1px var(--line); }
.xm-dock-text { min-width:0; }
.xm-dock-text b { display:block; font-size:13px; font-weight:800; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
.xm-dock-text span { display:block; margin-top:1px; font-size:11px; color:var(--ink-2); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.xm-dock-ctl { display:flex; align-items:center; gap:4px; flex:none; }
.xm-dock-btn { width:30px; height:30px; border-radius:50%; display:grid; place-items:center; color:var(--ink); opacity:.8; cursor:pointer; }
.xm-dock-btn:disabled { opacity:.35; cursor:default; }
.xm-dock-play { width:40px; height:40px; border-radius:50%; display:grid; place-items:center; color:#fff; background:var(--accent); box-shadow:0 8px 16px -10px rgba(37,48,110,.8); cursor:pointer; }
.xm-dock-play:disabled { opacity:.5; cursor:default; }
.xm-night .xm-dock-play { color:#10162a; background:#e9f1ff; }
.xm-dock-prog { flex:1 1 auto; min-width:0; display:flex; align-items:center; gap:10px; }
.xm-dock-bar { flex:1 1 auto; min-width:0; height:16px; display:flex; align-items:center; cursor:pointer; }
.xm-dock-track { position:relative; display:block; width:100%; height:4px; border-radius:99px; background:rgba(30,52,102,.14); overflow:hidden; }
.xm-night .xm-dock-track { background:rgba(160,200,255,.2); }
.xm-dock-track i { position:absolute; left:0; top:0; bottom:0; border-radius:99px; background:linear-gradient(90deg, var(--accent-2), var(--sky)); }
.xm-dock-time { font-size:11px; color:var(--ink-2); font-variant-numeric:tabular-nums; white-space:nowrap; }
.xm-dock-sep { width:1px; height:30px; background:rgba(30,52,102,.13); flex:none; margin:0 4px; }
.xm-night .xm-dock-sep { background:rgba(160,200,255,.18); }
.xm-dock-nav { display:flex; align-items:center; gap:2px; flex:none; }
.xm-dock-mini { width:auto; height:54px; padding:0 7px; gap:0; border-radius:24px; background:rgba(255,255,255,.44); backdrop-filter:blur(18px); box-shadow:0 18px 36px -26px rgba(12,26,72,.5), inset 0 0 0 1px rgba(255,255,255,.5), inset 0 0 0 1.5px rgba(30,52,102,.08); }
.xm-night .xm-dock-mini { background:rgba(18,30,60,.48); box-shadow:0 18px 36px -26px rgba(0,0,0,.6), inset 0 0 0 1.5px rgba(160,200,255,.16); }
.xm-dock-mini .xm-dock-item { height:42px; width:54px; border-radius:14px; font-size:10.5px; opacity:.9; }
.xm-dock-mini .xm-dock-item.is-on { opacity:1; }
.xm-dock:not(.xm-dock-mini) { width:960px; }
.xm-dock-vol { display:flex; align-items:center; gap:2px; flex:none; }
.xm-dock-range { width:62px; height:16px; accent-color:var(--accent); cursor:pointer; }
.xm-night .xm-dock-range { accent-color:var(--sky); }
.xm-dock-acts { display:flex; align-items:center; gap:2px; flex:none; }
@media (max-width: 1120px) { .xm-dock:not(.xm-dock-mini) { width:calc(100% - 36px); } .xm-dock-range { width:44px; } }
@media (max-width: 760px) { .xm-dock-vol, .xm-dock-acts { display:none; } }
.xm-dock { transition: width .32s var(--ease), height .32s var(--ease), padding .32s var(--ease), gap .32s var(--ease), border-radius .32s var(--ease); overflow:hidden; }
.xm-dock-mini { width:192px; }

/* 2026-12-18 播放页换新装（与首页 / Dock 统一；底部播放控制交给 Dock，旧黑条隐藏） */
.xm-scene::after { background:linear-gradient(90deg, rgba(246,250,255,.8) 0%, rgba(246,250,255,.42) 42%, rgba(246,250,255,0) 68%), linear-gradient(0deg, rgba(236,244,255,.3) 0%, rgba(236,244,255,0) 30%); }
.xm-night .xm-scene::after { background:radial-gradient(120% 80% at 70% 30%, transparent 40%, rgba(0,10,30,.25)); }
.xm-now-top { top:24px; left:36px; right:36px; gap:10px; }
.xm-now-top .xm-btn { height:38px; padding:0 16px; border-radius:999px; font-size:13px; color:var(--ink); background:rgba(255,255,255,.58); backdrop-filter:blur(14px); box-shadow:inset 0 0 0 1px rgba(255,255,255,.65), inset 0 0 0 1.5px rgba(30,52,102,.14); }
.xm-now-top .xm-btn:hover { background:rgba(255,255,255,.8); }
.xm-night .xm-now-top .xm-btn { color:#e9f1ff; background:rgba(20,32,64,.55); box-shadow:inset 0 0 0 1.5px rgba(160,200,255,.22); }
.xm-now-song { margin-left:auto; text-align:right; color:var(--ink); padding:7px 16px; border-radius:999px; background:rgba(255,255,255,.5); backdrop-filter:blur(14px); box-shadow:inset 0 0 0 1px rgba(255,255,255,.6), 0 8px 20px -14px rgba(30,52,102,.35); }
.xm-night .xm-now-song { color:#e9f1ff; background:rgba(14,24,50,.5); box-shadow:inset 0 0 0 1px rgba(160,200,255,.18); }
.xm-now-song b { font-size:14px; font-weight:800; }
.xm-now-song span { font-size:11.5px; opacity:1; color:var(--ink-2); }
.xm-night .xm-now-song span { color:rgba(222,234,255,.66); }
.xm-line { color:var(--ink-2); text-shadow:0 1px 2px rgba(255,255,255,.55); }
.xm-line.is-current { color:var(--ink); transform:translateX(4px); text-shadow:0 2px 18px rgba(255,255,255,.7); }
.xm-night .xm-line { color:var(--ink-2); text-shadow:0 1px 2px rgba(0,10,30,.6); }
.xm-night .xm-line.is-current { color:#fff; text-shadow:0 0 6px rgba(120,220,255,.9), 0 0 18px rgba(60,160,255,.75); }
.xm-lyrics { padding-bottom:92px; }
.xm-now .xm-ctl { display:none; }
/* 2026-12-18 Dock 收起/展开：左半边滑向左侧淡出，三个入口滑到中间；再点 ⌃ 展开（不停止、不跳页） */
.xm-dock { justify-content:center; }
.xm-dock-left { display:flex; align-items:center; gap:14px; width:736px; flex:none; min-width:0; overflow:hidden; opacity:1; transform:translateX(0); transition:width .32s var(--ease), opacity .22s ease, transform .32s var(--ease); }
.xm-dock-mini .xm-dock-left { width:0; opacity:0; transform:translateX(-40px); pointer-events:none; }
.xm-dock-mini-x { width:206px; }
.xm-dock-expand { width:26px; height:42px; flex:none; display:grid; place-items:center; color:var(--ink-2); cursor:pointer; border-radius:12px; }
.xm-dock-expand:hover { background:rgba(255,255,255,.6); color:var(--ink); }
.xm-dock-expand svg { width:16px; height:16px; }
/* 2026-12-18 再调：展开像慢慢拉长（约 0.95s），收起稍快（0.42s）；左半边不挤压变形 */
.xm-dock { transition: width 2s cubic-bezier(.22,.8,.26,1), height .8s var(--ease), padding .8s var(--ease), gap 1.2s var(--ease), border-radius .8s var(--ease); }
.xm-dock-left { transition: width 2s cubic-bezier(.22,.8,.26,1), opacity .8s ease .3s, transform 2s cubic-bezier(.22,.8,.26,1); }
.xm-dock-left > * { flex-shrink:0; }
.xm-dock-left .xm-dock-prog { flex:1 1 0; min-width:0; }
.xm-dock-mini { transition: width .42s var(--ease), height .42s var(--ease), padding .42s var(--ease), gap .42s var(--ease), border-radius .42s var(--ease); }
.xm-dock-mini .xm-dock-left { transition: width .42s var(--ease), opacity .2s ease, transform .42s var(--ease); }
/* 2026-12-18 收回 CSS transition（会被系统的「减少动画」压成 0）：宽高改由 Dock.tsx 的 rAF 逐帧驱动 */
.xm-dock, .xm-dock-left { transition: none; }
.xm-dock-item { display:flex; flex-direction:column; align-items:center; justify-content:center; gap:2px; width:58px; height:52px; border-radius:16px; font-size:11px; font-weight:700; color:var(--ink-2); letter-spacing:.04em; cursor:pointer; }
.xm-dock-item svg { width:18px; height:18px; }
.xm-dock-item.is-on { color:var(--ink); background:rgba(255,255,255,.62); box-shadow:inset 0 0 0 1.5px rgba(37,48,110,.35); }
.xm-night .xm-dock-item.is-on { background:rgba(233,241,255,.12); box-shadow:inset 0 0 0 1.5px rgba(160,200,255,.35); }
@media (max-width: 760px) { .xm-dock { gap:8px; padding:0 10px; } .xm-dock-now { width:44px; } .xm-dock-text { display:none; } .xm-dock-time { display:none; } .xm-dock-item { width:50px; } .xm-dock-sep { margin:0; } }

/* 极简首页 */
.xm-home { position:absolute; inset:0; z-index:3; overflow-y:auto; overflow-x:hidden; padding:0 0 130px; }
.xm-view-home:not(.xm-night) .xm-bg::after { background:linear-gradient(90deg, rgba(244,249,255,.55) 0%, rgba(244,249,255,.2) 40%, rgba(244,249,255,0) 62%), linear-gradient(0deg, rgba(236,244,255,.4) 0%, rgba(236,244,255,0) 28%); }
.xm-home-top { position:absolute; left:36px; right:36px; top:24px; z-index:5; display:flex; align-items:center; justify-content:space-between; }
.xm-home-brand { display:flex; align-items:center; gap:9px; padding:5px 16px 5px 5px; border-radius:999px; background:rgba(255,255,255,.5); backdrop-filter:blur(14px); box-shadow:inset 0 0 0 1px rgba(255,255,255,.6), 0 8px 20px -14px rgba(30,52,102,.35); font-size:15px; font-weight:800; letter-spacing:.02em; }
.xm-home-brand i { width:28px; height:28px; border-radius:9px; display:grid; place-items:center; color:#fff; font-size:15px; font-style:normal; font-weight:800; background:linear-gradient(135deg, var(--accent), var(--sky)); box-shadow:0 4px 10px -6px var(--accent-glow); }
.xm-home-round { width:38px; height:38px; border-radius:50%; display:grid; place-items:center; color:var(--ink); background:rgba(255,255,255,.5); backdrop-filter:blur(14px); box-shadow:inset 0 0 0 1px rgba(255,255,255,.6), 0 8px 20px -14px rgba(30,52,102,.35); cursor:pointer; }
.xm-home-round svg { width:17px; height:17px; }
.xm-night .xm-home-brand, .xm-night .xm-home-round { background:rgba(14,24,50,.5); box-shadow:inset 0 0 0 1px rgba(160,200,255,.18); }
.xm-home-hero { position:relative; margin:132px 72px 0; max-width:640px; z-index:4; }
.xm-home-hello { font-size:14px; font-weight:700; letter-spacing:.1em; color:var(--ink-2); margin-bottom:14px; }
.xm-home-hero h1 { margin:0; font-size:clamp(32px, 6vh, 58px); font-weight:900; letter-spacing:.01em; line-height:1.1; color:var(--ink); text-shadow:0 2px 24px rgba(255,255,255,.55); }
.xm-night .xm-home-hero h1 { text-shadow:0 2px 24px rgba(0,0,0,.5); }
.xm-home-actions { margin-top:34px; display:flex; gap:14px; align-items:center; flex-wrap:wrap; }
.xm-home-btn { display:inline-flex; align-items:center; justify-content:center; gap:8px; height:52px; padding:0 26px; border-radius:999px; font-size:15px; font-weight:700; white-space:nowrap; cursor:pointer; max-width:100%; }
.xm-home-btn svg { width:18px; height:18px; flex:none; }
.xm-home-btn-primary { color:#fff; background:var(--accent); box-shadow:0 14px 26px -16px rgba(37,48,110,.75), inset 0 1px 0 rgba(255,255,255,.18); }
.xm-home-btn-primary:hover { background:var(--accent-2); }
.xm-night .xm-home-btn-primary { color:#10162a; background:#e9f1ff; }
.xm-home-btn-glass { color:var(--ink); background:rgba(255,255,255,.62); backdrop-filter:blur(14px); box-shadow:inset 0 0 0 1px rgba(255,255,255,.65), inset 0 0 0 1.5px rgba(30,52,102,.14), 0 10px 22px -16px rgba(30,52,102,.4); }
.xm-home-btn-glass:hover { background:rgba(255,255,255,.8); }
.xm-night .xm-home-btn-glass { background:rgba(20,32,64,.55); box-shadow:inset 0 0 0 1.5px rgba(160,200,255,.22); }
.xm-home-note { margin-top:22px; font-size:13px; color:var(--ink-2); letter-spacing:.01em; }
.xm-home-note b { color:var(--ink); font-weight:800; }
/* 2026-12-24：主页正在进行的学歌（含 QQ 群点歌）——来源提示 + 只读工作流，放在主文字与最近学会之间、底部 Dock 上方的空白区，不压文字不挡导航 */
.xm-home-live { position:relative; margin:14px 68px 0; z-index:4; max-width:860px; text-align:left; }
.xm-home-live-head { display:flex; align-items:center; flex-wrap:wrap; gap:2px 8px; margin:0 2px 2px; font-size:12.5px; line-height:1.5; color:var(--ink-2); }
.xm-home-live-dot { width:7px; height:7px; border-radius:50%; background:var(--accent); box-shadow:0 0 0 3px color-mix(in srgb, var(--accent) 22%, transparent); animation:xm-live-pulse 1.6s ease-in-out infinite; flex:none; }
.xm-home-live-from { font-weight:800; color:var(--ink); }
.xm-home-live-song { font-weight:700; color:var(--ink); }
.xm-home-live-sub { color:var(--ink-3); }
.xm-home-live .xm-mini-flow { margin-top:4px; }
@keyframes xm-live-pulse { 0%,100% { opacity:1 } 50% { opacity:.35 } }
.xm-home-shelf { position:relative; margin:40px 68px 0; z-index:4; }
.xm-home-shelf-h { display:flex; align-items:baseline; gap:12px; margin-bottom:12px; }
.xm-home-shelf-h b { font-size:13px; font-weight:800; letter-spacing:.04em; }
.xm-home-shelf-h button { font-size:12px; color:var(--ink-2); cursor:pointer; }
.xm-home-covers { display:flex; gap:14px; }
.xm-home-cov { width:84px; text-align:left; cursor:pointer; }
.xm-home-cov i { display:block; width:84px; height:84px; border-radius:16px; background:#d7e3f5 center/cover no-repeat; box-shadow:0 14px 24px -16px rgba(10,20,60,.6), 0 0 0 1px rgba(255,255,255,.35); }
.xm-home-cov span { display:block; margin-top:7px; font-size:12px; font-weight:600; color:var(--ink); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; text-shadow:0 1px 8px rgba(255,255,255,.6); }
.xm-night .xm-home-cov span { text-shadow:0 1px 8px rgba(0,0,0,.6); }

/* 「更多」四张入口卡 */
.xm-more-grid { margin-top:6px; display:grid; grid-template-columns:1fr 1fr; gap:14px; }
.xm-tile { display:flex; align-items:center; gap:14px; height:92px; padding:0 22px; border-radius:18px; background:var(--glass); backdrop-filter:blur(18px); box-shadow:0 22px 44px -32px rgba(12,26,72,.55), inset 0 0 0 1px var(--line); text-align:left; cursor:pointer; color:var(--ink); }
.xm-tile:hover { background:color-mix(in srgb, var(--glass) 68%, white); }
.xm-tile-ico { width:44px; height:44px; border-radius:14px; display:grid; place-items:center; flex:none; background:color-mix(in srgb, var(--glass) 60%, transparent); box-shadow:inset 0 0 0 1px var(--line); }
.xm-tile-ico svg { width:21px; height:21px; }
.xm-tile-text { flex:1; min-width:0; }
.xm-tile-text b { display:block; font-size:15px; font-weight:800; }
.xm-tile-text span { display:block; margin-top:3px; font-size:12.5px; color:var(--ink-2); }
.xm-tile-arrow { color:var(--ink-2); opacity:.7; font-size:18px; }
.xm-more-note { margin-top:18px; font-size:12.5px; color:var(--ink-2); }
@media (max-width:760px) { .xm-more-grid { grid-template-columns:1fr; } }

/* 「全部歌曲」子页新风格：去掉旧大横幅，只留返回 + 标题 + 搜索 + 原来的封面墙 */
.xm-lib-nav { padding: 22px 26px 0; }
.xm-lib-back { display:inline-flex; align-items:center; gap:6px; height:34px; padding:0 14px; border-radius:999px; font-size:13px; font-weight:700; color:var(--ink); background:rgba(255,255,255,.5); backdrop-filter:blur(12px); box-shadow:inset 0 0 0 1px rgba(255,255,255,.6), inset 0 0 0 1.5px var(--line); cursor:pointer; }
.xm-lib-back:hover { background:rgba(255,255,255,.72); }
.xm-night .xm-lib-back { background:rgba(16,28,58,.5); box-shadow:inset 0 0 0 1.5px var(--line); }
.xm-lib-head { padding:16px 26px 14px; align-items:flex-end; }
.xm-lib-head .xm-lib-title { font-size:28px; font-weight:900; letter-spacing:.01em; }
.xm-lib-sub { margin-top:5px; font-size:12.5px; color:var(--ink-2); }
.xm-lib-tools { margin-left:auto; display:flex; align-items:center; gap:8px; flex:none; flex-wrap:nowrap; justify-content:flex-end; }
@media (max-width: 980px) { .xm-lib-tools { flex:1 1 100%; flex-wrap:wrap; } }

/* 学歌页右卡：配方小卡 + 调整抽屉（对照效果图 02 / 03） */
.xm-rc-head { display:flex; align-items:center; justify-content:space-between; }
.xm-rc-adj { padding:4px 12px; border-radius:999px; font-size:12px; font-weight:700; color:var(--ink); background:rgba(255,255,255,.6); box-shadow:inset 0 0 0 1px var(--line); cursor:pointer; }
.xm-rc-adj:hover { background:rgba(255,255,255,.85); }
.xm-sidecard-note { margin-top:4px; font-size:12.5px; color:var(--ink-2); }
.xm-sidecard-facts { margin-top:10px; font-size:12px; color:var(--ink-2); }
.xm-adj-scrim { position:fixed; inset:0; background:rgba(14,24,54,.26); z-index:70; }
.xm-adj { position:fixed; right:0; top:0; bottom:0; width:500px; max-width:100%; z-index:80; padding:26px 26px 22px 28px; display:flex; flex-direction:column; background:linear-gradient(180deg, rgba(255,255,255,.93), rgba(247,251,255,.9)); backdrop-filter:blur(26px); border-radius:30px 0 0 30px; box-shadow:-30px 0 70px -30px rgba(12,26,72,.55), inset 1px 0 0 rgba(255,255,255,.8); overflow-y:auto; }
.xm-night .xm-adj { background:linear-gradient(180deg, rgba(16,28,56,.94), rgba(12,22,46,.92)); box-shadow:-30px 0 70px -30px rgba(0,0,0,.7), inset 1px 0 0 rgba(160,200,255,.16); }
.xm-adj-head { display:flex; align-items:flex-start; justify-content:space-between; }
.xm-adj-title { margin-top:6px; font-size:26px; font-weight:900; letter-spacing:.01em; }
.xm-adj-x { width:32px; height:32px; border-radius:50%; display:grid; place-items:center; color:var(--ink-2); cursor:pointer; }
.xm-adj-x:hover { background:color-mix(in srgb, var(--ink) 8%, transparent); }
.xm-adj-lead { margin-top:10px; font-size:13px; line-height:1.65; color:var(--ink-2); }
.xm-adj-opts { margin-top:16px; display:flex; flex-direction:column; gap:8px; }
.xm-adj-opt { display:flex; align-items:flex-start; gap:10px; width:100%; padding:11px 14px 12px 16px; border-radius:16px; text-align:left; background:rgba(255,255,255,.56); box-shadow:inset 0 0 0 1px rgba(30,52,102,.11); cursor:pointer; color:var(--ink); }
.xm-night .xm-adj-opt { background:rgba(255,255,255,.06); box-shadow:inset 0 0 0 1px rgba(160,200,255,.16); }
.xm-adj-opt:hover { background:rgba(255,255,255,.8); }
.xm-adj-opt.is-on { background:linear-gradient(180deg, rgba(240,246,255,.95), rgba(255,255,255,.8)); box-shadow:inset 0 0 0 1.5px var(--accent), 0 10px 22px -18px rgba(37,48,110,.45); }
.xm-night .xm-adj-opt.is-on { background:rgba(233,241,255,.1); box-shadow:inset 0 0 0 1.5px rgba(160,200,255,.5); }
.xm-adj-opt:disabled { opacity:.6; cursor:default; }
.xm-adj-radio { width:16px; height:16px; border-radius:50%; flex:none; margin-top:2px; box-shadow:inset 0 0 0 1.5px rgba(30,52,102,.35); display:grid; place-items:center; }
.xm-adj-radio.is-on { box-shadow:inset 0 0 0 1.5px var(--accent); }
.xm-adj-radio.is-on::after { content:''; width:8px; height:8px; border-radius:50%; background:var(--accent); }
.xm-night .xm-adj-radio.is-on::after { background:#e9f1ff; }
.xm-adj-optbody { flex:1; min-width:0; display:flex; flex-direction:column; }
.xm-adj-optname { display:flex; align-items:center; gap:8px; flex-wrap:wrap; }
.xm-adj-optname b { font-size:14.5px; font-weight:800; }
.xm-adj-chip { font-size:11px; font-weight:700; padding:2px 8px; border-radius:999px; color:var(--ink-2); background:rgba(255,255,255,.8); box-shadow:inset 0 0 0 1px var(--line); }
.xm-night .xm-adj-chip { background:rgba(255,255,255,.08); }
.xm-adj-cur { font-size:12px; font-weight:800; color:var(--accent); }
.xm-night .xm-adj-cur { color:var(--sky); }
.xm-adj-good { margin-top:5px; font-size:12.5px; line-height:1.5; color:var(--ink); }
.xm-adj-cost { margin-top:3px; font-size:12px; line-height:1.5; color:var(--ink-2); }
.xm-adj-custom .xm-adj-good { color:var(--ink-2); }
.xm-adj-arrow { color:var(--ink-2); align-self:center; }
.xm-adj-sep { height:1px; background:rgba(30,52,102,.11); margin:14px 0 12px; }
.xm-adj-sub { font-size:12.5px; font-weight:800; letter-spacing:.04em; display:flex; align-items:baseline; gap:8px; }
.xm-adj-sub span { font-size:11.5px; font-weight:500; color:var(--ink-2); letter-spacing:0; }
.xm-adj-field { margin-top:10px; padding:11px 14px 12px; border-radius:16px; background:rgba(255,255,255,.5); box-shadow:inset 0 0 0 1px rgba(30,52,102,.1); }
.xm-night .xm-adj-field { background:rgba(255,255,255,.05); box-shadow:inset 0 0 0 1px rgba(160,200,255,.14); }
.xm-adj-fieldtop { display:flex; align-items:center; justify-content:space-between; gap:10px; font-size:13px; font-weight:800; }
.xm-adj-select { max-width:230px; height:32px; padding:0 10px; border-radius:10px; font:inherit; font-size:12.5px; font-weight:700; color:var(--ink); background:rgba(255,255,255,.85); box-shadow:inset 0 0 0 1px rgba(30,52,102,.16); outline:none; cursor:pointer; }
.xm-night .xm-adj-select { background:rgba(20,32,64,.85); }
.xm-adj-desc { margin-top:7px; font-size:12px; line-height:1.6; color:var(--ink-2); }
.xm-adj-foot { margin-top:auto; padding-top:14px; }
.xm-adj-est { font-size:12.5px; color:var(--ink-2); margin-bottom:10px; text-align:center; }
.xm-adj-foot .xm-sidecard-btn { height:46px; border-radius:16px; font-size:15px; }
/* 2026-12-18 训练页统一新风格：外层/嵌套块/输入框收成轻玻璃 + 12px 圆角，输入框不再是被拉得很长的胶囊 */
.xm-train { border-radius:20px; padding:18px 20px 20px; }
.xm-train .xm-corpus, .xm-train .xm-pretrain { background:rgba(255,255,255,.34); border-radius:16px; padding:12px 14px; margin-top:10px; box-shadow:inset 0 0 0 1px var(--line); }
.xm-train .xm-corpus-tabs { display:flex; gap:6px; flex-wrap:wrap; }
.xm-train .xm-corpus-tabs .xm-btn.is-on { background:var(--accent); color:#fff; box-shadow:0 8px 16px -10px rgba(37,48,110,.6); }
.xm-train .xm-input { height:38px; border-radius:12px; background:rgba(255,255,255,.68); backdrop-filter:none; box-shadow:inset 0 0 0 1px rgba(30,52,102,.16); }
.xm-train .xm-input:focus { box-shadow:0 0 0 1px var(--sky), 0 0 0 4px color-mix(in srgb, var(--sky) 20%, transparent); }
.xm-train .xm-btn { border-radius:12px; }
/* 2026-12-18 训练页重做（学歌页同款布局）：左主卡·步骤卡 + 右参数卡（训练参数 + 开始训练） */
.xm-train-grid { display:grid; grid-template-columns:minmax(0,1fr) 320px; gap:16px; align-items:start; }
.xm-train-main { min-width:0; padding:16px 18px 18px; border-radius:18px; background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); backdrop-filter:blur(10px); }
.xm-train-side { display:flex; flex-direction:column; gap:12px; min-width:0; }
.xm-train-status { display:flex; align-items:flex-start; justify-content:space-between; gap:10px; }
.xm-train-kicker { font-size:12px; font-weight:700; letter-spacing:.08em; color:var(--ink-2); }
.xm-train-state { margin-top:4px; font-size:22px; font-weight:900; letter-spacing:.02em; }
.xm-train-state .ok { margin-left:8px; font-size:12px; font-weight:700; color:var(--ok); vertical-align:middle; }
.xm-train-lead { margin-top:6px; font-size:12.5px; line-height:1.65; color:var(--ink-2); }
.xm-train-status .xm-toggle { flex:none; cursor:pointer; }
.xm-tstep { margin-top:14px; border-radius:16px; background:rgba(255,255,255,.36); box-shadow:inset 0 0 0 1px var(--line); }
.xm-tstep-h { display:flex; align-items:center; gap:8px; padding:11px 14px; flex-wrap:wrap; }
.xm-tstep-h i { width:22px; height:22px; border-radius:50%; display:grid; place-items:center; font-style:normal; font-size:12px; font-weight:800; color:#fff; background:var(--accent); flex:none; }
.xm-night .xm-tstep-h i { color:#10162a; background:#e9f1ff; }
.xm-tstep-h b { font-size:14px; font-weight:800; }
.xm-tstep-h > span { font-size:12px; color:var(--ink-2); }
.xm-tstep-b { padding:0 14px 12px; }
.xm-tertiary { margin-left:auto; font-size:12px; font-weight:700; color:var(--ink-2); text-decoration:underline; text-underline-offset:3px; cursor:pointer; }
.xm-tertiary:hover { color:var(--ink); }
.xm-tstep-b .xm-corpus-tabs { display:flex; gap:6px; flex-wrap:wrap; margin-bottom:8px; }
.xm-tstep-b .xm-corpus-tabs button { height:30px; padding:0 12px; border-radius:10px; font-size:12.5px; font-weight:700; color:var(--ink-2); background:rgba(255,255,255,.55); box-shadow:inset 0 0 0 1px var(--line); cursor:pointer; }
.xm-tstep-b .xm-corpus-tabs button.is-on { color:#fff; background:var(--accent); box-shadow:none; }
.xm-night .xm-tstep-b .xm-corpus-tabs button.is-on { color:#10162a; background:#e9f1ff; }
.xm-tstep-desc { font-size:12.5px; line-height:1.6; color:var(--ink-2); }
.xm-tstep-row { display:flex; align-items:center; gap:8px; flex-wrap:wrap; margin-top:8px; }
.xm-tstep-path { font-size:12px; line-height:1.55; color:var(--ink-2); word-break:break-all; }
.xm-tstep-note { font-size:12px; color:var(--ink-2); }
.xm-tfield-row { display:flex; align-items:center; gap:8px; flex-wrap:wrap; margin-top:8px; }
.xm-tstep-b .xm-input { border-radius:12px; height:38px; background:rgba(255,255,255,.7); backdrop-filter:none; box-shadow:inset 0 0 0 1px rgba(30,52,102,.16); }
.xm-tstep-b .xm-input:focus { box-shadow:0 0 0 1px var(--sky), 0 0 0 4px color-mix(in srgb, var(--sky) 20%, transparent); }
.xm-tsmall { margin-top:8px; font-size:12px; line-height:1.6; color:var(--ink-2); }
.xm-tmsg { margin-top:8px; font-size:12.5px; color:var(--ink-2); }
.xm-tparams { margin-top:6px; }
.xm-tfield2 { display:flex; align-items:center; justify-content:space-between; gap:8px; margin-top:8px; font-size:12.5px; font-weight:700; color:var(--ink); }
.xm-tfield2 .xm-input { width:120px; height:34px; border-radius:10px; text-align:right; font-weight:700; }
.xm-tf0 { display:inline-flex; align-items:center; gap:4px; font-weight:600; }
.xm-tf0 .xm-input { width:60px; text-align:center; padding:0 6px; }
.xm-train-go { margin-top:14px; height:42px; border-radius:14px; font-size:14px; }
.xm-train-side .xm-tsmall { margin-top:6px; }
.xm-i { display:inline-grid; place-items:center; width:15px; height:15px; margin-left:5px; border-radius:50%; font-style:normal; font-size:10px; font-weight:800; line-height:1; color:var(--ink-2); background:rgba(255,255,255,.5); box-shadow:inset 0 0 0 1px rgba(30,52,102,.24); cursor:help; vertical-align:middle; flex:none; text-transform:none; letter-spacing:0; }
.xm-i:hover { color:var(--ink); background:#fff; }
/* 2026-12-18 训练页：去掉收起后左右两栏等高对齐；底部记录行做成卡片页脚 */
.xm-train-grid { align-items:stretch; }
.xm-train-side { display:flex; flex-direction:column; }
.xm-train-side > .xm-sidecard { flex:1 1 auto; display:flex; flex-direction:column; padding:16px 18px; border-radius:18px; }
.xm-train-go { margin-top:auto; }
.xm-train-params { margin-bottom:14px; }
.xm-train-job { margin-top:14px; padding-top:12px; border-top:1px solid var(--line); display:flex; align-items:center; gap:8px; flex-wrap:wrap; }
/* 2026-12-18 不强行等高：两栏顶部对齐，右卡按内容高度，开始训练紧跟参数 */
.xm-train-grid { align-items:start; }
.xm-train-side > .xm-sidecard { flex:0 0 auto; display:block; }
.xm-train-go { margin-top:16px; }
.xm-train-params { margin-bottom:0; }
/* 2026-12-18 步骤①不再是三行短内容全挤在左边：改成一行流式、按宽度分开 */
.xm-tstep-b.xm-flow { display:flex; flex-wrap:wrap; align-items:center; gap:10px 22px; justify-content:space-between; }
.xm-tstep-b.xm-flow > * { margin-top:0 !important; }
.xm-tstep-b.xm-flow > .xm-corpus-tabs { margin-bottom:0; }
/* 2026-12-18 训练页微调：换底模箭头按钮、右栏输入框右边对齐 */
.xm-arrowbtn { width:30px; height:30px; flex:none; border-radius:50%; display:grid; place-items:center; color:var(--ink-2); background:rgba(255,255,255,.55); box-shadow:inset 0 0 0 1px var(--line); cursor:pointer; }
.xm-arrowbtn:hover { color:var(--ink); background:#fff; }
.xm-arrowbtn:focus-visible { outline:2px solid var(--sky); outline-offset:2px; }
.xm-arrowbtn svg { transition:transform .2s var(--ease); }
.xm-arrowbtn svg.is-open { transform:rotate(180deg); }
.xm-train-side .xm-tfield2 .xm-input { width:150px; }
.xm-train-side .xm-tf0 { width:150px; justify-content:space-between; flex:none; }
.xm-train-side .xm-tf0 .xm-input { width:66px; }
.xm-tfield-row .xm-arrowbtn { margin-left:auto; }
.xm-train-job .xm-arrowbtn { margin-left:auto; }
.xm-train-job .xm-tail, .xm-tail { border-radius:12px; }
/* 2026-12-18 训练页：日志箭头靠右与底模箭头对齐；所有按钮同尺寸同配色、文案更短 */
.xm-train-job { display:block; }
.xm-train-main .xm-btn, .xm-tstep-b .xm-corpus-tabs button { height:32px; padding:0 14px; border-radius:10px; font-size:12.5px; font-weight:700; color:var(--ink); background:rgba(255,255,255,.55); box-shadow:inset 0 0 0 1px var(--line); border:none; backdrop-filter:none; }
.xm-train-main .xm-btn:hover, .xm-tstep-b .xm-corpus-tabs button:hover { background:rgba(255,255,255,.88); }
.xm-train-main .xm-btn.xm-btn-primary { color:#fff; background:var(--accent); box-shadow:none; }
.xm-tstep-b .xm-corpus-tabs button.is-on { color:#fff; background:var(--accent); box-shadow:none; }
.xm-night .xm-tstep-b .xm-corpus-tabs button.is-on { color:#10162a; background:#e9f1ff; }
.xm-tstep-b .xm-corpus-tabs button { min-width:0; }
/* 2026-12-18 模型页简化：说明只留一行、未装模型收进开关、chips 小字短名 */
.xm-mmodels-toggle, .xm-models-toggle { margin: 2px 0 8px; }
.xm-mmodels-toggle .xm-chip, .xm-models-toggle .xm-chip { font-size:12px; }
.xm-models { margin-top:6px; }
.xm-mgroup-b .xm-model { padding:7px 10px; }
.xm-mgroup-b .xm-model-note { font-size:11.5px; line-height:1.5; -webkit-line-clamp:1; }
.xm-mgroup-b .xm-model-name { font-size:12.5px; }
.xm-chips { margin:2px 0 8px; }
.xm-chip { padding:5px 11px; font-size:12px; }
.xm-engine-summary .xm-sub:empty { display:none; }
.xm-engine-summary { margin:0 2px 8px; }
/* 2026-12-18 模型页：说明收进 ⓘ，行内只留名字/大小/状态 */
.xm-mgroup-b .xm-model { padding:5px 10px; align-items:center; }
.xm-mgroup-b .xm-model-name { font-size:13px; }
.xm-mgroup-b .xm-model-note { display:none; }
.xm-mgroup-b .xm-model .xm-i { margin-left:2px; }
.xm-mgroup-h { padding:10px 16px 2px; align-items:center; }
.xm-mgroup-b { padding:0 8px 6px 12px; }
/* 2026-12-18 模型页整体对齐训练页：卡片透明度一致、按钮/标签同款高对比度 */
.xm-models-page .xm-models { background:var(--glass); backdrop-filter:blur(10px); border-radius:18px; box-shadow:inset 0 0 0 1px var(--line); }
.xm-models-page .xm-engine-tabs { background:rgba(255,255,255,.32); border-radius:16px; }
.xm-models-page .xm-engine-tab.is-on { background:var(--accent); color:#fff; box-shadow:0 10px 20px -14px rgba(37,48,110,.75); }
.xm-models-page .xm-engine-tab.is-on .xm-engine-tab-sub, .xm-models-page .xm-engine-tab.is-on .xm-engine-tab-count { color:rgba(255,255,255,.82); }
.xm-models-page .xm-engine-tab.is-on .xm-engine-pill { color:#fff; background:rgba(255,255,255,.22); }
.xm-night .xm-models-page .xm-engine-tab.is-on { background:#e9f1ff; color:#10162a; }
.xm-night .xm-models-page .xm-engine-tab.is-on .xm-engine-tab-sub, .xm-night .xm-models-page .xm-engine-tab.is-on .xm-engine-tab-count { color:rgba(16,22,42,.75); }
.xm-models-page .xm-chip { background:rgba(255,255,255,.55); color:var(--ink); font-size:12.5px; font-weight:700; box-shadow:inset 0 0 0 1px var(--line); }
.xm-models-page .xm-chip:hover { background:rgba(255,255,255,.85); }
.xm-models-page .xm-chip.is-on { background:var(--accent); color:#fff; box-shadow:none; }
.xm-night .xm-models-page .xm-chip.is-on { background:#e9f1ff; color:#10162a; }
.xm-models-page .xm-btn { height:32px; padding:0 14px; border-radius:10px; font-size:12.5px; font-weight:700; color:var(--ink); background:rgba(255,255,255,.6); box-shadow:inset 0 0 0 1px var(--line); border:none; backdrop-filter:none; }
.xm-models-page .xm-btn:hover { background:rgba(255,255,255,.9); }
.xm-models-page .xm-btn.xm-btn-primary { color:#fff; background:var(--accent); box-shadow:none; }
.xm-night .xm-models-page .xm-btn { background:rgba(255,255,255,.1); }
.xm-night .xm-models-page .xm-btn.xm-btn-primary { background:#e9f1ff; color:#10162a; }
.xm-models-page .xm-model-ok { color:#157347; font-weight:800; }
.xm-models-page .xm-mgroup-meta.is-ok { color:#157347; font-weight:800; }
.xm-night .xm-models-page .xm-model-ok, .xm-night .xm-models-page .xm-mgroup-meta.is-ok { color:#84d9a8; }
.xm-models-page .xm-mgroup-h b { font-size:13.5px; }
.xm-models-page .xm-engine-summary .xm-sub { color:var(--ink-2); }
/* 2026-12-18 模型页 chips：放大排一行；用途点击再点一下取消；右边合并成「可用模型 / 可下模型」 */
.xm-models-page .xm-chips { flex-wrap:nowrap; align-items:center; gap:8px; overflow-x:auto; padding-bottom:2px; }
.xm-models-page .xm-chip { padding:8px 18px; font-size:14px; border-radius:12px; flex:none; white-space:nowrap; }
.xm-models-seg { margin-left:auto; flex:none; display:inline-flex; padding:3px; border-radius:12px; background:rgba(255,255,255,.35); box-shadow:inset 0 0 0 1px var(--line); }
.xm-models-seg button { height:32px; padding:0 16px; border-radius:9px; font-size:13px; font-weight:700; color:var(--ink); white-space:nowrap; cursor:pointer; }
.xm-models-seg button:hover { background:rgba(255,255,255,.55); }
.xm-models-seg button.is-on { background:var(--accent); color:#fff; }
.xm-models-seg button.is-on:hover { background:var(--accent); }
.xm-night .xm-models-seg button.is-on { background:#e9f1ff; color:#10162a; }
.xm-model-name .xm-only-tag { margin-left:2px; }
.xm-model-name .xm-i { margin-left:2px; }
/* 2026-12-18 「仅 UVR6」标签改成绿色，和整体绿色状态色一致 */
.xm-model-name .xm-only-tag.is-uvr6 { color:#157347; background:rgba(60,190,130,.16); box-shadow:inset 0 0 0 1px rgba(60,190,130,.42); }
.xm-night .xm-model-name .xm-only-tag.is-uvr6 { color:#84d9a8; background:rgba(60,190,130,.18); box-shadow:inset 0 0 0 1px rgba(60,190,130,.35); }
/* 2026-12-18 模型行右侧：状态标记（已下好/当前使用）固定宽度右对齐成一列，按钮统一靠最右对齐 */
.xm-models-page .xm-model-act { flex:none; width:284px; max-width:284px; display:flex; align-items:center; gap:8px; }
.xm-models-page .xm-model-act > .xm-act-inner { flex:1 1 auto; min-width:0; display:flex; align-items:center; gap:6px; justify-content:flex-end; }
.xm-models-page .xm-model-act .xm-model-ok { flex:0 0 62px; width:62px; text-align:right; white-space:nowrap; }
.xm-models-page .xm-model-act > .xm-btn:only-child { margin-left:auto; }
@media (max-width: 1000px) { .xm-models-page .xm-model-act { width:250px; max-width:250px; } .xm-models-page .xm-model-act .xm-model-ok { flex-basis:52px; width:52px; } }
/* 2026-12-18 仅 MSST / 仅 UVR6 标签移到右侧操作区最左边，一列左对齐；右边紧跟状态列（已下好/当前使用）和按钮列 */
.xm-models-page .xm-model-act { width:332px; max-width:332px; }
.xm-models-page .xm-model-act > .xm-model-tag { flex:0 0 60px; width:60px; justify-content:center; margin:0; }
@media (max-width: 1000px) { .xm-models-page .xm-model-act { width:300px; max-width:300px; } .xm-models-page .xm-model-act > .xm-model-tag { flex-basis:56px; width:56px; } }
/* 2026-12-18 修正右侧排布：操作内容包一层固定结构 [标签 60px][状态列 62px][按钮列靠右]，下载/选用/双按钮都对齐；UVR6 标签重新上绿色 */
.xm-models-page .xm-model-act-body { flex:1 1 auto; min-width:0; display:flex; align-items:center; justify-content:flex-end; gap:6px; }
.xm-models-page .xm-model-act-body > .xm-act-inner { flex:1 1 auto; width:100%; min-width:0; display:flex; align-items:center; justify-content:flex-end; gap:8px; }
.xm-models-page .xm-model-act-body .xm-act-btns { flex:1 1 auto; min-width:0; display:flex; align-items:center; justify-content:flex-end; gap:6px; }
.xm-models-page .xm-model-act-body > .xm-model-ok:only-child { margin-right:auto; }
/* 2027-01-01：货架「人声模型」行——面板窄，操作区不要固定 284/332px，把宽度让给音色名和说明 */
.xm-models-page .xm-voice-shelf .xm-model { align-items:flex-start; }
.xm-models-page .xm-voice-shelf .xm-model-act { flex:none; width:auto; max-width:56%; min-width:84px; }
.xm-models-page .xm-voice-shelf .xm-model-act .xm-model-ok { flex:none; width:auto; text-align:right; }
.xm-models-page .xm-model-act .xm-only-tag.is-uvr6 { color:#157347; background:rgba(60,190,130,.16); box-shadow:inset 0 0 0 1px rgba(60,190,130,.42); }
.xm-night .xm-models-page .xm-model-act .xm-only-tag.is-uvr6 { color:#84d9a8; background:rgba(60,190,130,.18); box-shadow:inset 0 0 0 1px rgba(60,190,130,.35); }
/* 2026-12-18 可下模型展开后按流派分小节：小标题弱化，行距紧凑 */
.xm-models-page .xm-msub + .xm-msub { margin-top:4px; }
.xm-models-page .xm-msub-h { display:flex; align-items:center; gap:6px; padding:9px 10px 3px; font-size:12px; font-weight:800; letter-spacing:.03em; color:var(--ink-2); }
.xm-models-page .xm-msub-h small { font-size:11px; font-weight:700; padding:0 6px; border-radius:999px; background:rgba(255,255,255,.5); box-shadow:inset 0 0 0 1px var(--line); color:var(--ink-2); }
.xm-models-page .xm-mgroup-b .xm-model { padding:5px 10px; }
.xm-models-page .xm-msub-h .xm-arrowbtn { margin-left:auto; width:24px; height:24px; }
.xm-arrowbtn.xm-arrowbtn-sm svg { width:14px; height:14px; }
.xm-models-page .xm-msub-h:hover { color:var(--ink); }
/* 2026-12-18 模型页重做：默认「当前配置」卡（四个环节 + 更换）；浏览全部收进第二层；更换抽屉只列该环节候选 */
.xm-models-page .xm-cfg { background:var(--glass); backdrop-filter:blur(10px); border-radius:18px; box-shadow:inset 0 0 0 1px var(--line); padding:16px 18px 14px; margin-top:4px; }
.xm-cfg-head { display:flex; align-items:center; justify-content:space-between; gap:10px; flex-wrap:wrap; }
.xm-cfg-kicker { font-size:12px; font-weight:700; letter-spacing:.08em; color:var(--ink-2); }
.xm-cfg-title { margin-top:4px; font-size:22px; font-weight:900; letter-spacing:.02em; color:var(--ink); }
.xm-cfg-list { margin-top:10px; }
.xm-cfg-row { display:grid; grid-template-columns:minmax(150px,210px) minmax(0,1fr) auto auto; align-items:center; gap:12px; padding:12px 4px; }
.xm-cfg-row + .xm-cfg-row { border-top:1px solid var(--line); }
.xm-cfg-role { display:flex; flex-direction:column; gap:2px; min-width:0; }
.xm-cfg-role b { font-size:13.5px; font-weight:800; color:var(--ink); }
.xm-cfg-role span { font-size:12px; color:var(--ink-2); line-height:1.5; }
.xm-cfg-model { min-width:0; }
.xm-cfg-name { font-size:13.5px; font-weight:800; color:var(--ink); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.xm-cfg-meta { margin-top:2px; font-size:12px; color:var(--ink-2); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.xm-cfg-state { font-size:12px; font-weight:800; color:var(--ink-2); white-space:nowrap; }
.xm-cfg-state.is-ok { color:#157347; }
.xm-cfg-state.is-missing { color:#a15c00; }
.xm-cfg-foot { margin-top:4px; padding-top:10px; border-top:1px solid var(--line); font-size:12px; color:var(--ink-2); line-height:1.6; }
@media (max-width: 760px) { .xm-cfg-row { grid-template-columns:minmax(0,1fr) auto auto; } .xm-cfg-role { grid-column:1 / -1; } }
.xm-browse-bar { display:flex; align-items:center; gap:10px; flex-wrap:wrap; margin:0 0 10px; }
.xm-browse-bar span { font-size:12px; color:var(--ink-2); }
.xm-rolepick { width:min(560px, calc(100vw - 32px)); max-height:82vh; overflow-y:auto; padding:20px 20px 16px; border-radius:22px; }
.xm-rp-head { display:flex; align-items:flex-start; justify-content:space-between; gap:10px; }
.xm-rp-title { margin-top:4px; font-size:20px; font-weight:900; color:var(--ink); }
.xm-rp-close { width:30px; height:30px; flex:none; border-radius:50%; color:var(--ink-2); background:rgba(255,255,255,.5); box-shadow:inset 0 0 0 1px var(--line); cursor:pointer; font-size:13px; }
.xm-rp-close:hover { color:var(--ink); background:#fff; }
.xm-rp-engine { margin-top:8px; font-size:12px; color:var(--ink-2); }
.xm-rp-sec { margin-top:14px; font-size:12px; font-weight:800; letter-spacing:.04em; color:var(--ink-2); }
.xm-rp-list { margin-top:6px; display:flex; flex-direction:column; }
.xm-rp-item { display:flex; align-items:center; gap:10px; padding:9px 4px; }
.xm-rp-item + .xm-rp-item { border-top:1px solid var(--line); }
.xm-rp-text { flex:1; min-width:0; }
.xm-rp-name { display:flex; align-items:center; gap:6px; flex-wrap:wrap; font-size:13px; font-weight:800; color:var(--ink); line-height:1.45; }
.xm-rp-sub { margin-top:2px; font-size:11.5px; color:var(--ink-2); line-height:1.5; }
.xm-rp-more { margin-top:12px; display:flex; align-items:center; gap:6px; width:100%; padding:10px 2px 4px; border-top:1px solid var(--line); font-size:12.5px; font-weight:700; color:var(--ink-2); cursor:pointer; background:transparent; }
.xm-rp-more:hover { color:var(--ink); }
.xm-rp-more svg { transition:transform .2s var(--ease); }
.xm-rp-more svg.is-open { transform:rotate(180deg); }
.xm-rp-foot { margin-top:12px; font-size:12px; color:var(--ink-2); line-height:1.6; }
.xm-rolepick .xm-only-tag.is-uvr6 { color:#157347; background:rgba(60,190,130,.16); box-shadow:inset 0 0 0 1px rgba(60,190,130,.42); }
.xm-rolepick .xm-model-ok { color:#157347; font-weight:800; flex:none; }
.xm-night .xm-rolepick { background:linear-gradient(180deg,#101c3a 0%,#0b1328 100%); color:#e9f1ff; }
.xm-night .xm-rolepick .xm-only-tag.is-uvr6 { color:#84d9a8; background:rgba(60,190,130,.18); }
/* 2026-12-18 设置页重做：默认三块摘要卡（她的声音 / 现在的学歌方案 / 模型与存放位置）；旧内容收进抽屉 */
.xm-models-page .xm-set, .xm-set { display:flex; flex-direction:column; gap:12px; }
.xm-setcard { background:var(--glass); backdrop-filter:blur(10px); border-radius:18px; box-shadow:inset 0 0 0 1px var(--line); padding:15px 18px 15px; }
.xm-setcard-h { display:flex; align-items:center; justify-content:space-between; gap:10px; flex-wrap:wrap; }
.xm-setcard-k { font-size:12px; font-weight:800; letter-spacing:.08em; color:var(--ink-2); }
.xm-set-current { margin-top:6px; font-size:21px; font-weight:900; letter-spacing:.02em; color:var(--ink); line-height:1.35; overflow-wrap:anywhere; }
.xm-set-badge { display:inline-block; margin-left:10px; padding:2px 9px; border-radius:999px; font-size:11.5px; font-weight:800; color:#157347; background:rgba(60,190,130,.16); box-shadow:inset 0 0 0 1px rgba(60,190,130,.42); vertical-align:middle; letter-spacing:0; }
.xm-set-sub { margin-top:5px; font-size:12.5px; line-height:1.7; color:var(--ink-2); }
.xm-setdrawer { width:min(1040px, calc(100vw - 32px)); max-height:86vh; overflow-y:auto; padding:20px 22px 18px; border-radius:22px; }
.xm-setdrawer.is-narrow { width:min(780px, calc(100vw - 32px)); }
.xm-setdrawer-h { display:flex; align-items:flex-start; justify-content:space-between; gap:10px; margin-bottom:12px; }
.xm-setdrawer-t { margin-top:4px; font-size:20px; font-weight:900; letter-spacing:.02em; color:var(--ink); }
.xm-setdrawer .xm-rp-close { flex:none; }
.xm-night .xm-set-badge { color:#84d9a8; background:rgba(60,190,130,.18); }
/* 2026-12-18 声音抽屉重排：去掉上传区和空输入框；声音胶囊 + 已选文件卡（浏览 / 确定）+ 新的目录浏览列表 */
.xm-vset-label { display:flex; align-items:baseline; gap:8px; flex-wrap:wrap; margin:12px 0 8px; font-size:12px; font-weight:800; letter-spacing:.06em; color:var(--ink-2); }
.xm-vset-label:first-of-type { margin-top:2px; }
.xm-vset-label span { font-weight:600; letter-spacing:0; opacity:.8; font-size:12px; }
.xm-vset-chips { display:flex; flex-wrap:wrap; gap:8px; }
.xm-vchip { display:inline-flex; align-items:center; border-radius:14px; background:rgba(255,255,255,.55); box-shadow:inset 0 0 0 1px var(--line); overflow:hidden; max-width:100%; }
.xm-vchip.is-on { background:var(--accent); color:#fff; box-shadow:none; }
.xm-night .xm-vchip.is-on { background:#e9f1ff; color:#10162a; }
.xm-vchip-main { display:inline-flex; align-items:center; gap:6px; height:36px; padding:0 12px; font-size:13px; font-weight:700; color:inherit; background:transparent; border:0; cursor:pointer; min-width:0; }
.xm-vchip-main em { font-style:normal; font-size:11px; font-weight:700; padding:1px 7px; border-radius:999px; background:rgba(255,255,255,.22); }
.xm-vchip:not(.is-on) .xm-vchip-main em { background:rgba(60,190,130,.16); color:#157347; }
.xm-vchip-x { width:28px; height:36px; flex:none; border:0; background:transparent; color:inherit; opacity:.55; cursor:pointer; font-size:15px; line-height:1; }
.xm-vchip-x:hover { opacity:1; }
.xm-vset-div { height:1px; margin:16px 0 2px; background:var(--line); }
.xm-vset-file { display:flex; align-items:center; gap:10px; padding:12px 12px 12px 14px; border-radius:16px; background:rgba(255,255,255,.45); box-shadow:inset 0 0 0 1px var(--line); }
.xm-vset-file-ico { width:36px; height:36px; flex:none; display:grid; place-items:center; border-radius:11px; font-size:16px; background:rgba(255,255,255,.7); box-shadow:inset 0 0 0 1px var(--line); }
.xm-vset-file-text { flex:1; min-width:0; display:flex; flex-direction:column; gap:2px; }
.xm-vset-file-text b { font-size:13.5px; font-weight:800; color:var(--ink); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.xm-vset-file-text small { font-size:11.5px; color:var(--ink-2); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.xm-vset-file .xm-btn { flex:none; }
.xm-vset-file .xm-btn:disabled { opacity:.45; cursor:not-allowed; }
.xm-vpick { margin-top:10px; border-radius:16px; background:rgba(255,255,255,.4); box-shadow:inset 0 0 0 1px var(--line); overflow:hidden; }
.xm-vpick-bar { display:flex; align-items:center; gap:8px; padding:10px 10px; border-bottom:1px solid var(--line); flex-wrap:wrap; }
.xm-vpick-path { flex:1; min-width:0; text-align:right; font-size:12px; color:var(--ink-2); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.xm-vpick-list { display:flex; flex-direction:column; max-height:250px; overflow-y:auto; padding:4px; gap:1px; }
.xm-vpick-item { display:flex; align-items:center; gap:10px; width:100%; padding:9px 10px; border:0; background:transparent; border-radius:10px; text-align:left; font-size:13px; font-weight:700; color:var(--ink); cursor:pointer; }
.xm-vpick-item:hover { background:rgba(255,255,255,.75); }
.xm-vpick-ico { flex:none; width:22px; text-align:center; font-size:15px; }
.xm-vpick-item.is-file .xm-vpick-ico { color:var(--sky); }
.xm-vpick .xm-set-sub { padding:10px 10px; }
.xm-rolepick .xm-vset .xm-set-sub { color:var(--ink-2); }
/* 2026-12-18 学歌进度：默认最近 5 首 + 展开全部按钮；学歌页底部留出 Dock 高度，列表不再被压住 */
.xm-jobs-more { display:flex; align-items:center; justify-content:center; gap:6px; width:100%; margin-top:10px; height:40px; border-radius:14px; border:0; font-size:12.5px; font-weight:700; color:var(--ink-2); background:rgba(255,255,255,.45); box-shadow:inset 0 0 0 1px var(--line); cursor:pointer; }
.xm-jobs-more:hover { color:var(--ink); background:rgba(255,255,255,.8); }
.xm-jobs-more svg { transition:transform .2s var(--ease); }
.xm-jobs-more svg.is-open { transform:rotate(180deg); }
.xm-overlay.is-embedded > .xm-drawer.xm-learn { padding-bottom:132px; }
/* 2026-12-18 搜索结果按纵向高度限住：内部滚动，整体不超出到 Dock 下面；滚动条做细 */
.xm-hits { max-height:calc(100vh - 380px); overflow-y:auto; overscroll-behavior:contain; padding-right:6px; scrollbar-width:thin; scrollbar-color:rgba(30,52,102,.28) transparent; align-content:start; }
.xm-hits::-webkit-scrollbar { width:6px; }
.xm-hits::-webkit-scrollbar-thumb { background:rgba(30,52,102,.26); border-radius:999px; }
.xm-hits::-webkit-scrollbar-track { background:transparent; }
.xm-night .xm-hits { scrollbar-color:rgba(200,220,255,.3) transparent; }
.xm-night .xm-hits::-webkit-scrollbar-thumb { background:rgba(200,220,255,.3); }
.xm-local-empty { display:flex; align-items:center; gap:10px; flex-wrap:wrap; margin-top:14px; }
.xm-local-empty span { font-size:12.5px; color:var(--ink-2); line-height:1.6; }
/* 2026-12-18 学歌页右侧卡片美化：一句短描述 + 两枚信息胶囊（耗时 / 是否就绪），不再是一大段文字 */
.xm-rc-desc { margin-top:6px; font-size:12.5px; line-height:1.65; color:var(--ink-2); }
.xm-rc-pills { display:flex; flex-wrap:wrap; gap:6px; margin-top:11px; }
.xm-rc-pill { display:inline-flex; align-items:center; height:25px; padding:0 11px; border-radius:999px; font-size:11.5px; font-weight:700; white-space:nowrap; color:var(--ink-2); background:rgba(255,255,255,.5); box-shadow:inset 0 0 0 1px var(--line); }
.xm-rc-pill.xm-rc-ok.is-on { color:#157347; background:rgba(60,190,130,.16); box-shadow:inset 0 0 0 1px rgba(60,190,130,.42); }
.xm-rc-pill.xm-rc-ok:not(.is-on) { color:#a15c00; background:rgba(255,166,60,.16); box-shadow:inset 0 0 0 1px rgba(255,166,60,.42); }
.xm-night .xm-rc-pill.xm-rc-ok.is-on { color:#84d9a8; background:rgba(60,190,130,.18); }
.xm-rc-miss { margin-top:8px; font-size:12px; color:var(--ink-2); line-height:1.6; }
.xm-learn-side .xm-sidecard { border-radius:18px; padding:16px 18px 17px; }
.xm-rc-adj { height:28px; padding:0 13px; }
/* 2026-12-18 设置的高级设置改为独立一页：页内返回 + 标题，不再弹层 */
.xm-advpage-head { display:flex; align-items:flex-start; gap:12px; margin:2px 0 14px; flex-wrap:wrap; }
.xm-advpage-head > .xm-btn { margin-top:2px; flex:none; }
.xm-advpage .xm-panel { background:var(--glass); }
/* 2026-12-18 高级设置页统一新装：轻玻璃卡、圆角输入/按钮、链路步骤行收成干净的浅色条 */
.xm-advpage .xm-panel { backdrop-filter:blur(10px); border-radius:18px; box-shadow:inset 0 0 0 1px var(--line); padding:16px 18px 16px; }
.xm-advpage .xm-adv-embedded { background:rgba(255,255,255,.34) !important; border-radius:16px !important; box-shadow:inset 0 0 0 1px var(--line) !important; padding:12px 14px !important; margin-top:12px; }
.xm-advpage .xm-panel-h { font-size:13.5px; font-weight:800; color:var(--ink); }
.xm-advpage .xm-sub { font-size:12.5px; line-height:1.68; color:var(--ink-2); }
.xm-advpage .xm-seg { background:rgba(255,255,255,.36); border-radius:12px; padding:3px; display:inline-flex; gap:2px; }
.xm-advpage .xm-seg button { height:30px; padding:0 14px; border-radius:9px; font-size:12.5px; font-weight:700; color:var(--ink); }
.xm-advpage .xm-seg button.is-on { background:var(--accent); color:#fff; }
.xm-advpage .xm-btn { height:32px; padding:0 14px; border-radius:10px; font-size:12.5px; font-weight:700; color:var(--ink); background:rgba(255,255,255,.6); box-shadow:inset 0 0 0 1px var(--line); border:none; backdrop-filter:none; }
.xm-advpage .xm-btn:hover { background:rgba(255,255,255,.9); }
.xm-advpage .xm-btn.xm-btn-primary { background:var(--accent); color:#fff; box-shadow:none; }
.xm-advpage .xm-input { border-radius:12px; height:36px; background:rgba(255,255,255,.7); backdrop-filter:none; box-shadow:inset 0 0 0 1px rgba(30,52,102,.16); }
.xm-advpage select.xm-input { padding:0 10px; }
.xm-advpage .xm-chain { display:flex; flex-direction:column; gap:6px; }
.xm-advpage .xm-link { border-radius:12px; background:rgba(255,255,255,.5); box-shadow:inset 0 0 0 1px var(--line); padding:9px 12px; }
.xm-advpage .xm-link-n { background:var(--accent); color:#fff; }
.xm-night .xm-advpage .xm-link-n { color:#10162a; background:#e9f1ff; }
.xm-advpage .xm-train-head { cursor:pointer; }
.xm-advpage .xm-toggle { padding:3px 11px; border-radius:999px; background:rgba(255,255,255,.55); box-shadow:inset 0 0 0 1px var(--line); font-size:12px; font-weight:700; color:var(--ink-2) !important; }
.xm-advpage .xm-mini-btn { border-radius:10px; }
.xm-night .xm-advpage .xm-toggle { background:rgba(255,255,255,.1); }
/* 2026-12-18 设置摘要里的引擎一键切换：MSST / UVR6 分段胶囊 */
.xm-setcard .xm-engseg { display:inline-flex; gap:4px; margin-top:10px; padding:4px; border-radius:14px; background:rgba(255,255,255,.36); box-shadow:inset 0 0 0 1px var(--line); }
.xm-engseg button { display:inline-flex; align-items:baseline; gap:6px; height:36px; padding:0 18px; border:0; border-radius:11px; font-size:14px; font-weight:900; letter-spacing:.02em; color:var(--ink); background:transparent; cursor:pointer; }
.xm-engseg button span { font-size:11px; font-weight:700; opacity:.62; letter-spacing:0; }
.xm-engseg button:hover { background:rgba(255,255,255,.6); }
.xm-engseg button.is-on { background:var(--accent); color:#fff; box-shadow:0 10px 18px -12px rgba(37,48,110,.8); }
.xm-engseg button.is-on:hover { background:var(--accent); }
.xm-engseg button:disabled { cursor:progress; opacity:.7; }
.xm-night .xm-engseg button.is-on { background:#e9f1ff; color:#10162a; }
.xm-set-msg { margin:0 2px 10px; }
/* 2026-12-18 高级设置页：链路块不再折叠；整体压紧行高与间距，一屏能看完整条链 */
.xm-advpage .xm-panel { padding:14px 16px 14px; }
.xm-advpage .xm-adv-embedded { margin-top:8px !important; padding:10px 12px !important; }
.xm-advpage .xm-train-head { margin-top:10px !important; }
.xm-advpage .xm-sub { font-size:12px; line-height:1.55; }
.xm-advpage .xm-chain { gap:4px; margin-top:6px; }
.xm-advpage .xm-link { padding:5px 10px; min-height:32px; border-radius:10px; }
.xm-advpage .xm-link-n { width:20px; height:20px; font-size:11px; }
.xm-advpage .xm-link-name { font-size:12.5px; }
.xm-advpage .xm-link-now { font-size:12px; }
.xm-advpage .xm-chain-add { margin-top:2px; }
.xm-advpage .xm-chain-add select { padding:5px 10px; }
.xm-advpage .xm-adv-embedded > .xm-sub:first-of-type { margin-top:2px; }
/* 2026-12-18 高级设置再收紧：去掉与设置摘要/学歌调整重复的引擎、配方和长说明，链路与音高/混音压到一屏内 */
.xm-advpage .xm-panel > .xm-seg { display:none; }
.xm-advpage .xm-panel > .xm-sub { display:none; }
.xm-advpage .xm-adv-embedded > .xm-sub { display:none; }
.xm-advpage .xm-panel { padding:12px 14px 12px; }
.xm-advpage .xm-panel > .xm-panel-h:first-of-type { margin-bottom:2px; }
.xm-advpage .xm-train-head { margin:8px 0 2px !important; font-size:13px !important; }
.xm-advpage .xm-chain { gap:3px; margin-top:4px; }
.xm-advpage .xm-link { padding:3px 9px; min-height:28px; }
.xm-advpage .xm-link-n { width:18px; height:18px; font-size:10.5px; }
.xm-advpage .xm-link-name { font-size:12px; }
.xm-advpage .xm-link-now { font-size:11.5px; }
.xm-advpage .xm-adv-embedded .xm-row { margin-top:4px !important; gap:8px; }
.xm-advpage .xm-adv-embedded .xm-input { height:32px; }
.xm-advpage .xm-adv-embedded select.xm-input { width:auto; min-width:190px; max-width:260px; }
.xm-advpage .xm-adv-embedded .xm-num { width:64px; min-width:0; }
.xm-advpage .xm-chain-add select { height:28px; padding:2px 9px; }
.xm-advpage .xm-adv-embedded { padding:9px 11px !important; }
.xm-advpage .xm-adv-embedded .xm-row input[type="range"] { height:18px; }
/* 2026-12-18 更换抽屉行：名称(1fr) | 引擎标签列(66px，左对齐) | 状态/按钮列(88px，右对齐) */
.xm-rolepick .xm-rp-item { display:grid; grid-template-columns:minmax(0,1fr) 66px 88px; align-items:center; column-gap:10px; padding:9px 4px; }
.xm-rolepick .xm-rp-tag { display:flex; justify-content:flex-start; min-width:0; }
.xm-rolepick .xm-rp-act { display:flex; justify-content:flex-end; align-items:center; justify-self:end; }
.xm-rolepick .xm-rp-name { display:block; font-size:13px; font-weight:800; line-height:1.45; }
.xm-rolepick .xm-rp-sub { margin-top:2px; }
.xm-rolepick .xm-rp-more { justify-content:flex-start; }
.xm-rolepick .xm-rp-subh { display:flex; align-items:center; gap:8px; padding:10px 4px 3px; font-size:11.5px; font-weight:800; letter-spacing:.04em; color:var(--ink-2); }
.xm-rolepick .xm-rp-subh::after { content:''; flex:1; height:1px; background:var(--line); }
.xm-mmodels-page .xm-mgroup, .xm-models-page .xm-mgroup { }
.xm-models-page .xm-mgroup-h .xm-arrowbtn { margin-left:4px; width:28px; height:28px; }
.xm-models-page .xm-mgroup:first-child .xm-mgroup-h { padding-top:10px; }
.xm-models-page .xm-mgroup-h { padding:11px 16px; }
.xm-models-page .xm-mgroup + .xm-mgroup { border-top:1px solid var(--line); }
.xm-models-page .xm-mgroup:not(:has(.xm-mgroup-b)) .xm-mgroup-h { padding-bottom:11px; }
@media (max-width: 980px) { .xm-train-grid { grid-template-columns:1fr; } }
@media (max-width:760px) { .xm-adj { width:100%; border-radius:0; } }

/* ── 页面配色统一：模型/更多/设置等页面共用蓝色玻璃面板与语义色 ── */
.xm-root .xm-page { background: linear-gradient(180deg, color-mix(in srgb, var(--accent) 5%, transparent), transparent 42%); }
.xm-root .xm-tile { background: var(--panel); backdrop-filter: blur(18px); box-shadow: 0 22px 44px -32px rgba(12, 26, 72, .5), inset 0 0 0 1px var(--line); transition: background-color .18s var(--ease), box-shadow .18s var(--ease), transform .18s var(--ease); }
.xm-root .xm-tile:hover { background: var(--panel-hover); box-shadow: 0 26px 48px -30px rgba(12, 26, 72, .55), inset 0 0 0 1px color-mix(in srgb, var(--sky) 26%, var(--line)); transform: translateY(-2px); }
.xm-root button.xm-tile:active { transform: scale(.99); }
.xm-root .xm-tile-ico { color: var(--accent); background: color-mix(in srgb, var(--accent) 10%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 22%, transparent); }
.xm-root .xm-tile-arrow { color: var(--ink-3); }
.xm-root .xm-models-page .xm-cfg,
.xm-root .xm-models-page .xm-models { background: var(--panel); backdrop-filter: blur(18px); border-radius: 22px; box-shadow: 0 22px 48px -36px rgba(12, 26, 72, .45), inset 0 0 0 1px var(--line); }
.xm-root .xm-models-page .xm-models { background: var(--panel-2); border-radius: 18px; }
.xm-root .xm-cfg-row { border-radius: 12px; transition: background-color .18s var(--ease); }
.xm-root .xm-cfg-row:hover { background: color-mix(in srgb, var(--sky) 6%, transparent); }
.xm-root .xm-models-page .xm-btn { height: 32px; padding: 0 14px; border-radius: 999px; font-size: 12.5px; font-weight: 700; color: var(--ink); background: color-mix(in srgb, var(--accent) 16%, var(--glass)); border: 1.5px solid color-mix(in srgb, var(--accent) 65%, transparent); box-shadow: none; backdrop-filter: blur(10px); }
.xm-root .xm-models-page .xm-btn:hover { background: color-mix(in srgb, var(--accent) 26%, var(--glass)); }
.xm-root .xm-models-page .xm-btn.xm-btn-primary { color: #fff; background: var(--accent); border-color: var(--accent); }
.xm-root.xm-night .xm-models-page .xm-btn.xm-btn-primary { color: #10162a; background: #e9f1ff; border-color: #e9f1ff; }
.xm-root .xm-models-page .xm-chip { background: color-mix(in srgb, var(--accent) 8%, var(--glass)); color: var(--ink); box-shadow: inset 0 0 0 1px var(--line); }
.xm-root .xm-models-page .xm-chip:hover { background: var(--panel-hover); }
.xm-root .xm-models-page .xm-chip.is-on { background: var(--accent); color: #fff; box-shadow: none; }
.xm-root.xm-night .xm-models-page .xm-chip.is-on { background: #e9f1ff; color: #10162a; }
.xm-root .xm-engine-tabs, .xm-root .xm-models-seg { background: var(--panel-2); box-shadow: inset 0 0 0 1px var(--line); }
.xm-root .xm-models-seg button:hover { background: var(--panel-hover); }
.xm-root .xm-models-seg button.is-on { background: var(--accent); color: #fff; }
.xm-root.xm-night .xm-models-seg button.is-on { background: #e9f1ff; color: #10162a; }
.xm-root .xm-arrowbtn, .xm-root .xm-rp-close, .xm-root .xm-rc-adj, .xm-root .xm-lib-back { background: var(--panel-2); }
.xm-root .xm-arrowbtn:hover, .xm-root .xm-rp-close:hover, .xm-root .xm-rc-adj:hover { background: var(--panel-hover); color: var(--ink); }
.xm-root .xm-train-main .xm-btn { color: var(--ink); background: color-mix(in srgb, var(--accent) 14%, var(--glass)); border: 1.5px solid color-mix(in srgb, var(--accent) 60%, transparent); }
.xm-root .xm-train-main .xm-btn:hover { background: color-mix(in srgb, var(--accent) 24%, var(--glass)); }
.xm-root .xm-train-main .xm-btn.xm-btn-primary { color: #fff; background: var(--accent); border-color: var(--accent); }
.xm-root.xm-night .xm-train-main .xm-btn.xm-btn-primary { color: #10162a; background: #e9f1ff; border-color: #e9f1ff; }
.xm-root .xm-models-page .xm-model-ok, .xm-root .xm-models-page .xm-mgroup-meta.is-ok, .xm-root .xm-cfg-state.is-ok { color: var(--ok); }
.xm-root.xm-night .xm-models-page .xm-model-ok, .xm-root.xm-night .xm-models-page .xm-mgroup-meta.is-ok, .xm-root.xm-night .xm-cfg-state.is-ok { color: var(--ok); }
.xm-root .xm-mgroup-b .xm-model:hover, .xm-root .xm-mdrawer-b .xm-model:hover { background: color-mix(in srgb, var(--sky) 5%, transparent); }
.xm-root .xm-panel, .xm-root .xm-sidecard { background: var(--panel); backdrop-filter: blur(14px); }
.xm-root .xm-tstep { background: var(--panel-2); backdrop-filter: blur(14px); }
.xm-root .xm-learnbar { background: var(--panel); backdrop-filter: blur(14px); box-shadow: inset 0 0 0 1px var(--line); }
.xm-root .xm-home-btn-glass { background: var(--panel); }
.xm-root .xm-home-btn-glass:hover { background: var(--panel-hover); }

/* ── 统一微交互：悬停/按下/焦点/切换/进入都保持轻、软、克制 ── */
.xm-root button:not(:disabled),
.xm-root [role="button"],
.xm-root .xm-chip, .xm-root .xm-pack, .xm-root .xm-sort, .xm-root .xm-browse-item,
.xm-root .xm-seg button, .xm-root .xm-corpus-tabs button, .xm-root .xm-engine-tab,
.xm-root .xm-dock-item, .xm-root .xm-dock-btn, .xm-root .xm-dock-play, .xm-root .xm-dock-expand,
.xm-root .xm-side-btn, .xm-root .xm-side-theme, .xm-root .xm-link, .xm-root .xm-mdrawer-h,
.xm-root .xm-x, .xm-root .xm-mini-btn, .xm-root .xm-ctl-btn, .xm-root .xm-card, .xm-root .xm-tstep-h {
  -webkit-tap-highlight-color: transparent;
  transition: background-color .18s var(--ease), color .18s var(--ease), box-shadow .18s var(--ease),
    border-color .18s var(--ease), opacity .18s var(--ease), transform .16s var(--ease);
}
.xm-root button:not(:disabled):active,
.xm-root .xm-dock-item:active, .xm-root .xm-dock-btn:active, .xm-root .xm-side-btn:active,
.xm-root .xm-side-theme:active, .xm-root .xm-mdrawer-h:active, .xm-root .xm-x:active,
.xm-root .xm-mini-btn:active, .xm-root .xm-chip:active, .xm-root .xm-pack:active,
.xm-root .xm-engine-tab:active, .xm-root .xm-corpus-tabs button:active {
  transform: scale(.96);
}
.xm-root .xm-ctl-btn:active { transform: scale(.92); }
.xm-root .xm-ctl-main:active { transform: scale(.94); }
.xm-root .xm-dock-play:active { transform: scale(.95); }
.xm-root .xm-link:active { transform: scale(.995); }
.xm-root .xm-card:active { transform: scale(.985); }

/* 悬停 */
.xm-root .xm-chip:hover, .xm-root .xm-sort:hover { transform: translateY(-1px); }
.xm-root .xm-chip.is-on { transform: translateY(-1px); }
.xm-root .xm-card { transition: transform .22s var(--ease), filter .22s var(--ease); }
.xm-root .xm-card:hover { transform: translateY(-2px); }
.xm-root .xm-card:active { transform: scale(.985); }
.xm-root .xm-play { transition: opacity .25s var(--ease), transform .25s var(--ease), background-color .18s var(--ease); }
.xm-root .xm-play:hover { background: rgba(10, 16, 38, .72); }
.xm-root .xm-card:active .xm-play { transform: scale(.94); }
.xm-root .xm-ctl-btn:hover { background: rgba(255, 255, 255, .12); }
.xm-root .xm-ctl-main:hover { filter: brightness(1.07); }
.xm-root .xm-dock-item:hover { background: color-mix(in srgb, var(--glass) 70%, transparent); transform: translateY(-1px); }
.xm-root .xm-dock-item.is-on:hover { transform: none; }
.xm-root .xm-dock-btn:hover { background: color-mix(in srgb, var(--ink) 7%, transparent); }
.xm-root .xm-dock-play:hover { filter: brightness(1.06); transform: scale(1.035); }
.xm-root .xm-dock-expand:hover { transform: translateX(1px); }
.xm-root .xm-side-btn:hover, .xm-root .xm-side-btn.is-on { transform: none; }
.xm-root .xm-side-btn:hover { transform: translateX(1px); }
.xm-root .xm-link:hover { background: color-mix(in srgb, var(--glass) 72%, var(--sky) 8%); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--sky) 34%, var(--line)); }
.xm-root .xm-browse-item:hover { transform: translateX(2px); }
.xm-root .xm-browse-item:active { transform: scale(.995); }
.xm-root .xm-pack:hover { transform: translateY(-1px); }
.xm-root .xm-sort:hover { color: var(--ink); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--sky) 30%, var(--line)); }
.xm-root .xm-seg button:hover:not(.is-on) { color: var(--ink); background: color-mix(in srgb, var(--glass) 70%, transparent); }
.xm-root .xm-seg button.is-on { box-shadow: 0 6px 14px -8px rgba(0, 0, 0, .42); }
.xm-root .xm-engine-tab:hover { color: var(--ink); }
.xm-root .xm-corpus-tabs button:hover:not(.is-on) { background: color-mix(in srgb, var(--glass) 78%, var(--ink) 5%); color: var(--ink); }
.xm-root .xm-mdrawer-h:hover { background: color-mix(in srgb, var(--ink) 5%, transparent); }
.xm-root .xm-tstep-h { border-radius: 16px; }
.xm-root .xm-tstep:hover { box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--sky) 24%, var(--line)); }

/* 开关、输入、选择 */
.xm-root .xm-input, .xm-root select, .xm-root textarea {
  transition: box-shadow .18s var(--ease), background-color .18s var(--ease), border-color .18s var(--ease), color .18s var(--ease);
}
.xm-root .xm-input:hover:not(:focus), .xm-root select:hover:not(:focus), .xm-root textarea:hover:not(:focus) {
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--sky) 28%, var(--line));
}
.xm-root .xm-input:focus, .xm-root select:focus, .xm-root textarea:focus {
  outline: none;
  box-shadow: 0 0 0 1px var(--sky), 0 0 0 4px color-mix(in srgb, var(--sky) 18%, transparent);
}
.xm-root .xm-switch { transition: transform .16s var(--ease); }
.xm-root .xm-switch:active { transform: scale(.94); }
.xm-root .xm-switch:hover i { box-shadow: 0 0 0 4px color-mix(in srgb, var(--sky) 14%, transparent); }
.xm-root .xm-switch i { transition: background-color .18s var(--ease), box-shadow .18s var(--ease); }
.xm-root .xm-switch i::after { transition: left .2s cubic-bezier(.34, 1.56, .64, 1), background-color .18s var(--ease); }

/* 焦点可见 */
.xm-root :where(button, [role="button"], a, .xm-chip, .xm-link, .xm-card, .xm-pack, .xm-sort):focus-visible {
  outline: 2px solid color-mix(in srgb, var(--sky) 75%, transparent);
  outline-offset: 2px;
  border-radius: 10px;
}

/* 面板/弹窗/页面进入 */
.xm-root .xm-page { animation: xm-page-in .24s var(--ease); }
.xm-root .xm-scrim { animation: xm-fade-in .2s ease; }
.xm-root .xm-drawer { animation: xm-rise .26s var(--ease); }
.xm-root .xm-tour { animation: xm-fade-in .2s ease; }
.xm-root .xm-tour-card { animation: xm-pop .26s var(--ease); }
.xm-root .xm-toast { animation: xm-toast-in .24s var(--ease); }
.xm-root .xm-ctxmenu { animation: xm-pop .16s var(--ease); transform-origin: top left; }
@keyframes xm-fade-in { from { opacity: 0; } to { opacity: 1; } }
@keyframes xm-rise { from { opacity: 0; transform: translateY(10px) scale(.985); } to { opacity: 1; transform: none; } }
@keyframes xm-pop { from { opacity: 0; transform: translateY(4px) scale(.97); } to { opacity: 1; transform: none; } }
@keyframes xm-page-in { from { opacity: 0; transform: translateY(6px); } to { opacity: 1; transform: none; } }
@keyframes xm-toast-in { from { opacity: 0; transform: translate(-50%, 8px); } to { opacity: 1; transform: translate(-50%, 0); } }
@media (prefers-reduced-motion: reduce) {
  .xm-root .xm-page, .xm-root .xm-drawer, .xm-root .xm-tour-card, .xm-root .xm-toast, .xm-root .xm-ctxmenu,
  .xm-root .xm-scrim, .xm-root .xm-tour { animation: none; }
  .xm-root .xm-card:hover, .xm-root .xm-chip:hover, .xm-root .xm-chip.is-on, .xm-root .xm-dock-item:hover,
  .xm-root .xm-dock-play:hover, .xm-root .xm-pack:hover, .xm-root .xm-browse-item:hover, .xm-root .xm-side-btn:hover { transform: none; }
}
/* 2026-12-19 新用户引导：设置页顶部「一键准备」大卡 —— 显眼、说清要下什么、点一下就行 */
.xm-onboard { position:relative; overflow:hidden; padding:22px 24px 22px; border-radius:20px; color:#fff; background:linear-gradient(135deg, #2b3a85 0%, #3f54b8 55%, #3d8bff 130%); box-shadow:0 22px 44px -28px rgba(24,34,86,.85), inset 0 0 0 1px rgba(255,255,255,.16); }
.xm-onboard::after { content:''; position:absolute; right:-70px; top:-90px; width:280px; height:280px; border-radius:50%; background:radial-gradient(circle, rgba(160,215,255,.42), rgba(160,215,255,0) 68%); pointer-events:none; }
.xm-onboard > * { position:relative; z-index:1; }
.xm-onboard-kicker { font-size:12px; font-weight:800; letter-spacing:.1em; opacity:.8; }
.xm-onboard-title { margin-top:6px; font-size:26px; font-weight:900; letter-spacing:.01em; line-height:1.28; text-shadow:0 2px 14px rgba(10,16,46,.25); }
.xm-onboard-desc { margin-top:7px; max-width:760px; font-size:13.5px; line-height:1.7; color:rgba(255,255,255,.9); }
.xm-onboard-needs { display:flex; flex-wrap:wrap; gap:6px; margin-top:13px; }
.xm-onboard-need { display:inline-flex; align-items:center; gap:6px; padding:4px 11px; border-radius:999px; font-size:12px; font-weight:600; background:rgba(255,255,255,.14); box-shadow:inset 0 0 0 1px rgba(255,255,255,.16); }
.xm-onboard-need em { font-style:normal; font-size:11px; opacity:.72; font-weight:500; }
.xm-onboard-actions { display:flex; align-items:center; gap:14px; flex-wrap:wrap; margin-top:18px; }
.xm-onboard-go { display:inline-flex; align-items:center; justify-content:center; gap:9px; height:54px; padding:0 32px; border-radius:16px; background:#fff; color:#243074; font-size:17px; font-weight:900; letter-spacing:.01em; box-shadow:0 14px 28px -14px rgba(4,10,40,.6); cursor:pointer; transition:transform .18s var(--ease), box-shadow .18s var(--ease), filter .18s; }
.xm-onboard-go svg { width:20px; height:20px; flex:none; }
.xm-onboard-go:hover { transform:translateY(-1px); filter:brightness(1.03); box-shadow:0 18px 32px -14px rgba(4,10,40,.66); }
.xm-onboard-go:active { transform:scale(.98); }
.xm-onboard-go:disabled { opacity:.72; cursor:progress; transform:none; }
.xm-onboard-tip { flex:1 1 240px; min-width:200px; font-size:12px; line-height:1.6; color:rgba(255,255,255,.78); }
.xm-onboard .xm-warn { color:#5c1a1a; border-radius:12px; }
.xm-onboard .xm-steps { margin-top:12px; }
.xm-onboard .xm-step { color:rgba(255,255,255,.92); font-size:12.5px; }
.xm-onboard .xm-step span { color:rgba(255,255,255,.7); }
.xm-onboard .xm-step-sec { color:rgba(255,255,255,.7); }
.xm-onboard .xm-step i { background:rgba(255,255,255,.45); }
.xm-onboard .xm-step i.is-running { background:#9fd4ff; }
.xm-onboard .xm-step i.is-done { background:#6ff0a8; }
.xm-onboard .xm-step i.is-failed { background:#ff8a8a; }
.xm-onboard .xm-job-bar { background:rgba(255,255,255,.2); }
.xm-onboard .xm-job-bar i { background:linear-gradient(90deg,#fff,#bfe2ff); }
.xm-night .xm-onboard { background:linear-gradient(135deg, #1e2c60 0%, #31479a 58%, #3f7ad6 130%); box-shadow:0 22px 44px -28px rgba(0,0,0,.8), inset 0 0 0 1px rgba(160,200,255,.2); }
/* 首页：环境没准备好时的醒目入口 */
.xm-home-setup { display:inline-flex; align-items:center; gap:8px; margin-top:18px; height:44px; padding:0 22px; border-radius:999px; font-size:13.5px; font-weight:800; color:#fff; background:linear-gradient(135deg, var(--accent), var(--accent-2)); box-shadow:0 14px 26px -14px rgba(37,48,110,.75), inset 0 1px 0 rgba(255,255,255,.18); cursor:pointer; }
.xm-home-setup:hover { filter:brightness(1.08); }
.xm-home-setup svg { width:16px; height:16px; flex:none; }
.xm-night .xm-home-setup { color:#10162a; background:#e9f1ff; }
.xm-home-setup + .xm-home-actions { margin-top:18px; }

/* ── 2026-12-20 工作流页面（高级设置 → 工作流）：macOS 原生风，全部走现有 .xm 语义 token ── */
.xm-root:has(.xm-adv-embedded.is-wf) .xm-drawer.xm-studio { width: min(1520px, calc(100% - 32px)); max-width: min(1520px, calc(100% - 32px)); }
/* 工作流是高级设置里的独立页面（2026-12-20 哥哥要求）：切到工作流时整页只留大画布面板，安装与准备/常用内容隐藏；回常用即恢复 */
.xm-advpage .xm-panel.is-wf-page { background: transparent; box-shadow: none; backdrop-filter: none; padding: 0; }
.xm-advpage .xm-panel.is-wf-page > :not(.xm-adv-embedded) { display: none !important; }
.xm-advpage .xm-adv-embedded.is-wf { margin-top: 0 !important; padding: 14px 16px 16px !important; background: var(--glass) !important; border-radius: 18px !important; box-shadow: inset 0 0 0 1px var(--line) !important; backdrop-filter: blur(14px); }
.xm-wf-tabs { display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap; margin:0 0 10px; }
.xm-wf-tabnote { font-size:12px; color:var(--ink-2); min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.xm-wf { display:block; min-width:0; color:var(--ink); }
.xm-wf-empty { font-size:12px; color:var(--ink-2); padding:10px 2px; }
.xm-wf-head { display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap; margin-bottom:8px; }
.xm-wf-head-t { display:flex; align-items:center; gap:8px; flex-wrap:wrap; min-width:0; }
.xm-wf-title { font-size:14px; font-weight:800; letter-spacing:.01em; }
.xm-wf-badge { display:inline-flex; align-items:center; height:20px; padding:0 8px; border-radius:999px; font-size:10.5px; font-weight:700; white-space:nowrap; }
.xm-wf-badge.is-custom { color:var(--sky); background:var(--accent-soft); box-shadow:inset 0 0 0 1px color-mix(in srgb, var(--sky) 35%, transparent); }
.xm-wf-badge.is-preset { color:var(--ink-2); background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); }
.xm-wf-head-ops { display:flex; align-items:center; gap:6px; flex-wrap:wrap; min-width:0; }
.xm-wf-sel { height:28px; padding:0 8px; border:0; border-radius:8px; font-size:12px; font-weight:600; color:var(--ink); background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); max-width:100%; cursor:pointer; }
.xm-wf-sel:hover:not(:disabled) { background:var(--panel-hover); }
.xm-wf-sel:disabled { opacity:.45; cursor:default; }
.xm-wf-sel:focus-visible { outline:none; box-shadow:0 0 0 1px var(--sky), 0 0 0 4px color-mix(in srgb, var(--sky) 20%, transparent); }
.xm-wf-btn { display:inline-flex; align-items:center; justify-content:center; height:28px; padding:0 11px; border:0; border-radius:8px; font-size:12px; font-weight:600; color:var(--ink); background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); white-space:nowrap; cursor:pointer; transition:background-color .16s ease, box-shadow .16s ease, opacity .16s ease; }
.xm-wf-btn:hover:not(:disabled) { background:var(--panel-hover); }
.xm-wf-btn:disabled { opacity:.42; cursor:default; }
.xm-wf-btn.is-primary { color:#fff; background:var(--accent); box-shadow:none; }
.xm-wf-btn.is-primary:hover:not(:disabled) { background:var(--accent-2); }
.xm-night .xm-wf-btn.is-primary { color:#10162a; background:#e9f1ff; }
.xm-night .xm-wf-btn.is-primary:hover:not(:disabled) { background:#fff; }
.xm-wf-btn:focus-visible, .xm-wf-tb:focus-visible, .xm-wf-linkbtn:focus-visible, .xm-wf-mini:focus-visible { outline:2px solid var(--sky); outline-offset:2px; }
.xm-wf-hint { font-size:12px; line-height:1.6; color:var(--ink-2); padding:7px 10px; border-radius:9px; background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); margin-bottom:10px; }
.xm-wf-hint.is-edit { background:color-mix(in srgb, var(--sky) 7%, var(--glass)); }
.xm-wf-grid { display:grid; grid-template-columns:minmax(0, 1fr) 304px; gap:12px; align-items:start; min-width:0; }
.xm-wf-main { min-width:0; display:flex; flex-direction:column; gap:8px; }
.xm-wf-toolbar { display:flex; align-items:center; gap:4px; flex-wrap:wrap; min-width:0; }
.xm-wf-tb { display:inline-flex; align-items:center; justify-content:center; min-width:26px; height:26px; padding:0 9px; border:0; border-radius:7px; font-size:11.5px; font-weight:600; color:var(--ink-2); background:transparent; white-space:nowrap; cursor:pointer; transition:background-color .15s ease, color .15s ease; }
.xm-wf-tb:hover:not(:disabled) { background:var(--glass); color:var(--ink); }
.xm-wf-tb:disabled { opacity:.38; cursor:default; }
.xm-wf-zoom { min-width:44px; height:26px; padding:0 4px; border:0; border-radius:7px; text-align:center; font-size:11.5px; font-weight:600; color:var(--ink-2); background:transparent; font-variant-numeric:tabular-nums; cursor:pointer; }
.xm-wf-zoom:hover { background:var(--glass); color:var(--ink); }
.xm-wf-zoomit { margin-left:auto; font-size:10.5px; color:var(--ink-3); white-space:nowrap; }
.xm-wf-tgap { flex:1 1 0; min-width:2px; }
.xm-wf-viewport { position:relative; height:clamp(460px, calc(100vh - 290px), 820px); border-radius:12px; overflow:hidden; background-color:color-mix(in srgb, var(--panel-2) 70%, transparent); background-image:radial-gradient(circle, color-mix(in srgb, var(--ink) 11%, transparent) 1px, transparent 1.2px); background-size:18px 18px; box-shadow:inset 0 0 0 1px var(--line); cursor:grab; touch-action:none; user-select:none; -webkit-user-select:none; min-width:0; }
.xm-wf-viewport:active { cursor:grabbing; }
.xm-wf-viewport.is-editing [data-wf-node] { cursor:grab; }
.xm-wf-stage { position:absolute; left:0; top:0; transform-origin:0 0; will-change:transform; }
.xm-wf-edges { position:absolute; left:0; top:0; pointer-events:none; overflow:visible; }
.xm-wf-edge { fill:none; stroke-width:1.2; stroke-linecap:round; }
.xm-wf-edge.is-on { stroke:color-mix(in srgb, var(--ink) 38%, transparent); }
.xm-wf-edge.is-skip { stroke:color-mix(in srgb, var(--ink) 22%, transparent); stroke-dasharray:3 3; }
.xm-wf-edge.is-off { stroke:color-mix(in srgb, var(--ink) 15%, transparent); stroke-dasharray:3 3; }
.xm-wf-arrow-on { fill:color-mix(in srgb, var(--ink) 38%, transparent); }
.xm-wf-arrow-off { fill:color-mix(in srgb, var(--ink) 22%, transparent); }
.xm-wf-node { position:absolute; left:0; top:0; display:flex; flex-direction:column; justify-content:center; gap:2px; padding:7px 10px; border-radius:10px; background:color-mix(in srgb, var(--panel) 86%, var(--glass)); box-shadow:inset 0 0 0 1px var(--line), 0 1px 2px rgba(0,0,0,.05), 0 4px 10px -6px rgba(0,0,0,.18); cursor:pointer; color:var(--ink); overflow:hidden; text-align:left; user-select:none; -webkit-user-select:none; touch-action:none; }
.xm-wf-node:hover { box-shadow:inset 0 0 0 1px color-mix(in srgb, var(--sky) 40%, var(--line)), 0 6px 14px -8px rgba(0,0,0,.3); }
.xm-wf-node.is-sel { box-shadow:inset 0 0 0 1.5px var(--sky), 0 0 0 3px color-mix(in srgb, var(--sky) 18%, transparent), 0 6px 14px -8px rgba(0,0,0,.3); }
.xm-wf-node.is-off { opacity:.6; background:color-mix(in srgb, var(--glass) 35%, transparent); box-shadow:none; border:1px dashed color-mix(in srgb, var(--ink) 24%, transparent); }
.xm-wf-node.is-off:hover { border-color:color-mix(in srgb, var(--sky) 45%, var(--line)); }
.xm-wf-node.is-off.is-sel { border-color:var(--sky); box-shadow:0 0 0 3px color-mix(in srgb, var(--sky) 16%, transparent); }
.xm-wf-node:focus-visible { outline:2px solid var(--sky); outline-offset:2px; }
.xm-night .xm-wf-node { background:color-mix(in srgb, var(--panel) 92%, transparent); }
.xm-wf-node-top { display:flex; align-items:center; gap:5px; font-size:10px; line-height:1.2; color:var(--ink-3); white-space:nowrap; }
.xm-wf-gdot { width:5px; height:5px; border-radius:50%; flex:none; background:var(--ink-3); }
.xm-wf-gdot.is-split { background:var(--sky); }
.xm-wf-gdot.is-voice { background:color-mix(in srgb, var(--sky) 55%, var(--accent)); }
.xm-wf-gdot.is-postfx { background:var(--ink-2); }
.xm-wf-gdot.is-output { background:var(--ok); }
.xm-wf-gdot.is-lyrics { background:color-mix(in srgb, var(--ok) 55%, var(--sky)); }
.xm-wf-node-g { font-weight:700; letter-spacing:.04em; }
.xm-wf-node-flag { margin-left:auto; font-size:9.5px; font-weight:700; opacity:.88; }
.xm-wf-node-name { font-size:13px; font-weight:700; line-height:1.25; letter-spacing:.005em; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.xm-wf-node-sum { font-size:10.5px; line-height:1.3; color:var(--ink-2); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; font-variant-numeric:tabular-nums; }
.xm-wf-status { display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap; font-size:11.5px; color:var(--ink-2); padding:2px 2px 0; }
.xm-wf-status-l { display:flex; align-items:center; gap:6px; flex-wrap:wrap; min-width:0; }
.xm-wf-dot2 { width:7px; height:7px; border-radius:50%; flex:none; background:var(--ok); }
.xm-wf-dot2.is-err { background:#d0573f; }
.xm-wf-sep { opacity:.5; }
.xm-wf-save.is-saving { color:var(--sky); }
.xm-wf-save.xm-wf-error { color:#d0573f; }
.xm-night .xm-wf-save.xm-wf-error { color:#ffb4a0; }
.xm-wf-save.is-saved { color:var(--ok); }
.xm-wf-linkbtn { padding:2px 4px; border:0; border-radius:6px; font-size:11.5px; font-weight:600; color:var(--sky); white-space:nowrap; cursor:pointer; }
.xm-wf-linkbtn:hover { background:var(--glass); }
.xm-wf-issues { list-style:none; margin:0; padding:8px 10px; border-radius:9px; background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); font-size:11.5px; line-height:1.6; display:flex; flex-direction:column; gap:3px; color:var(--ink-2); }
.xm-wf-issues li { position:relative; padding-left:12px; }
.xm-wf-issues li::before { content:''; position:absolute; left:2px; top:7px; width:5px; height:5px; border-radius:50%; background:var(--ink-3); }
.xm-wf-issues li.is-ok { color:var(--ok); }
.xm-wf-issues li.is-ok::before { background:var(--ok); }
.xm-wf-issues li.is-warn::before { background:color-mix(in srgb, #b26a00 70%, var(--ink-2)); }
.xm-wf-issues li.xm-wf-error { color:#d0573f; }
.xm-wf-issues li.xm-wf-error::before { background:#d0573f; }
.xm-night .xm-wf-issues li.xm-wf-error { color:#ffb4a0; }
.xm-wf-alert { font-size:12px; line-height:1.55; color:#b23c26; background:color-mix(in srgb, #d0573f 9%, transparent); box-shadow:inset 0 0 0 1px color-mix(in srgb, #d0573f 30%, transparent); border-radius:8px; padding:6px 9px; }
.xm-night .xm-wf-alert { color:#ffb4a0; }
.xm-wf-note { font-size:11.5px; line-height:1.5; color:var(--ink-2); padding:0 2px; }
.xm-wf-insp { min-width:0; max-height:clamp(520px, calc(100vh - 250px), 860px); overflow-y:auto; background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); border-radius:12px; padding:12px; backdrop-filter:blur(10px); color:var(--ink); }
.xm-wf-insp-k { font-size:10.5px; font-weight:700; letter-spacing:.06em; color:var(--ink-3); margin-bottom:6px; }
.xm-wf-insp-h { display:flex; align-items:flex-start; justify-content:space-between; gap:8px; }
.xm-wf-insp-name { font-size:15px; font-weight:800; line-height:1.3; }
.xm-wf-insp-id { margin-top:2px; font-size:11px; color:var(--ink-3); font-family:ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; }
.xm-wf-insp-desc { margin:8px 0; font-size:12px; line-height:1.55; color:var(--ink-2); }
.xm-wf-insp-off { font-size:11.5px; line-height:1.5; color:var(--ink-2); padding:6px 8px; border-radius:8px; background:color-mix(in srgb, var(--ink) 5%, transparent); margin-bottom:8px; }
.xm-wf-field { display:flex; align-items:center; justify-content:space-between; flex-wrap:wrap; gap:8px; padding:6px 0; border-top:1px solid var(--line); min-width:0; }
.xm-wf-dl { flex:1 1 100%; display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap; min-width:0; padding:6px 8px; border-radius:8px; background:color-mix(in srgb, var(--sky) 7%, var(--glass)); box-shadow:inset 0 0 0 1px var(--line); font-size:11.5px; line-height:1.5; color:var(--ink-2); }
.xm-wf-dl > span { min-width:0; overflow-wrap:anywhere; }
.xm-wf-dl .xm-wf-btn { height:24px; padding:0 10px; font-size:11.5px; }
.xm-wf-globalhint { margin-top:6px; font-size:10.5px; line-height:1.55; color:var(--ink-3); }
.xm-wf-dirty { margin-left:5px; font-size:10px; font-weight:700; color:var(--sky); white-space:nowrap; }
.xm-wf-save.is-pending { color:var(--sky); font-weight:700; }
.xm-wf-pendbar { display:flex; align-items:center; justify-content:space-between; gap:10px; flex-wrap:wrap; margin:0 0 10px; padding:8px 10px; border-radius:10px; background:color-mix(in srgb, var(--sky) 10%, var(--glass)); box-shadow:inset 0 0 0 1px color-mix(in srgb, var(--sky) 45%, var(--line)); }
.xm-wf-pendbar-t { display:flex; align-items:baseline; gap:8px; flex-wrap:wrap; min-width:0; }
.xm-wf-pendbar-k { font-size:12px; font-weight:800; color:var(--ink); white-space:nowrap; }
.xm-wf-pendbar-sum { font-size:11.5px; line-height:1.5; color:var(--ink-2); min-width:0; overflow-wrap:anywhere; }
.xm-wf-pendbar-ops { display:flex; align-items:center; gap:6px; flex:none; }
.xm-wf-pendbar-save { min-width:64px; }
.xm-wf-field-l { font-size:11.5px; color:var(--ink-3); flex:none; }
.xm-wf-field-v { font-size:11.5px; font-weight:600; color:var(--ink); text-align:right; overflow-wrap:anywhere; min-width:0; }
.xm-wf-field .xm-wf-sel { max-width:62%; min-width:0; font-weight:600; }
.xm-wf-insp-sec { margin-top:8px; padding-top:8px; border-top:1px solid var(--line); }
.xm-wf-insp-sec-h { display:flex; align-items:center; justify-content:space-between; margin-bottom:4px; font-size:11.5px; font-weight:700; color:var(--ink-2); }
.xm-wf-count { font-size:11px; font-weight:500; color:var(--ink-3); }
.xm-wf-noparam { font-size:11.5px; color:var(--ink-3); padding:4px 0; }
.xm-wf-param { padding:8px 0 9px; border-bottom:1px solid color-mix(in srgb, var(--line) 65%, transparent); }
.xm-wf-param:last-of-type { border-bottom:none; padding-bottom:2px; }
.xm-wf-param-top { display:flex; align-items:center; justify-content:space-between; gap:6px; flex-wrap:wrap; min-height:18px; }
.xm-wf-param-l { font-size:12px; font-weight:700; color:var(--ink); }
.xm-wf-param-tags { display:inline-flex; align-items:center; gap:4px; flex:none; }
.xm-wf-tag { display:inline-flex; align-items:center; height:18px; padding:0 6px; border-radius:999px; font-size:10px; font-weight:700; color:var(--ink-2); background:color-mix(in srgb, var(--ink) 6%, transparent); white-space:nowrap; }
.xm-wf-tag.is-mod { color:var(--sky); background:var(--accent-soft); }
.xm-wf-mini { height:18px; padding:0 6px; border:0; border-radius:6px; font-size:10px; font-weight:700; color:var(--ink-2); background:transparent; cursor:pointer; }
.xm-wf-mini:hover { background:var(--glass); color:var(--ink); }
.xm-wf-ctl { display:flex; align-items:center; gap:6px; margin-top:5px; min-height:28px; min-width:0; }
.xm-wf-range { flex:1 1 auto; min-width:56px; height:18px; margin:0; padding:0; background:transparent; accent-color:var(--sky); cursor:pointer; }
.xm-wf-range:disabled { opacity:.5; cursor:default; }
.xm-wf-num { width:58px; height:28px; padding:0 6px; border:0; border-radius:7px; background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); color:var(--ink); font-size:12px; font-variant-numeric:tabular-nums; text-align:right; }
.xm-wf-num:focus-visible { outline:none; box-shadow:0 0 0 1px var(--sky), 0 0 0 4px color-mix(in srgb, var(--sky) 18%, transparent); }
.xm-wf-num:disabled { opacity:.5; }
.xm-wf-unit { font-size:10.5px; color:var(--ink-3); flex:none; min-width:20px; }
.xm-wf-param-desc { margin-top:4px; font-size:10.5px; line-height:1.5; color:var(--ink-3); }
.xm-wf-text, .xm-wf-select { width:100%; height:30px; border-radius:8px; font-size:12px; }
.xm-wf-sw { position:relative; display:inline-block; width:34px; height:20px; flex:none; cursor:pointer; }
.xm-wf-sw input { position:absolute; inset:0; width:100%; height:100%; margin:0; opacity:0; cursor:pointer; }
.xm-wf-sw i { position:absolute; inset:0; border-radius:999px; background:color-mix(in srgb, var(--ink) 20%, transparent); transition:background-color .15s ease; pointer-events:none; }
.xm-wf-sw i::after { content:''; position:absolute; top:2px; left:2px; width:16px; height:16px; border-radius:50%; background:#fff; box-shadow:0 1px 2px rgba(0,0,0,.25); transition:transform .15s ease; }
.xm-wf-sw input:checked + i { background:var(--sky); }
.xm-wf-sw input:checked + i::after { transform:translateX(14px); }
.xm-wf-sw input:disabled { cursor:default; }
.xm-wf-sw input:disabled + i { opacity:.5; }
.xm-wf-sw input:focus-visible + i { box-shadow:0 0 0 2px color-mix(in srgb, var(--sky) 55%, transparent); }
.xm-wf-reset-node { margin-top:8px; width:100%; height:30px; }
@media (max-width: 900px) {
  .xm-wf-grid { grid-template-columns:minmax(0, 1fr); }
  .xm-wf-insp { max-height:none; }
  .xm-wf-viewport { height:420px; }
}
@media (max-width: 560px) {
  .xm-wf-viewport { height:340px; }
  .xm-wf-zoomit { display:none; }
  .xm-wf-head-ops { width:100%; }
  .xm-wf-head-ops .xm-wf-sel { flex:1 1 90px; min-width:0; }
  .xm-wf-tabnote { display:none; }
}


/* ── 2026-12-20 第 10 步：常用设置页精简——安装与准备一行摘要、更多设置折叠 ── */
.xm-cfg-sum { display:flex; align-items:center; gap:8px; flex-wrap:wrap; }
.xm-cfg-sum .xm-panel-h { margin:0; }
.xm-cfg-sum-v { font-size:12px; color:var(--ink-2); }
.xm-cfg-sum .xm-btn { margin-left:auto; }
.xm-cfg-prep { margin-top:10px; padding-top:8px; border-top:1px dashed var(--line); }
.xm-cfg-eng { margin-top:14px; }
.xm-cfg-eng > .xm-panel-h { margin:0; }
.xm-cfg-eng > .xm-seg { margin-top:6px; }
.xm-cfg-eng > .xm-sub { margin:6px 0 0; font-size:12px; color:var(--ink-2); }
.xm-cfg-fold { display:flex; align-items:center; justify-content:space-between; gap:8px; width:100%; background:none; border:0; padding:0; cursor:pointer; color:inherit; font-family:inherit; text-align:left; }
.xm-cfg-fold .xm-sub { margin:0; font-weight:400; }
.xm-cfg-more-body { margin-top:2px; }

/* ── M4-1（2026-12-20）：节点运行态——任务页节点条 + 工作流页运行条/节点徽标 ── */
.xm-job-nodes { display:flex; flex-wrap:wrap; gap:4px 5px; margin-top:6px; }
.xm-job-node { display:inline-flex; align-items:center; gap:4px; font-size:10.5px; line-height:1.55; padding:1px 6px; border-radius:999px; color:var(--ink-2); background:color-mix(in srgb, var(--ink) 4%, transparent); box-shadow:inset 0 0 0 1px var(--line); white-space:nowrap; }
.xm-job-node i { width:6px; height:6px; border-radius:50%; background:color-mix(in srgb, var(--ink) 30%, transparent); flex:none; }
.xm-job-node em { font-style:normal; opacity:.72; }
.xm-job-node.is-running { color:var(--sky); background:var(--accent-soft, color-mix(in srgb, var(--sky) 10%, transparent)); box-shadow:inset 0 0 0 1px color-mix(in srgb, var(--sky) 38%, transparent); font-weight:700; }
.xm-job-node.is-running i { background:var(--sky); animation:xm-pulse 1.1s ease-in-out infinite; }
.xm-job-node.is-done { color:var(--ink); }
.xm-job-node.is-done i { background:#2f9e6b; }
.xm-job-node.is-cached i { background:#7aa7c7; }
.xm-job-node.is-skipped { opacity:.62; }
.xm-job-node.is-failed { color:#c0392b; background:color-mix(in srgb,#c0392b 8%, transparent); box-shadow:inset 0 0 0 1px color-mix(in srgb,#c0392b 36%, transparent); font-weight:700; }
.xm-job-node.is-failed i { background:#c0392b; }
.xm-job-fail { margin-top:4px; font-size:11.5px; line-height:1.5; color:#c0392b; overflow-wrap:anywhere; }
.xm-wf-run { display:flex; align-items:center; gap:6px 8px; flex-wrap:wrap; margin:0 0 8px; padding:6px 10px; border-radius:10px; font-size:11.5px; line-height:1.5; color:var(--ink-2); background:color-mix(in srgb, var(--sky) 6%, var(--glass)); box-shadow:inset 0 0 0 1px var(--line); min-width:0; }
.xm-wf-run.is-failed { background:color-mix(in srgb,#c0392b 6%, var(--glass)); }
.xm-wf-run-t { font-weight:800; color:var(--ink); white-space:nowrap; }
.xm-wf-run-title { color:var(--ink); min-width:0; max-width:46%; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.xm-wf-run-state { min-width:0; overflow-wrap:anywhere; }
.xm-wf-run.is-running .xm-wf-run-state { color:var(--sky); font-weight:700; }
.xm-wf-run.is-failed .xm-wf-run-state { color:#c0392b; }
.xm-wf-runflag { font-size:9.5px; line-height:1.5; font-weight:700; padding:0 5px; border-radius:999px; white-space:nowrap; color:var(--ink-2); background:color-mix(in srgb, var(--ink) 6%, transparent); }
.xm-wf-runflag.is-running { color:#fff; background:var(--sky); animation:xm-pulse 1.1s ease-in-out infinite; }
.xm-wf-runflag.is-done { color:#1e7a52; background:color-mix(in srgb,#2f9e6b 14%, transparent); }
.xm-wf-runflag.is-cached { color:#3f6f8f; background:color-mix(in srgb,#7aa7c7 16%, transparent); }
.xm-wf-runflag.is-skipped { opacity:.65; }
.xm-wf-runflag.is-failed { color:#fff; background:#c0392b; }
.xm-wf-node.is-run-running { box-shadow:inset 0 0 0 1.5px var(--sky), 0 0 0 3px color-mix(in srgb, var(--sky) 16%, transparent), 0 6px 14px -8px rgba(0,0,0,.3); }
.xm-wf-node.is-run-failed { box-shadow:inset 0 0 0 1.5px #c0392b, 0 0 0 3px color-mix(in srgb,#c0392b 14%, transparent), 0 6px 14px -8px rgba(0,0,0,.3); }
.xm-wf-pv-img { display:block; width:100%; margin-top:6px; border-radius:8px; box-shadow:inset 0 0 0 1px var(--line); background:color-mix(in srgb, var(--glass) 70%, transparent); }


/* 2026-12-20：学歌进度里的只读迷你工作流（缩小的节点图，只读不可编辑） */
.xm-mini-flow { margin-top:8px; padding:7px 10px 6px; border-radius:12px; background:color-mix(in srgb, var(--glass) 62%, transparent); box-shadow:inset 0 0 0 1px var(--line); max-width:860px; pointer-events:auto; user-select:none; -webkit-user-select:none; }
.xm-mini-flow-tag { display:flex; align-items:center; gap:5px; font-size:10px; line-height:1.4; color:var(--ink-3); margin:0 0 1px 2px; letter-spacing:.03em; }
.xm-mini-flow-tag i { width:5px; height:5px; border-radius:50%; background:color-mix(in srgb, var(--ink) 30%, transparent); }
.xm-mini-flow svg { display:block; width:100%; height:auto; max-height:280px; overflow:visible; }
.xm-mf-edge { fill:none; stroke:color-mix(in srgb, var(--ink) 20%, transparent); stroke-width:1.3; }
.xm-mf-edge.is-on { stroke:color-mix(in srgb, #2f6fed 55%, transparent); stroke-width:1.6; }
.xm-mf-edge.is-bad { stroke:#c0392b; stroke-width:1.6; }
.xm-mf-node rect { fill:color-mix(in srgb, var(--panel) 90%, var(--glass)); stroke:color-mix(in srgb, var(--ink) 16%, transparent); stroke-width:1; }
.xm-mf-node .xm-mf-dot { fill:color-mix(in srgb, var(--ink) 28%, transparent); }
.xm-mf-node .xm-mf-name { font-family:inherit; font-size:11.4px; font-weight:700; fill:var(--ink); }
.xm-mf-node .xm-mf-name.is-long { font-size:9.9px; }
.xm-mf-node .xm-mf-status { font-family:inherit; font-size:9px; fill:var(--ink-3); }
.xm-mf-node.is-done rect { stroke:color-mix(in srgb, #2f9e6b 48%, transparent); }
.xm-mf-node.is-done .xm-mf-dot { fill:#2f9e6b; }
.xm-mf-node.is-done .xm-mf-status { fill:#1e7a52; }
.xm-mf-node.is-running rect { stroke:#2f6fed; stroke-width:1.6; fill:color-mix(in srgb, #2f6fed 6%, var(--panel)); }
.xm-mf-node.is-running .xm-mf-dot { fill:#2f6fed; animation:xm-pulse 1.1s ease-in-out infinite; }
.xm-mf-node.is-running .xm-mf-status { fill:#2f6fed; font-weight:700; }
.xm-mf-node.is-cached rect { stroke:color-mix(in srgb, #7aa7c7 55%, transparent); fill:color-mix(in srgb, #7aa7c7 8%, var(--panel)); }
.xm-mf-node.is-cached .xm-mf-dot { fill:#3f6f8f; }
.xm-mf-node.is-cached .xm-mf-status { fill:#3f6f8f; }
.xm-mf-node.is-skipped { opacity:.55; }
.xm-mf-node.is-failed rect { stroke:#c0392b; stroke-width:1.6; fill:color-mix(in srgb, #c0392b 7%, var(--panel)); }
.xm-mf-node.is-failed .xm-mf-dot { fill:#c0392b; }
.xm-mf-node.is-failed .xm-mf-status { fill:#c0392b; font-weight:700; }
.xm-mf-node.is-waiting .xm-mf-name { fill:var(--ink-2); font-weight:600; }
.xm-mf-node.is-waiting .xm-mf-status { fill:var(--ink-3); }
@media (prefers-reduced-motion: reduce) { .xm-mf-node.is-running .xm-mf-dot { animation:none; } }

/* ===== 内核精调层 FineTune（实验副本 2026-12-20）：左链路 + 右检查器 ===== */
.xm-ft { display:flex; flex-direction:column; gap:12px; height:calc(100vh - 130px); min-height:480px; font-size:13px; }
.xm-ft-bar { height:50px; flex:none; border-radius:18px; background:var(--glass); backdrop-filter:blur(10px); box-shadow:inset 0 0 0 1px var(--line); display:flex; align-items:center; padding:0 14px; gap:12px; }
.xm-ft-back { border:1px solid var(--line); background:var(--panel-2); color:var(--ink-2); border-radius:8px; padding:5px 11px; font-size:11px; cursor:pointer; }
.xm-ft-back:hover { background:var(--accent-soft); }
.xm-ft-crumb { font-size:12px; color:var(--ink-2); }
.xm-ft-crumb b { color:var(--ink); font-weight:700; }
.xm-ft-sub { font-size:11px; color:var(--ink-3); }
.xm-ft-bar-r { margin-left:auto; display:flex; align-items:center; gap:10px; }
.xm-ft-kbd { font-size:10px; border:1px solid var(--line); border-radius:5px; padding:2px 6px; color:var(--ink-2); }
.xm-ft-save { height:32px; padding:0 16px; border-radius:9px; background:var(--accent); color:#fff; font-weight:700; font-size:12px; border:none; cursor:pointer; }
.xm-ft-save.is-dirty { background:var(--warn,#c47a1e); color:#fff; }
.xm-ft-save:disabled { opacity:.5; cursor:default; }
.xm-ft-cols { display:flex; gap:12px; flex:1; min-height:0; }
.xm-ft-left { width:44%; min-width:320px; flex:none; background:var(--glass); backdrop-filter:blur(10px); box-shadow:inset 0 0 0 1px var(--line); border-radius:18px; display:flex; flex-direction:column; min-height:0; overflow:hidden; }
.xm-ft-right { flex:1; min-width:0; background:var(--glass); backdrop-filter:blur(10px); box-shadow:inset 0 0 0 1px var(--line); border-radius:18px; display:flex; flex-direction:column; min-height:0; overflow:hidden; }
.xm-ft-ph { padding:12px 15px 10px; border-bottom:1px solid var(--line); display:flex; align-items:center; gap:10px; flex:none; font-weight:700; font-size:13px; }
.xm-ft-ph small { font-size:11px; color:var(--ink-3); font-weight:400; }
.xm-ft-ph em { margin-left:auto; font-style:normal; font-size:10px; color:var(--ok); background:color-mix(in srgb, var(--ok) 12%, transparent); border-radius:20px; padding:3px 9px; font-weight:600; }
.xm-ft-presets { display:flex; gap:5px; padding:10px 14px 4px; flex:none; }
.xm-ft-presets button { border:1px solid var(--line); background:var(--panel-2); color:var(--ink-2); border-radius:8px; padding:5px 13px; font-size:11px; cursor:pointer; font-weight:600; }
.xm-ft-presets button.is-on { background:var(--accent); color:#fff; border-color:transparent; }
.xm-ft-tip { padding:5px 15px 8px; font-size:10.5px; color:var(--ink-3); flex:none; }
.xm-ft-steps { flex:1; overflow:auto; padding:4px 10px 12px; }
.xm-ft-step { display:flex; align-items:center; gap:9px; padding:8px 10px; border-radius:9px; margin-bottom:4px; cursor:pointer; border:1px solid transparent; transition:background .12s; }
.xm-ft-step:hover { background:var(--panel-2); }
.xm-ft-step.is-on { background:color-mix(in srgb, var(--accent) 12%, transparent); border-color:color-mix(in srgb, var(--accent) 45%, transparent); }
.xm-ft-step.is-off { opacity:.55; }
.xm-ft-step.is-off .xm-ft-name { font-weight:500; }
.xm-ft-step.is-off .xm-ft-dot { background:var(--ink-3); }
.xm-ft-n { width:20px; height:20px; border-radius:6px; background:var(--panel-2); border:1px solid var(--line); display:grid; place-items:center; font-size:10px; color:var(--ink-2); flex:none; font-variant-numeric:tabular-nums; }
.xm-ft-step.is-on .xm-ft-n { background:var(--accent); color:#fff; border-color:transparent; }
.xm-ft-dot { width:6px; height:6px; border-radius:50%; flex:none; }
.xm-ft-dot.is-req { background:var(--ok); }
.xm-ft-dot.is-opt { background:var(--warn,#c47a1e); }
.xm-ft-name { font-size:12px; font-weight:600; min-width:76px; }
.xm-ft-meta { font-size:10px; color:var(--ink-3); flex:1; text-align:right; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.xm-ft-sw { width:26px; height:15px; border-radius:9px; background:var(--accent); position:relative; flex:none; transition:background .15s; }
.xm-ft-sw i { position:absolute; right:2px; top:2px; width:11px; height:11px; border-radius:50%; background:#fff; transition:all .15s; }
.xm-ft-sw.is-locked { background:color-mix(in srgb, var(--accent) 55%, transparent); cursor:default; }
.xm-ft-sw.is-off { background:color-mix(in srgb, var(--ink-3) 35%, transparent); }
.xm-ft-sw.is-off i { left:2px; right:auto; }
.xm-ft-inspect { padding:14px 18px; overflow:auto; flex:1; }
.xm-ft-insp-h { display:flex; align-items:baseline; gap:9px; margin-bottom:4px; }
.xm-ft-insp-h h3 { font-size:17px; }
.xm-ft-tag { font-size:10px; color:var(--ink-2); border:1px solid var(--line); border-radius:5px; padding:2px 6px; }
.xm-ft-insp-sub { font-size:11px; color:var(--ink-3); line-height:1.6; margin-bottom:16px; }
.xm-ft-group { font-size:11px; font-weight:700; color:var(--ink-2); margin:16px 0 8px; padding-bottom:6px; border-bottom:1px solid var(--line); }
.xm-ft-field { margin-bottom:15px; }
.xm-ft-field-h { display:flex; align-items:center; gap:8px; font-size:11px; color:var(--ink-2); margin-bottom:7px; font-weight:600; }
.xm-ft-val { margin-left:auto; color:var(--ink); font-variant-numeric:tabular-nums; }
.xm-ft-dlrow { margin-left:auto; display:flex; align-items:center; gap:6px; flex-wrap:wrap; justify-content:flex-end; }
.xm-ft-dlrow .xm-ft-val { margin-left:0; }
.xm-ft-dlbtn { height:auto; padding:4px 9px; font-size:11px; line-height:1.4; }
.xm-ft-dltag { font-size:10.5px; color:var(--ink-3); white-space:nowrap; }
.xm-ft-mini { border:1px solid var(--line); background:var(--panel-2); color:var(--ink-2); border-radius:5px; font-size:10px; padding:1px 6px; cursor:pointer; }
.xm-ft-ctl { display:flex; align-items:center; gap:10px; }
.xm-ft-range { flex:1; height:5px; accent-color:var(--accent); cursor:pointer; }
.xm-ft-num { width:64px; height:30px; border-radius:7px; border:1px solid var(--line); background:var(--panel-2); color:var(--ink); padding:0 7px; font-size:12px; }
.xm-ft-select { width:100%; height:32px; border-radius:8px; border:1px solid var(--line); background:var(--panel-2); color:var(--ink); padding:0 9px; font-size:12px; font-family:inherit; }
.xm-ft-hint { font-size:10.5px; color:var(--ink-3); line-height:1.6; margin-top:6px; }
.xm-ft-seg { display:flex; gap:4px; background:var(--panel-2); padding:3px; border-radius:9px; border:1px solid var(--line); }
.xm-ft-seg button { flex:1; border:none; background:transparent; color:var(--ink-2); border-radius:7px; padding:6px; font-size:11px; cursor:pointer; font-weight:600; }
.xm-ft-seg button.is-on { background:var(--accent); color:#fff; }
.xm-ft-off { padding:12px; border-radius:9px; background:var(--panel-2); color:var(--ink-2); font-size:11px; line-height:1.6; margin-bottom:12px; }
.xm-ft-spacer { height:14px; }
.xm-ft-footline { font-size:10.5px; color:var(--ink-3); line-height:1.6; border-top:1px solid var(--line); padding-top:10px; }
.xm-ft-footline b { color:var(--warn,#c47a1e); }
.xm-ft-reset { margin-top:10px; border:1px solid var(--line); background:var(--panel-2); color:var(--ink-2); border-radius:8px; padding:6px 12px; font-size:11px; cursor:pointer; }
.xm-ft-status { height:48px; flex:none; box-shadow:0 -1px 0 var(--line); border-radius:0 0 18px 18px; display:flex; align-items:center; gap:11px; padding:0 18px; font-size:11px; color:var(--ink-2); background:var(--glass); backdrop-filter:blur(10px); }
.xm-ft-sdot { width:7px; height:7px; border-radius:50%; background:var(--ok); display:inline-block; margin-right:5px; }
.xm-ft-sep { color:var(--ink-3); }
.xm-ft-status b { color:var(--ink); }
.xm-ft-status-r { margin-left:auto; display:flex; gap:12px; align-items:center; }
.xm-ft-discard { border:1px solid var(--line); background:var(--panel-2); color:var(--ink-2); border-radius:7px; padding:4px 10px; font-size:11px; cursor:pointer; }
.xm-ft-note { color:var(--ok); font-size:10.5px; }
.xm-ft-err { color:#c0392b; font-size:10.5px; }
.xm-ft-more { flex:none; margin:0 10px 10px; padding:8px 10px; border:1px solid var(--line); background:var(--panel-2); color:var(--ink-2); border-radius:9px; font-size:11px; cursor:pointer; text-align:left; }
.xm-ft-more:hover, .xm-ft-more.is-on { background:var(--accent-soft); color:var(--ink); }
.xm-ft-paths { display:flex; flex-direction:column; gap:6px; }
.xm-ft-pathrow { display:flex; align-items:center; gap:10px; font-size:11px; color:var(--ink-2); }
.xm-ft-pathrow > span { width:140px; flex:none; }
.xm-ft-checks { display:flex; flex-wrap:wrap; gap:6px 14px; margin:6px 0 8px; font-size:12px; }
.xm-ft-check { display:inline-flex; align-items:center; gap:6px; cursor:pointer; }
@media (max-width: 900px) { .xm-ft-cols { flex-direction:column; } .xm-ft-left { width:100%; min-width:0; max-height:44%; } }
@media (prefers-reduced-motion: reduce) { .xm-ft-step, .xm-ft-sw, .xm-ft-sw i { transition:none; } }
/* ===== 模型页结构重做（2026-12-20）：左 4 环节 + 右候选列表，不再用抽屉 ===== */
.xm-mc-head-r { margin-left:auto; display:flex; align-items:center; gap:8px; flex-wrap:wrap; justify-content:flex-end; }
.xm-mc-stat { font-size:11px; color:var(--ink-3); white-space:nowrap; }
.xm-mc-eng { display:inline-flex; gap:2px; padding:3px; border-radius:10px; background:var(--glass); box-shadow:inset 0 0 0 1px var(--line); }
.xm-mc-eng button { height:26px; padding:0 12px; border-radius:7px; font-size:11px; font-weight:700; color:var(--ink-2); cursor:pointer; }
.xm-mc-eng button.is-on { background:var(--accent); color:#fff; }
.xm-mc-eng button:disabled { opacity:.6; cursor:default; }
.xm-mc-cols { display:flex; gap:12px; height:calc(100vh - 150px); min-height:420px; }
.xm-mc-left { width:300px; flex:none; display:flex; flex-direction:column; background:var(--glass); backdrop-filter:blur(10px); box-shadow:inset 0 0 0 1px var(--line); border-radius:18px; overflow:hidden; min-height:0; }
.xm-mc-right { flex:1; min-width:0; display:flex; flex-direction:column; background:var(--glass); backdrop-filter:blur(10px); box-shadow:inset 0 0 0 1px var(--line); border-radius:18px; overflow:hidden; min-height:0; }
.xm-mc-ph { padding:12px 15px 10px; display:flex; align-items:center; gap:10px; flex:none; font-weight:700; font-size:13px; }
.xm-mc-ph small { font-size:11px; color:var(--ink-3); font-weight:400; }
.xm-mc-roles { flex:1; overflow:auto; padding:0 10px 10px; display:flex; flex-direction:column; gap:6px; }
.xm-mc-role { display:flex; flex-direction:column; gap:3px; text-align:left; padding:10px 12px; border-radius:12px; border:1px solid transparent; background:transparent; cursor:pointer; color:var(--ink); }
.xm-mc-role:hover { background:var(--panel-2); }
.xm-mc-role.is-on { background:color-mix(in srgb, var(--accent) 12%, transparent); border-color:color-mix(in srgb, var(--accent) 45%, transparent); }
.xm-mc-role-h { display:flex; align-items:center; gap:8px; }
.xm-mc-role-h b { font-size:12px; }
.xm-mc-state { margin-left:auto; font-size:10px; color:var(--ink-3); white-space:nowrap; }
.xm-mc-state.is-ok { color:var(--ok); font-weight:600; }
.xm-mc-role-m { font-size:12px; font-weight:600; display:flex; flex-direction:column; gap:1px; }
.xm-mc-role-m em { font-style:normal; font-weight:400; font-size:10px; color:var(--ink-3); }
.xm-mc-role-meta { font-size:10px; color:var(--ink-3); }
.xm-mc-allbtn { flex:none; margin:0 10px 10px; padding:8px 10px; border:1px solid var(--line); background:var(--panel-2); color:var(--ink-2); border-radius:9px; font-size:11px; cursor:pointer; text-align:left; }
.xm-mc-allbtn:hover, .xm-mc-allbtn.is-on { background:color-mix(in srgb, var(--accent) 12%, transparent); color:var(--ink); }
.xm-mc-search { flex:none; padding:0 14px 8px; }
.xm-mc-input { width:100%; height:32px; border-radius:9px; border:1px solid var(--line); background:var(--panel-2); color:var(--ink); padding:0 10px; font-size:12px; outline:none; }
.xm-mc-input:focus-visible { box-shadow:0 0 0 1px var(--accent), 0 0 0 4px color-mix(in srgb, var(--accent) 16%, transparent); }
.xm-mc-scroll { flex:1; overflow:auto; padding:0 12px 12px; min-height:0; }
.xm-mc-sec { font-size:11px; font-weight:700; color:var(--ink-2); margin:6px 2px 8px; }
.xm-mc-item { display:flex; align-items:center; gap:10px; padding:9px 10px; border-radius:10px; border:1px solid transparent; margin-bottom:4px; }
.xm-mc-item:hover { background:var(--panel-2); }
.xm-mc-item.is-cur { background:color-mix(in srgb, var(--accent) 10%, transparent); border-color:color-mix(in srgb, var(--accent) 35%, transparent); }
.xm-mc-item-dot { width:7px; height:7px; border-radius:50%; flex:none; background:var(--line); }
.xm-mc-item.is-cur .xm-mc-item-dot { background:var(--ok); }
.xm-mc-item-text { flex:1; min-width:0; }
.xm-mc-item-name { display:flex; align-items:center; gap:6px; flex-wrap:wrap; font-size:12px; font-weight:700; }
.xm-mc-item-sub { margin-top:2px; font-size:10.5px; color:var(--ink-3); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.xm-mc-item-act { flex:none; display:flex; align-items:center; gap:8px; }
.xm-mc-recommend { font-size:10px; font-weight:700; color:var(--accent); border:1px solid color-mix(in srgb, var(--accent) 50%, transparent); border-radius:5px; padding:1px 5px; }
.xm-mc-dl { display:inline-flex; align-items:center; gap:6px; font-size:10.5px; color:var(--ink-2); }
.xm-mc-bar { width:64px; height:5px; border-radius:9px; background:var(--panel-2); overflow:hidden; box-shadow:inset 0 0 0 1px var(--line); }
.xm-mc-bar i { display:block; height:100%; background:var(--accent); }
.xm-mc-foot { flex:none; padding:8px 14px; border-top:1px solid var(--line); font-size:10.5px; color:var(--ink-3); }
@media (max-width: 900px) { .xm-mc-cols { flex-direction:column; height:auto; } .xm-mc-left { width:100%; } }
@media (prefers-reduced-motion: reduce) { .xm-mc-role, .xm-mc-item { transition:none; } }
/* 2026-12-20 学歌配置摘要：卡片内容整体居中对齐 */
.xm-set .xm-setcard { display:flex; flex-direction:column; align-items:center; text-align:center; gap:4px; }
.xm-set .xm-setcard-h { justify-content:center; width:100%; }
.xm-set .xm-set-current { text-align:center; }
.xm-set .xm-set-sub { text-align:center; }
.xm-set .xm-engseg { align-self:center; }
.xm-set .xm-setcard-actions { margin-top:12px; display:flex; justify-content:center; }
.xm-set .xm-cfg-foot { text-align:center; }
/* 2026-12-20 学歌配置摘要：宽屏三卡并排（Bento 三列），免得上中下居中后两侧空 */
@media (min-width: 1000px) {
  .xm-set { display:grid; grid-template-columns:repeat(3, minmax(0,1fr)); gap:14px; align-items:stretch; }
  .xm-set .xm-onboard, .xm-set .xm-cfg-foot { grid-column:1 / -1; }
  .xm-set .xm-setcard { height:100%; padding:20px 16px 18px; }
  .xm-set .xm-set-current { font-size:19px; }
  .xm-set .xm-setcard-actions { margin-top:auto; padding-top:14px; }
  .xm-set .xm-set-sub { margin-top:4px; }
}
@media (max-width: 999px) {
  .xm-set .xm-setcard { width:100%; max-width:640px; margin-left:auto; margin-right:auto; }
}



/* 2026-12-20 关于页统一：居中卡片，与学歌配置摘要同款 */
.xm-about-cards { display:grid; grid-template-columns:repeat(2, minmax(0,1fr)); gap:14px; align-items:stretch; }
.xm-about-cards .xm-setcard { display:flex; flex-direction:column; align-items:center; justify-content:center; text-align:center; gap:4px; padding:20px 22px 18px; height:100%; }
@media (max-width: 999px) { .xm-about-cards { grid-template-columns:1fr; max-width:700px; margin:0 auto; } }
.xm-about-cards .xm-setcard-h { justify-content:center; width:100%; }
.xm-about-cards .xm-set-sub { text-align:center; }
.xm-about-cards .xm-set-badge.is-warn { color:#92600a; background:rgba(245,158,11,.16); box-shadow:inset 0 0 0 1px rgba(245,158,11,.42); }
.xm-about-cards .xm-setcard-actions { margin-top:10px; display:flex; justify-content:center; }
.xm-about-text { margin-top:8px; max-width:720px; text-align:left; font-size:12.5px; line-height:1.8; color:var(--ink-2); }
.xm-about-update { display:flex; flex-direction:column; align-items:center; gap:4px; width:100%; }
.xm-about-update .xm-tour-list { text-align:left; max-width:640px; margin:6px auto 0; }


/* 2026-12-20 一键准备页可选链路：推荐 / 快速 / 轻量 */
.xm-preset-pick-h { margin-top: 14px; font-size: 12.5px; font-weight: 800; color: var(--ink); display: flex; align-items: baseline; flex-wrap: wrap; gap: 6px; }
.xm-preset-pick-h span { font-weight: 500; font-size: 11.5px; color: var(--ink-2); opacity: .95; }
.xm-preset-list { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; margin-top: 8px; }
.xm-preset-card { display: flex; flex-direction: column; align-items: stretch; gap: 5px; text-align: left; min-width: 0; padding: 10px 12px 11px; border: 0; border-radius: 13px; background: var(--glass); color: var(--ink); box-shadow: inset 0 0 0 1px var(--line); cursor: pointer; font: inherit; transition: background-color .15s ease, box-shadow .15s ease, transform .12s ease; }
.xm-preset-card:hover:not(:disabled) { background: var(--panel-hover); }
.xm-preset-card:active:not(:disabled) { transform: scale(.985); }
.xm-preset-card.is-on { background: var(--accent-soft); box-shadow: inset 0 0 0 1.5px var(--sky), 0 8px 18px -14px rgba(20, 40, 100, .45); }
.xm-preset-card:focus-visible { outline: none; box-shadow: 0 0 0 2px var(--sky), 0 0 0 4px color-mix(in srgb, var(--sky) 22%, transparent); }
.xm-preset-card:disabled { cursor: default; opacity: .66; }
.xm-preset-top { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; min-width: 0; }
.xm-preset-top b { font-size: 14px; font-weight: 800; letter-spacing: .01em; }
.xm-preset-tag { font-style: normal; font-size: 10.5px; font-weight: 700; padding: 2px 7px; border-radius: 999px; background: color-mix(in srgb, var(--sky) 14%, transparent); color: var(--sky); white-space: nowrap; }
.xm-preset-cur { margin-left: auto; font-style: normal; font-size: 10.5px; font-weight: 700; color: var(--ok); white-space: nowrap; }
.xm-preset-desc { font-size: 11.5px; line-height: 1.55; color: var(--ink-2); overflow-wrap: anywhere; }
.xm-prep-presets { margin-top: 12px; padding: 11px 12px 12px; border-radius: 14px; background: color-mix(in srgb, var(--glass) 70%, transparent); box-shadow: inset 0 0 0 1px var(--line); }
.xm-prep-presets .xm-preset-pick-h { margin-top: 0; }
/* 蓝色引导大卡里的版本：白字/半透明白底，选中项翻成白底深字 */
.xm-onboard .xm-preset-pick-h { color: #fff; margin-top: 13px; }
.xm-onboard .xm-preset-pick-h span { color: rgba(255, 255, 255, .78); }
.xm-onboard .xm-preset-card { background: rgba(255, 255, 255, .1); color: #fff; box-shadow: inset 0 0 0 1px rgba(255, 255, 255, .2); }
.xm-onboard .xm-preset-card:hover:not(:disabled) { background: rgba(255, 255, 255, .17); }
.xm-onboard .xm-preset-card.is-on { background: #fff; color: #243074; box-shadow: 0 12px 24px -14px rgba(4, 10, 40, .6), inset 0 0 0 1px rgba(255, 255, 255, .9); }
.xm-onboard .xm-preset-tag { background: rgba(255, 255, 255, .17); color: #fff; }
.xm-onboard .xm-preset-desc { color: rgba(255, 255, 255, .85); }
.xm-onboard .xm-preset-cur { color: #9fe3bd; }
.xm-onboard .xm-preset-card.is-on .xm-preset-tag { background: rgba(63, 84, 184, .12); color: #3f54b8; }
.xm-onboard .xm-preset-card.is-on .xm-preset-desc { color: rgba(36, 48, 116, .74); }
.xm-onboard .xm-preset-card.is-on .xm-preset-cur { color: #237a4a; }
.xm-onboard .xm-preset-card:focus-visible { box-shadow: 0 0 0 2px #fff, 0 0 0 4px rgba(159, 212, 255, .6); }
@media (max-width: 720px) {
  .xm-preset-list { grid-template-columns: 1fr; }
}
/* 2026-12-20：一键准备完成后回主页，Dock 的「学歌」脉冲高亮 + 提示泡泡「已经可以开始学歌了」 */
.xm-dock-item.is-pulse {
  position: relative; z-index: 2; color: #fff !important;
  background: linear-gradient(135deg, #3d8bff, #6f7bff) !important;
  box-shadow: 0 0 0 0 rgba(61, 139, 255, .6), 0 10px 22px -10px rgba(61, 139, 255, .9) !important;
  animation: xm-learn-pulse 1.35s ease-in-out infinite;
  will-change: transform, box-shadow;
}
.xm-night .xm-dock-item.is-pulse {
  color: #10162a !important;
  background: linear-gradient(135deg, #e9f1ff, #b8dcff) !important;
  box-shadow: 0 0 0 0 rgba(160, 210, 255, .7), 0 10px 22px -10px rgba(160, 210, 255, .7) !important;
}
.xm-dock-item.is-pulse svg { transform: scale(1.08); }
@keyframes xm-learn-pulse {
  0%, 100% { transform: scale(1); box-shadow: 0 0 0 0 rgba(61, 139, 255, .6), 0 8px 18px -12px rgba(61, 139, 255, .75); }
  50% { transform: scale(1.1); box-shadow: 0 0 0 10px rgba(61, 139, 255, 0), 0 14px 28px -8px rgba(61, 139, 255, 1); }
}
.xm-learn-hint {
  position: fixed; left: 50%; bottom: 96px; transform: translateX(-50%); z-index: 80;
  display: inline-flex; align-items: center; gap: 7px; height: 42px; padding: 0 18px 0 14px;
  border-radius: 999px; font-size: 13.5px; font-weight: 800; letter-spacing: .02em; white-space: nowrap;
  color: #fff; background: linear-gradient(135deg, #2b3a85 0%, #3d7df0 100%);
  box-shadow: 0 18px 38px -18px rgba(24, 34, 86, .9), inset 0 0 0 1px rgba(255, 255, 255, .28);
  pointer-events: none; animation: xm-learn-hint-in .32s ease both;
}
.xm-learn-hint svg { width: 16px; height: 16px; flex: none; }
.xm-learn-hint::after {
  content: ''; position: absolute; left: 50%; bottom: -5px; width: 10px; height: 10px;
  background: #3d7df0; transform: translateX(-50%) rotate(45deg); border-radius: 2px;
  box-shadow: 1px 1px 0 rgba(255, 255, 255, .12) inset;
}
.xm-night .xm-learn-hint {
  color: #10162a; background: linear-gradient(135deg, #eef5ff, #bfdcff);
  box-shadow: 0 18px 38px -18px rgba(0, 0, 0, .8), inset 0 0 0 1px rgba(255, 255, 255, .5);
}
.xm-night .xm-learn-hint::after { background: #d7e9ff; }
@keyframes xm-learn-hint-in {
  from { opacity: 0; transform: translate(-50%, 8px) scale(.96); }
  to { opacity: 1; transform: translate(-50%, 0) scale(1); }
}
@media (prefers-reduced-motion: reduce) {
  .xm-dock-item.is-pulse { animation: none; box-shadow: 0 0 0 3px rgba(61, 139, 255, .35), 0 10px 22px -10px rgba(61, 139, 255, .85) !important; }
  .xm-learn-hint { animation: none; }
}

/* 2026-12-23 Batch 46：统一键盘焦点可见样式（之前只有迷你播放器有 focus-visible，主界面按钮/输入键盘操作看不到焦点）。 */
.xm-root button:focus-visible, .xm-root a:focus-visible, .xm-root input:focus-visible, .xm-root select:focus-visible,
.xm-root textarea:focus-visible, .xm-root [role="button"]:focus-visible, .xm-root [tabindex]:focus-visible {
  outline: 2px solid #6f8cff; outline-offset: 2px;
}
.xm-day .xm-root button:focus-visible, .xm-day button:focus-visible { outline-color: #3f63e8; }
.xm-body button:focus-visible, .xm-body a:focus-visible { outline: 2px solid #6f8cff; outline-offset: 2px; }

/* 2026-12-23 Batch 53：哥哥说首页封面/卡片上的常驻「⋯」小点多余、挡封面——已全部撤回（只保留右键菜单与原有按钮）；下面只留菜单图标/焦点样式。 */
.xm-ctx-ico { display:inline-flex; align-items:center; justify-content:center; font-size:15px; }
.xm-ctxmenu button[role="menuitem"]:focus-visible, .xm-ctxmenu button:focus-visible { outline:2px solid #6f8cff; outline-offset:-2px; }

/* 2026-12-23 Batch 50：钢琴卷帘拖动更跟手（禁止触摸滚动/文字选择抢手势；拖动中不做过渡动画）。 */
.xm-roll { touch-action: none; user-select: none; -webkit-user-select: none; }
.xm-roll-note, .xm-roll-curve, .xm-roll-sel { transition: none !important; }

/* 2026-12-23 Batch 52：主唱分轨异常提示条（播放页悬浮在歌词上方） + 任务卡警告 */
.xm-multi-warn { position: absolute; left: 50%; top: 58px; transform: translateX(-50%); z-index: 8; width: max-content; max-width: min(720px, 92%); text-align: center; pointer-events: auto; box-shadow: 0 10px 30px -14px rgba(0,0,0,.5); }
.xm-job-warning { font-size: 12px; line-height: 1.55; }

/* 2026-12-30 0.4.9 AI 访问（MCP）页：分组行布局（对齐「其他工具」的玻璃卡片风格） */
.xm-ai-card { margin-top: 14px; padding: 2px 20px; }
.xm-ai-row { padding: 14px 0; border-top: 1px solid var(--line); }
.xm-ai-row:first-child { border-top: none; }
.xm-ai-rowhead { display: flex; align-items: flex-start; gap: 12px; }
.xm-ai-ico { flex: none; width: 34px; height: 34px; margin-top: 1px; border-radius: 10px; display: inline-flex; align-items: center; justify-content: center; background: var(--accent-soft); color: var(--sky); }
.xm-ai-ico svg { width: 18px; height: 18px; }
.xm-ai-rowtext { flex: 1; min-width: 0; }
.xm-ai-rowtitle { font-size: 14px; font-weight: 800; color: var(--ink); line-height: 1.5; }
.xm-ai-rowsub { margin-top: 3px; font-size: 12.5px; line-height: 1.65; color: var(--ink-2); }
.xm-ai-rowsub code { font-family: ui-monospace, "SFMono-Regular", Consolas, "Cascadia Mono", monospace; font-size: 12px; }
.xm-ai-ctl { flex: none; display: flex; align-items: center; gap: 8px; margin-left: 8px; }
.xm-ai-statetxt { font-size: 12px; color: var(--ink-2); margin-right: 2px; }
.xm-ai-pill { flex: none; display: inline-flex; align-items: center; gap: 6px; height: 26px; padding: 0 11px; border-radius: 999px; font-size: 12px; font-weight: 700; color: var(--ink-2); background: color-mix(in srgb, var(--ink) 8%, transparent); box-shadow: inset 0 0 0 1px var(--line); }
.xm-ai-pill i { width: 7px; height: 7px; border-radius: 50%; background: var(--ink-3); }
.xm-ai-pill.is-on { color: var(--ok); background: color-mix(in srgb, var(--ok) 12%, transparent); }
.xm-ai-pill.is-on i { background: var(--ok); }
.xm-ai-note { margin: 10px 0 0 46px; font-size: 12.5px; line-height: 1.6; color: var(--ok); }
.xm-ai-note.is-bad { color: #b02a37; }
.xm-night .xm-ai-note.is-bad { color: #ff9aa2; }
.xm-ai-code { display: block; margin: 10px 0 0 46px; padding: 10px 14px; border-radius: 12px; background: var(--panel-2); box-shadow: inset 0 0 0 1px var(--line); font-family: ui-monospace, "SFMono-Regular", Consolas, "Cascadia Mono", monospace; font-size: 12px; line-height: 1.65; color: var(--ink); white-space: pre-wrap; word-break: break-all; }
pre.xm-ai-code { margin-bottom: 0; overflow: auto; max-height: 280px; }
.xm-ai-cmdline { margin: 8px 0 0 46px; display: flex; align-items: baseline; gap: 8px; font-size: 12px; line-height: 1.6; }
.xm-ai-cmdlabel { flex: none; color: var(--ink-3); }
.xm-ai-cmdline code { font-family: ui-monospace, "SFMono-Regular", Consolas, "Cascadia Mono", monospace; word-break: break-all; color: var(--ink); }
.xm-ai-footico { width: 14px; height: 14px; vertical-align: -2px; margin-right: 5px; color: var(--ink-3); }
.xm-ai-card .xm-btn { white-space: nowrap; }
.xm-ai-card .xm-btn:focus-visible, .xm-ai-card .xm-switch input:focus-visible + i { outline: 2px solid var(--sky); outline-offset: 2px; }
@media (max-width: 760px) {
  .xm-ai-rowhead { flex-wrap: wrap; }
  .xm-ai-ctl { margin-left: 46px; }
  .xm-ai-code, .xm-ai-cmdline, .xm-ai-note { margin-left: 0; }
}

/* 2026-12-30 0.4.9 关于页「立即更新」：更新源下拉 + 进度条 */
.xm-upd-src { display: flex; align-items: center; gap: 10px; margin-top: 12px; width: 100%; max-width: 100%; box-sizing: border-box; }
.xm-upd-src > span { flex: none; }
.xm-upd-src select { flex: 1 1 0; min-width: 0; width: 100%; max-width: 100%; height: 34px; padding: 0 10px; font-size: 13px; text-overflow: ellipsis; }
.xm-upd-note { margin-top: 6px; font-size: 12px; line-height: 1.45; color: var(--ink-2); text-align: center; max-width: 100%; overflow-wrap: anywhere; }
.xm-upd-prog { margin-top: 10px; }
.xm-upd-bar { height: 6px; border-radius: 999px; overflow: hidden; background: color-mix(in srgb, var(--ink) 10%, transparent); box-shadow: inset 0 0 0 1px var(--line); }
.xm-upd-bar > i { display: block; height: 100%; border-radius: 999px; background: linear-gradient(90deg, var(--sky), var(--sky-2)); transition: width .25s var(--ease); }
.xm-upd-bar > i.is-indet { animation: xm-upd-slide 1.1s ease-in-out infinite alternate; }
@keyframes xm-upd-slide { from { transform: translateX(-60%); } to { transform: translateX(320%); } }
.xm-upd-prog .xm-set-sub.is-bad, .xm-set-sub.is-bad { color: #b02a37; }
.xm-night .xm-upd-prog .xm-set-sub.is-bad, .xm-night .xm-set-sub.is-bad { color: #ff9aa2; }

/* 2026-12-24 接入记录页 */
.xm-access-card { margin-top: 14px; }
.xm-access-tip { font-size: 11.5px; color: var(--ink-2); opacity: .85; }
.xm-access-err { margin-top: 8px; padding: 10px 14px; border-radius: 12px; font-size: 13px; color: #b02a37; background: rgba(220, 80, 90, .12); box-shadow: inset 0 0 0 1px rgba(220, 80, 90, .3); }
.xm-access-list { margin-top: 8px; display: flex; flex-direction: column; }
.xm-access-row { display: flex; align-items: center; gap: 12px; padding: 11px 2px; border-top: 1px solid var(--line); }
.xm-access-row:first-child { border-top: none; }
.xm-access-main { min-width: 0; flex: 1; }
.xm-access-name { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; font-size: 14.5px; font-weight: 800; color: var(--ink); line-height: 1.5; }
.xm-access-note { margin-top: 2px; font-size: 12.5px; color: var(--ink-2); line-height: 1.5; word-break: break-word; }
.xm-access-ops { display: flex; align-items: center; gap: 6px; flex: none; }
.xm-access-badge { display: inline-block; padding: 1px 8px; border-radius: 999px; font-size: 11px; font-weight: 800; letter-spacing: 0; }
.xm-access-badge.is-approved { color: #157347; background: rgba(60, 190, 130, .16); box-shadow: inset 0 0 0 1px rgba(60, 190, 130, .42); }
.xm-access-badge.is-pending { color: #8a5a00; background: rgba(240, 170, 40, .16); box-shadow: inset 0 0 0 1px rgba(240, 170, 40, .42); }
.xm-access-badge.is-blocked { color: #a12b3a; background: rgba(220, 80, 90, .14); box-shadow: inset 0 0 0 1px rgba(220, 80, 90, .36); }
.xm-access-state { flex: none; font-size: 12px; font-weight: 800; padding: 2px 9px; border-radius: 999px; white-space: nowrap; }
.xm-access-state.is-ok { color: #157347; background: rgba(60, 190, 130, .16); }
.xm-access-state.is-run { color: #0b6fb8; background: rgba(0, 120, 212, .12); }
.xm-access-state.is-bad { color: #a12b3a; background: rgba(220, 80, 90, .14); }
.xm-access-state.is-muted { color: var(--ink-2); background: rgba(120, 120, 130, .12); }
.xm-access-log { margin-top: 8px; display: flex; flex-direction: column; }
.xm-access-logrow { display: flex; align-items: flex-start; gap: 12px; padding: 10px 2px; border-top: 1px solid var(--line); }
.xm-access-logrow:first-child { border-top: none; }
.xm-access-logmain { min-width: 0; flex: 1; }
.xm-access-logside { flex: none; display: flex; flex-direction: column; align-items: flex-end; gap: 4px; }
.xm-access-src { display: inline-block; margin-left: 6px; padding: 0 7px; border-radius: 999px; font-size: 11px; font-weight: 700; color: var(--ink-2); background: rgba(120, 120, 130, .12); }
.xm-access-time { font-size: 11.5px; color: var(--ink-2); opacity: .8; white-space: nowrap; }
.xm-access-empty { padding: 16px 2px 6px; font-size: 13px; color: var(--ink-2); }


/* 2026-12-31 17:50 左上角 LOGO 条展开式「我的声音 / 双人合唱」快捷条（像播放条一样拉长/缩回，8 秒不操作自动缩回） */
.xm-home-top { z-index: 65; align-items: flex-start; }
.xm-home-top-acts { position: absolute; right: 0; top: 0; flex: none; }
.xm-brandbar-wrap { position: absolute; left: 0; top: 0; display: flex; flex-direction: column; align-items: flex-start; max-width: calc(100% - 96px); z-index: 66; }
.xm-brandbar { display: inline-flex; align-items: center; max-width: 100%; height: 38px; overflow: hidden; flex: none; border-radius: 999px; background: rgba(255,255,255,.5); backdrop-filter: blur(14px); box-shadow: inset 0 0 0 1px rgba(255,255,255,.62), 0 10px 26px -18px rgba(30,52,102,.5); padding: 0 5px; transition: background .22s var(--ease), box-shadow .22s var(--ease); }
.xm-night .xm-brandbar { background: rgba(14,24,50,.5); box-shadow: inset 0 0 0 1px rgba(160,200,255,.18), 0 10px 26px -18px rgba(0,0,0,.6); }
.xm-brandbar-wrap.xm-bb-open .xm-brandbar, .xm-brandbar-wrap.xm-bb-panel .xm-brandbar { background: rgba(255,255,255,.66); box-shadow: inset 0 0 0 1px rgba(255,255,255,.78), 0 14px 34px -18px rgba(30,52,102,.55); }
.xm-night .xm-brandbar-wrap.xm-bb-open .xm-brandbar, .xm-night .xm-brandbar-wrap.xm-bb-panel .xm-brandbar { background: rgba(20,34,66,.66); box-shadow: inset 0 0 0 1px rgba(160,200,255,.28), 0 14px 34px -18px rgba(0,0,0,.65); }
.xm-brand-main { display: inline-flex; align-items: center; gap: 9px; height: 100%; padding: 0 2px 0 0; color: var(--ink); cursor: pointer; white-space: nowrap; border-radius: 999px; }
.xm-brand-main:focus-visible, .xm-brand-arrow:focus-visible, .xm-brand-part:focus-visible { outline: 2px solid var(--sky); outline-offset: 2px; }
.xm-brandbar-logo { width: 28px; height: 28px; border-radius: 9px; display: grid; place-items: center; color: #fff; font-size: 15px; font-style: normal; font-weight: 800; background: linear-gradient(135deg, #4c7dff, #67b6ff); box-shadow: 0 6px 14px -8px rgba(61,139,255,.8); flex: none; }
.xm-brandbar-name { font-size: 14px; font-weight: 800; letter-spacing: .02em; }
.xm-brandbar-tag { font-size: 10.5px; font-weight: 800; padding: 1px 7px; border-radius: 999px; background: var(--accent-soft); color: var(--ink); line-height: 1.5; }
.xm-brandbar-tag.is-duet { background: color-mix(in srgb, var(--sky) 22%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--sky) 36%, transparent); }
.xm-brand-extra { display: flex; align-items: center; width: 0; opacity: 0; overflow: hidden; flex: none; pointer-events: none; }
.xm-brand-extra-in { display: flex; align-items: center; flex: none; height: 38px; width: max-content; }
.xm-brandbar-sep { width: 1px; height: 18px; margin: 0 3px; background: var(--line); flex: none; }
.xm-brand-part { display: flex; align-items: center; gap: 7px; height: 30px; padding: 0 7px; border-radius: 10px; cursor: pointer; text-align: left; color: var(--ink); white-space: nowrap; transition: background .15s ease; }
.xm-brand-part:hover { background: rgba(255,255,255,.42); }
.xm-night .xm-brand-part:hover { background: rgba(160,200,255,.10); }
.xm-brand-part-ico { width: 24px; height: 24px; border-radius: 8px; display: grid; place-items: center; flex: none; color: var(--ink); background: color-mix(in srgb, var(--ink) 7%, transparent); }
.xm-brand-part-ico.is-duet { color: var(--sky); background: color-mix(in srgb, var(--sky) 12%, transparent); }
.xm-brand-part-txt { display: flex; flex-direction: column; min-width: 0; }
.xm-brand-part-k { display: flex; align-items: center; gap: 4px; font-size: 9.5px; line-height: 1.25; font-weight: 700; color: var(--ink-2); letter-spacing: .03em; }
.xm-brand-part-v { font-size: 11.5px; line-height: 1.3; font-weight: 700; color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 192px; }
.xm-brandbar-dot { width: 5px; height: 5px; border-radius: 50%; background: var(--ok); flex: none; }
.xm-brandbar-dot.is-duet { background: var(--sky); box-shadow: 0 0 0 2px color-mix(in srgb, var(--sky) 22%, transparent); }
.xm-brand-arrow { width: 28px; height: 28px; border-radius: 50%; display: grid; place-items: center; flex: none; color: var(--ink); cursor: pointer; opacity: .8; transition: background .15s ease, opacity .15s ease, transform .14s ease; }
.xm-brand-arrow:hover { background: var(--accent-soft); opacity: 1; }
.xm-brand-arrow:active { transform: scale(.94); }
.xm-brandbar-wrap.xm-bb-alert .xm-brandbar { animation: xm-brand-pop .28s var(--ease); }
@keyframes xm-brand-pop { from { transform: scale(.97); } to { transform: scale(1); } }
.xm-island-toast { position: absolute; left: 0; top: calc(100% + 8px); z-index: 40; margin: 0; display: flex; align-items: center; gap: 8px; padding: 8px 10px 8px 12px; border-radius: 16px; background: rgba(255,255,255,.82); backdrop-filter: blur(18px) saturate(1.2); box-shadow: inset 0 0 0 1px rgba(255,255,255,.72), 0 14px 34px -14px rgba(20,40,90,.4); font-size: 12.5px; color: var(--ink); width: max-content; max-width: min(520px, calc(100cqw - 72px)); animation: xm-island-toast-in .22s var(--ease); }
.xm-night .xm-island-toast { background: rgba(16,28,58,.86); box-shadow: inset 0 0 0 1px rgba(160,200,255,.25), 0 14px 34px -14px rgba(0,0,0,.55); }
@keyframes xm-island-toast-in { from { opacity: 0; transform: translateY(-4px) scale(.98); } to { opacity: 1; transform: none; } }
.xm-island-toast-ico { display: grid; place-items: center; width: 24px; height: 24px; border-radius: 50%; background: var(--accent-soft); color: var(--sky); flex: none; }
.xm-island-toast-txt { line-height: 1.4; }
.xm-island-toast-btn { flex: none; padding: 4px 10px; border-radius: 999px; background: var(--accent); color: #fff; font-size: 12px; font-weight: 700; cursor: pointer; }
.xm-night .xm-island-toast-btn { color: #10162a; background: #e9f1ff; }
.xm-island-toast-x { flex: none; width: 22px; height: 22px; border-radius: 50%; color: var(--ink-2); font-size: 15px; line-height: 1; cursor: pointer; }
.xm-island-toast-x:hover { background: var(--accent-soft); }
.xm-island-panel { position: absolute; left: 0; top: calc(100% + 8px); z-index: 30; width: min(460px, calc(100cqw - 72px)); margin-top: 0; overflow: visible; padding: 14px 16px; border-radius: 20px; background: rgba(255,255,255,.82); backdrop-filter: blur(20px) saturate(1.25); box-shadow: inset 0 0 0 1px rgba(255,255,255,.72), 0 24px 56px -20px rgba(20,40,90,.5); color: var(--ink); text-align: left; animation: xm-island-toast-in .2s var(--ease); }
.xm-night .xm-island-panel { background: rgba(14,25,52,.88); box-shadow: inset 0 0 0 1px rgba(160,200,255,.24), 0 24px 56px -20px rgba(0,0,0,.65); }
.xm-island-panel-h { display: flex; align-items: baseline; gap: 8px; margin-bottom: 10px; }
.xm-island-panel-h b { font-size: 14px; font-weight: 800; }
.xm-island-panel-h span { font-size: 11.5px; color: var(--ink-3); flex: 1; min-width: 0; }
.xm-island-x { width: 26px; height: 26px; border-radius: 50%; font-size: 16px; color: var(--ink-2); flex: none; cursor: pointer; }
.xm-island-x:hover { background: var(--accent-soft); }
.xm-island-sec { padding: 10px 0; border-top: 1px solid var(--line); }
.xm-island-h { display: flex; align-items: baseline; justify-content: space-between; gap: 10px; margin-bottom: 6px; }
.xm-island-h b, .xm-island-h label { font-size: 12.5px; font-weight: 800; }
.xm-island-h > span { font-size: 12px; color: var(--ink-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 65%; }
.xm-island-row-r { display: inline-flex; align-items: center; gap: 6px; max-width: 65%; min-width: 0; }
.xm-island-row-r > span:first-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-island-seg { display: flex; gap: 4px; padding: 3px; border-radius: 12px; background: var(--panel-2); box-shadow: inset 0 0 0 1px var(--line); }
.xm-island-seg button { flex: 1; height: 32px; border-radius: 9px; font-size: 12.5px; font-weight: 700; color: var(--ink-2); white-space: nowrap; cursor: pointer; transition: background .15s ease, color .15s ease; }
.xm-island-seg button:hover { color: var(--ink); background: var(--panel-hover); }
.xm-island-seg button.is-on { color: #fff; background: var(--accent); box-shadow: 0 4px 12px -6px var(--accent-glow); }
.xm-night .xm-island-seg button.is-on { color: #10162a; background: #e9f1ff; }
.xm-island-hint { margin-top: 5px; font-size: 11.5px; line-height: 1.45; color: var(--ink-3); }
.xm-island-select { width: 100%; height: 36px; padding: 0 10px; border-radius: 10px; border: 1px solid var(--line); background: var(--panel-hover); color: var(--ink); font-size: 13px; font-weight: 600; outline: none; }
.xm-island-select:focus-visible { box-shadow: 0 0 0 1px var(--sky), 0 0 0 4px color-mix(in srgb, var(--sky) 20%, transparent); }
.xm-island-field { margin-top: 10px; }
.xm-island-dlbtn { display: inline-flex; align-items: center; height: 30px; padding: 0 11px; border-radius: 999px; font-size: 12px; font-weight: 700; color: #fff; background: var(--accent); white-space: nowrap; cursor: pointer; }
.xm-night .xm-island-dlbtn { color: #10162a; background: #e9f1ff; }
.xm-island-dlbtn:hover { filter: brightness(1.06); }
.xm-island-dlbtn:disabled { opacity: .6; cursor: default; }
.xm-island-dl { display: flex; flex-direction: column; gap: 4px; font-size: 11.5px; color: var(--ink-2); min-width: 0; }
.xm-island-dlbar { display: block; height: 5px; border-radius: 999px; overflow: hidden; background: color-mix(in srgb, var(--ink) 12%, transparent); }
.xm-island-dlbar > i { display: block; height: 100%; border-radius: 999px; background: linear-gradient(90deg, var(--sky), var(--sky-2)); transition: width .2s ease; }
.xm-island-ok { display: inline-flex; align-items: center; height: 24px; padding: 0 9px; border-radius: 999px; font-size: 11.5px; font-weight: 700; color: var(--ok); background: color-mix(in srgb, var(--ok) 12%, transparent); white-space: nowrap; }
.xm-island-alertline { margin-top: 8px; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; font-size: 12px; color: var(--ink-2); }
.xm-island-alert { margin-top: 10px; padding: 8px 10px; border-radius: 12px; background: color-mix(in srgb, var(--sky) 10%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--sky) 26%, transparent); font-size: 12px; line-height: 1.5; color: var(--ink); }
.xm-island-alert-acts { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; margin-top: 6px; }
.xm-island-err { display: block; margin-top: 5px; font-size: 11.5px; color: #b02a37; }
.xm-night .xm-island-err { color: #ff9c9c; }
.xm-island-foot { padding-top: 10px; border-top: 1px solid var(--line); display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.xm-island-train { display: inline-flex; align-items: center; height: 32px; padding: 0 13px; border-radius: 999px; font-size: 12.5px; font-weight: 700; color: var(--ink); background: var(--panel-2); box-shadow: inset 0 0 0 1px var(--line); white-space: nowrap; cursor: pointer; }
.xm-island-train:hover { background: var(--panel-hover); }
@media (max-width: 900px) { .xm-brand-part-v { max-width: 120px; } .xm-brand-part-txt { max-width: 120px; } }
@container (max-width: 760px) { .xm-brand-part { padding: 0 5px; gap: 5px; } .xm-brand-part-ico { width: 22px; height: 22px; } .xm-brand-part-v { max-width: 128px; } .xm-brand-part-txt { max-width: 128px; } .xm-brandbar-sep { margin: 0 2px; } }
@container (max-width: 640px) { .xm-brand-part-ico { display: none; } .xm-brand-part-v { max-width: 108px; } .xm-brand-part-txt { max-width: 108px; } }
@media (prefers-reduced-motion: reduce) { .xm-brandbar, .xm-brand-arrow, .xm-brandbar-wrap.xm-bb-alert .xm-brandbar, .xm-island-toast, .xm-island-panel { transition: none; animation: none; } }
`;

export const TOOLCARD_CSS = `
.xm-toolcard { display: flex; align-items: flex-start; gap: 10px; margin: 4px 0; padding: 10px 12px; border-radius: 12px;
  background: color-mix(in srgb, currentColor 4%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, currentColor 10%, transparent);
  font-size: 13px; line-height: 1.5; max-width: 560px;
  transition: background-color .18s ease, box-shadow .18s ease; }
.xm-toolcard:hover { background: color-mix(in srgb, currentColor 6%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, currentColor 14%, transparent); }
.xm-toolcard-icon { flex: none; width: 28px; height: 28px; border-radius: 50%; display: grid; place-items: center;
  color: #3f7fe0; background: rgba(63,127,224,.12); }
.xm-toolcard.xm-tc-err .xm-toolcard-icon { color: #d0573f; background: rgba(208,87,63,.12); }
.xm-toolcard-body { flex: 1; min-width: 0; }
.xm-toolcard-title { font-weight: 600; }
.xm-toolcard-text { opacity: .7; white-space: pre-wrap; word-break: break-word; }
.xm-toolcard-more { all: unset; cursor: pointer; font-size: 12px; opacity: .55; transition: opacity .16s ease; }
.xm-toolcard-more:hover { opacity: .9; }
.xm-toolcard-go { all: unset; cursor: pointer; flex: none; align-self: center; padding: 5px 12px; border-radius: 99px; font-size: 12.5px; font-weight: 600;
  color: #fff; background: #3f7fe0; transition: background-color .16s ease, transform .14s ease; }
.xm-toolcard-go:hover { background: #336fce; }
.xm-toolcard-go:hover { transform: translateY(-1px); }
.xm-toolcard-go:active { transform: scale(.96); }
.xm-ctxmenu button { transition: background-color .15s ease, transform .12s ease; }
.xm-ctxmenu button:active { transform: scale(.98); }
@media (prefers-reduced-motion: reduce) {
  .xm-toolcard, .xm-toolcard-go, .xm-toolcard-more, .xm-ctxmenu button { transition: none; }
}
.xm-toolcard-dots::after { content: '…'; animation: sl-dots 1.2s steps(3) infinite; display: inline-block; width: 1em; overflow: hidden; vertical-align: bottom; }
`;
