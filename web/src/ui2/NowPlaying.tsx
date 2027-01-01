/**
 * 播放页（ui2）：场景图 + 歌词 + 控制条。
 * 进度从 engine.time 读（每 250ms 取一次，不订阅高频事件）。
 */
import React, { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { IcoVolume } from './icons';
import { getEngine } from '../core/engine';
import { api } from '../core/api';
import { fmtTime, type Theme, type ThemePref } from './theme';
import { WorkCard } from './WorkCard';

function currentIndex(lines: { start: number }[] | undefined, t: number): number {
  if (!lines?.length) return -1;
  let lo = 0;
  let hi = lines.length - 1;
  let hit = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid].start <= t) { hit = mid; lo = mid + 1; } else { hi = mid - 1; }
  }
  return hit;
}

export function NowPlaying({ onBack, theme, onEdit }: { onBack: () => void; theme: Theme; pref: ThemePref; onTheme: () => void; onEdit: (id: string) => void }) {
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  const cur = s.current;
  const [t, setT] = useState(engine.time);
  const [bg, setBg] = useState<string | null>(null);
  const [drag, setDrag] = useState<number | null>(null);
  const [cardOpen, setCardOpen] = useState(false);

  // 2026-12-23 Batch 48：只在播放时 250ms 刷新进度；暂停/停止时停表（之前无条件 4Hz 重渲染）。
  useEffect(() => {
    setT(engine.time);
    if (!s.playing) return;
    const id = window.setInterval(() => setT(engine.time), 250);
    return () => window.clearInterval(id);
  }, [engine, s.playing, s.current?.id]);

  useEffect(() => {
    setBg(api.assetUrl(theme === 'night' ? 'bg-night.webp' : 'bg-day.webp') + '&v=20261203d');
  }, [theme]);

  const lines = cur?.lyrics ?? [];
  // 打开的歌没有歌词：先直接拉一次详情（学歌时可能已经补好了，播放器拿到的 summary 没带歌词），
  // 真没有才让后台补一次（每首歌只触发一次），25 秒后把元数据拉回来
  const filledRef = useRef<string | null>(null);
  useEffect(() => {
    if (!cur || lines.length) return;
    if (filledRef.current === cur.id) return;
    filledRef.current = cur.id;
    const songId = cur.id;
    let cancelled = false;
    let timer = 0;
    const poll = async (started: number) => {
      if (cancelled) return;
      try { await engine.refreshSong(songId); } catch { /* retry below */ }
      if (cancelled) return;
      if (engine.getState().current?.lyrics?.length) return;
      if (Date.now() - started < 6 * 60_000) timer = window.setTimeout(() => void poll(started), 5000);
    };
    void (async () => {
      try { await engine.refreshSong(songId); } catch { /* ignore */ }
      if (cancelled || engine.getState().current?.lyrics?.length) return;
      try {
        const r = await api.lyricsFill(songId);
        if (cancelled || !r.filling) return;
        timer = window.setTimeout(() => void poll(Date.now()), 5000);
      } catch { /* leave no-lyrics message; user can revisit */ }
    })();
    return () => { cancelled = true; window.clearTimeout(timer); };
  }, [cur?.id, lines.length]);
  const idx = useMemo(() => currentIndex(lines, t), [lines, t]);
  const shown = useMemo(() => {
    if (idx < 0) return lines.slice(0, 3);
    return lines.slice(Math.max(0, idx - 3), idx + 4);
  }, [lines, idx]);

  const dur = s.duration || 0;
  const p = drag ?? (dur > 0 ? Math.min(1, t / dur) : 0);

  const seekAt = (e: React.PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - r.left) / Math.max(1, r.width)));
    setDrag(ratio);
    return ratio;
  };

  return (
    <div className="xm-now">
      <div className="xm-scene" style={bg ? { backgroundImage: `url(${bg})` } : undefined} />
      <div className="xm-now-top">
        <button className="xm-btn xm-btn-sm" onClick={onBack}>← 首页</button>
        {cur ? <button className="xm-btn xm-btn-sm" onClick={() => setCardOpen(true)} title="作品卡：试听 / 导出 / 分享">作品卡</button> : null}
        {cur ? <button className="xm-btn xm-btn-sm" onClick={() => onEdit(cur.id)} title="修音">修音</button> : null}
        <div className="xm-now-song">
          <b>{cur?.title ?? '还没在放歌'}</b>
          <span>{cur ? (cur.artist || '本地') : '点一首歌开始'}</span>
        </div>
      </div>
      {/* 2026-12-23 Batch 52：主唱分轨异常/叠唱太多提示（读 song.json 的 multiSingerWarning，持久显示） */}
      {cur?.multiSingerWarning?.detected ? (
        <div className="xm-multi-warn xm-warn is-tip" role="status" aria-live="polite">
          {cur.multiSingerWarning.message || '检测到这首歌的主唱分轨可能异常（拆主唱没分干净），换声后可能发糊。建议换一首歌曲；或去「模型」页下载其他的拆主唱模型自己试。'}
        </div>
      ) : null}

      <div className="xm-lyrics">
        <div className="xm-lyrics-in">
          {shown.length === 0 ? (
            <div className="xm-line" style={{ opacity: cur ? 0.5 : 0.8 }}>{s.loading && cur ? '正在加载…' : cur ? '这首没有歌词' : '从歌库选一首吧'}</div>
          ) : (
            shown.map((l, i) => {
              const realIdx = idx >= 0 ? Math.max(0, idx - 3) + i : i; // 和上面 slice 的起点一致
              const on = idx >= 0 && realIdx === idx;
              return <div key={`${realIdx}-${l.start}`} className={`xm-line${on ? ' is-current' : ''}`}>{l.text}</div>;
            })
          )}
        </div>
      </div>

      <div className="xm-ctl">
        <button className="xm-ctl-btn" onClick={() => engine.step(-1)} title="上一首" aria-label="上一首">⏮</button>
        <button className="xm-ctl-btn xm-ctl-main" onClick={() => engine.toggle()} title="播放 / 暂停" aria-label={s.playing ? '暂停' : '播放'}>{s.playing ? '⏸' : '▶'}</button>
        <button className="xm-ctl-btn" onClick={() => engine.step(1)} title="下一首" aria-label="下一首">⏭</button>
        <span className="xm-ctl-time">{fmtTime(t)}</span>
        <div
          className={`xm-bar${drag !== null ? ' is-dragging' : ''}`}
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
              const base = typeof engine.time === 'number' ? engine.time : t;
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
        <span className="xm-ctl-time">{fmtTime(dur)}</span>
        <span className="xm-ctl-vol">
          <button className="xm-ctl-btn" onClick={() => engine.setVolume(s.volume > 0 ? 0 : 0.7)} title="静音 / 取消静音" aria-label={s.volume > 0 ? "静音" : "取消静音"}><IcoVolume on={s.volume > 0} /></button>
          <input className="xm-vol" type="range" min="0" max="1" step="0.02" value={s.volume} onChange={(e) => engine.setVolume(Number(e.target.value))} aria-label="音量" />
        </span>
        <button className="xm-ctl-btn" onClick={() => engine.stop()} title="停止" aria-label="停止">■</button>
      </div>
      {cardOpen && cur ? <WorkCard id={cur.id} onClose={() => setCardOpen(false)} onEdit={(id) => { setCardOpen(false); onEdit(id); }} /> : null}
    </div>
  );
}
