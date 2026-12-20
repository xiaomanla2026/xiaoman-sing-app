/**
 * 桌面端迷你播放器窗口（2026-12-20）：主窗口放歌时关到托盘，由原生壳弹出的小工具窗（/ui/app/?mini=1）。
 * 样式与功能和插件的全局悬浮迷你播放条（plugin/src/miniFloat.ts）保持一致：
 * 封面+歌名/歌手·时间、歌词三行（可收起/展开，记住开关）、可拖进度条、上一首/播放暂停/下一首/音量弹层/停止/关闭（停止并收起）。
 * 它不自己 new 播放器状态：通过 BroadcastChannel('xm-player-bridge') 接收主窗口引擎广播的状态，按钮把命令发回主窗口执行。
 */
import React, { useEffect, useMemo, useRef, useState } from 'react';
import { api } from './core/api';
import { useTheme } from './ui2/theme';

const CH = 'xm-player-bridge';
const svg = (body: string) => `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
const ICON = {
  prev: svg('<path d="M6 5v14"/><path d="M18 6.5 9.5 12l8.5 5.5z" fill="currentColor" stroke="none"/>'),
  next: svg('<path d="M18 5v14"/><path d="M6 6.5 14.5 12 6 17.5z" fill="currentColor" stroke="none"/>'),
  play: svg('<path d="M8 5.2 19 12 8 18.8z" fill="currentColor" stroke="none"/>'),
  pause: svg('<rect x="7" y="5" width="3.4" height="14" rx="1.2" fill="currentColor" stroke="none"/><rect x="13.6" y="5" width="3.4" height="14" rx="1.2" fill="currentColor" stroke="none"/>'),
  volume: svg('<path d="M4 9.5v5h3.5L12 18V6L7.5 9.5H4z" fill="currentColor" stroke="none"/><path d="M15.5 9a4.5 4.5 0 0 1 0 6"/><path d="M18.5 6.5a8 8 0 0 1 0 11"/>'),
  mute: svg('<path d="M4 9.5v5h3.5L12 18V6L7.5 9.5H4z" fill="currentColor" stroke="none"/><path d="m16 9 5 6m0-6-5 6"/>'),
  stop: svg('<rect x="6" y="6" width="12" height="12" rx="2.5" fill="currentColor" stroke="none"/>'),
  close: svg('<path d="m7 7 10 10M17 7 7 17"/>'),
  chevron: svg('<path d="m6 14 6-6 6 6"/>'),
  back: svg('<path d="m14 6-6 6 6 6"/>'),
  list: svg('<path d="M8 6h12M8 12h12M8 18h12"/><circle cx="4" cy="6" r="1" fill="currentColor" stroke="none"/><circle cx="4" cy="12" r="1" fill="currentColor" stroke="none"/><circle cx="4" cy="18" r="1" fill="currentColor" stroke="none"/>'),
  plus: svg('<path d="M12 5v14M5 12h14"/>'),
};

interface SnapSong { id: string; title: string; artist: string; kind?: string; lyrics?: Array<{ text?: string; start?: number }> }
interface LibSong { id: string; title: string; artist?: string; kind?: string; hasLyrics?: boolean }
interface Snap { t: number; playing: boolean; duration: number; volume: number; current: SnapSong | null; error?: string | null }

function fmt(v: number): string {
  if (!Number.isFinite(v) || v < 0) v = 0;
  return `${Math.floor(v / 60)}:${String(Math.floor(v % 60)).padStart(2, '0')}`;
}

/** 与插件 src/miniFloat.ts 的 MINI_CSS 保持一致（+ 空态/独立窗微调） */
const MINI_CSS = `
html,body,#root{height:100%;margin:0;background:#0b1226;overflow:hidden}
#sl-mini.xm-mf {
  --mf-text: #e8efff; --mf-muted: rgba(232, 239, 255, .62); --mf-line: rgba(200, 220, 255, .16);
  --mf-btn: rgba(255, 255, 255, .07); --mf-btn-h: rgba(255, 255, 255, .14); --mf-rail: rgba(210, 225, 255, .18);
  display: flex; flex-direction: column; gap: 8px;
  padding: 10px 12px; border-radius: 28px; overflow: hidden;
  background: rgba(15, 22, 42, .96); color: var(--mf-text);
  border: 1px solid var(--mf-line);
  font: 13px/1.35 system-ui, -apple-system, "Segoe UI", sans-serif;
  user-select: none; touch-action: none; box-sizing: border-box; height: 100%; width: 100%;
  position: relative;
}
#sl-mini.xm-mf.is-day {
  --mf-text: #1e2b4d; --mf-muted: rgba(30, 43, 77, .62); --mf-line: rgba(40, 70, 130, .14);
  --mf-btn: rgba(40, 70, 130, .07); --mf-btn-h: rgba(40, 70, 130, .13); --mf-rail: rgba(40, 70, 130, .13);
  background: rgba(250, 252, 255, .96);
}
.xm-mf-head { display: flex; align-items: center; gap: 10px; min-width: 0; flex: none; }
.xm-mf-cover { width: 42px; height: 42px; border-radius: 12px; flex: none; background: linear-gradient(135deg, #4867c8, #93a8ff) center / cover no-repeat; box-shadow: inset 0 0 0 1px rgba(255, 255, 255, .14), 0 6px 16px -8px rgba(0, 0, 0, .5); }
.xm-mf-info { flex: 1; min-width: 0; }
.xm-mf-title { font-size: 13.5px; font-weight: 700; letter-spacing: .01em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xm-mf-sub { margin-top: 2px; font-size: 11px; color: var(--mf-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-variant-numeric: tabular-nums; }
.xm-mf-headtools { display: flex; align-items: center; gap: 4px; flex: none; align-self: flex-start; }
.xm-mf-btn {
  display: inline-flex; align-items: center; justify-content: center; flex: none;
  width: 34px; height: 34px; padding: 0; border: 0; border-radius: 12px; cursor: pointer;
  background: var(--mf-btn); color: inherit; opacity: .86;
  transition: background-color .16s ease, opacity .16s ease, transform .12s ease;
}
.xm-mf-btn:hover { background: var(--mf-btn-h); opacity: 1; }
.xm-mf-btn:active { transform: scale(.95); }
.xm-mf-btn:focus-visible { outline: 2px solid #8fa8ff; outline-offset: 2px; }
.xm-mf-btn svg { display: block; pointer-events: none; transition: transform .2s cubic-bezier(.22, 1, .36, 1); }
.xm-mf-headtools .xm-mf-btn { width: 28px; height: 28px; border-radius: 9px; }
.xm-mf-toggle.is-open svg { transform: rotate(180deg); }
.xm-mf-lyrics { display: flex; flex-direction: column; justify-content: center; gap: 2px; min-height: 0; flex: 1 1 auto; overflow: hidden; margin-top: -2px; mask-image: linear-gradient(180deg, transparent, #000 16%, #000 84%, transparent); -webkit-mask-image: linear-gradient(180deg, transparent, #000 16%, #000 84%, transparent); }
.xm-mf.is-lyrics-closed .xm-mf-lyrics { display: none; }
.xm-mf-lyric { font-size: 11.5px; line-height: 1.45; text-align: center; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--mf-muted); opacity: .55; transition: opacity .25s ease, color .25s ease; }
.xm-mf-lyric.is-cur { font-size: 13px; font-weight: 700; color: var(--mf-text); opacity: 1; }
.xm-mf-lyric.is-empty { opacity: .5; }
.xm-mf-bar { position: relative; height: 18px; display: flex; align-items: center; cursor: pointer; touch-action: none; flex: none; }
.xm-mf-rail { position: relative; width: 100%; height: 4px; border-radius: 999px; background: var(--mf-rail); overflow: hidden; transition: height .18s ease, background-color .18s ease; }
.xm-mf-bar:hover .xm-mf-rail, .xm-mf-bar.is-dragging .xm-mf-rail { height: 5px; }
.xm-mf-fill { position: absolute; inset: 0 auto 0 0; width: 0; border-radius: 999px; background: linear-gradient(90deg, #7f9cff, #b28dff); transition: width .25s linear; }
#sl-mini.xm-mf.is-day .xm-mf-fill { background: linear-gradient(90deg, #5d7dea, #8c6ee9); }
.xm-mf-bar.is-dragging .xm-mf-fill { transition: none; }
.xm-mf-fill::after { content: ''; position: absolute; right: 0; top: 0; bottom: 0; width: 8px; background: linear-gradient(90deg, transparent, rgba(255, 255, 255, .5)); }
.xm-mf-ctl { display: flex; align-items: center; justify-content: space-between; gap: 5px; flex: none; }
.xm-mf-play { width: 40px; height: 40px; border-radius: 14px; opacity: 1; color: #fff; background: linear-gradient(135deg, #6f8cff, #9b7bff); box-shadow: 0 8px 20px -10px rgba(111, 140, 255, .85); }
.xm-mf-play:hover { background: linear-gradient(135deg, #7d98ff, #a586ff); }
#sl-mini.xm-mf.is-day .xm-mf-play { color: #fff; background: linear-gradient(135deg, #5d7dea, #8c6ee9); }
.xm-mf-close { opacity: .58; }
.xm-mf-close:hover { background: rgba(255, 120, 130, .18); opacity: 1; }
.xm-mf-volpop {
  position: absolute; right: 52px; bottom: 54px; width: 42px; height: 112px; z-index: 2;
  display: flex; align-items: center; justify-content: center; border-radius: 16px;
  background: rgba(12, 20, 40, .92); box-shadow: 0 14px 34px -14px rgba(0, 0, 0, .7), inset 0 0 0 1px rgba(140, 170, 255, .18);
  backdrop-filter: blur(18px); -webkit-backdrop-filter: blur(18px);
}
#sl-mini.xm-mf.is-day .xm-mf-volpop { background: rgba(250, 252, 255, .94); box-shadow: 0 14px 34px -16px rgba(40, 60, 110, .35), inset 0 0 0 1px rgba(40, 70, 130, .12); }
.xm-mf-volpop input { width: 92px; transform: rotate(-90deg); accent-color: #7f9cff; cursor: pointer; }
/* 2026-12-20：底部控制条与主页播放页的 .xm-ctl 同款（圆形按钮/主播放键/时间/进度条/音量滑杆/停止，不带后面的选项按钮） */
.xmc-ctl { display: flex; align-items: center; gap: 6px; flex: none; width: 100%; box-sizing: border-box; padding: 7px 10px; border-radius: 20px;
  background: rgba(12, 20, 44, .42); backdrop-filter: blur(18px); -webkit-backdrop-filter: blur(18px); color: #eaf3ff;
  box-shadow: 0 14px 30px -18px rgba(0,0,0,.7), inset 0 0 0 1px rgba(180,210,255,.16); --mf-accent: #5d7dea; }
#sl-mini.xm-mf.is-day .xmc-ctl { background: rgba(233, 240, 255, .72); color: #1e2b4d; box-shadow: 0 10px 24px -16px rgba(40,60,110,.35), inset 0 0 0 1px rgba(40,70,130,.12); --mf-accent: #25306e; }
.xmc-btn { display: inline-flex; align-items: center; justify-content: center; flex: none; width: 28px; height: 28px; padding: 0; border: 0; border-radius: 50%; background: transparent; color: inherit; cursor: pointer; font: 13px/1 system-ui, "Segoe UI", sans-serif; opacity: .92; transition: background-color .15s ease, transform .12s ease, opacity .15s ease; }
.xmc-btn:hover { background: rgba(255,255,255,.12); opacity: 1; }
#sl-mini.xm-mf.is-day .xmc-btn:hover { background: rgba(37,48,110,.1); }
.xmc-btn:active { transform: scale(.92); }
.xmc-btn:focus-visible { outline: 2px solid #8fa8ff; outline-offset: 2px; }
.xmc-main { width: 34px; height: 34px; background: var(--mf-accent); color: #fff; font-size: 14px; }
.xmc-main:hover { background: var(--mf-accent); filter: brightness(1.1); }
.xmc-time { flex: none; font-size: 10.5px; min-width: 26px; text-align: center; font-variant-numeric: tabular-nums; opacity: .8; }
.xmc-bar { flex: 1 1 40px; min-width: 28px; height: 20px; display: flex; align-items: center; cursor: pointer; touch-action: none; }
.xmc-track { position: relative; width: 100%; height: 4px; border-radius: 999px; background: rgba(220,232,255,.22); overflow: hidden; transition: height .18s ease, background .18s ease; }
#sl-mini.xm-mf.is-day .xmc-track { background: rgba(40,70,130,.16); }
.xmc-bar:hover .xmc-track, .xmc-bar.is-dragging .xmc-track { height: 5px; background: rgba(220,232,255,.3); }
.xmc-fill { position: absolute; inset: 0 auto 0 0; border-radius: 999px; background: linear-gradient(90deg, #8ab0ff, var(--mf-accent)); transition: width .25s linear; }
.xmc-fill::after { content: ''; position: absolute; right: 0; top: 0; bottom: 0; width: 8px; background: linear-gradient(90deg, transparent, rgba(255,255,255,.55)); border-radius: 999px; }
.xmc-bar.is-dragging .xmc-fill { transition: none; }
.xmc-vol { display: flex; align-items: center; gap: 2px; flex: none; }
.xmc-volrange { width: 38px; height: 14px; accent-color: var(--mf-accent); cursor: pointer; margin: 0; }
@media (max-width: 350px) { .xmc-volrange { display: none; } }
.xmc-btn.xmc-close { opacity: .6; } .xmc-btn.xmc-close:hover { background: rgba(255,120,130,.18); opacity: 1; }
@media (prefers-reduced-motion: reduce) { .xmc-fill, .xmc-track, .xmc-btn { transition: none !important; } }
.xm-mf-empty { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; text-align: center; padding: 0 12px; }
.xm-mf-empty-t { font-size: 14px; font-weight: 700; }
.xm-mf-empty-s { font-size: 11.5px; color: var(--mf-muted); line-height: 1.6; }
@media (prefers-reduced-motion: reduce) {
  .xm-mf-fill, .xm-mf-btn, .xm-mf-rail, .xm-mf-btn svg, .xm-mf-lyric { transition: none !important; }
}
/* 2026-12-20：歌单页（歌库 / 本地） */
.xm-mf-listhead { display: flex; align-items: center; gap: 8px; flex: none; }
.xm-mf-listtitle { font-size: 13.5px; font-weight: 700; flex: 1; min-width: 0; }
.xm-mf-tabs { display: flex; gap: 6px; flex: none; }
.xm-mf-tab { height: 26px; padding: 0 10px; border-radius: 999px; border: 0; cursor: pointer; font: inherit; font-size: 11.5px; color: var(--mf-muted); background: var(--mf-btn); }
.xm-mf-tab.is-on { color: #fff; background: linear-gradient(135deg, #5d7dea, #8c6ee9); }
.xm-mf-list { flex: 1 1 auto; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 4px; padding-right: 2px; }
.xm-mf-list::-webkit-scrollbar { width: 6px; } .xm-mf-list::-webkit-scrollbar-thumb { background: var(--mf-rail); border-radius: 99px; }
.xm-mf-item { display: flex; align-items: center; gap: 8px; padding: 5px 8px; border-radius: 10px; cursor: pointer; background: var(--mf-btn); border: 1px solid transparent; color: inherit; text-align: left; width: 100%; flex: none; font: inherit; }
.xm-mf-item:hover { background: var(--mf-btn-h); }
.xm-mf-item.is-cur { border-color: rgba(143, 168, 255, .65); }
.xm-mf-item-cover { width: 26px; height: 26px; border-radius: 7px; flex: none; background: linear-gradient(135deg, #4867c8, #93a8ff) center / cover no-repeat; }
.xm-mf-item-txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.xm-mf-item-name { font-size: 12px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.xm-mf-item-sub { font-size: 10.5px; color: var(--mf-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.xm-mf-item-tag { flex: none; font-size: 10px; padding: 1px 6px; border-radius: 999px; background: rgba(127, 156, 255, .18); color: var(--mf-text); opacity: .85; }
.xm-mf-listempty { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; text-align: center; font-size: 11.5px; color: var(--mf-muted); line-height: 1.6; padding: 0 10px; }
.xm-mf-listfoot { display: flex; align-items: center; gap: 6px; flex: none; }
.xm-mf-btn2 { display: inline-flex; align-items: center; gap: 5px; height: 30px; padding: 0 10px; border-radius: 10px; border: 0; cursor: pointer; font: inherit; font-size: 11.5px; color: #fff; background: linear-gradient(135deg, #5d7dea, #8c6ee9); opacity: .95; }
.xm-mf-btn2:hover { opacity: 1; }
.xm-mf-btn2:disabled { opacity: .5; cursor: default; }
.xm-mf-note { flex: 1; min-width: 0; font-size: 10.5px; color: var(--mf-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

/* 2026-12-20：播放器视图 = 主页底部 Dock 播放条同款（单行胶囊：封面+歌名/歌手 | ⏮⏸⏭ | 进度条+时间 | 音量 | ■ 歌单 ↑歌词 ✕；去掉后面的歌库/学歌/更多三入口）；歌词默认收起，点 ↑ 在条上方展开 */
#sl-mini.xm-mf.xm-mf-stage {
  --ink: #e9f1ff; --ink-2: rgba(222, 234, 255, .66); --sky: #7cc4ff; --sky-2: #a8e0ff; --accent: #e9f1ff; --accent-2: #5f74b8;
  display: flex; flex-direction: column; justify-content: center; align-items: stretch; gap: 0;
  height: 100%; width: 100%; padding: 0; background: transparent; border: 0; border-radius: 0;
  color: var(--ink); font-family: "HarmonyOS Sans SC", "PingFang SC", "Microsoft YaHei UI", "Microsoft YaHei", system-ui, sans-serif; box-sizing: border-box;
}
#sl-mini.xm-mf.xm-mf-stage.is-day {
  --ink: #1e3466; --ink-2: rgba(30, 52, 102, .78); --sky: #3d8bff; --sky-2: #79c6ff; --accent: #25306e; --accent-2: #3c4a9c;
  background: transparent; border: 0;
}
#sl-mini.xm-mf-stage .xm-dock {
  position: relative; left: auto; bottom: auto; transform: none; width: 100%; max-width: none; min-width: 0; height: 72px; flex: none; z-index: 1;
  display: flex; align-items: center; gap: 14px; padding: 0 18px 0 14px; border-radius: 28px;
  background: rgba(18, 30, 60, .64); backdrop-filter: blur(24px) saturate(1.35); -webkit-backdrop-filter: blur(24px) saturate(1.35);
  box-shadow: 0 26px 50px -26px rgba(0, 0, 0, .7), inset 0 0 0 1px rgba(160, 200, 255, .22), inset 0 0 0 1.5px rgba(160, 200, 255, .14);
  box-sizing: border-box; overflow: hidden;
}
#sl-mini.xm-mf-stage.is-day .xm-dock { background: rgba(255, 255, 255, .74); box-shadow: 0 26px 50px -26px rgba(12, 26, 72, .6), inset 0 0 0 1px rgba(255, 255, 255, .65), inset 0 0 0 1.5px rgba(30, 52, 102, .1); }
.xm-dock-now { display: flex; align-items: center; gap: 10px; width: 190px; flex: none; min-width: 0; text-align: left; cursor: pointer; background: none; border: 0; padding: 0; color: inherit; font: inherit; }
.xm-dock-cover { width: 44px; height: 44px; border-radius: 12px; background: #1a2a4f center/cover no-repeat; flex: none; box-shadow: 0 6px 12px -8px rgba(0, 0, 0, .5); }
.xm-dock-text { min-width: 0; flex: 1 1 auto; display: block; }
.xm-dock-text b { display: block; font-size: 13px; font-weight: 800; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.xm-dock-text span { display: block; margin-top: 1px; font-size: 11px; color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.xm-dock-ctl { display: flex; align-items: center; gap: 4px; flex: none; }
.xm-dock-btn { width: 30px; height: 30px; border-radius: 50%; display: grid; place-items: center; color: var(--ink); opacity: .8; cursor: pointer; background: none; border: 0; padding: 0; transition: background-color .15s ease, opacity .15s ease, transform .12s ease; }
.xm-dock-btn:hover { opacity: 1; background: rgba(160, 200, 255, .14); }
.xm-dock-btn:active { transform: scale(.94); }
.xm-dock-btn:focus-visible, .xm-dock-play:focus-visible, .xm-dock-now:focus-visible { outline: 2px solid var(--sky); outline-offset: 2px; }
.xm-dock-btn svg, .xm-dock-play svg { display: block; pointer-events: none; }
.xm-dock-play { width: 40px; height: 40px; border-radius: 50%; display: grid; place-items: center; color: #10162a; background: #e9f1ff; box-shadow: 0 8px 16px -10px rgba(37, 48, 110, .8); cursor: pointer; border: 0; padding: 0; transition: filter .15s ease, transform .12s ease; }
#sl-mini.xm-mf-stage.is-day .xm-dock-play { color: #fff; background: #25306e; }
.xm-dock-play:hover { filter: brightness(1.08); }
.xm-dock-play:active { transform: scale(.95); }
.xm-dock-prog { flex: 1 1 auto; min-width: 0; display: flex; align-items: center; gap: 10px; }
.xm-dock-bar { flex: 1 1 auto; min-width: 0; height: 16px; display: flex; align-items: center; cursor: pointer; touch-action: none; }
.xm-dock-track { position: relative; display: block; width: 100%; height: 4px; border-radius: 99px; background: rgba(160, 200, 255, .2); overflow: hidden; transition: height .18s ease; }
.xm-dock-bar:hover .xm-dock-track, .xm-dock-bar.is-dragging .xm-dock-track { height: 5px; }
#sl-mini.xm-mf-stage.is-day .xm-dock-track { background: rgba(30, 52, 102, .14); }
.xm-dock-track i { position: absolute; left: 0; top: 0; bottom: 0; border-radius: 99px; background: linear-gradient(90deg, var(--accent-2), var(--sky)); transition: width .25s linear; }
.xm-dock-bar.is-dragging .xm-dock-track i { transition: none; }
.xm-dock-time { font-size: 11px; color: var(--ink-2); font-variant-numeric: tabular-nums; white-space: nowrap; flex: none; }
.xm-dock-vol { display: flex; align-items: center; gap: 2px; flex: none; }
.xm-dock-range { width: 62px; height: 16px; accent-color: var(--sky); cursor: pointer; margin: 0; }
#sl-mini.xm-mf-stage.is-day .xm-dock-range { accent-color: var(--accent); }
.xm-dock-acts { display: flex; align-items: center; gap: 2px; flex: none; }
.xm-dock-lyr svg { transition: transform .2s cubic-bezier(.22, 1, .36, 1); }
.xm-dock-lyr.is-open svg { transform: rotate(180deg); }
.xm-dock-lyrics { display: flex; flex-direction: column; justify-content: center; gap: 2px; flex: none; padding: 4px 20px 2px; overflow: hidden; text-align: center;
  mask-image: linear-gradient(180deg, transparent, #000 14%, #000 86%, transparent); -webkit-mask-image: linear-gradient(180deg, transparent, #000 14%, #000 86%, transparent); }
.xm-dock-lyrics .xm-mf-lyric { color: var(--ink-2); font-size: 11.5px; line-height: 1.45; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; opacity: .55; }
.xm-dock-lyrics .xm-mf-lyric.is-cur { font-size: 13px; font-weight: 700; color: var(--ink); opacity: 1; }
/* 2026-12-20：迷你条默认宽 660 逻辑（约原来的 2/3）——收紧间距让封面/歌名/歌手、时间、音量滑杆、四个操作键全部保留可见 */
#sl-mini.xm-mf-stage .xm-dock { gap: 10px; padding: 0 16px 0 12px; }
#sl-mini.xm-mf-stage .xm-dock-now { width: 148px; gap: 8px; }
#sl-mini.xm-mf-stage .xm-dock-ctl { gap: 2px; }
#sl-mini.xm-mf-stage .xm-dock-prog { gap: 8px; }
#sl-mini.xm-mf-stage .xm-dock-range { width: 40px; }
#sl-mini.xm-mf-stage .xm-dock-acts { gap: 0; }
#sl-mini.xm-mf-stage .xm-dock-time { font-size: 10.5px; }
@media (max-width: 540px) { #sl-mini.xm-mf-stage .xm-dock { gap: 6px; padding: 0 10px; } #sl-mini.xm-mf-stage .xm-dock-now { width: 44px; } #sl-mini.xm-mf-stage .xm-dock-text, #sl-mini.xm-mf-stage .xm-dock-time, #sl-mini.xm-mf-stage .xm-dock-range { display: none; } }
@media (prefers-reduced-motion: reduce) { .xm-dock-track i, .xm-dock-btn, .xm-dock-play, .xm-dock-lyr svg { transition: none !important; } }
/* 2026-12-20：歌词卡片（点 ↑ 在迷你条上方弹出，铺满圆角卡片；样式照「我的声音」那张浅色渐变大圆角卡片） */
.xm-mf-lcard {
  position: relative; flex: 1 1 auto; min-height: 0; width: 100%; box-sizing: border-box; border-radius: 26px; padding: 14px 26px; display: flex; flex-direction: column; overflow: hidden;
  background: linear-gradient(155deg, rgba(252, 253, 255, .97) 0%, rgba(235, 243, 255, .94) 46%, rgba(240, 236, 255, .93) 100%);
  color: #1e3466; box-shadow: 0 24px 54px -28px rgba(40, 60, 110, .42), inset 0 1px 0 rgba(255, 255, 255, .9), inset 0 0 0 1px rgba(255, 255, 255, .55);
  backdrop-filter: blur(22px) saturate(1.2); -webkit-backdrop-filter: blur(22px) saturate(1.2);
}
#sl-mini.xm-mf-stage:not(.is-day) .xm-mf-lcard {
  background: linear-gradient(155deg, rgba(26, 40, 78, .95) 0%, rgba(17, 28, 60, .95) 55%, rgba(24, 34, 74, .95) 100%); color: #e9f1ff;
  box-shadow: 0 24px 54px -26px rgba(0, 0, 0, .75), inset 0 1px 0 rgba(255, 255, 255, .08), inset 0 0 0 1px rgba(160, 200, 255, .16);
}
.xm-mf-lcard-head { flex: none; display: flex; align-items: center; justify-content: center; gap: 6px; font-size: 10.5px; font-weight: 700; color: rgba(30, 52, 102, .6); letter-spacing: .08em; padding-bottom: 4px; }
#sl-mini.xm-mf-stage:not(.is-day) .xm-mf-lcard-head { color: rgba(222, 234, 255, .6); }
.xm-mf-lcard-scroll { flex: 1 1 auto; min-height: 0; overflow-y: auto; scrollbar-width: none; display: flex; flex-direction: column; gap: 5px; padding: 10px 0; }
.xm-mf-lcard-scroll::-webkit-scrollbar { display: none; }
.xm-mf-lcard-line { flex: none; text-align: center; font-size: 12.5px; line-height: 1.5; font-weight: 600; color: rgba(30, 52, 102, .48); transition: color .25s ease, opacity .25s ease, font-size .2s ease; padding: 1px 0; }
#sl-mini.xm-mf-stage:not(.is-day) .xm-mf-lcard-line { color: rgba(222, 234, 255, .48); }
.xm-mf-lcard-line.is-cur { font-size: 16px; font-weight: 800; color: #1b2c63; }
#sl-mini.xm-mf-stage:not(.is-day) .xm-mf-lcard-line.is-cur { color: #ffffff; }
.xm-mf-lcard-empty { margin: auto; font-size: 13px; font-weight: 700; color: rgba(30, 52, 102, .6); }
#sl-mini.xm-mf-stage:not(.is-day) .xm-mf-lcard-empty { color: rgba(222, 234, 255, .6); }
/* 展开歌词时：卡片在上、条在下，零间隙同宽吸附成一个整体面板（上圆角在卡片、下圆角在条） */
#sl-mini.xm-mf-stage.has-lyrics { justify-content: flex-start; }
#sl-mini.xm-mf-stage.has-lyrics .xm-mf-lcard { border-radius: 28px 28px 0 0; box-shadow: 0 -18px 44px -30px rgba(40, 60, 110, .35), inset 0 1px 0 rgba(255, 255, 255, .9), inset 0 0 0 1px rgba(255, 255, 255, .55); }
#sl-mini.xm-mf-stage.has-lyrics:not(.is-day) .xm-mf-lcard { box-shadow: inset 0 1px 0 rgba(255, 255, 255, .08), inset 0 0 0 1px rgba(160, 200, 255, .16); }
#sl-mini.xm-mf-stage.has-lyrics .xm-dock { border-radius: 0 0 28px 28px; box-shadow: 0 18px 36px -22px rgba(12, 26, 72, .45), inset 0 0 0 1px rgba(255, 255, 255, .65), inset 0 0 0 1.5px rgba(30, 52, 102, .1); }
#sl-mini.xm-mf-stage.has-lyrics:not(.is-day) .xm-dock { box-shadow: 0 18px 36px -22px rgba(0, 0, 0, .6), inset 0 0 0 1.5px rgba(160, 200, 255, .16); }
`;

export function MiniPlayerWindow() {
  const [theme] = useTheme();
  const [snap, setSnap] = useState<(Snap & { at: number }) | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const [lyricsOpen, setLyricsOpen] = useState<boolean>(() => {
    try { return localStorage.getItem('dsh-xiaoman-cover.mini.lyrics') === '1'; } catch { return false; }
  });
  // 2026-12-20：歌单页（歌库 + 本地歌曲）与本地原唱歌词自动匹配
  const [view, setView] = useState<'player' | 'list'>('player');
  const [tab, setTab] = useState<'lib' | 'local'>('lib');
  const [libSongs, setLibSongs] = useState<LibSong[]>([]);
  const [listBusy, setListBusy] = useState(false);
  const [extraLyrics, setExtraLyrics] = useState<Array<{ text?: string; start?: number }> | null>(null);
  const [listNote, setListNote] = useState('');
  const [localTracks, setLocalTracks] = useState<Array<{ id: string; title: string; artist: string; path: string; lyrics?: Array<{ text?: string; start?: number }> }>>([]);
  const [localCurId, setLocalCurId] = useState<string | null>(null);
  const [localPlaying, setLocalPlaying] = useState(false);
  const [localTime, setLocalTime] = useState(0);
  const [localDur, setLocalDur] = useState(0);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const dragRef = useRef(false);
  const dragTRef = useRef(0);
  const barRef = useRef<HTMLDivElement | null>(null);
  const chanRef = useRef<BroadcastChannel | null>(null);
  const lcardRef = useRef<HTMLDivElement | null>(null);
  const cmd = (m: Record<string, unknown>) => { try { chanRef.current?.postMessage({ type: 'cmd', ...m }); } catch { /* ignore */ } };
  const postHost = (m: Record<string, unknown>) => { try { const wv = (window as unknown as { chrome?: { webview?: { postMessage: (x: unknown) => void } } }).chrome?.webview; wv?.postMessage(m); } catch { /* ignore */ } };

  useEffect(() => {
    if (typeof BroadcastChannel === 'undefined') return;
    const ch = new BroadcastChannel(CH);
    chanRef.current = ch;
    ch.onmessage = (ev) => {
      const m = ev.data as { type?: string; snap?: Snap } | null;
      if (m && m.type === 'state' && m.snap) setSnap({ ...m.snap, at: Date.now() });
    };
    const hellos = [0, 300, 900, 1800].map((ms) => window.setTimeout(() => { try { ch.postMessage({ type: 'hello' }); } catch { /* ignore */ } }, ms));
    return () => { hellos.forEach((id) => window.clearTimeout(id)); try { ch.close(); } catch { /* ignore */ } chanRef.current = null; };
  }, []);
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 200);
    return () => window.clearInterval(id);
  }, []);
  // 舞台背景：跟随主界面深浅主题（浅色是柔白蓝、夜间是深蓝），列表页保持深色卡片
  useEffect(() => {
    // 无边框迷你条：播放视图整窗透明（窗口 Region 裁成圆角条形状，窗体底色由壳按主题设），歌单页保持深色卡片
    const bg = view === 'list' ? (theme === 'day' ? '#eef3fb' : '#0b1226') : 'transparent';
    document.documentElement.style.background = bg; document.body.style.background = bg;
    const rootEl = document.getElementById('root'); if (rootEl) rootEl.style.background = bg;
    postHost({ type: 'xm-theme', theme });
  }, [theme, view]);
  // 歌词卡片与条吸附在同一个无边框窗口里、同宽：收起 72；展开 72+372=444；歌单页 420。
  // 2026-12-20 审查修复：没有当前歌时即使 lyricsOpen 也不能把窗口撑到 444 空态（无控件可收起）。
  const hasCur = !!(snap?.current || localCurId);
  const wantH = view === 'list' ? 420 : (lyricsOpen && hasCur ? 444 : 72);
  useEffect(() => { postHost({ type: 'xm-mini-h', h: wantH }); }, [wantH]);
  useEffect(() => { if (!hasCur && lyricsOpen) setLyricsOpen(false); }, [hasCur, lyricsOpen]);

  const loadLibrary = async () => {
    try {
      const r = await fetch('/api/dsh-xiaoman-cover/library', { credentials: 'same-origin' }).then((x) => x.json());
      if (r && r.ok && Array.isArray(r.songs)) setLibSongs(r.songs as LibSong[]);
    } catch { /* ignore */ }
  };
  const pickedLocal = async (files: string[]) => {
    if (!files.length) return;
    setListBusy(true); setListNote('正在扫描本地歌曲…');
    try {
      const found: Array<{ path: string; title: string; artist: string }> = [];
      let truncated = false; let err = '';
      for (const f of files) {
        try {
          const r = await fetch('/api/dsh-xiaoman-cover/local-scan', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ path: f }) }).then((x) => x.json());
          if (r && r.ok && Array.isArray(r.files)) { found.push(...r.files); if (r.truncated) truncated = true; }
          else if (r && r.error) err = String(r.error);
        } catch { /* 一个失败继续 */ }
      }
      // 2026-12-20 审查修复：扫描完立刻把歌加进列表，不预先给每首拉在线歌词（大文件夹会被逐首网络请求卡在「正在扫描」）；
      // 歌词等真正点播放时 playLocal 按需补（它本来就有这段逻辑）。同一路径不重复加。
      const have = new Set(localTracks.map((x) => x.path.toLowerCase()));
      const base = Date.now();
      const added: Array<{ id: string; title: string; artist: string; path: string; lyrics: Array<{ text?: string; start?: number }> }> = [];
      for (const f of found) {
        const key = String(f.path).toLowerCase();
        if (have.has(key)) continue;
        have.add(key);
        added.push({ id: `local-${base}-${added.length}`, title: f.title, artist: f.artist, path: f.path, lyrics: [] });
      }
      if (added.length) { setLocalTracks((prev) => [...prev, ...added]); setTab('local'); }
      setListNote(err && !added.length ? err : added.length ? `已添加 ${added.length} 首本地歌曲（不进翻唱歌库），播放时会自动匹配歌词` + (truncated ? '（歌曲太多，只取了前 300 首）' : '') : '没找到新的音频文件');
    } finally { setListBusy(false); }
  };
  useEffect(() => {
    // 原生壳选择文件后回传绝对路径（WebMessage 从壳发来）
    try {
      const wv = (window as unknown as { chrome?: { webview?: { addEventListener?: (t: string, fn: (e: { data: unknown }) => void) => void; removeEventListener?: (t: string, fn: (e: { data: unknown }) => void) => void } } }).chrome?.webview;
      if (!wv?.addEventListener) return;
      const onMsg = (e: { data: unknown }) => {
        const d = e.data as { type?: string; files?: unknown } | null;
        if (d && d.type === 'xm-picked' && Array.isArray(d.files)) void pickedLocal(d.files.map(String));
      };
      wv.addEventListener('message', onMsg);
      return () => { try { wv.removeEventListener?.('message', onMsg); } catch { /* ignore */ } };
    } catch { return; }
  }, []);
  const pickLocal = (mode: 'files' | 'folder') => {
    setListNote('');
    const wv = (window as unknown as { chrome?: { webview?: { postMessage: (m: unknown) => void } } }).chrome?.webview;
    if (wv) { wv.postMessage({ type: 'xm-pick-audio', mode }); return; }
    setListNote('请在桌面软件里使用（浏览器预览拿不到本地路径）');
  };
  const localCur = localTracks.find((x) => x.id === localCurId) || null;
  const doToggle = () => { const a = audioRef.current; if (localCur) { if (!a) return; if (a.paused) void a.play().catch(() => {}); else a.pause(); } else cmd({ cmd: 'toggle' }); };
  const stopLocal = () => { const a = audioRef.current; if (a) { try { a.pause(); a.removeAttribute('src'); a.load(); } catch { /* ignore */ } } setLocalCurId(null); setLocalPlaying(false); setLocalTime(0); };
  const playLocal = async (tr: { id: string; title: string; artist: string; path: string; lyrics?: Array<{ text?: string; start?: number }> }) => {
    cmd({ cmd: 'pause' });
    let a = audioRef.current;
    if (!a) {
      a = new Audio(); audioRef.current = a;
      a.addEventListener('timeupdate', () => setLocalTime(a!.currentTime || 0));
      a.addEventListener('loadedmetadata', () => setLocalDur(a!.duration || 0));
      a.addEventListener('play', () => setLocalPlaying(true));
      a.addEventListener('pause', () => setLocalPlaying(false));
      a.addEventListener('ended', () => { setLocalPlaying(false); });
    }
    a.src = `/api/dsh-xiaoman-cover/local-audio?path=${encodeURIComponent(tr.path)}`;
    a.volume = Math.max(0, Math.min(1, snap?.volume ?? 0.8));
    setLocalCurId(tr.id); setLocalTime(0); setLocalDur(0); setView('player');
    try { await a.play(); } catch { /* ignore */ }
    if (!tr.lyrics || !tr.lyrics.length) {
      try { const r = await fetch('/api/dsh-xiaoman-cover/local-lyrics', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ title: tr.title, artist: tr.artist }) }).then((x) => x.json()); if (r && r.found && Array.isArray(r.lyrics)) setLocalTracks((prev) => prev.map((x) => x.id === tr.id ? { ...x, lyrics: r.lyrics } : x)); } catch { /* ignore */ }
    }
  };
  const doStep = (delta: number) => { if (localCur) { const i = localTracks.findIndex((x) => x.id === localCur.id); const n = localTracks[i + delta]; if (n) void playLocal(n); } else cmd({ cmd: 'step', delta }); };
  const doSeek = (sec: number) => { const a = audioRef.current; if (localCur) { if (a) a.currentTime = Math.max(0, sec); setLocalTime(Math.max(0, sec)); } else cmd({ cmd: 'seek', t: sec }); };
  const doStop = () => { const a = audioRef.current; if (localCur) { if (a) { a.pause(); a.currentTime = 0; } setLocalPlaying(false); setLocalTime(0); } else cmd({ cmd: 'stop' }); };
  const doVolume = (v: number) => { const a = audioRef.current; if (a) a.volume = Math.max(0, Math.min(1, v)); cmd({ cmd: 'volume', v }); };

  const snapCur = snap?.current ?? null;
  const cur = localCur ? { id: localCur.id, title: localCur.title, artist: localCur.artist || '本地', kind: 'local', lyrics: localCur.lyrics || [] } : snapCur;
  const d = localCur ? localDur : (snap?.duration || 0);
  const rawT = localCur ? localTime : (snap ? (dragRef.current ? dragTRef.current : snap.playing ? snap.t + Math.max(0, now - snap.at) / 1000 : snap.t) : 0);
  const t = d > 0 ? Math.min(d, Math.max(0, rawT)) : Math.max(0, rawT);
  const pct = d > 0 ? Math.min(1, Math.max(0, t / d)) * 100 : 0;
  const playing = localCur ? localPlaying : !!snap?.playing;
  const volume = snap?.volume ?? 0;

  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if (view !== 'player' || !cur) return;
      const target = ev.target as HTMLElement | null;
      // 2026-12-20 审查修复：本地歌曲播放时快捷键必须走 doToggle/doSeek（之前直接发给主窗口引擎：空格会让上一条歌库曲目恢复播放→双声）；输入框/音量条/按钮自己处理按键，不管；长按不重复触发
      if (ev.repeat) return;
      if (target && target.closest && target.closest('input, textarea, select, button, [contenteditable="true"]')) return;
      if (ev.code === 'Space') { ev.preventDefault(); doToggle(); }
      else if (ev.code === 'ArrowRight') { ev.preventDefault(); doSeek(Math.min(d || 1e9, t + 5)); }
      else if (ev.code === 'ArrowLeft') { ev.preventDefault(); doSeek(Math.max(0, t - 5)); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const toggleLyrics = () => {
    // 2026-12-20：歌词卡片吸附在条上方（同一个无边框窗口、同宽、零间隙），只能从条上的 ↑ 弹出/收起
    setLyricsOpen((v) => {
      const nv = !v;
      try { localStorage.setItem('dsh-xiaoman-cover.mini.lyrics', nv ? '1' : '0'); } catch { /* ignore */ }
      return nv;
    });
  };

  const at = (clientX: number) => {
    const r = barRef.current?.getBoundingClientRect();
    if (!r) return 0;
    return Math.min(1, Math.max(0, (clientX - r.left) / Math.max(1, r.width)));
  };
  const onBarDown = (e: React.PointerEvent) => {
    if (!d) return;
    dragRef.current = true;
    try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch { /* ignore */ }
    dragTRef.current = at(e.clientX) * d; setNow(Date.now());
  };
  const onBarMove = (e: React.PointerEvent) => { if (dragRef.current) dragTRef.current = at(e.clientX) * d; };
  const onBarUp = (e: React.PointerEvent) => {
    if (!dragRef.current) return;
    dragRef.current = false;
    doSeek(at(e.clientX) * d);
  };

  // 本地原唱歌曲没有歌词时：自动调后端按歌名/歌手匹配在线歌词（存进 song.json；本次先用匹配结果显示）
  const curKind = cur?.kind; const curId = cur?.id; const curHasLyrics = !!(cur?.lyrics && cur.lyrics.length);
  useEffect(() => {
    if (localCurId || !curId || curKind !== 'original' || curHasLyrics) { setExtraLyrics(null); return; }
    let alive = true; setExtraLyrics(null);
    (async () => {
      try {
        const r = await fetch('/api/dsh-xiaoman-cover/lyrics-match', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ id: curId }) }).then((x) => x.json());
        if (alive && r && r.found && Array.isArray(r.lyrics)) setExtraLyrics(r.lyrics as Array<{ text?: string; start?: number }>);
      } catch { /* ignore */ }
    })();
    return () => { alive = false; };
  }, [curId, curKind, curHasLyrics]);

  const { prevLine, curLine, nextLine, hasLyrics, lyrLines, lyrIdx } = useMemo(() => {
    const lines = ((cur?.lyrics?.length ? cur.lyrics : extraLyrics) ?? []).filter((x) => typeof x?.text === 'string') as Array<{ text: string; start?: number }>;
    const texts = lines.map((x) => x.text || '');
    if (!lines.length) return { prevLine: '', curLine: '暂无歌词', nextLine: '', hasLyrics: false, lyrLines: [] as string[], lyrIdx: -1 };
    let idx = -1;
    for (let i = 0; i < lines.length; i++) { if ((lines[i].start ?? 0) <= t) idx = i; else break; }
    const shownIdx = idx >= 0 ? idx : 0;
    return {
      prevLine: idx > 0 ? (lines[idx - 1].text || '') : '',
      curLine: lines[idx >= 0 ? idx : 0].text || '',
      nextLine: idx >= 0 && idx + 1 < lines.length ? (lines[idx + 1].text || '') : '',
      hasLyrics: true,
      lyrLines: texts,
      lyrIdx: shownIdx,
    };
  }, [cur, extraLyrics, t]);
  // 歌词卡片：让当前句停在卡片正中间，随播放滚（200ms 更新进度）；窗口被原生壳改高后 ResizeObserver 再居中一次
  useEffect(() => {
    if (!lyricsOpen || view !== 'player') return;
    const box = lcardRef.current; if (!box) return;
    const center = () => {
      const el = box.querySelector('.is-cur') as HTMLElement | null; if (!el) return;
      const br = box.getBoundingClientRect(); const er = el.getBoundingClientRect();
      const want = box.scrollTop + (er.top - br.top) - (box.clientHeight - er.height) / 2;
      box.scrollTop = Math.max(0, want);
    };
    center();
    let ro: ResizeObserver | null = null;
    try { ro = new ResizeObserver(() => center()); ro.observe(box); } catch { /* ignore */ }
    return () => { try { ro?.disconnect(); } catch { /* ignore */ } };
  }, [lyricsOpen, view, lyrIdx, cur?.id]);

  const closeMini = () => {
    try { stopLocal(); } catch { /* ignore */ }
    cmd({ cmd: 'stop' });
    try {
      const wv = (window as unknown as { chrome?: { webview?: { postMessage: (m: unknown) => void } } }).chrome?.webview;
      if (wv) wv.postMessage({ type: 'xm-close-mini' });
      else window.close();
    } catch { /* ignore */ }
  };

  const cls = 'xm-mf' + (theme === 'day' ? ' is-day' : '') + (view === 'player' ? ' xm-mf-stage' : '') + (view === 'player' && lyricsOpen && cur ? ' has-lyrics' : '');
  const tip = lyricsOpen ? '收起歌词' : '展开歌词';
  const openList = () => { setView('list'); setListNote(''); void loadLibrary(); };
  const shown: LibSong[] = tab === 'local' ? localTracks.map((x) => ({ id: x.id, title: x.title, artist: x.artist, kind: 'original', hasLyrics: !!(x.lyrics && x.lyrics.length) })) : libSongs;
  const playFromList = (s: LibSong) => {
    if (tab === 'local') { const tr = localTracks.find((x) => x.id === s.id); if (tr) void playLocal(tr); return; }
    stopLocal();
    const q = shown.map((x) => x.id);
    cmd({ cmd: 'play', id: s.id, queue: q.length ? q : undefined });
    setView('player');
  };
  const ico = { width: 18, height: 18, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 1.8, strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const, 'aria-hidden': true } as const;
  return (
    <div id="sl-mini" className={cls}>
      <style>{MINI_CSS}</style>
      {view === 'list' ? (
        <>
          <div className="xm-mf-listhead">
            <button type="button" className="xm-mf-btn" title="返回播放器" aria-label="返回播放器" onClick={() => setView('player')} dangerouslySetInnerHTML={{ __html: ICON.back }} />
            <span className="xm-mf-listtitle">歌单{cur ? ` · 正在放：${cur.title || ''}` : ''}</span>
          </div>
          <div className="xm-mf-tabs">
            <button type="button" className={'xm-mf-tab' + (tab === 'lib' ? ' is-on' : '')} onClick={() => { setTab('lib'); void loadLibrary(); }}>歌库 {libSongs.length}</button>
            <button type="button" className={'xm-mf-tab' + (tab === 'local' ? ' is-on' : '')} onClick={() => { setTab('local'); void loadLibrary(); }}>本地 {localTracks.length}</button>
          </div>
          {shown.length ? (
            <div className="xm-mf-list">
              {shown.map((s) => (
                <button key={s.id} type="button" className={'xm-mf-item' + (cur && cur.id === s.id ? ' is-cur' : '')} onClick={() => playFromList(s)} title={`${s.title}${s.artist ? ' - ' + s.artist : ''}`}>
                  <span className="xm-mf-item-cover" style={{ backgroundImage: `url("${api.coverUrl(s.id)}")` }} />
                  <span className="xm-mf-item-txt">
                    <span className="xm-mf-item-name">{s.title || s.id}</span>
                    <span className="xm-mf-item-sub">{s.artist || (s.kind === 'original' ? '本地歌曲' : '翻唱')}{s.hasLyrics ? ' · 有歌词' : ''}</span>
                  </span>
                  <span className="xm-mf-item-tag">{s.kind === 'original' ? '本地' : '歌库'}</span>
                </button>
              ))}
            </div>
          ) : (
            <div className="xm-mf-listempty">{tab === 'local' ? '还没有本地歌曲。点下面「添加文件」或「添加文件夹」（mp3/flac/wav/m4a/aac/ogg），只加入本次播放器列表、不进翻唱歌库；播放时自动匹配歌词。' : '歌库是空的，先去学一首歌或添加本地歌曲。'}</div>
          )}
          <div className="xm-mf-listfoot">
            {tab === 'local' ? (<><button type="button" className="xm-mf-btn2" disabled={listBusy} onClick={() => pickLocal('files')} dangerouslySetInnerHTML={{ __html: ICON.plus + '<span>' + (listBusy ? '处理中…' : '添加文件') + '</span>' }} /><button type="button" className="xm-mf-btn2" disabled={listBusy} onClick={() => pickLocal('folder')} dangerouslySetInnerHTML={{ __html: ICON.plus + '<span>添加文件夹</span>' }} /></>) : null}
            <span className="xm-mf-note">{listNote || (tab === 'local' ? '本地歌曲自动匹配歌词' : '点一首歌就会用她的声音放')}</span>
          </div>
        </>
      ) : cur ? (
        <>
          {lyricsOpen ? (
            <div className="xm-mf-lcard" aria-label="歌词卡片">
              <div className="xm-mf-lcard-head">歌 词 · {cur.title || ''}</div>
              {hasLyrics ? (
                <div className="xm-mf-lcard-scroll" ref={lcardRef}>
                  {lyrLines.map((line, i) => (
                    <div key={i} className={'xm-mf-lcard-line' + (i === lyrIdx ? ' is-cur' : '')}>{line || '· · ·'}</div>
                  ))}
                </div>
              ) : (
                <div className="xm-mf-lcard-empty">这首歌还没有歌词</div>
              )}
            </div>
          ) : null}
          <nav className="xm-dock" aria-label="迷你播放条" onPointerDown={(e) => { const el = e.target as HTMLElement; if (e.button !== 0 || el.closest('button, input, .xm-dock-bar')) return; postHost({ type: 'xm-drag' }); }}>
            <button type="button" className="xm-dock-now" onClick={openList} title="歌单" aria-label="歌单">
              <span className="xm-dock-cover" style={localCur ? undefined : { backgroundImage: `url("${api.coverUrl(cur.id)}")` }} />
              <span className="xm-dock-text"><b>{cur.title || '正在播放'}</b><span>{cur.artist || '本地'}</span></span>
            </button>
            <div className="xm-dock-ctl">
              <button type="button" className="xm-dock-btn" title="上一首" aria-label="上一首" onClick={() => doStep(-1)}><svg {...ico} fill="currentColor" stroke="none"><path d="M6 5h2v14H6zM19 5v14l-9-7z" /></svg></button>
              <button type="button" className="xm-dock-play" title={playing ? '暂停' : '播放'} aria-label={playing ? '暂停' : '播放'} onClick={doToggle}>{playing ? <svg {...ico} fill="currentColor" stroke="none"><path d="M7 5h3.5v14H7zM13.5 5H17v14h-3.5z" /></svg> : <svg {...ico} fill="currentColor" stroke="none"><path d="M8 5.5v13l11-6.5z" /></svg>}</button>
              <button type="button" className="xm-dock-btn" title="下一首" aria-label="下一首" onClick={() => doStep(1)}><svg {...ico} fill="currentColor" stroke="none"><path d="M16 5h2v14h-2zM5 5l9 7-9 7z" /></svg></button>
            </div>
            <div className="xm-dock-prog">
              <div className={'xm-dock-bar' + (dragRef.current ? ' is-dragging' : '')} ref={barRef}
                onPointerDown={onBarDown} onPointerMove={onBarMove} onPointerUp={onBarUp} onPointerCancel={onBarUp}
                role="slider" aria-label="播放进度" aria-valuemin={0} aria-valuemax={Math.round(d)} aria-valuenow={Math.round(t)} aria-valuetext={`${fmt(t)} / ${fmt(d)}`}>
                <span className="xm-dock-track"><i style={{ width: pct + '%' }} /></span>
              </div>
              <span className="xm-dock-time">{fmt(t)} / {fmt(d)}</span>
            </div>
            <span className="xm-dock-vol">
              <button type="button" className="xm-dock-btn" title="静音 / 取消静音" aria-label={volume > 0 ? '静音' : '取消静音'} onClick={() => doVolume(volume > 0 ? 0 : 0.7)}>
                {volume > 0 ? <svg {...ico}><path d="M11 5 6 9H3v6h3l5 4z" /><path d="M15.5 8.5a5 5 0 0 1 0 7" /></svg> : <svg {...ico}><path d="M11 5 6 9H3v6h3l5 4z" /><path d="m16 9 5 5m0-5-5 5" /></svg>}
              </button>
              <input className="xm-dock-range" type="range" min="0" max="1" step="0.02" value={volume} aria-label="音量" onChange={(e) => doVolume(Number(e.target.value))} />
            </span>
            <span className="xm-dock-acts">
              <button type="button" className="xm-dock-btn" title="停止" aria-label="停止" onClick={doStop}><svg {...ico} fill="currentColor" stroke="none"><rect x="6" y="6" width="12" height="12" rx="2" /></svg></button>
              <button type="button" className="xm-dock-btn" title="歌单" aria-label="歌单列表" onClick={openList}><svg {...ico}><path d="M8 6h12M8 12h12M8 18h12" /><circle cx="4" cy="6" r="1" fill="currentColor" stroke="none" /><circle cx="4" cy="12" r="1" fill="currentColor" stroke="none" /><circle cx="4" cy="18" r="1" fill="currentColor" stroke="none" /></svg></button>
              <button type="button" className={'xm-dock-btn xm-dock-lyr' + (lyricsOpen ? ' is-open' : '')} title={tip} aria-label={tip} aria-expanded={lyricsOpen} onClick={toggleLyrics}><svg {...ico} strokeWidth={2}><path d="m6 14 6-6 6 6" /></svg></button>
              <button type="button" className="xm-dock-btn" title="停止并收起这条" aria-label="停止并收起这条" onClick={closeMini}><svg {...ico} strokeWidth={2}><path d="M6 6l12 12M18 6 6 18" /></svg></button>
            </span>
          </nav>
        </>
      ) : (
        <div className="xm-mf-empty">
          <div className="xm-mf-empty-t">{snap ? '还没有在播放的歌' : '正在连接主窗口…'}</div>
          <div className="xm-mf-empty-s">{snap ? '回到主窗口点一首歌开始放；放歌时关窗口，迷你播放器就会自动出现在桌面。' : '如果一直停在这里：在主窗口旁边重新点一首歌就行。'}</div>
        </div>
      )}
    </div>
  );
}
