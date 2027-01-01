/**
 * 学歌（ui2）：B 站搜索 / 本地文件 / 学歌进度，一个抽屉。
 * 只复用 engine（learn / jobs / playSong）和 api；不引用旧 ui/ 的组件和样式。
 */
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { IcoTrash } from './icons';
import { api, type BrowseList, type Hit } from '../core/api';
import { DirPick } from './studio/DirPick';
import { getEngine } from '../core/engine';
import { fmtTime } from './theme';
import { post, PITCH_ENGINES } from './studio/shared';
import { jobNodeName, jobShortReason } from './jobNodes';
import { MiniWorkflow } from './MiniWorkflow';

/** 配方选项下面的「代价」一行（效果见后端 recipe.note；耗时等没有实测数字就不写死） */
const RC_COST: Record<string, string> = {
  recommended: '质量最好 · 每首耗时最长',
  fast: '学得快一些 · 伴奏可能有一点点残留',
  light: '最省显存 · 音质降一档',
};

// 2026-12-18 右侧配方卡只用一句短说明，不再把后端那一整段工艺说明铺出来（工艺细节留在「调整」里）
const RC_BRIEF: Record<string, string> = {
  recommended: '分离最干净 · 质量优先',
  fast: '学得快一些 · 伴奏可能略残留',
  light: '最省显存 · 音质降一档',
};

export type LearnTab = 'bili' | 'youtube' | 'local' | 'jobs';

interface Pick {
  bvid?: string;
  ytId?: string;
  page?: number;
  file?: string;
  title: string;
  artist: string;
}

