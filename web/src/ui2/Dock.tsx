/**
 * 底部悬浮 Dock（2026-12-18 效果图落地）：迷你播放 + 歌库 / 学歌 / 更多 三个入口。
 * · 没选歌：只显示三个入口的小胶囊。
 * · 有歌：完整玻璃播放条；点 × 只是把左半边收回到左边（不停止、不跳页），三个入口滑到中间；
 *   收起后点小胶囊左端的 ‹ 再展开。每次开始播放（换歌、停止/收起后再点歌、从暂停变成播放）都会自动
 *   按 2 秒慢慢展开；播放中途手动点 × 才保持收起，直到按 ‹ 或下一首开始播放。
 */
import React, { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import { getEngine } from '../core/engine';
import { api } from '../core/api';
import { fmtTime } from './theme';

export type DockTab = 'home' | 'learn' | 'more';

export function Dock({ nav, onNav, onOpen, pulseLearn }: { nav: string; onNav: (tab: DockTab) => void; onOpen: () => void; pulseLearn?: boolean }) {
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  const [t, setT] = useState(engine.time);
  const [drag, setDrag] = useState<number | null>(null);
  const [collapsed, setCollapsed] = useState(false);

  // 2026-12-23 Batch 48：只在播放时 500ms 刷新进度；暂停/停止时停表。
  useEffect(() => {
    setT(engine.time);
    if (!s.playing) return;
    const id = window.setInterval(() => setT(engine.time), 500);
    return () => window.clearInterval(id);
  }, [engine, s.playing, s.current?.id]);

  const cur = s.current;
  // 每次「开始播放」都自动展开（换歌、停止/收起后再点歌、暂停→播放）；播放中手动点 × 后保持收起
  const prevId = useRef<string | undefined>(undefined);
  const prevPlaying = useRef(false);
  useEffect(() => {
    const id = cur?.id;
    const started = !!s.playing && !prevPlaying.current;
    if (!id) setCollapsed(false);
    else if (started || prevId.current !== id) setCollapsed(false);
    prevId.current = id;
    prevPlaying.current = !!s.playing;
  }, [cur?.id, s.playing]);

  const dur = s.duration || 0;
  const p = drag ?? (dur > 0 ? Math.min(1, t / dur) : 0);

  const seekAt = (e: React.PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - r.left) / Math.max(1, r.width)));
    setDrag(ratio);
    return ratio;
  };

  const ico = {
    width: 18, height: 18, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 1.8,
    strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const, 'aria-hidden': true,
  };
  const on = (k: DockTab) =>
    k === 'home' ? (nav === 'home' || nav === 'library' || nav === 'now') :
    k === 'learn' ? nav === 'learn' :
    ['more', 'models', 'train', 'settings', 'about'].includes(nav);

  const mini = !cur || collapsed;

  // 宽度/高度过渡用 rAF 自己逐帧算：这个环境里系统开了「减少动画」，CSS transition 会被压成 0，
  // 所以不用 CSS transition，而是每帧改内联宽高——整个条真的是一点点长出来/一点点收回去。
  const dockRef = useRef<HTMLElement>(null);
  const leftRef = useRef<HTMLDivElement>(null);
  const raf = useRef(0);
  const firstAnim = useRef(true);
  useLayoutEffect(() => {
    const d = dockRef.current;
    if (!d) return;
    const l = leftRef.current;
    const isMini = !cur || collapsed;
    const fullW = Math.min(960, Math.max(320, window.innerWidth - 36));
    const targetD = isMini ? (cur ? 206 : 192) : fullW;
    const targetL = isMini ? 0 : Math.max(0, fullW - 224);
    const targetH = isMini ? 54 : 72;
    cancelAnimationFrame(raf.current);
    if (!cur || firstAnim.current) {
      firstAnim.current = false;
      d.style.width = targetD + 'px';
      d.style.height = targetH + 'px';
      if (l) { l.style.width = targetL + 'px'; l.style.opacity = isMini ? '0' : '1'; l.style.transform = `translateX(${isMini ? -40 : 0}px)`; l.style.pointerEvents = isMini ? 'none' : 'auto'; }
      return;
    }
    const curW = parseFloat(d.style.width) || d.getBoundingClientRect().width;
    const curH = parseFloat(d.style.height) || d.getBoundingClientRect().height;
    const curL = l ? (parseFloat(l.style.width) || 0) : 0;
    const curOp = l ? (parseFloat(l.style.opacity) || (l.style.opacity === '' ? 1 : 0)) : 0;
    const m = l ? l.style.transform.match(/-?\d+(\.\d+)?/) : null;
    const curTx = m ? parseFloat(m[0]) : 0;
    const toOp = isMini ? 0 : 1;
    const toTx = isMini ? -40 : 0;
    const dur = isMini ? 420 : 2000;
    const t0 = performance.now();
    const ease = (x: number) => x < .5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
    const step = (now: number) => {
      const k = Math.min(1, (now - t0) / dur);
      const e = ease(k);
      d.style.width = (curW + (targetD - curW) * e) + 'px';
      d.style.height = (curH + (targetH - curH) * e) + 'px';
      if (l) {
        l.style.width = (curL + (targetL - curL) * e) + 'px';
        l.style.opacity = String(curOp + (toOp - curOp) * e);
        l.style.transform = `translateX(${(curTx + (toTx - curTx) * e).toFixed(2)}px)`;
        l.style.pointerEvents = e > .5 ? (isMini ? 'none' : 'auto') : (curOp > .5 ? 'auto' : 'none');
      }
      if (k < 1) raf.current = requestAnimationFrame(step);
    };
    raf.current = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf.current);
  }, [mini]);

  return (
    <nav ref={dockRef} className={'xm-dock' + (mini ? ' xm-dock-mini' : '') + (cur && collapsed ? ' xm-dock-mini-x' : '')} aria-label="主导航">
      {cur ? (
        <div ref={leftRef} className="xm-dock-left" aria-hidden={collapsed}>
          <button className="xm-dock-now" onClick={onOpen} title="打开播放页" aria-label="打开播放页" tabIndex={collapsed ? -1 : 0}>
            <span className="xm-dock-cover" style={{ backgroundImage: `url(${api.coverUrl(cur.id)})` }} />
            <span className="xm-dock-text">
              <b>{cur.title}</b>
              <span>{cur.artist || '本地'}</span>
            </span>
          </button>

          <div className="xm-dock-ctl">
            <button className="xm-dock-btn" onClick={() => engine.step(-1)} title="上一首" aria-label="上一首" tabIndex={collapsed ? -1 : 0}>
              <svg {...ico} fill="currentColor" stroke="none"><path d="M6 5h2v14H6zM19 5v14l-9-7z" /></svg>
            </button>
            <button className="xm-dock-play" onClick={() => engine.toggle()} title={s.playing ? '暂停' : '播放'} aria-label={s.playing ? '暂停' : '播放'} tabIndex={collapsed ? -1 : 0}>
              {s.playing
                ? <svg {...ico} fill="currentColor" stroke="none"><path d="M7 5h3.5v14H7zM13.5 5H17v14h-3.5z" /></svg>
                : <svg {...ico} fill="currentColor" stroke="none"><path d="M8 5.5v13l11-6.5z" /></svg>}
            </button>
            <button className="xm-dock-btn" onClick={() => engine.step(1)} title="下一首" aria-label="下一首" tabIndex={collapsed ? -1 : 0}>
              <svg {...ico} fill="currentColor" stroke="none"><path d="M16 5h2v14h-2zM5 5l9 7-9 7z" /></svg>
            </button>
          </div>

          <div className="xm-dock-prog">
            <div
              className="xm-dock-bar"
              role="slider"
              tabIndex={collapsed ? -1 : 0}
              aria-label="播放进度"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.round(p * 100)}
              aria-valuetext={`${fmtTime(t)} / ${fmtTime(dur)}`}
              onKeyDown={(e) => {
                const total = dur || 0;
                if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'Home' || e.key === 'End') {
                  e.preventDefault(); e.stopPropagation();
                  const next = e.key === 'Home' ? 0 : e.key === 'End' ? total : Math.max(0, Math.min(total, t + (e.key === 'ArrowRight' ? 5 : -5)));
                  engine.seek(next);
                }
              }}
              onPointerDown={(e) => { e.currentTarget.setPointerCapture?.(e.pointerId); seekAt(e); }}
              onPointerMove={(e) => { if (drag !== null) seekAt(e); }}
              onPointerUp={(e) => {
                if (drag !== null) { engine.seek(drag * (dur || 0)); setDrag(null); }
                e.currentTarget.releasePointerCapture?.(e.pointerId);
              }}
            >
              <span className="xm-dock-track"><i style={{ width: `${p * 100}%` }} /></span>
            </div>
            <span className="xm-dock-time">{fmtTime(t)} / {fmtTime(dur)}</span>
          </div>

          <span className="xm-dock-vol">
            <button className="xm-dock-btn" onClick={() => engine.setVolume(s.volume > 0 ? 0 : 0.7)} title="静音 / 取消静音" aria-label={s.volume > 0 ? '静音' : '取消静音'} tabIndex={collapsed ? -1 : 0}>
              {s.volume > 0
                ? <svg {...ico}><path d="M11 5 6 9H3v6h3l5 4z" /><path d="M15.5 8.5a5 5 0 0 1 0 7" /></svg>
                : <svg {...ico}><path d="M11 5 6 9H3v6h3l5 4z" /><path d="m16 9 5 5m0-5-5 5" /></svg>}
            </button>
            <input className="xm-dock-range" type="range" min="0" max="1" step="0.02" value={s.volume} onChange={(e) => engine.setVolume(Number(e.target.value))} aria-label="音量" tabIndex={collapsed ? -1 : 0} />
          </span>

          <span className="xm-dock-acts">
            <button className="xm-dock-btn" onClick={() => engine.stop()} title="停止" aria-label="停止" tabIndex={collapsed ? -1 : 0}>
              <svg {...ico} fill="currentColor" stroke="none"><rect x="6" y="6" width="12" height="12" rx="2" /></svg>
            </button>
            <button className="xm-dock-btn" onClick={() => setCollapsed(true)} title="收起播放条" aria-label="收起播放条" tabIndex={collapsed ? -1 : 0}>
              <svg {...ico} strokeWidth={2}><path d="M6 6l12 12M18 6 6 18" /></svg>
            </button>
          </span>

          <span className="xm-dock-sep" aria-hidden />
        </div>
      ) : null}

      <div className="xm-dock-nav">
        {cur && collapsed ? (
          <button className="xm-dock-expand" onClick={() => setCollapsed(false)} title="展开播放条" aria-label="展开播放条">
            <svg {...ico} strokeWidth={2}><path d="m15 6-6 6 6 6" /></svg>
          </button>
        ) : null}
        <button className={'xm-dock-item' + (on('home') ? ' is-on' : '')} onClick={() => onNav('home')} aria-current={on('home') ? 'page' : undefined}>
          <svg {...ico}><path d="M9 18V5l12-2v13" /><circle cx="6" cy="18" r="3" /><circle cx="18" cy="16" r="3" /></svg><span>歌库</span>
        </button>
        <button className={'xm-dock-item' + (on('learn') ? ' is-on' : '') + (pulseLearn ? ' is-pulse' : '')} onClick={() => onNav('learn')} aria-current={on('learn') ? 'page' : undefined}>
          <svg {...ico}><rect x="9" y="2" width="6" height="12" rx="3" /><path d="M5 10a7 7 0 0 0 14 0" /><path d="M12 17v5" /></svg><span>学歌</span>
        </button>
        <button className={'xm-dock-item' + (on('more') ? ' is-on' : '')} onClick={() => onNav('more')} aria-current={on('more') ? 'page' : undefined}>
          <svg {...ico} fill="currentColor" stroke="none"><circle cx="5" cy="12" r="1.7" /><circle cx="12" cy="12" r="1.7" /><circle cx="19" cy="12" r="1.7" /></svg><span>更多</span>
        </button>
      </div>
    </nav>
  );
}
