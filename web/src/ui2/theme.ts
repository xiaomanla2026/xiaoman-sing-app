/**
 * 新框架主题：auto 按钟点走（19:00 后雨夜，07:00 后白天），也能手动锁白天 / 雨夜。
 */
import { useEffect, useState } from 'react';

export type Theme = 'day' | 'night';
export type ThemePref = 'auto' | Theme;

const KEY = 'dsh-xiaoman-cover.theme.v2';
const LEGACY_KEY = 'dsh-xiaoman-cover.theme';

function readPref(): ThemePref {
  try {
    // 2026-12-03 起默认走自动：旧的手动值不再沿用，顺手清掉。
    localStorage.removeItem(LEGACY_KEY);
    const v = localStorage.getItem(KEY);
    return v === 'day' || v === 'night' ? v : 'auto';
  } catch {
    return 'auto';
  }
}

export function useTheme(): [Theme, ThemePref, () => void] {
  const [pref, setPref] = useState<ThemePref>(readPref);
  const [clock, setClock] = useState<Theme>(hostTheme);
  useEffect(() => {
    // 自动 = 跟 DSH 的主题走（浅色→白天、深色→雨夜），不再按钟点；宿主换主题时跟着变
    const tick = () => setClock(hostTheme());
    tick();
    const id = window.setInterval(tick, 60_000);
    const mo = new MutationObserver(tick);
    try { mo.observe(document.documentElement, { attributes: true, attributeFilter: ['class', 'data-theme', 'data-mode', 'style'] }); } catch { /* 观察不了就只靠轮询 */ }
    const mq = window.matchMedia ? window.matchMedia('(prefers-color-scheme: dark)') : null;
    if (mq) mq.addEventListener?.('change', tick);
    return () => { window.clearInterval(id); mo.disconnect(); if (mq) mq.removeEventListener?.('change', tick); };
  }, []);
  const apply = (next: ThemePref) => {
    setPref(next);
    try { localStorage.setItem(KEY, next); } catch { /* ignore */ }
  };
  /** auto → 切到跟当前显示相反的固定档；白天 → 雨夜；雨夜 → 回到自动。每一下都看得见变化。 */
  const cycle = () => {
    const shown: Theme = pref === 'auto' ? clock : pref;
    if (pref === 'auto') apply(shown === 'night' ? 'day' : 'night');
    else if (pref === 'day') apply('night');
    else apply('auto');
  };
  return [pref === 'auto' ? clock : pref, pref, cycle];
}

/** 看宿主 DSH 的当前主题：先读 html 的 class/data-theme，读不到再看系统偏好。 */
export function hostTheme(): Theme {
  try {
    const el = document.documentElement;
    const sig = ((el.getAttribute('data-theme') || '') + ' ' + (el.getAttribute('data-mode') || '') + ' ' + (el.className || '')).toLowerCase();
    if (/dark|night/.test(sig)) return 'night';
    if (/light|day/.test(sig)) return 'day';
  } catch { /* 读不到继续 */ }
  try {
    // 再看页面底色：深色主题的 body 背景通常很暗（rgb 三通道都低）
    const bg = getComputedStyle(document.body).backgroundColor || '';
    const m = bg.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
    if (m) {
      const lum = 0.299 * Number(m[1]) + 0.587 * Number(m[2]) + 0.114 * Number(m[3]);
      if (lum > 110) return 'day';
      if (lum < 80) return 'night';
    }
  } catch { /* ignore */ }
  try {
    return window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? 'night' : 'day';
  } catch { return 'night'; }
}

/** 旧的高点逻辑保留（手动档的「按时间」已不用）。 */
export const NIGHT_FROM_HOUR = 19;
export const DAY_FROM_HOUR = 7;

export function byClock(now: Date = new Date()): Theme {
  const h = now.getHours() + now.getMinutes() / 60;
  return h >= NIGHT_FROM_HOUR || h < DAY_FROM_HOUR ? 'night' : 'day';
}

export const fmtTime = (v: number): string => {
  if (!Number.isFinite(v) || v < 0) v = 0;
  return `${Math.floor(v / 60)}:${String(Math.floor(v % 60)).padStart(2, '0')}`;
};
