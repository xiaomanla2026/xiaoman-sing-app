/**
 * 极简首页（2026-12-18 效果图）：小满插画背景 + 一句问候 + 两个大按钮 + 最近学会 + Dock。
 * 完整歌库仍是 Library（点「全部 N 首」进）。
 */
import React, { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { api, type SongSummary } from '../core/api';
import { getEngine } from '../core/engine';
import { MiniWorkflow } from './MiniWorkflow';
import { HomeIsland } from './HomeIsland';

function greeting(): string {
  const h = new Date().getHours();
  if (h < 5) return '夜深了';
  if (h < 11) return '早上好呀';
  if (h < 14) return '中午好呀';
  if (h < 18) return '下午好呀';
  if (h < 23) return '晚上好呀';
  return '夜深了';
}

export function Home({ pref, onTheme, onGo, onEdit, onWizard, onDemo, showFirstHint }: { pref: 'auto' | 'day' | 'night'; onTheme: () => void; onGo: (nav: 'learn' | 'library' | 'now' | 'settings' | 'train') => void; onEdit?: (id: string) => void; onWizard: () => void; onDemo: () => void; showFirstHint?: boolean }) {
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  const [songs, setSongs] = useState<SongSummary[] | null>(null);
  // 2026-12-22：翻唱（整首重唱）进行中 → 首页显示只读工作流（和「学歌进度」里同一套 MiniWorkflow）；完成/失败自动消失
  const resingJob = (s.jobs ?? []).find((j) => j.kind === 'resing' && j.state === 'running');
  // 2026-12-24：学歌（含 QQ 群/私聊点歌递交的任务）进行中/排队中 → 主页文字下方给出来源提示 + 只读工作流；完成/失败自动消失
  const liveJob = (s.jobs ?? []).find((j) => j.kind !== 'resing' && (j.state === 'running' || j.state === 'queued'));
  const liveOrigin = liveJob?.origin;
  const liveTitle = liveJob ? (liveJob.title || liveJob.songId || '') : '';
  const liveFrom = liveOrigin?.via === 'qq'
    ? (liveOrigin.groupId
      ? `QQ 群${liveOrigin.groupName ? `「${liveOrigin.groupName}」` : ` ${liveOrigin.groupId}`} 递交的任务`
      : 'QQ 私聊递交的任务')
    : '正在学';
  const liveStep = liveJob?.state === 'running' && liveJob.label ? ` · ${liveJob.label}…` : '';
  const [err, setErr] = useState(false);
  const [tries, setTries] = useState(0); // 2026-12-23 Batch 49：歌库/设置读取失败后的重试计数
  // 2026-12-19 新用户引导：环境还没准备好时，首页也给一个显眼入口，别让人摸不着头脑
  const [setupReady, setSetupReady] = useState<boolean | null>(null);
  const [menu, setMenu] = useState<{ s?: SongSummary; x: number; y: number } | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);

  // 点别处关菜单（和歌库右键菜单一致）；2026-12-23：补 Esc 关闭、方向键移动、打开时焦点移入第一项
  useEffect(() => {
    if (!menu) return;
    const close = (e: MouseEvent) => {
      const t = e.target as Element | null;
      if (t && t.closest?.('.xm-ctxmenu')) return;
      setMenu(null);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); setMenu(null); return; }
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        const items = Array.from(menuRef.current?.querySelectorAll<HTMLElement>('button:not([disabled])') ?? []);
        if (!items.length) return;
        e.preventDefault();
        const i = items.indexOf(document.activeElement as HTMLElement);
        items[(i + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length].focus();
      }
    };
    window.addEventListener('mousedown', close, true);
    window.addEventListener('keydown', onKey);
    const timer = window.setTimeout(() => menuRef.current?.querySelector<HTMLElement>('button:not([disabled])')?.focus(), 0);
    return () => { window.removeEventListener('mousedown', close, true); window.removeEventListener('keydown', onKey); window.clearTimeout(timer); };
  }, [menu]);

  useEffect(() => {
    let alive = true;
    api.library()
      .then((list) => { if (alive) { setSongs(list); setErr(false); } })
      .catch(() => { if (alive) setErr(true); });
    fetch('/api/dsh-xiaoman-cover/studio')
      .then((r) => r.json())
      .then((r) => { if (alive && r && typeof r.ready === 'boolean') setSetupReady(!!r.ready); })
      .catch(() => {});
    return () => { alive = false; };
  }, [tries]);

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
        <HomeIsland liveJob={liveJob} onTrain={() => onGo('train')} />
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
        <p className="xm-home-tagline">本地运行 · 不传云端 · 点封面就直接听你的版本；想唱新的，做一首就行。</p>
        <div className="xm-home-actions">
          <button className="xm-home-btn xm-home-btn-primary" onClick={() => { if (setupReady === false) onGo('settings'); else onWizard(); }}>
            <svg {...ico} fill="currentColor" stroke="none"><path d="M8 5.5v13l11-6.5z" /></svg>做一首翻唱 →
          </button>
          <button className="xm-home-btn xm-home-btn-glass" onClick={onDemo}>
            <svg {...ico} strokeWidth={2}><path d="M4 18V6l10-2v12" /><circle cx="7" cy="18" r="2" /><path d="M14 8l6 2v8" /><circle cx="17" cy="18" r="2" /></svg>先听听效果
          </button>
        </div>
        {setupReady === false ? (
          <button type="button" className="xm-home-setup" onClick={() => onGo('settings')}>
            <svg {...ico} strokeWidth={2}><path d="M12 3v12M7 11l5 5 5-5M4 20h16" /></svg>
            学歌环境还没准备好 · 去一键准备 →
          </button>
        ) : null}
        <p className="xm-home-note" role={err ? 'alert' : undefined}>
          {err ? <>歌库暂时没读出来 <button type="button" className="xm-btn xm-btn-sm" onClick={() => { setErr(false); setTries((t) => t + 1); }}>重试</button></>
            : songs === null ? '正在看看我会唱什么…'
              : songs.length ? <>已经会唱 <b>{songs.length}</b> 首 · 点封面直接听；随时可以做新的</>
                : '还不会唱呢 · 从下面选一个开始就行'}
        </p>
        {cur || first ? (
          <button type="button" className="xm-home-continue" onClick={onContinue}>▶ {continueLabel}</button>
        ) : null}
        {resingJob && resingJob.nodes && resingJob.nodes.length ? (
          <div className="xm-home-resing" data-home-resing-flow="1" style={{ margin: '12px auto 0', maxWidth: 720, textAlign: 'left' }}>
            <div style={{ fontSize: 12, color: 'var(--ink-3)', margin: '0 0 2px 4px' }}>正在翻唱《{resingJob.title || resingJob.songId || ''}》…（只读工作流 · 完成自动消失）</div>
            <MiniWorkflow nodes={resingJob.nodes} title={resingJob.title} />
          </div>
        ) : null}
      </main>

      {liveJob ? (
        <section className="xm-home-live" data-home-live-flow="1" aria-label={`正在学《${liveTitle}》的只读工作流`}>
          <div className="xm-home-live-head">
            <i className="xm-home-live-dot" aria-hidden="true" />
            <span className="xm-home-live-from">{liveFrom}</span>
            <span className="xm-home-live-song">{liveOrigin?.via === 'qq' ? `· 要翻唱《${liveTitle}》` : `《${liveTitle}》`}</span>
            {liveJob.state === 'queued' ? <span className="xm-home-live-state">· 排队中</span> : liveStep ? <span className="xm-home-live-state">{liveStep}</span> : null}
            <span className="xm-home-live-sub">只读工作流 · {liveJob.state === 'queued' ? '开始后自动更新' : '完成后自动消失'}</span>
          </div>
          {liveJob.nodes && liveJob.nodes.length ? <MiniWorkflow nodes={liveJob.nodes} title={liveJob.title} /> : null}
        </section>
      ) : null}

      {songs !== null && !err && !songs.length && !liveJob && !resingJob ? (
        <section className="xm-ux-empty" aria-label="开始使用">
          <h3>歌库里还没有歌</h3>
          <p>从下面选一个开始，不用先看教程：</p>
          <div className="xm-ux-empty-acts">
            <button type="button" className="xm-ux-empty-act" onClick={onDemo}><i>1</i><span><b>🎧 试听示例成品</b><em>先听听用这种声音唱出来是什么样</em></span></button>
            <button type="button" className="xm-ux-empty-act" onClick={onWizard}><i>2</i><span><b>🎵 选一首歌开始翻唱</b><em>搜歌、贴链接或导入本地音频</em></span></button>
            <button type="button" className="xm-ux-empty-act" onClick={() => onGo('train')}><i>3</i><span><b>🎙 训练我的声音</b><em>用自己唱过的歌/录音，训出更像自己的声音</em></span></button>
          </div>
        </section>
      ) : recent.length ? (
        <section className="xm-home-shelf" aria-label="最近学会">
          <div className="xm-home-shelf-h">
            <b>最近学会</b>
            <button onClick={() => onGo('library')}>全部 {songs?.length ?? 0} 首 →</button>
          </div>
          <div className="xm-home-covers">
            {recent.map((sg) => (
              <button key={sg.id} className="xm-home-cov" data-song-id={sg.id} onClick={() => onPlay(sg.id)} title={`播放 ${sg.title}（右键或 Shift+F10 可修音）`} aria-haspopup="menu"
                onKeyDown={(e) => { if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) { e.preventDefault(); const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); setMenu({ s: sg, x: r.left + 8, y: r.bottom - 20 }); } }}>
                <i style={{ backgroundImage: `url(${api.coverUrl(sg.id)})` }} />
                <span>{sg.title}</span>
              </button>
            ))}
          </div>
        </section>
      ) : null}
      {showFirstHint ? <div className="xm-home-foot">
        <button type="button" className="xm-home-foot-link" onClick={() => onGo('train')}>🎙 训练我的声音</button>
        <span>· 其他功能在左上角「小满的歌」快捷条和底部 Dock</span>
      </div> : null}
      {menu ? (
        <div className="xm-ctxmenu" data-xm-menu="ctx" role="menu" ref={menuRef} aria-label="首页操作菜单"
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
