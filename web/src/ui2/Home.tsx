/**
 * 极简首页（2026-12-18 效果图）：小满插画背景 + 一句问候 + 两个大按钮 + 最近学会 + Dock。
 * 完整歌库仍是 Library（点「全部 N 首」进）。
 */
import React, { useEffect, useState, useSyncExternalStore } from 'react';
import { api, type SongSummary } from '../core/api';
import { getEngine } from '../core/engine';

function greeting(): string {
  const h = new Date().getHours();
  if (h < 5) return '夜深了';
  if (h < 11) return '早上好呀';
  if (h < 14) return '中午好呀';
  if (h < 18) return '下午好呀';
  if (h < 23) return '晚上好呀';
  return '夜深了';
}

export function Home({ pref, onTheme, onGo, onEdit }: { pref: 'auto' | 'day' | 'night'; onTheme: () => void; onGo: (nav: 'learn' | 'library' | 'now' | 'settings') => void; onEdit?: (id: string) => void }) {
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  const [songs, setSongs] = useState<SongSummary[] | null>(null);
  const [err, setErr] = useState(false);
  // 2026-12-19 新用户引导：环境还没准备好时，首页也给一个显眼入口，别让人摸不着头脑
  const [setupReady, setSetupReady] = useState<boolean | null>(null);
  const [menu, setMenu] = useState<{ s?: SongSummary; x: number; y: number } | null>(null);

  // 点别处关菜单（和歌库右键菜单一致）
  useEffect(() => {
    if (!menu) return;
    const close = (e: MouseEvent) => {
      const t = e.target as Element | null;
      if (t && t.closest?.('.xm-ctxmenu')) return;
      setMenu(null);
    };
    window.addEventListener('mousedown', close, true);
    return () => window.removeEventListener('mousedown', close, true);
  }, [menu]);

  useEffect(() => {
    let alive = true;
    api.library()
      .then((list) => { if (alive) setSongs(list); })
      .catch(() => { if (alive) { setSongs([]); setErr(true); } });
    return () => { alive = false; };
  }, []);

  useEffect(() => {
    let alive = true;
    fetch('/api/dsh-xiaoman-cover/studio')
      .then((r) => r.json())
      .then((r) => { if (alive && r && typeof r.ready === 'boolean') setSetupReady(!!r.ready); })
      .catch(() => {});
    return () => { alive = false; };
  }, []);

  const recent = (songs ?? []).slice().sort((a, b) => (b.learnedAt || 0) - (a.learnedAt || 0)).slice(0, 5);
  const first = recent[0] || null;
  const cur = s.current;
  const continueLabel = cur ? `继续听 · ${cur.title}` : first ? `听一首 · ${first.title}` : '去学第一首';

  const onContinue = () => {
    if (cur) { if (!s.playing) void engine.toggle(); onGo('now'); return; }
    if (first) { void engine.playSong(first.id); onGo('now'); return; }
    onGo('learn');
  };
  const onPlay = (id: string) => { void engine.playSong(id); onGo('now'); };
  const onOpenNow = () => {
    if (!cur && first) void engine.playSong(first.id);
    onGo('now');
  };
  // 首页整页接管右键：封面上弹歌曲菜单，空白处弹首页菜单，别让 WebView2 自带菜单漏出来
  const onHomeCtx = (e: React.MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.stopPropagation();
    const el = (e.target as Element | null)?.closest?.('.xm-home-cov') as HTMLElement | null;
    const id = el?.dataset.songId;
    const s = id ? recent.find((r) => r.id === id) : undefined;
    setMenu({ s, x: e.clientX, y: e.clientY });
  };

  const ico = {
    width: 18, height: 18, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 1.8,
    strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const, 'aria-hidden': true,
  };

  return (
    <div className="xm-home" data-xm-menu="home" onContextMenu={onHomeCtx}>
      <header className="xm-home-top">
        <div className="xm-home-brand"><i aria-hidden>♪</i><span>小满的歌</span></div>
        <div className="xm-home-top-acts">
          {cur || first ? (
            <button className="xm-home-round" onClick={onOpenNow} title="打开播放页" aria-label="打开播放页">
              <svg {...ico}><path d="M4 18V6l10-2v12" /><circle cx="7" cy="18" r="2" /><path d="M14 8l6 2v8" /><circle cx="17" cy="18" r="2" /></svg>
            </button>
          ) : null}
          <button className="xm-home-round" onClick={onTheme} title={`主题：${pref === 'auto' ? '跟随系统' : pref === 'day' ? '白天' : '雨夜'}（点一下切一档）`} aria-label="切换主题">
            <svg {...ico}><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z" /></svg>
          </button>
        </div>
      </header>

      <main className="xm-home-hero">
        <div className="xm-home-hello">{greeting()}</div>
        <h1>今天想听什么？</h1>
        {setupReady === false ? (
          <button type="button" className="xm-home-setup" onClick={() => onGo('settings')}>
            <svg {...ico} strokeWidth={2}><path d="M12 3v12M7 11l5 5 5-5M4 20h16" /></svg>
            学歌环境还没准备好 · 去一键准备 →
          </button>
        ) : null}
        <div className="xm-home-actions">
          <button className="xm-home-btn xm-home-btn-primary" onClick={onContinue}>
            <svg {...ico} fill="currentColor" stroke="none"><path d="M8 5.5v13l11-6.5z" /></svg>{continueLabel}
          </button>
          <button className="xm-home-btn xm-home-btn-glass" onClick={() => onGo('learn')}>
            <svg {...ico} strokeWidth={2}><path d="M12 5v14M5 12h14" /></svg>学首新歌
          </button>
        </div>
        <p className="xm-home-note">
          {songs === null ? '正在看看我会唱什么…'
            : songs.length ? <>已经会唱 <b>{songs.length}</b> 首 · 随时可以学新的</>
              : err ? '歌库暂时没读出来，点「学首新歌」可以直接去学'
                : '还不会唱呢 · 点「学首新歌」教我第一首'}
        </p>
      </main>

      {recent.length ? (
        <section className="xm-home-shelf" aria-label="最近学会">
          <div className="xm-home-shelf-h">
            <b>最近学会</b>
            <button onClick={() => onGo('library')}>全部 {songs?.length ?? 0} 首 →</button>
          </div>
          <div className="xm-home-covers">
            {recent.map((sg) => (
              <button key={sg.id} className="xm-home-cov" data-song-id={sg.id} onClick={() => onPlay(sg.id)} title={`播放 ${sg.title}（右键可修音）`}>
                <i style={{ backgroundImage: `url(${api.coverUrl(sg.id)})` }} />
                <span>{sg.title}</span>
              </button>
            ))}
          </div>
        </section>
      ) : null}
      {menu ? (
        <div className="xm-ctxmenu" data-xm-menu="ctx" role="menu"
          style={{ left: Math.min(menu.x, window.innerWidth - 200), top: Math.min(menu.y, window.innerHeight - 170) }}>
          {menu.s ? (
            <>
              {onEdit && menu.s.kind !== 'original' ? (
                <button role="menuitem" onClick={() => { const s = menu.s!; setMenu(null); onEdit(s.id); }}><span className="xm-ctx-ico">♫</span>修音</button>
              ) : null}
              <button role="menuitem" onClick={() => { const s = menu.s!; setMenu(null); onPlay(s.id); }}><span className="xm-ctx-ico">▶</span>播放这首</button>
              <div className="xm-ctx-sep" />
              <button role="menuitem" onClick={() => { setMenu(null); onGo('library'); }}><span className="xm-ctx-ico">☰</span>去歌库</button>
            </>
          ) : (
            <>
              {cur || first ? <button role="menuitem" onClick={() => { setMenu(null); onOpenNow(); }}><span className="xm-ctx-ico">▶</span>打开播放页</button> : null}
              <button role="menuitem" onClick={() => { setMenu(null); onGo('library'); }}><span className="xm-ctx-ico">☰</span>全部歌曲</button>
              <button role="menuitem" onClick={() => { setMenu(null); onGo('learn'); }}><span className="xm-ctx-ico">＋</span>学首新歌</button>
              <div className="xm-ctx-sep" />
              <button role="menuitem" onClick={() => { setMenu(null); onTheme(); }}><span className="xm-ctx-ico">◐</span>切换主题</button>
            </>
          )}
        </div>
      ) : null}
    </div>
  );
}