export function LearnSheet({ onClose, onBack, onPlayed, initialTab, embedded, onTabChange, onOpenSettings, onOpenAdvanced }: { onClose: () => void; onBack?: () => void; onPlayed?: () => void; initialTab?: LearnTab; embedded?: boolean; onTabChange?: (tab: LearnTab) => void; onOpenSettings?: () => void; onOpenAdvanced?: () => void }) {
  // 2026-12-18：学歌进度默认只列最近 5 首，其余折叠在下面，点开才看
  const [allJobs, setAllJobs] = useState(false);
  // 2026-12-18：搜索结果默认最多只占 4 行（前 16 个），不铺满整页，底部 Dock 一直露着；想多看再展开全部
  // 2026-12-18：本地文件改用统一的目录选择弹窗（默认盘符页；选过记住上次位置）
  const [localOpen, setLocalOpen] = useState(false);
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  const [tab, setTab] = useState<LearnTab>(initialTab ?? 'bili');
  // 把当前 tab 记给外层：歌库点「学歌进度」进来直接落到 jobs，下次再点「学歌」也回到上次看的 tab
  useEffect(() => { onTabChange?.(tab); }, [tab]);

  // —— B 站 ——
  const [q, setQ] = useState('');
  const [hits, setHits] = useState<Hit[] | null>(null);
  const [hq, setHq] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const seq = useRef(0);

  // 2026-12-23 Batch 49：切标签清掉上一次搜索的结果/错误并作废还在飞的搜索（之前从 B 站切到 YouTube 仍显示 B 站的结果和「B 站上没搜到」文案）。
  const switchSearchTab = (t: LearnTab) => {
    if (t === tab) return;
    seq.current++;
    setBusy(false); setHits(null); setErr(null); setHq('');
    setTab(t);
  };
  const search = async (text = q) => {
    const t = text.trim();
    if (!t) return;
    setBusy(true);
    setErr(null);
    const my = ++seq.current;
    try {
      const r = await api.search(t, tab === 'youtube' ? 'youtube' : undefined);
      if (my === seq.current) { setHits(r); setHq(t); }
    } catch (e) {
      if (my === seq.current) { setErr(String((e as Error)?.message ?? e)); setHits([]); }
    } finally {
      if (my === seq.current) setBusy(false);
    }
  };

  // —— 本地文件 ——
  const [browse, setBrowse] = useState<BrowseList | null>(null);
  const [, setBErr] = useState<string | null>(null);

  const openDir = (p?: string) => {
    setBErr(null);
    api.browse(p ?? '@drives').then(setBrowse).catch((e) => setBErr(String((e as Error)?.message ?? e)));
  };

  useEffect(() => {
    if (tab === 'local' && !browse) openDir('@drives');
  }, [tab, browse]);

  const [pick, setPick] = useState<Pick | null>(null);

  // 学歌进度右键菜单：以前取消/失败的记录可以「重新学」或「删除」
  const [menu, setMenu] = useState<{ j: (typeof s.jobs)[number]; x: number; y: number; confirm?: boolean } | null>(null);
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

  const learned = new Set(s.songs.map((x) => x.id));
  const learning = new Set(s.jobs.filter((j) => j.state === 'queued' || j.state === 'running').map((j) => j.id));
  // 右栏「学歌配方」：读 /studio 的摘要（配方选项 + 音高提取）；读不到给占位，不挡学歌
  type RC = { id: string; name: string; note: string };
  const [cfg, setCfg] = useState<{ id: string; name: string; note: string; ready: boolean; needs: number; misses: string[]; recipes: RC[]; pitchEngine: string } | null>(null);
  const [cfgErr, setCfgErr] = useState('');
  const [adj, setAdj] = useState(false);
  const [adjBusy, setAdjBusy] = useState('');
  const [adjErr, setAdjErr] = useState('');
  const loadCfg = () => {
    setCfgErr('');
    fetch('/api/dsh-xiaoman-cover/studio').then((r) => r.json()).then((j) => {
      if (!j || !j.ok) { setCfgErr('设置没读到'); return; }
      const names: Record<string, string> = { recommended: '推荐', fast: '快速', light: '轻量', custom: '自定义' };
      const recipes: RC[] = Array.isArray(j.recipes)
        ? j.recipes.filter((r: { id?: string }) => r && r.id && r.id !== 'custom').map((r: { id: string; name?: string; note?: string }) => ({ id: String(r.id), name: String(r.name || names[r.id] || r.id), note: String(r.note || '') }))
        : [];
      const cur = recipes.find((r) => r.id === j.recipe?.id);
      setCfg({
        id: String(j.recipe?.id || ''),
        name: String(j.recipe?.name || cur?.name || names[j.recipe?.id] || '推荐'),
        note: String(cur?.note || ''),
        ready: !!j.ready,
        needs: Array.isArray(j.needs) ? j.needs.length : 0,
        misses: Array.isArray(j.needs) ? j.needs.slice(0, 3).map((n: { name?: string }) => String(n?.name ?? '')) : [],
        recipes,
        pitchEngine: String(j.pitchEngine || 'judge'),
      });
    }).catch(() => setCfgErr('连不上插件接口'));
  };
  useEffect(() => { loadCfg(); }, []);
  const chooseRecipe = async (id: string) => {
    if (!cfg || adjBusy) return;
    setAdjErr(''); setAdjBusy(id);
    const r = await post('recipe', { id });
    setAdjBusy('');
    if (!r || !r.ok) { setAdjErr((r && r.error) || '没换成，稍后再试'); return; }
    loadCfg();
  };
  const choosePitch = async (v: string) => {
    if (!cfg || adjBusy) return;
    setAdjErr(''); setAdjBusy('pitch');
    const r = await post('settings', { pitchEngine: v });
    setAdjBusy('');
    if (!r || !r.ok) { setAdjErr((r && r.error) || '没换成，稍后再试'); return; }
    loadCfg();
  };
  // 用最近完成的学歌任务实测「学一首大概多久」；没有数据就老实说没测过
  // 2026-12-20：平均每首耗时只算真正学歌的任务，不算单节点重跑（重跑很快，会把「约 X 分钟/首」拉低甚至变成 0）
  // 2026-12-23 Batch 45：重唱（kind=resing，2–3 分钟）也不算学歌，平均耗时只统计学一首新歌
  const doneJobs = s.jobs.filter((j) => j.state === 'done' && j.startedAt && j.endedAt && !j.rerun && j.kind !== 'resing').slice(-5);
  const avgMin = doneJobs.length ? Math.round(doneJobs.reduce((a, j) => a + ((j.endedAt as number) - (j.startedAt as number)), 0) / doneJobs.length / 60000) : 0;

  // 2026-12-23 哥哥：学歌进度里只保留「最近学会的那一首」的工作流节点图（能看到完成后的各步状态/耗时）；更早的历史（包括历次重唱）只留封面+标题+状态+听听
  // 正在学/排队中的任务照旧显示实时工作流；重唱任务（kind='resing'）完成不算「学会一首歌」，不参与保留
  // 2026-12-23 Batch 45：单节点重跑（j.rerun）也不算「学会一首歌」，不顶掉最近学会那首的完整工作流；按 endedAt 取最近完成的。
  const latestLearnedJobId = (() => {
    const done = s.jobs.filter((j) => j.state === 'done' && j.kind !== 'resing' && !j.rerun);
    const latest = done.reduce<typeof done[number] | null>((a, b) => ((b.endedAt ?? 0) > (a?.endedAt ?? 0) ? b : a), null);
    return latest ? latest.id : null;
  })();
  const showWorkflow = (j: { id: string; state: string; kind?: string; rerun?: unknown }) => j.state === 'running' || j.state === 'queued' || (j.state === 'done' && j.kind !== 'resing' && !j.rerun && j.id === latestLearnedJobId);

  const startLearn = (p: Pick) => {
    void engine.learn({
      ...(p.bvid ? { bvid: p.bvid, page: p.page } : {}),
      ...(p.ytId ? { ytId: p.ytId } : {}),
      ...(p.file ? { file: p.file } : {}),
      title: p.title,
      artist: p.artist || undefined,
    });
    setPick(null);
    setTab('jobs');
  };

  return (
    <div className={'xm-overlay' + (embedded ? ' is-embedded' : '')}>
      <div className="xm-scrim" onClick={onClose} />
      <div className="xm-drawer xm-learn" role="dialog" aria-label="学歌">
        <div className="xm-page-head xm-learn-head">
          <div>
                <div className="xm-page-title">学一首</div>
            <div className="xm-page-sub">挑一首歌，学会了就唱给你听</div>
          </div>
          <div className="xm-page-actions">
            <button type="button" className="xm-btn xm-btn-sm" onClick={() => (onBack ? onBack() : onClose())}>← 返回</button>
          </div>
        </div>

        <div className="xm-learn-grid">
          <section className="xm-learn-main">
        <div className="xm-seg xm-tabs">
          <button className={tab === 'bili' ? 'is-on' : ''} onClick={() => switchSearchTab('bili')}>B 站找</button>
          <button className={tab === 'youtube' ? 'is-on' : ''} onClick={() => switchSearchTab('youtube')}>YouTube 找</button>
          <button className={tab === 'local' ? 'is-on' : ''} onClick={() => { setTab('local'); setLocalOpen(true); }}>本地文件</button>
          <button className={tab === 'jobs' ? 'is-on' : ''} onClick={() => setTab('jobs')}>
            学歌进度{s.jobs.some((j) => j.state === 'running' || j.state === 'queued') ? ' ·' : ''}
          </button>
        </div>

        {(tab === 'bili' || tab === 'youtube') ? (
          <>
            <div className="xm-searchrow">
              <input
                className="xm-input"
                value={q}
                placeholder="歌名、歌手，或者 BV 号 / 视频链接"
                aria-label="搜索歌曲：歌名、歌手或 BV 号 / 视频链接"
                onChange={(e) => setQ(e.target.value)}
                onKeyDown={(e) => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) void search(); }}
                autoFocus
              />
              <button className="xm-btn xm-btn-primary" disabled={busy || !q.trim()} onClick={() => void search()}>
                {busy ? '找…' : tab === 'youtube' ? '去 YT 找' : '去 B 站找'}
              </button>
            </div>
            {err ? <div className="xm-warn is-bad">{err}</div> : null}
            {hits === null && !busy ? <div className="xm-empty">{tab === 'youtube' ? '写歌名，去 YouTube 挑一个原唱版本。' : '写歌名，去 B 站挑一个原唱版本。'}</div> : null}
            {hits !== null && !hits.length && !err ? <div className="xm-empty">{tab === 'youtube' ? 'YouTube 上没搜到' : 'B 站上没搜到'}「{hq}」。</div> : null}
            {hits && hits.length ? (
              <div className="xm-hits">
                {hits.map((h) => {
                  const id = `${h.bvid || ('yt-' + (h.ytId ?? ''))}-p${h.page}`;
                  const state = learned.has(id) ? 'learned' : learning.has(id) ? 'learning' : '';
                  return (
                    <div key={id} className="xm-hit">
                      <div className="xm-hit-cover" style={{ backgroundImage: `url(${api.imgUrl(h.cover)})` }}>
                        <span>{fmtTime(h.durationSec)}{h.views ? ` · ${h.views >= 10000 ? (h.views / 10000).toFixed(h.views >= 100000 ? 0 : 1) + '万' : h.views}播放` : ''}</span>
                      </div>
                      <div className="xm-hit-title" title={h.title}>{h.title}</div>
                      <div className="xm-hit-sub">{h.up}</div>
                      {state === 'learned' ? (
                        <button className="xm-btn xm-btn-sm xm-hit-btn" onClick={() => { void engine.playSong(id); (onPlayed ?? onClose)(); }}>我会唱，听听</button>
                      ) : state === 'learning' ? (
                        <button className="xm-btn xm-btn-sm xm-hit-btn" disabled>正在学…</button>
                      ) : (
                        <button className="xm-btn xm-btn-sm xm-btn-primary xm-hit-btn" onClick={() => setPick(h.ytId ? { ytId: h.ytId, title: h.guess || h.title, artist: '' } : { bvid: h.bvid, page: h.page, title: h.guess || h.title, artist: '' })}>学这首</button>
                      )}
                    </div>
                  );
                })}
              </div>
            ) : null}
          </>
        ) : null}

        {tab === 'local' ? (
          <div className="xm-local-empty">
            <button type="button" className="xm-btn xm-btn-sm xm-btn-primary" onClick={() => setLocalOpen(true)}>浏览电脑选歌…</button>
            <span>选一个电脑里的音频文件（wav / mp3 / flac / m4a 等），选好再决定学不学。</span>
          </div>
        ) : null}

        {tab === 'jobs' ? (
          <div className="xm-jobs">
            {s.jobs.some((j) => j.state === 'running' || j.state === 'queued') ? (
              <div className="xm-ux-learn-note" role="status">可以离开这页去逛歌库，学完会通知你{avgMin ? `；最近学一首约 ${avgMin} 分钟` : ''}。</div>
            ) : null}
            {s.jobs.length === 0 ? <div className="xm-empty">还没学过歌。去「B 站找」或「本地文件」挑一首。</div> : null}
            {(allJobs ? s.jobs.slice().reverse() : s.jobs.slice(-5).reverse()).map((j) => (
              <div key={j.id} className={`xm-job is-${j.state}`} data-xm-menu="job"
                onContextMenu={(e) => { e.preventDefault(); e.stopPropagation(); if (j.kind === 'resing') return; /* 重唱任务没有学歌那套右键菜单 */ setMenu({ j, x: e.clientX, y: e.clientY }); }}
                onKeyDown={(e) => { if (j.kind === 'resing') return; if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) { e.preventDefault(); const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); setMenu({ j, x: Math.max(8, Math.min(window.innerWidth - 200, r.left + Math.min(140, r.width / 2))), y: Math.max(8, Math.min(window.innerHeight - 170, r.top + 8)) }); } }}>
                <div className="xm-job-cover" style={{ backgroundImage: `url(${api.coverUrl(j.songId ?? j.id)})` }} />
                <div className="xm-job-text">
                  <div className="xm-job-title">{j.title}</div>
                  <div className="xm-job-sub" title={j.state === 'running' || j.state === 'queued' || j.state === 'done' ? undefined : (j.reason ?? '')}>
                    {j.state === 'running' ? `${j.label} · ${Math.round(j.progress * 100)}%`
                      : j.state === 'queued' ? '排队中'
                        : j.state === 'done' ? (j.kind === 'resing' ? '重唱完成' : '学会了')
                          : `${j.kind === 'resing' ? '没重唱成' : '没学成'}：${jobShortReason(j.reason, 60)}`}
                  </div>
                  {j.state === 'running' ? <div className="xm-job-bar"><i style={{ width: `${Math.round(j.progress * 100)}%` }} /></div> : null}
                  {/* 2026-12-20：把节点文字胶囊换成只读迷你工作流（缩小的节点图，随任务轮询实时更新；不能调也不能点） */}
                  {/* 2026-12-22 哥哥：只有正在学/排队中的当前任务显示工作流节点图；下面已完成/没学成的历史只留一条（封面+标题+状态+听听） */}
                  {/* 2026-12-23 哥哥：最近学会的那一首也保留工作流（完成后仍能看到各步状态/耗时）；更早的历史都消除工作流 */}
                  {showWorkflow(j) && j.nodes && j.nodes.length ? <MiniWorkflow nodes={j.nodes} title={j.title} /> : null}
                  {showWorkflow(j) && j.nodes && j.nodes.some((n) => n.state === 'failed') ? (() => {
                    const fn = j.nodes.find((n) => n.state === 'failed')!;
                    return <div className="xm-job-fail">卡在「{jobNodeName(fn.id)}」：{jobShortReason(fn.reason || j.reason, 160) || '失败'}</div>;
                  })() : null}
                  {/* 2026-12-23 Batch 52：检测到主唱分轨异常/副歌叠唱太多（拆主唱没分干净）时提示换歌或去模型页下载其它拆主唱模型 */}
                  {j.warning ? <div className="xm-warn is-tip xm-job-warning" role="status" style={{ marginTop: 6, textAlign: 'left' }}>{j.warning}</div> : null}
                </div>
                {j.state === 'done' ? (
                  <button className="xm-btn xm-btn-sm" onClick={() => { void engine.playSong(j.songId ?? j.id); (onPlayed ?? onClose)(); }}>听听</button>
                ) : j.state === 'queued' || (j.state === 'running' && j.kind !== 'resing') ? (
                  // 修音重唱任务（kind=resing）不能取消，不显示取消按钮；学歌任务照旧
                  <button className="xm-btn xm-btn-sm" onClick={() => void engine.cancelJob(j.id)}>取消</button>
                ) : null}
              </div>
            ))}
            {s.jobs.length > 5 ? (
              <button type="button" className="xm-jobs-more" aria-expanded={allJobs} onClick={() => setAllJobs((v) => !v)}>
                {allJobs ? '收起，只看最近 5 首' : `展开其余 ${s.jobs.length - 5} 首（共 ${s.jobs.length} 首）`}
                <svg className={allJobs ? 'is-open' : ''} viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
              </button>
            ) : null}
          </div>
        ) : null}
          </section>
          <aside className="xm-learn-side" aria-label="学歌设置与进度">
            <section className="xm-sidecard">
              <div className="xm-rc-head"><span className="xm-sidecard-h">学歌配方</span><button className="xm-rc-adj" onClick={() => { setAdjErr(''); setAdj(true); }}>调整</button></div>
              <div className="xm-sidecard-name">{cfg ? cfg.name : cfgErr ? '读取失败' : '……'}</div>
              <div className="xm-rc-desc" role={cfgErr ? 'alert' : undefined}>{cfg ? (RC_BRIEF[cfg.id] ?? '按当前设置自动学') : cfgErr ? <>{cfgErr} <button type="button" className="xm-btn xm-btn-sm" onClick={loadCfg}>重试</button></> : '正在读取…'}</div>
              <div className="xm-rc-pills">
                <span className="xm-rc-pill">{avgMin ? `约 ${avgMin} 分钟 / 首` : '耗时还没实测'}</span>
                <span className={'xm-rc-pill xm-rc-ok' + (cfg?.ready ? ' is-on' : '')}>{cfg ? (cfg.ready ? '已就绪' : `缺 ${cfg.needs} 项`) : cfgErr ? '未读到' : '…'}</span>
              </div>
              {cfg && !cfg.ready && cfg.misses.length ? <div className="xm-rc-miss">需要补：{cfg.misses.join('、')}</div> : null}
            </section>
            <section className="xm-sidecard">
              <div className="xm-sidecard-h">歌库</div>
              <div className="xm-learn-stats">
                <div><b>{s.songs.length}</b><span>已学会</span></div>
                <div><b>{s.jobs.filter((j) => j.state === 'running' || j.state === 'queued').length}</b><span>正在学</span></div>
              </div>
              <button className="xm-btn xm-sidecard-btn" onClick={() => setTab('jobs')}>看学歌进度</button>
            </section>
          </aside>
        </div>
      </div>

      {adj ? (
        <>
          <div className="xm-adj-scrim" onClick={() => setAdj(false)} />
          <aside className="xm-adj" role="dialog" aria-modal="true" aria-label="学歌配方调整">
            <div className="xm-adj-head">
              <div>
              <div className="xm-adj-title">学歌配方</div>
              </div>
              <button className="xm-adj-x" data-xm-close onClick={() => setAdj(false)} title="关闭" aria-label="关闭调整" autoFocus>✕</button>
            </div>
              <p className="xm-adj-lead">不想折腾，就按「推荐」直接学；每项都写了它换什么、要付出什么。</p>
            {adjErr ? <div className="xm-warn is-bad" role="alert" style={{ margin: '0 0 8px' }}>{adjErr}</div> : null}
            {!cfg && cfgErr ? <div className="xm-warn is-bad" role="alert" style={{ margin: '0 0 8px' }}>{cfgErr} <button type="button" className="xm-btn xm-btn-sm" onClick={loadCfg}>重试</button></div> : null}
            <div className="xm-adj-opts">
              {(cfg?.recipes?.length ? cfg.recipes : [{ id: 'recommended', name: '推荐', note: '' }]).map((r) => {
                const on = cfg?.id === r.id;
                return (
                  <button key={r.id} type="button" className={'xm-adj-opt' + (on ? ' is-on' : '')} disabled={!!adjBusy || !cfg} aria-pressed={on} onClick={() => { void chooseRecipe(r.id); }}>
                    <span className={'xm-adj-radio' + (on ? ' is-on' : '')} aria-hidden />
                    <span className="xm-adj-optbody">
                      <span className="xm-adj-optname"><b>{r.name}</b>{on ? <span className="xm-adj-cur">正在用</span> : null}{r.id === 'recommended' ? <span className="xm-adj-chip">默认</span> : null}</span>
                      <span className="xm-adj-good">{r.note || (on ? '当前用的配方' : '换个配方')}</span>
                      {RC_COST[r.id] ? <span className="xm-adj-cost">{RC_COST[r.id]}</span> : null}
                    </span>
                  </button>
                );
              })}
              <button type="button" className="xm-adj-opt xm-adj-custom" onClick={() => { setAdj(false); if (onOpenAdvanced) onOpenAdvanced(); else onOpenSettings?.(); }}>
                <span className="xm-adj-optbody"><span className="xm-adj-optname"><b>自定义…</b></span><span className="xm-adj-good">换模型、调引擎和链路</span></span>
                <span className="xm-adj-arrow" aria-hidden>→</span>
              </button>
            </div>
            <div className="xm-adj-sep" />
            <div className="xm-adj-sub">单独调一项<span>其他照旧跟着当前配方走</span></div>
            <div className="xm-adj-field">
              <div className="xm-adj-fieldtop">
                <span>音高提取</span>
                <select className="xm-adj-select" value={cfg?.pitchEngine || 'judge'} disabled={!cfg || !!adjBusy} aria-label="音高提取" onChange={(e) => void choosePitch(e.target.value)}>
                  {PITCH_ENGINES.map((p) => <option key={p.id} value={p.id}>{p.label}</option>)}
                </select>
              </div>
              <p className="xm-adj-desc">{PITCH_ENGINES.find((p) => p.id === (cfg?.pitchEngine || 'judge'))?.note || '换声时用来听「我该唱多高」。'}</p>
            </div>
            <div className="xm-adj-foot">
              <div className="xm-adj-est">{avgMin ? `按最近实测：学一首约 ${avgMin} 分钟` : '还没实测过每首要多久；学完一首就会记下来'}</div>
              <button className="xm-btn xm-btn-primary xm-sidecard-btn" onClick={() => setAdj(false)}>用这个配方</button>
            </div>
          </aside>
        </>
      ) : null}

      {pick ? (
        <div className="xm-overlay" style={{ zIndex: 21 }}>
          <div className="xm-scrim" onClick={() => setPick(null)} />
          <div className="xm-drawer" role="dialog" aria-modal="true" aria-label="让我学这首" style={{ width: 'min(380px, calc(100% - 32px))' }} onClick={(e) => e.stopPropagation()}>
            <div className="xm-drawer-head">
              <div className="xm-drawer-title">让我学这首</div>
              <button className="xm-x" onClick={() => setPick(null)} title="关闭" aria-label="关闭">✕</button>
            </div>
            <label className="xm-field"><span>歌名</span>
              <input className="xm-input" value={pick.title} onChange={(e) => setPick({ ...pick, title: e.target.value })} placeholder="对歌词要用，写准一点" aria-label="歌名" autoFocus />
            </label>
            <label className="xm-field"><span>歌手</span>
              <input className="xm-input" value={pick.artist} onChange={(e) => setPick({ ...pick, artist: e.target.value })} placeholder="可以不填" aria-label="原唱歌手" />
            </label>
            <div className="xm-modal-actions">
              <button className="xm-btn" onClick={() => setPick(null)}>算了</button>
              <button className="xm-btn xm-btn-primary" disabled={!pick.title.trim()} onClick={() => startLearn(pick)}>开始学（学会了就唱给你听）</button>
            </div>
          </div>
        </div>
      ) : null}

      {menu ? (
        <>
          <div className="xm-ctxmenu" data-xm-menu="ctx" role="menu" aria-label="歌曲操作菜单" ref={menuRef} style={{ left: Math.min(menu.x, window.innerWidth - 200), top: Math.min(menu.y, window.innerHeight - 170) }}>
            {menu.confirm ? (
              <div className="xm-ctx-confirm">
                <div className="xm-ctx-warn">重新学《{menu.j.title}》会用新版本覆盖现在这版。</div>
                <div className="xm-ctx-actions">
                  <button onClick={() => setMenu({ ...menu, confirm: undefined })}>取消</button>
                  <button className="xm-ctx-ok" onClick={() => {
                    const j = menu.j; setMenu(null);
                    void engine.learn({ ...(j.bvid ? { bvid: j.bvid, page: j.page } : {}), ...(j.ytId ? { ytId: j.ytId } : {}), ...(j.file ? { file: j.file } : {}), title: j.title, artist: j.artist || undefined, relearn: true });
                    setTab('jobs');
                  }}>重学</button>
                </div>
              </div>
            ) : (
              <>
                <button onClick={() => {
                  if (menu.j.state === 'done') { setMenu({ ...menu, confirm: true }); return; }
                  const j = menu.j; setMenu(null);
                  void engine.learn({ ...(j.bvid ? { bvid: j.bvid, page: j.page } : {}), ...(j.ytId ? { ytId: j.ytId } : {}), ...(j.file ? { file: j.file } : {}), title: j.title, artist: j.artist || undefined, relearn: true });
                  setTab('jobs');
                }}><span className="xm-ctx-ico">↻</span>重新学</button>
                <button onClick={() => { void engine.removeJob(menu.j.id); setMenu(null); }}><span className="xm-ctx-ico"><IcoTrash /></span>删除记录</button>
              </>
            )}
          </div>
        </>
      ) : null}
      {localOpen ? <DirPick start={(() => { try { return localStorage.getItem('dsh-xiaoman-cover.pick.local') || '@drives'; } catch { return '@drives'; } })()} title="选本地音频文件" hint="选一个电脑里的歌或录音（wav / mp3 / flac 等）" fileMode ext="mp3,wav,flac,m4a,aac,ogg,opus" onPick={(p) => { try { localStorage.setItem('dsh-xiaoman-cover.pick.local', p.replace(/[\\/][^\\/]*$/, '')); } catch { /* ignore */ } setPick({ file: p, title: p.split(/[\\/]/).pop()!.replace(/\.[^.]+$/, ''), artist: '' }); }} onClose={() => setLocalOpen(false)} /> : null}
    </div>
  );
}
