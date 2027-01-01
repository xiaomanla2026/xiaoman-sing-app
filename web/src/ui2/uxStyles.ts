/** 2027-01-01 UX 首批：引导/向导/简洁主页/训练标准卡样式（追加在原 CSS 后面，不改原 style.ts 结构）。 */
export const UX_CSS = `
/* ===== UX 首批：首次引导 / 三步向导 ===== */
.xm-ux-modal { position: fixed; inset: 0; z-index: 70; display: flex; align-items: center; justify-content: center; padding: 20px; background: rgba(6, 12, 28, .58); backdrop-filter: blur(8px); overflow-y: auto; }
/* 2027-01-01：新 UX 弹层也提升到 top layer（popover，App.tsx 统一调 showPopover）——重置 popover 的默认居中/边框/背景/边距 */
.xm-ux-modal[popover] { inset: 0; width: 100vw; height: 100vh; max-width: none; max-height: none; margin: 0; padding: 20px; border: 0; background: rgba(6, 12, 28, .58); color: inherit; overflow-y: auto; }
.xm-ux-modal:focus { outline: none; }
.xm-ux-card { width: min(900px, 100%); max-height: calc(100vh - 40px); overflow-y: auto; border-radius: 26px; padding: 24px 30px 18px; color: var(--ink); background: linear-gradient(180deg, color-mix(in srgb, var(--panel, #fff) 92%, white) 0%, var(--panel, #fff) 100%); box-shadow: 0 40px 90px -40px rgba(0,0,0,.65), inset 0 0 0 1px color-mix(in srgb, var(--ink) 12%, transparent); }
.xm-night .xm-ux-card { background: linear-gradient(180deg, #122040 0%, #0c152c 100%); color: #e9f1ff; }
.xm-ux-top { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-bottom: 14px; flex-wrap: wrap; }
.xm-ux-brand { font-weight: 800; font-size: 15px; letter-spacing: .02em; opacity: .85; }
.xm-ux-stepsbar { display: flex; gap: 8px; align-items: center; font-size: 12.5px; color: var(--ink-3); flex-wrap: wrap; }
.xm-ux-stepsbar button { padding: 4px 10px; border-radius: 999px; border: 0; background: color-mix(in srgb, var(--ink) 7%, transparent); color: inherit; font: inherit; cursor: pointer; }
.xm-ux-stepsbar button:hover { background: color-mix(in srgb, var(--ink) 14%, transparent); }
.xm-ux-stepsbar button.is-on { color: #fff; background: var(--accent); font-weight: 700; }
.xm-ux-stepsbar button.is-on:hover { background: var(--accent); }
.xm-ux-stepsbar button.is-done { color: var(--ink-2); }
.xm-ux-kicker { font-size: 12.5px; font-weight: 700; color: var(--accent-2); letter-spacing: .04em; margin-bottom: 4px; }
.xm-ux-h1 { font-size: 28px; line-height: 1.25; font-weight: 800; letter-spacing: -.02em; margin: 2px 0 6px; }
.xm-ux-sub { font-size: 13.5px; line-height: 1.65; color: var(--ink-2); margin: 0 0 14px; }
.xm-ux-demos { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; margin: 16px 0 4px; }
@media (max-width: 720px) { .xm-ux-demos { grid-template-columns: 1fr; } }
.xm-ux-demo { display: flex; align-items: center; gap: 10px; text-align: left; padding: 12px; border-radius: 18px; border: 1px solid color-mix(in srgb, var(--ink) 12%, transparent); background: color-mix(in srgb, var(--ink) 4%, transparent); color: inherit; cursor: pointer; min-width: 0; }
.xm-ux-demo:hover, .xm-ux-demo.is-playing { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 10%, transparent); }
.xm-ux-demo-cover { position: relative; flex: none; width: 58px; height: 58px; border-radius: 14px; background: linear-gradient(145deg, #7c8cff, #3f4aa7); color: #fff; display: flex; align-items: center; justify-content: center; }
.xm-ux-demo-cover i { font-style: normal; position: absolute; top: 5px; left: 7px; font-size: 10px; opacity: .8; font-weight: 700; }
.xm-ux-demo-cover b { font-size: 20px; font-weight: 700; }
.xm-ux-demo-txt { min-width: 0; display: flex; flex-direction: column; gap: 2px; flex: 1; }
.xm-ux-demo-txt b { font-size: 14px; font-weight: 800; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.xm-ux-demo-txt span { font-size: 11.5px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.xm-ux-demo em { flex: none; font-style: normal; font-size: 11px; color: var(--accent-2); font-weight: 700; }
.xm-ux-actions { display: flex; align-items: center; flex-wrap: wrap; gap: 10px; margin-top: 18px; }
.xm-ux-big { min-width: 200px; min-height: 46px; height: 46px; border-radius: 999px; font-size: 14.5px; font-weight: 700; padding: 0 24px; }
.xm-btn.xm-ux-big { height: 46px; }
.xm-ux-telemetry { display: flex; align-items: center; gap: 6px; margin-top: 14px; font-size: 11.5px; color: var(--ink-3); cursor: pointer; }
.xm-ux-foot { display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap; margin-top: 16px; padding-top: 10px; border-top: 1px solid color-mix(in srgb, var(--ink) 9%, transparent); font-size: 11.5px; color: var(--ink-3); }
.xm-ux-link { background: none; border: 0; padding: 0; color: var(--accent-2); font: inherit; font-weight: 700; cursor: pointer; }
.xm-ux-q { margin: 12px 0 4px; }
.xm-ux-q-t { font-size: 13px; font-weight: 800; margin-bottom: 6px; }
.xm-ux-opts { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
.xm-ux-opts.xm-ux-opts-4 { grid-template-columns: repeat(4, minmax(0, 1fr)); }
@media (max-width: 720px) { .xm-ux-opts, .xm-ux-opts.xm-ux-opts-4 { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
.xm-ux-opt { text-align: left; padding: 10px 12px; border-radius: 14px; border: 1px solid color-mix(in srgb, var(--ink) 12%, transparent); background: color-mix(in srgb, var(--ink) 4%, transparent); color: inherit; cursor: pointer; display: flex; flex-direction: column; gap: 2px; }
.xm-ux-opt b { font-size: 13px; }
.xm-ux-opt span { font-size: 11px; color: var(--ink-3); line-height: 1.45; }
.xm-ux-opt.is-on { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 12%, transparent); box-shadow: inset 0 0 0 1px var(--accent); }
.xm-ux-fit { margin-top: 8px; padding: 8px 12px; border-radius: 12px; background: color-mix(in srgb, var(--accent) 8%, transparent); font-size: 12px; color: var(--ink-2); }
.xm-ux-fit b { color: var(--ink); }
.xm-ux-recipes { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; margin: 12px 0 4px; }
@media (max-width: 720px) { .xm-ux-recipes { grid-template-columns: 1fr; } }
.xm-ux-recipe { text-align: left; padding: 12px; border-radius: 16px; border: 1px solid color-mix(in srgb, var(--ink) 12%, transparent); background: color-mix(in srgb, var(--ink) 4%, transparent); color: inherit; cursor: pointer; display: flex; flex-direction: column; gap: 5px; min-height: 112px; }
.xm-ux-recipe.is-on { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 12%, transparent); box-shadow: inset 0 0 0 1px var(--accent); }
.xm-ux-recipe:disabled { opacity: .65; cursor: default; }
.xm-ux-recipe-top { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
.xm-ux-recipe-top b { font-size: 15px; font-weight: 800; }
.xm-ux-recipe-top em { font-style: normal; font-size: 10.5px; padding: 1px 7px; border-radius: 999px; background: color-mix(in srgb, var(--ink) 10%, transparent); color: var(--ink-2); }
.xm-ux-recipe-top i { font-style: normal; font-size: 10.5px; color: var(--accent-2); font-weight: 700; }
.xm-ux-recipe-top u { text-decoration: none; font-size: 10.5px; color: #fff; background: var(--accent); padding: 1px 7px; border-radius: 999px; margin-left: auto; }
.xm-ux-recipe-desc { font-size: 12px; line-height: 1.5; color: var(--ink-2); }
.xm-ux-needs { margin-top: 10px; padding: 10px 12px; border-radius: 12px; background: color-mix(in srgb, var(--ink) 4%, transparent); font-size: 12px; color: var(--ink-2); }
.xm-ux-needs-h b { color: var(--ink); }
.xm-ux-needs ul { margin: 4px 0 0; padding-left: 18px; line-height: 1.65; }
.xm-ux-ready-note { margin-top: 10px; font-size: 12.5px; color: var(--accent-2); font-weight: 700; }
.xm-ux-fine { margin-top: 10px; font-size: 11.5px; color: var(--ink-3); line-height: 1.5; }
.xm-ux-steps { display: flex; flex-direction: column; gap: 8px; margin: 12px 0 4px; }
.xm-ux-step { display: flex; gap: 10px; align-items: flex-start; padding: 10px 12px; border-radius: 12px; background: color-mix(in srgb, var(--ink) 4%, transparent); border: 1px solid color-mix(in srgb, var(--ink) 8%, transparent); }
.xm-ux-step i { font-style: normal; width: 20px; text-align: center; font-weight: 800; color: var(--ink-3); }
.xm-ux-step.is-running { border-color: var(--accent); }
.xm-ux-step.is-running i { color: var(--accent); }
.xm-ux-step.is-done i { color: #2a9d6a; }
.xm-ux-step b { display: block; font-size: 13px; }
.xm-ux-step span { font-size: 11.5px; color: var(--ink-3); }
.xm-ux-step-sec { margin-left: auto; flex: none; font-style: normal; font-size: 11.5px; color: var(--ink-3); white-space: nowrap; align-self: center; }
.xm-ux-search { display: flex; gap: 8px; }
.xm-ux-search .xm-input { flex: 1; height: 40px; }
.xm-ux-or { display: flex; align-items: center; gap: 10px; color: var(--ink-3); font-size: 11.5px; margin: 10px 0; }
.xm-ux-or::before, .xm-ux-or::after { content: ''; flex: 1; height: 1px; background: color-mix(in srgb, var(--ink) 10%, transparent); }
.xm-ux-localbtn { width: 100%; }
.xm-ux-hits { display: flex; flex-direction: column; gap: 6px; margin-top: 10px; max-height: 250px; overflow-y: auto; }
.xm-ux-hit { display: flex; align-items: center; gap: 10px; text-align: left; padding: 7px 9px; border-radius: 12px; border: 1px solid transparent; background: color-mix(in srgb, var(--ink) 4%, transparent); color: inherit; cursor: pointer; }
.xm-ux-hit:hover, .xm-ux-hit.is-on { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 10%, transparent); }
.xm-ux-hit-cover { flex: none; width: 74px; height: 44px; border-radius: 8px; background-size: cover; background-position: center; background-color: color-mix(in srgb, var(--ink) 12%, transparent); font-size: 10px; color: #fff; display: flex; align-items: flex-end; padding: 3px 5px; text-shadow: 0 1px 3px rgba(0,0,0,.8); }
.xm-ux-hit-txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.xm-ux-hit-txt b { font-size: 12.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.xm-ux-hit-txt span { font-size: 11px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.xm-ux-hit i { font-style: normal; font-size: 11.5px; font-weight: 700; color: var(--accent-2); flex: none; }
.xm-ux-picked { margin-top: 10px; font-size: 12px; color: var(--ink-2); }
.xm-ux-voices { display: flex; flex-direction: column; gap: 8px; margin: 10px 0 4px; }
.xm-ux-voice { display: flex; align-items: center; gap: 10px; text-align: left; width: 100%; padding: 10px 12px; border-radius: 14px; border: 1px solid color-mix(in srgb, var(--ink) 12%, transparent); background: color-mix(in srgb, var(--ink) 4%, transparent); color: inherit; cursor: pointer; }
.xm-ux-voice:hover:not(:disabled) { border-color: color-mix(in srgb, var(--accent) 55%, transparent); }
.xm-ux-voice.is-on { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 11%, transparent); box-shadow: inset 0 0 0 1px var(--accent); }
.xm-ux-voice:disabled { opacity: .6; cursor: default; }
.xm-ux-voice-main { display: flex; align-items: center; gap: 10px; flex: 1; min-width: 0; text-align: left; border: 0; background: none; color: inherit; cursor: pointer; padding: 0; }
.xm-ux-voice-main:disabled { cursor: default; }
.xm-ux-voice-ico { flex: none; width: 34px; height: 34px; border-radius: 50%; display: flex; align-items: center; justify-content: center; background: color-mix(in srgb, var(--accent) 12%, transparent); font-size: 15px; }
.xm-ux-voice-txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.xm-ux-voice-txt b { font-size: 13px; font-weight: 800; }
.xm-ux-voice-txt span { font-size: 11.5px; color: var(--ink-3); line-height: 1.45; }
.xm-ux-voice > i { font-style: normal; font-size: 11.5px; font-weight: 700; color: var(--accent-2); flex: none; }
.xm-ux-voice-train { cursor: default; border-style: dashed; }
.xm-ux-summary { display: flex; flex-direction: column; gap: 8px; margin: 10px 0 4px; }
.xm-ux-summary > div { display: flex; align-items: baseline; gap: 10px; padding: 10px 12px; border-radius: 12px; background: color-mix(in srgb, var(--ink) 4%, transparent); }
.xm-ux-summary span { font-size: 11.5px; color: var(--ink-3); width: 62px; flex: none; }
.xm-ux-summary b { font-size: 13.5px; }
.xm-ux-summary em { font-style: normal; font-size: 11.5px; color: var(--ink-3); margin-left: auto; text-align: right; }

/* ===== UX 首批：简洁主页（延续原主页样式，加空状态/页脚/继续听） ===== */
.xm-home-tagline { margin: 10px 0 0; font-size: 13.5px; color: var(--ink-2); line-height: 1.6; }
.xm-home-continue { margin-top: 10px; border: 0; background: none; padding: 0; color: var(--accent-2); font: inherit; font-size: 12.5px; font-weight: 700; cursor: pointer; }
.xm-home-continue:hover { text-decoration: underline; }
.xm-home-foot { margin: 20px auto 8px; max-width: 1000px; display: flex; align-items: center; justify-content: center; flex-wrap: wrap; gap: 6px; font-size: 11.5px; color: var(--ink-3); }
.xm-home-foot-link { border: 0; background: none; padding: 0; color: var(--accent-2); font: inherit; font-weight: 700; cursor: pointer; }
.xm-ux-empty { max-width: 760px; margin: 18px auto 6px; padding: 16px 18px; border-radius: 22px; background: color-mix(in srgb, var(--panel, #fff) 78%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ink) 10%, transparent), 0 18px 40px -32px rgba(0,0,0,.4); backdrop-filter: blur(12px); color: var(--ink); }
.xm-night .xm-ux-empty { background: rgba(16, 30, 60, .62); }
.xm-ux-empty h3 { margin: 0 0 2px; font-size: 15px; font-weight: 800; }
.xm-ux-empty p { margin: 0 0 10px; font-size: 12.5px; color: var(--ink-2); }
.xm-ux-empty-acts { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
@media (max-width: 760px) { .xm-ux-empty-acts { grid-template-columns: 1fr; } }
.xm-ux-empty-act { display: flex; align-items: flex-start; gap: 8px; text-align: left; padding: 10px 11px; border-radius: 14px; border: 1px solid color-mix(in srgb, var(--ink) 12%, transparent); background: color-mix(in srgb, var(--ink) 4%, transparent); color: inherit; cursor: pointer; }
.xm-ux-empty-act:hover { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 10%, transparent); }
.xm-ux-empty-act i { font-style: normal; flex: none; width: 20px; height: 20px; border-radius: 50%; background: var(--accent); color: #fff; display: flex; align-items: center; justify-content: center; font-size: 11px; font-weight: 800; }
.xm-ux-empty-act span { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
.xm-ux-empty-act b { font-size: 12.5px; }
.xm-ux-empty-act em { font-style: normal; font-size: 11px; color: var(--ink-3); line-height: 1.4; }

/* ===== UX 首批：训练标准卡 ===== */
.xm-train-guide { margin: 0 0 12px; padding: 12px 14px; border-radius: 16px; background: color-mix(in srgb, var(--accent) 8%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 24%, transparent); }
.xm-train-guide-h { font-size: 13.5px; font-weight: 800; margin-bottom: 4px; }
.xm-train-guide-h b { color: var(--accent-2); }
.xm-train-guide ul { margin: 0; padding-left: 18px; font-size: 12px; line-height: 1.65; color: var(--ink-2); }
.xm-train-guide li b { color: var(--ink); }

.xm-ux-learn-note { margin: 0 0 10px; padding: 8px 12px; border-radius: 12px; background: color-mix(in srgb, var(--accent) 10%, transparent); font-size: 12px; color: var(--ink-2); line-height: 1.5; }

/* ===== UX 首批：作品卡（试听 / 原唱对比 / 修音 / 导出分享） ===== */
.xm-wc-card { width: min(860px, 100%); }
.xm-wc-hero { display: flex; gap: 18px; align-items: stretch; margin-bottom: 14px; }
.xm-wc-cover { width: 190px; height: 190px; flex: none; border-radius: 20px; overflow: hidden; background: linear-gradient(145deg, #6d7cff, #2e3a8a); display: flex; align-items: center; justify-content: center; color: #fff; font-size: 42px; box-shadow: 0 16px 40px -20px rgba(0,0,0,.5); }
.xm-wc-cover img { width: 100%; height: 100%; object-fit: cover; display: block; }
.xm-wc-info { min-width: 0; flex: 1; display: flex; flex-direction: column; gap: 4px; }
.xm-wc-tag { align-self: flex-start; padding: 2px 9px; border-radius: 999px; background: color-mix(in srgb, var(--accent) 14%, transparent); color: var(--accent-2); font-size: 11.5px; font-weight: 800; }
.xm-wc-title { margin: 2px 0 0; font-size: 24px; line-height: 1.25; font-weight: 800; letter-spacing: -.01em; }
.xm-wc-sub { font-size: 12.5px; color: var(--ink-2); }
.xm-wc-playrow { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; margin-top: 10px; }
.xm-wc-play { min-width: 150px; }
.xm-wc-ab { display: inline-flex; border-radius: 999px; padding: 3px; background: color-mix(in srgb, var(--ink) 8%, transparent); gap: 2px; }
.xm-wc-ab button { border: 0; background: transparent; color: var(--ink-2); padding: 6px 13px; border-radius: 999px; font-size: 12px; font-weight: 700; cursor: pointer; }
.xm-wc-ab button.is-on { background: var(--accent); color: #fff; }
.xm-wc-ab-note { font-size: 11.5px; color: var(--ink-3); margin-top: 6px; }
.xm-wc-audio { width: 100%; margin-top: 8px; height: 36px; }
.xm-wc-actions { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; margin: 4px 0 10px; }
.xm-wc-act { display: flex; flex-direction: column; align-items: flex-start; gap: 3px; text-align: left; padding: 12px 13px; border-radius: 16px; border: 1px solid color-mix(in srgb, var(--ink) 12%, transparent); background: color-mix(in srgb, var(--ink) 4%, transparent); color: inherit; cursor: pointer; }
.xm-wc-act:hover { border-color: var(--accent); }
.xm-wc-act.is-primary { border-color: color-mix(in srgb, var(--accent) 45%, transparent); background: color-mix(in srgb, var(--accent) 10%, transparent); }
.xm-wc-act b { font-size: 13.5px; font-weight: 800; }
.xm-wc-act span { font-size: 11.5px; color: var(--ink-3); line-height: 1.45; }
.xm-wc-msg { margin-top: 8px; padding: 8px 12px; border-radius: 12px; background: color-mix(in srgb, var(--accent) 10%, transparent); font-size: 12px; color: var(--ink-2); }
.xm-wc-foot { margin-top: 10px; font-size: 11px; color: var(--ink-3); line-height: 1.5; }
.xm-wc-loading, .xm-wc-err { padding: 26px 0; font-size: 13px; color: var(--ink-2); }
.xm-wc-sharehead { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin: 4px 0 14px; }
.xm-wc-share-title { font-size: 14px; font-weight: 800; }
.xm-wc-export { display: flex; gap: 10px; flex-wrap: wrap; margin-bottom: 14px; }
.xm-wc-label { display: block; font-size: 12px; color: var(--ink-2); margin-bottom: 6px; }
.xm-input.xm-wc-textarea { width: 100%; resize: vertical; min-height: 92px; line-height: 1.6; font-family: inherit; border-radius: 16px; }
.xm-wc-share-note { font-size: 11.5px; color: var(--ink-3); line-height: 1.55; margin-top: 8px; }
@media (max-width: 680px) {
  .xm-wc-hero { flex-direction: column; }
  .xm-wc-cover { width: 140px; height: 140px; }
  .xm-wc-actions { grid-template-columns: 1fr; }
}
`;
