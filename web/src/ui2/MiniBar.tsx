/**
 * 迷你播放条（ui2）：歌库页底部一条，能暂停、切歌、拖进度、点开播放页。
 */
import React, { useEffect, useState, useSyncExternalStore } from 'react';
import { getEngine } from '../core/engine';
import { api } from '../core/api';
import { fmtTime } from './theme';

export function MiniBar({ onOpen }: { onOpen: () => void }) {
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  const [t, setT] = useState(engine.time);
  const [drag, setDrag] = useState<number | null>(null);

  useEffect(() => {
    const id = window.setInterval(() => setT(engine.time), 500);
    return () => window.clearInterval(id);
  }, [engine]);

  if (!s.current) return null;
  const dur = s.duration || 0;
  const p = drag ?? (dur > 0 ? Math.min(1, t / dur) : 0);

  const seekAt = (e: React.PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - r.left) / Math.max(1, r.width)));
    setDrag(ratio);
    return ratio;
  };

  return (
    <div className="xm-mini" onClick={(e) => { if ((e.target as HTMLElement).closest("button, input, .xm-mini-bar, .xm-ctl-vol")) return; onOpen(); }} title="打开播放页">
      <div className="xm-mini-cover" style={{ backgroundImage: `url(${api.coverUrl(s.current.id)})` }} />
      <div className="xm-mini-text">
        <b>{s.current.title}</b>
        <span>{s.current.artist || '本地'} · {fmtTime(t)} / {fmtTime(dur)}</span>
      </div>
      <button className="xm-ctl-btn" onClick={() => engine.step(-1)} title="上一首" aria-label="上一首">⏮</button>
      <button className="xm-ctl-btn" onClick={() => engine.toggle()} title="播放 / 暂停" aria-label={s.playing ? '暂停' : '播放'}>{s.playing ? '⏸' : '▶'}</button>
      <button className="xm-ctl-btn" onClick={() => engine.step(1)} title="下一首" aria-label="下一首">⏭</button>
      <div
          className={`xm-mini-bar${drag !== null ? ' is-dragging' : ''}`}
        role="slider"
        tabIndex={0}
        aria-label="播放进度"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(p * 100)}
        aria-valuetext={`${fmtTime(t)} / ${fmtTime(dur)}`}
          onKeyDown={(e) => {
            const total = dur || 0;
            if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'Home' || e.key === 'End') {
              e.preventDefault(); e.stopPropagation();
              const base = t;
              const next = e.key === 'Home' ? 0 : e.key === 'End' ? total : Math.max(0, Math.min(total, base + (e.key === 'ArrowRight' ? 5 : -5)));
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
          <div className="xm-bar-track"><div className="xm-bar-fill" style={{ width: `${p * 100}%` }} /></div>
      </div>
      <span className="xm-ctl-vol">
        <button className="xm-ctl-btn" onClick={() => engine.setVolume(s.volume > 0 ? 0 : 0.7)} title="静音 / 取消静音" aria-label={s.volume > 0 ? "静音" : "取消静音"}>{s.volume > 0 ? "🔊" : "🔇"}</button>
        <input className="xm-vol" type="range" min="0" max="1" step="0.02" value={s.volume} onChange={(e) => engine.setVolume(Number(e.target.value))} aria-label="音量" />
      </span>
      <button className="xm-ctl-btn" onClick={onOpen} title="打开播放页" aria-label="打开播放页">⤢</button>
      <button className="xm-ctl-btn" onClick={() => engine.stop()} title="停止" aria-label="停止">■</button>
    </div>
  );
}
