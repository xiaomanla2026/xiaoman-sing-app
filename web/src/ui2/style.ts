/**
 * 新框架样式（ui2）：不继承任何 sl- 类，整套独立。
 * 命名前缀 xm-；颜色变量只在 .xm-root 上定义，靠 .xm-night 覆盖。
 */
export const CSS = `
.xm-root {
  --ink: #1e3466;
  --ink-2: rgba(30, 52, 102, .62);
  --ink-3: rgba(30, 52, 102, .38);
  --sky: #3d8bff;
  --sky-2: #79c6ff;
  --accent: #25306e;
  --accent-2: #3c4a9c;
  --accent-glow: rgba(37, 48, 110, .5);
  --glass: rgba(255, 255, 255, .58);
  --line: rgba(30, 52, 102, .12);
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
  --ink-3: rgba(222, 234, 255, .4);
  --sky: #7cc4ff;
  --sky-2: #a8e0ff;
  --accent: #4a5f9e;
  --accent-2: #5f74b8;
  --accent-glow: rgba(74, 95, 158, .55);
  --glass: rgba(255, 255, 255, .07);
  --line: rgba(160, 200, 255, .16);
  background: #0b1226;
}

/* 背景：模糊场景 */
.xm-bg { position: absolute; inset: -4%; z-index: -1; background-color: #dcebfb; background-position: center; background-size: cover; }
.xm-view-library .xm-bg { filter: blur(26px) saturate(.92) brightness(.92); transform: scale(1.1); background-position: 100% 34%; }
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
.xm-btn:hover { background: color-mix(in srgb, var(--accent) 30%, var(--glass)); }
.xm-btn:active { transform: scale(.97); }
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
.xm-lib { position: absolute; inset: 0; overflow-y: auto; padding-bottom: 84px; }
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
  position: absolute; right: 8px; top: 8px; width: 22px; height: 22px; border-radius: 50%;
  display: none; place-items: center; font-size: 13px; line-height: 1;
  background: rgba(10,16,38,.6); color: #fff; backdrop-filter: blur(6px);
}
.xm-card:hover .xm-card-del { display: grid; }
.xm-card-del:hover { background: #e5484d; }
.xm-card-redo {
  position: absolute; right: 36px; top: 8px; width: 22px; height: 22px; border-radius: 50%;
  display: none; place-items: center; font-size: 13px; line-height: 1;
  background: rgba(10,16,38,.6); color: #fff; backdrop-filter: blur(6px);
}
.xm-card:hover .xm-card-redo { display: grid; }
.xm-card-redo:hover { background: var(--accent); }
.xm-play {
  position: absolute; right: 8px; bottom: 8px; width: 34px; height: 34px; border-radius: 50%;
  display: grid; place-items: center; color: #fff; background: rgba(10,16,38,.55); backdrop-filter: blur(8px);
  opacity: 0; transform: translateY(4px); transition: opacity .25s var(--ease), transform .25s var(--ease);
}
.xm-card:hover .xm-play { opacity: 1; transform: none; }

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
.xm-bar-track { position: relative; width: 100%; height: 4px; border-radius: 999px; background: rgba(220,232,255,.22); overflow: hidden; }
.xm-bar-fill { position: absolute; inset: 0 auto 0 0; width: 0; background: linear-gradient(90deg, var(--accent-2), var(--accent)); border-radius: 999px; }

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
.xm-job-sub { font-size: 11px; color: var(--ink-2); margin-top: 2px; }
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
.xm-drop { display: block; margin-top: 10px; padding: 16px; border-radius: 14px; border: 1.5px dashed var(--line); text-align: center; font-size: 12px; color: var(--ink-2); cursor: pointer; }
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
/* 修音页 */
.xm-edit { width: min(820px, calc(100% - 32px)); }
.xm-edit-bar { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.xm-edit-key { min-width: 34px; text-align: center; font-size: 14px; }
.xm-edit-list { display: flex; flex-direction: column; gap: 2px; margin-top: 10px; max-height: min(56vh, 560px); overflow-y: auto; padding: 6px; background: #fff; border-radius: 14px; box-shadow: inset 0 0 0 1px var(--line); }
.xm-night .xm-edit-list { background: #0d1730; }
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
/* 训练底模选择：7 个结构包，像货架一样列出来 */
.xm-pretrain { margin-top: 4px; }
.xm-packs { display: flex; flex-direction: column; gap: 4px; margin-top: 6px; }
.xm-pack { display: flex; align-items: center; gap: 8px; padding: 4px 10px; border-radius: 8px; border: 1px solid rgba(255,255,255,.08); background: rgba(255,255,255,.02); cursor: pointer; transition: border-color .15s, background .15s; }
.xm-pack:hover { border-color: rgba(255,255,255,.2); }
.xm-pack.is-on { border-color: rgba(130,160,255,.65); background: rgba(120,150,255,.1); }
.xm-pack-t { flex: 1; font-size: 12.5px; line-height: 1.5; }
.xm-pack-s { font-size: 11px; opacity: .55; flex: none; }
.xm-pack-dl { margin: 2px 0; padding: 2px 10px; font-size: 11px; }

/* 2026-12-14 分页框架：顶部导航 + 整页内容 */
.xm-app-nav { position: absolute; top: 0; left: 0; right: 0; height: 52px; z-index: 40; display: flex; align-items: center; justify-content: center; gap: 4px; padding: 0 16px; background: color-mix(in srgb, var(--bg) 68%, transparent); backdrop-filter: blur(18px); box-shadow: inset 0 -1px 0 var(--line); }
.xm-app-nav .xm-nav-btn { padding: 7px 16px; border-radius: 999px; font-size: 13px; font-weight: 700; color: var(--ink-2); transition: color .15s, background .15s, box-shadow .15s; }
.xm-app-nav .xm-nav-btn:hover { color: var(--ink); background: color-mix(in srgb, var(--ink) 6%, transparent); }
.xm-app-nav .xm-nav-btn.is-on { color: var(--ink); background: var(--glass); box-shadow: inset 0 0 0 1.5px var(--accent); }
.xm-app-nav .xm-nav-theme { position: absolute; right: 14px; top: 50%; transform: translateY(-50%); font-size: 12px; }
.xm-view-library .xm-views, .xm-view-now .xm-views { top: 52px; }
.xm-page { position: absolute; inset: 52px 0 0 0; overflow-y: auto; z-index: 25; }
.xm-page-inner { max-width: 920px; margin: 18px auto; padding: 22px 24px 60px; border-radius: 22px; background: rgba(255,255,255,.62); backdrop-filter: blur(10px); box-shadow: inset 0 0 0 1px var(--line), 0 40px 90px -50px rgba(0,0,0,.55); }
.xm-night .xm-page-inner { background: rgba(10,18,40,.66); box-shadow: inset 0 0 0 1px var(--line), 0 40px 90px -50px rgba(0,0,0,.65); }
.xm-view-page .xm-bg { filter: brightness(.6) saturate(1.06); transform: none; }
.xm-page-head { display: flex; align-items: flex-start; gap: 12px; margin-bottom: 14px; }
.xm-page-title { font-size: 22px; font-weight: 900; letter-spacing: .02em; }
.xm-overlay.is-embedded { position: relative; display: block; pointer-events: auto; padding: 18px 20px 70px; }
.xm-overlay.is-embedded .xm-scrim { display: none; }
.xm-overlay.is-embedded .xm-drawer { position: relative; width: 100%; max-width: 920px; margin: 0 auto; max-height: none; height: auto; min-height: 0; border-radius: 22px; background: rgba(255,255,255,.62); backdrop-filter: blur(10px); box-shadow: inset 0 0 0 1px var(--line), 0 40px 90px -50px rgba(0,0,0,.55); padding: 22px 24px 60px; }
.xm-night .xm-overlay.is-embedded .xm-drawer { background: rgba(10,18,40,.66); box-shadow: inset 0 0 0 1px var(--line), 0 40px 90px -50px rgba(0,0,0,.65); }
.xm-overlay.is-embedded .xm-drawer-head { position: sticky; top: 0; z-index: 2; }

`;

