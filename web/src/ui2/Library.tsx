/**
 * 歌库页（ui2）：一张大图 + 全部歌曲网格。
 * 数据来自 api.library()；点歌走 engine.playSong；删除走 api.songDelete。
 */
import { useEffect, useMemo, useState, useSyncExternalStore, useRef } from 'react';
import { IcoTrash, IcoBroom, IcoFolder } from './icons';
import { api, type SongSummary } from '../core/api';
import { getEngine } from '../core/engine';
import type { ThemePref } from './theme';
import { WorkCard } from './WorkCard';

type Sort = 'recent' | 'name';

export function Library({ onHome, onOpenNow, onOpenLearn, onEdit }: { heroImage: string | null; onHome: () => void; onOpenNow: () => void; onOpenLearn: (tab: 'bili' | 'local' | 'jobs') => void; onEdit?: (id: string) => void; pref: ThemePref; onTheme: () => void }) {
  const engine = getEngine();
  const st = useSyncExternalStore(engine.subscribe, engine.getState);
  const [songs, setSongs] = useState<SongSummary[] | null>(null);
  const [sort, setSort] = useState<Sort>('recent');
  const [q, setQ] = useState('');
  const [err, setErr] = useState<string | null>(null);
  // 操作成功的轻提示：几秒后自己消失，不像错误横幅那样一直挂着
  const [okMsg, setOkMsg] = useState('');
  const flash = (text: string) => {
    setOkMsg(text);
    window.setTimeout(() => setOkMsg((m) => (m === text ? '' : m)), 4000);
  };
  const [redoId, setRedoId] = useState<string | null>(null);
  // 正在学/重学的歌：从 job 状态拿，刷新页面、别处开的任务也能看到（不然按钮照样能点）
  const [busyIds, setBusyIds] = useState<Set<string>>(new Set());
  // 歌库封面右键：重唱 / 删除 / 去歌曲目录
  const [menu, setMenu] = useState<{ s: SongSummary; x: number; y: number; confirm?: 'relearn' | 'slim' | 'delete' } | null>(null);
  const [cardId, setCardId] = useState<string | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  // 点别处关菜单：不用全屏遮罩——遮罩会挡住右键，右键落到遮罩上时会弹出全局菜单
  // 2026-12-23：补 Esc 关闭、方向键移动、打开时焦点移入第一项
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

  const load = () => {
    setErr(null);
    // 2026-12-23 Batch 47：首次加载失败保持 songs=null（显示「正在读歌库…」+ 错误条与重试），不再伪装成「歌库还是空的」新手引导。
    api.library().then((list) => { setSongs(list); setErr(null); }).catch((e) => {
      setErr(String(e?.message ?? e));
    });
  };
  useEffect(load, []);
  useEffect(() => {
    let alive = true;
    const tick = () => {
      api.jobs().then((r) => {
        if (!alive) return;
        const ids = (r.jobs ?? [])
          .filter((j) => ['queued', 'preparing', 'running'].includes(String(j.state)))
          .map((j) => String(j.id));
        setBusyIds(new Set(ids));
      }).catch(() => { /* 拿不到就维持原状 */ });
    };
    void tick();
    const timer = window.setInterval(tick, 3000);
    return () => { alive = false; window.clearInterval(timer); };
  }, []);

  const shown = useMemo(() => {
    if (!songs) return [];
    const list = q.trim()
      ? songs.filter((s) => `${s.title} ${s.artist ?? ''}`.toLowerCase().includes(q.trim().toLowerCase()))
      : songs.slice();
    if (sort === 'name') list.sort((a, b) => a.title.localeCompare(b.title, 'zh-Hans-CN'));
    return list;
  }, [songs, q, sort]);

  const play = (id: string) => {
    engine.playSong(id);
    onOpenNow();
    // 没有歌词的歌：后台补一次（不挡播放；补好了下次打开就有）
    const s = songs?.find((x) => x.id === id);
    if (s && !s.hasLyrics) {
      void fetch('/api/dsh-xiaoman-cover/lyrics-fill', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ id }) }).catch(() => {});
    }
  };

  const del = async (s: SongSummary) => {
    // 2026-12-17: 哥哥怕误点，删除前在鼠标旁弹就地确认（取消 / 删除）再删整个目录
    try {
      await api.songDelete(s.id);
      setErr(null);
      setSongs((prev) => (prev ? prev.filter((x) => x.id !== s.id) : prev));
    } catch (e) {
      setErr(`删不掉：${String((e as Error)?.message ?? e)}`);
    }
  };

  // 右键「只保留歌曲/歌词/封面」：删掉 edit 分轨、recipe、中间产物，成品和原曲都还在（确认放在右键菜单里就地做）
  const slim = async (s: SongSummary) => {
    try {
      await api.songSlim(s.id);
      setErr(null);
      flash(`已瘦身《${s.title}》：只保留歌曲、歌词和封面`);
    } catch (e) {
      setErr(`瘦身失败：${String((e as Error)?.message ?? e)}`);
    }
  };

  // 2026-12-23 Batch 45：轮询/超时定时器存 ref，离开页面时清掉；重学请求带上 page/ytId（B 站分 P 之前重学会落成 P1）。
  const redoPoll = useRef<{ timer: number; timeout: number } | null>(null);
  const clearRedoPoll = () => {
    if (redoPoll.current) { window.clearInterval(redoPoll.current.timer); window.clearTimeout(redoPoll.current.timeout); redoPoll.current = null; }
  };
  useEffect(() => () => clearRedoPoll(), []);
  const relearn = async (s: SongSummary) => {
    if (redoId || busyIds.has(s.id)) return;
    setRedoId(s.id);
    setErr(`正在重新学《${s.title}》…可以关掉这页，学完会回来`);
    const pg = Number((s.id.match(/-p(\d+)$/) || s.source.match(/[?&]p=(\d+)/) || [])[1]) || 1;
    const yt = !s.bvid ? (s.source.match(/(?:youtube\.com\/watch\?v=|youtu\.be\/)([\w-]{11})/) || [])[1] : undefined;
    const src = s.bvid ? { bvid: s.bvid, page: pg } : yt ? { ytId: yt } : { file: s.source };
    try {
      const r = await api.learn({ ...src, title: s.title, artist: s.artist, relearn: true });
      if (r && (r as { ok?: boolean }).ok === false) throw new Error((r as { error?: string }).error ?? '排不上队');
    } catch (e) {
      setRedoId(null);
      setErr(`重学没开始：${String((e as Error)?.message ?? e)}`);
      return;
    }
    // 学习是后台队列，接口立刻返回：轮询到这条任务结束再放开按钮，防止重复开任务
    clearRedoPoll();
    const done = () => {
      clearRedoPoll();
      setRedoId((v) => (v === s.id ? null : v));
      setErr(null); // 学完了，横幅收掉
      load();
    };
    const timer = window.setInterval(() => {
      api.jobs().then((x) => {
        const active = (x.jobs ?? []).some((j) => (j.state === 'queued' || j.state === 'running') && (j.title === s.title || j.id === s.id));
        if (!active) done();
      }).catch(() => { /* 接口抖一下继续等 */ });
    }, 4000);
    const timeout = window.setTimeout(done, 25 * 60 * 1000);
    redoPoll.current = { timer, timeout };
  };

  return (
    <div className="xm-lib">
      <div className="xm-lib-nav">
        <button className="xm-lib-back" onClick={onHome}><span aria-hidden>←</span> 首页</button>
      </div>

      {(() => {
        const run = st.jobs.find((j) => j.state === 'running');
        const queued = st.jobs.filter((j) => j.state === 'queued').length;
        if (!run && !queued) return null;
        const pct = run ? Math.round(run.progress * 100) : 0;
        return (
          <button className="xm-learnbar" onClick={() => onOpenLearn('jobs')} title="学歌进度">
            <span className="xm-learnbar-text">{run ? `正在学《${run.title}》${run.label ? ' · ' + run.label : ''} ${pct}%` : `${queued} 首在排队`}</span>
            <span className="xm-learnbar-track"><i style={{ width: `${pct}%` }} /></span>
          </button>
        );
      })()}

      {songs && songs.length === 0 ? (
        <div className="xm-lib-nudge">
          <span>歌库还是空的 —— 点 <b>「＋ 学一首」</b> 挑一首，我会换成你的声音唱给你听。</span>
          <button className="xm-btn xm-btn-sm xm-btn-primary" onClick={() => onOpenLearn('bili')}>去学一首</button>
        </div>
      ) : null}
      <div className="xm-lib-head">
        <div>
          <div className="xm-lib-title">全部歌曲{songs ? <span className="xm-lib-count"> · {songs.length} 首</span> : null}</div>
          <div className="xm-lib-sub">点封面就听我的版本；右键可修音、重唱、删除或只留成品。</div>
        </div>
        <div className="xm-lib-tools">
          <input className="xm-input xm-lib-search" placeholder="找歌：我会唱的" value={q} onChange={(e) => setQ(e.target.value)} aria-label="找歌：我会唱的" />
          <select className="xm-sort" value={sort} onChange={(e) => setSort(e.target.value as Sort)} aria-label="排序">
            <option value="recent">最近学会</option>
            <option value="name">按歌名</option>
          </select>
          <button className={'xm-btn xm-btn-sm xm-btn-primary' + (songs && songs.length === 0 ? ' xm-learn-hint' : '')} onClick={() => onOpenLearn('bili')}>＋ 学一首</button>
        </div>
      </div>

      {err ? <div className="xm-warn is-bad" style={{ margin: '0 26px 12px' }}>{err} <button className="xm-btn xm-btn-sm" onClick={load}>重试</button></div> : null}
      {okMsg ? <div className="xm-warn" style={{ margin: '0 26px 12px' }}>{okMsg}</div> : null}

      {songs === null ? (
        <div className="xm-empty">正在读歌库…</div>
      ) : shown.length === 0 ? (
        <div className="xm-empty">
          {songs.length === 0 ? (
            <>歌库还是空的。点「＋ 学一首」从 B 站找，或者点它里面的「本地文件」。</>
          ) : (
            <>没有匹配「{q}」的歌。</>
          )}
        </div>
      ) : (
        <div className="xm-grid">
          {shown.map((s) => (
            <div key={s.id} className="xm-card" data-xm-menu="song"
              onContextMenu={(e) => { e.preventDefault(); e.stopPropagation(); setMenu({ s, x: e.clientX, y: e.clientY }); }}
              onKeyDown={(e) => { if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) { e.preventDefault(); const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); setMenu({ s, x: Math.max(8, Math.min(window.innerWidth - 200, r.left + Math.min(140, r.width / 2))), y: Math.max(8, Math.min(window.innerHeight - 170, r.top + 8)) }); } }}>
              <button className="xm-card-cover" data-xm-menu="song" style={{ backgroundImage: `url(${api.coverUrl(s.id)})` }} onClick={() => play(s.id)} title={s.title} aria-label={`播放《${s.title}》`}>
                {s.kind === 'original' ? <span className="xm-card-tag">原唱</span> : null}
                <span className="xm-play">▶</span>
              </button>
              <button className="xm-card-redo" title="重新学一遍（正在学或重学中会禁用，避免重复开任务）" aria-label="重新学一遍" disabled={!!redoId || busyIds.has(s.id)} onClick={(e) => { e.stopPropagation(); void relearn(s); }}>{redoId === s.id ? "…" : "↻"}</button>
              <button className="xm-card-del" title="删掉这首" aria-label="删除这首歌" onClick={(e) => { e.stopPropagation(); setMenu({ s, x: e.clientX, y: e.clientY, confirm: 'delete' }); }}>×</button>
              <div className="xm-card-title" title={s.title}>{s.title}</div>
              <div className="xm-card-sub">{s.kind === 'original' ? '原曲' : (s.artist || s.who || '本地')}</div>
            </div>
          ))}
        </div>
      )}

      {menu ? (
        <>
          <div className="xm-ctxmenu" data-xm-menu="ctx" role="menu" aria-label="歌曲操作菜单" ref={menuRef} style={{ left: Math.min(menu.x, window.innerWidth - 200), top: Math.min(menu.y, window.innerHeight - 170) }}>
            {menu.confirm ? (
              <div className="xm-ctx-confirm">
                <div className="xm-ctx-warn">
                  {menu.confirm === 'relearn'
                    ? `重唱《${menu.s.title}》会用新版本覆盖现在这版。`
                    : menu.confirm === 'slim'
                      ? `只保留《${menu.s.title}》的歌曲、歌词和封面，会删掉修音用的 edit 分轨。`
                      : `删除《${menu.s.title}》会把整首歌的成品、分轨和中间文件都删掉，删了找不回来。`}
                </div>
                <div className="xm-ctx-actions">
                  <button onClick={() => setMenu({ ...menu, confirm: undefined })}>取消</button>
                  <button className={'xm-ctx-ok' + (menu.confirm === 'delete' ? ' is-danger' : '')} onClick={() => {
                    const s = menu.s; const what = menu.confirm; setMenu(null);
                    if (what === 'relearn') void relearn(s); else if (what === 'slim') void slim(s); else void del(s);
                  }}>{menu.confirm === 'relearn' ? '重唱' : menu.confirm === 'slim' ? '只保留' : '删除'}</button>
                </div>
              </div>
            ) : (
              <>
                <button onClick={() => { const s = menu.s; setMenu(null); setCardId(s.id); }}><span className="xm-ctx-ico">✦</span>作品卡 / 导出</button>
                {onEdit && menu.s.kind !== 'original' ? (
                  <button onClick={() => { const s = menu.s; setMenu(null); onEdit(s.id); }}><span className="xm-ctx-ico">♫</span>修音</button>
                ) : null}
                <button onClick={() => setMenu({ ...menu, confirm: 'relearn' })}><span className="xm-ctx-ico">↻</span>重唱一遍</button>
                <button className="is-danger" onClick={() => setMenu({ ...menu, confirm: 'delete' })}><span className="xm-ctx-ico"><IcoTrash /></span>删除整首歌曲</button>
                <button onClick={() => setMenu({ ...menu, confirm: 'slim' })}><span className="xm-ctx-ico"><IcoBroom /></span>只保留歌曲/歌词/封面</button>
                <div className="xm-ctx-sep" />
                <button onClick={() => { setMenu(null); void api.openSongDir(menu.s.id).catch(() => {}); }}><span className="xm-ctx-ico"><IcoFolder /></span>去歌曲目录</button>
              </>
            )}
          </div>
        </>
      ) : null}
      {cardId ? <WorkCard id={cardId} onClose={() => setCardId(null)} onEdit={onEdit} /> : null}
    </div>
  );
}