export const TOOLCARD_CSS = `
.xm-toolcard { display: flex; align-items: flex-start; gap: 10px; margin: 4px 0; padding: 10px 12px; border-radius: 12px;
  background: color-mix(in srgb, currentColor 4%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, currentColor 10%, transparent);
  font-size: 13px; line-height: 1.5; max-width: 560px; }
.xm-toolcard-icon { flex: none; width: 28px; height: 28px; border-radius: 50%; display: grid; place-items: center;
  color: #3f7fe0; background: rgba(63,127,224,.12); }
.xm-toolcard.is-error .xm-toolcard-icon { color: #d0573f; background: rgba(208,87,63,.12); }
.xm-toolcard-body { flex: 1; min-width: 0; }
.xm-toolcard-title { font-weight: 600; }
.xm-toolcard-text { opacity: .7; white-space: pre-wrap; word-break: break-word; }
.xm-toolcard-more { all: unset; cursor: pointer; font-size: 12px; opacity: .55; }
.xm-toolcard-more:hover { opacity: .9; }
.xm-toolcard-go { all: unset; cursor: pointer; flex: none; align-self: center; padding: 5px 12px; border-radius: 99px; font-size: 12.5px; font-weight: 600;
  color: #fff; background: #3f7fe0; }
.xm-toolcard-go:hover { background: #336fce; }
.xm-toolcard-dots::after { content: '…'; animation: sl-dots 1.2s steps(3) infinite; display: inline-block; width: 1em; overflow: hidden; vertical-align: bottom; }

`;
