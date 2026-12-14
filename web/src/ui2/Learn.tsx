/**
 * 学歌（ui2）：B 站搜索 / 本地文件 / 学歌进度，一个抽屉。
 * 只复用 engine（learn / jobs / playSong）和 api；不引用旧 ui/ 的组件和样式。
 */
import React, { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { api, type BrowseList, type Hit } from '../core/api';
import { getEngine } from '../core/engine';
import { fmtTime } from './theme';

export type LearnTab = 'bili' | 'youtube' | 'local' | 'jobs';

interface Pick {
  bvid?: string;
  ytId?: string;
  page?: number;
  file?: string;
  title: string;
  artist: string;
}

const isAudio = (name: string) => /\.(wav|mp3|flac|m4a|aac|ogg|opus)$/i.test(name);

export function LearnSheet({ onClose, initialTab, embedded, onTabChange }: { onClose: () => void; initialTab?: LearnTab; embedded?: boolean; onTabChange?: (tab: LearnTab) => void }) {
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
  const [bErr, setBErr] = useState<string | null>(null);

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
  // 点别处关菜单：不用全屏遮罩——遮罩会挡住右键，右键落到遮罩上时会弹出全局菜单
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

  const learned = new Set(s.songs.map((x) => x.id));
  const learning = new Set(s.jobs.filter((j) => j.state === 'queued' || j.state === 'running').map((j) => j.id));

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
        <div className="xm-drawer-head">
          <div className="xm-drawer-title">学一首</div>
          <div className="xm-drawer-sub" style={{ margin: 0 }}>学会了就唱给你听</div>
          <button className="xm-x" onClick={onClose} title="关掉">✕</button>
        </div>

        <div className="xm-seg xm-tabs">
          <button className={tab === 'bili' ? 'is-on' : ''} onClick={() => setTab('bili')}>B 站找</button>
          <button className={tab === 'youtube' ? 'is-on' : ''} onClick={() => setTab('youtube')}>YouTube 找</button>
          <button className={tab === 'local' ? 'is-on' : ''} onClick={() => setTab('local')}>本地文件</button>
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
                onChange={(e) => setQ(e.target.value)}
                onKeyDown={(e) => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) void search(); }}
                autoFocus
              />
              <button className="xm-btn xm-btn-primary" disabled={busy || !q.trim()} onClick={() => void search()}>
                {busy ? '找…' : tab === 'youtube' ? '去 YT 找' : '去 B 站找'}
              </button>
            </div>
            {err ? <div className="xm-warn is-bad">{err}</div> : null}
            {hits === null && !busy ? <div className="xm-empty">写歌名，去 B 站挑一个原唱版本。</div> : null}
            {hits !== null && !hits.length && !err ? <div className="xm-empty">B 站上没搜到「{hq}」。</div> : null}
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
                        <button className="xm-btn xm-btn-sm xm-hit-btn" onClick={() => { void engine.playSong(id); onClose(); }}>她会唱，听听</button>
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
          <>
            {bErr ? <div className="xm-warn is-bad">{bErr}</div> : null}
            {!browse?.dir && (browse?.places?.length ?? 0) > 0 ? (
              <div className="xm-place-grid">
                {(browse?.places ?? []).map((p) => (
                  <button key={p.path} className="xm-place-card" title={p.path} onClick={() => void openDir(p.path)}>
                    <span className="xm-place-ico">📁</span>
                    <span className="xm-place-name">{p.name}</span>
                    <span className="xm-place-sub">{p.audios ? `${p.audios} 首音频` : p.dirs ? `${p.dirs} 个文件夹` : '空'}</span>
                  </button>
                ))}
              </div>
            ) : null}
            {browse?.dir ? (
              <>
                <div className="xm-crumb-bar">
                  <button className="xm-btn xm-btn-sm" onClick={() => void openDir('@drives')}>🏠 常用位置</button>
                  <span className="xm-crumb-now" title={browse.dir}>{browse.dir}</span>
                </div>
                {browse.dirs.length || browse.files.filter((f) => isAudio(f.name)).length ? (
                  <div className="xm-pick-grid">
                    {browse.dirs.map((d) => (
                      <button key={d} className="xm-pick-card" title={d} onClick={() => void openDir(d)}>
                        <span>📁</span>
                        <span className="xm-pick-card-name">{d.split(/[\\/]/).filter(Boolean).pop() || d}</span>
                      </button>
                    ))}
                    {browse.files.filter((f) => isAudio(f.name)).map((f) => (
                      <button key={f.path} className="xm-pick-card" title={f.path} onClick={() => setPick({ file: f.path, title: f.name.replace(/\.[^.]+$/, ''), artist: '' })}>
                        <span>🎵</span>
                        <span className="xm-pick-card-name">{f.name}</span>
                      </button>
                    ))}
                  </div>
                ) : (
                  <div className="xm-empty">这个目录里没有音频，点文件夹进去看看。</div>
                )}
              </>
            ) : null}
          </>
        ) : null}

        {tab === 'jobs' ? (
          <div className="xm-jobs">
            {s.jobs.length === 0 ? <div className="xm-empty">还没学过歌。去「B 站找」或「本地文件」挑一首。</div> : null}
            {s.jobs.slice().reverse().map((j) => (
              <div key={j.id} className={`xm-job is-${j.state}`} data-xm-menu="job"
                onContextMenu={(e) => { e.preventDefault(); e.stopPropagation(); setMenu({ j, x: e.clientX, y: e.clientY }); }}>
                <div className="xm-job-cover" style={{ backgroundImage: `url(${api.coverUrl(j.id)})` }} />
                <div className="xm-job-text">
                  <div className="xm-job-title">{j.title}</div>
                  <div className="xm-job-sub">
                    {j.state === 'running' ? `${j.label} · ${Math.round(j.progress * 100)}%`
                      : j.state === 'queued' ? '排队中'
                        : j.state === 'done' ? '学会了'
                          : `没学成：${j.reason ?? ''}`}
                  </div>
                  {j.state === 'running' ? <div className="xm-job-bar"><i style={{ width: `${Math.round(j.progress * 100)}%` }} /></div> : null}
                </div>
                {j.state === 'done' ? (
                  <button className="xm-btn xm-btn-sm" onClick={() => { void engine.playSong(j.id); onClose(); }}>听听</button>
                ) : j.state === 'queued' || j.state === 'running' ? (
                  <button className="xm-btn xm-btn-sm" onClick={() => void engine.cancelJob(j.id)}>取消</button>
                ) : null}
              </div>
            ))}
          </div>
        ) : null}
      </div>

      {pick ? (
        <div className="xm-overlay" style={{ zIndex: 21 }}>
          <div className="xm-scrim" onClick={() => setPick(null)} />
          <div className="xm-drawer" style={{ width: 'min(380px, calc(100% - 32px))' }} onClick={(e) => e.stopPropagation()}>
            <div className="xm-drawer-head">
              <div className="xm-drawer-title">让她学这首</div>
              <button className="xm-x" onClick={() => setPick(null)}>✕</button>
            </div>
            <label className="xm-field"><span>歌名</span>
              <input className="xm-input" value={pick.title} onChange={(e) => setPick({ ...pick, title: e.target.value })} placeholder="对歌词要用，写准一点" autoFocus />
            </label>
            <label className="xm-field"><span>歌手</span>
              <input className="xm-input" value={pick.artist} onChange={(e) => setPick({ ...pick, artist: e.target.value })} placeholder="可以不填" />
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
          <div className="xm-ctxmenu" data-xm-menu="ctx" style={{ left: Math.min(menu.x, window.innerWidth - 200), top: Math.min(menu.y, window.innerHeight - 170) }}>
            {menu.confirm ? (
              <div className="xm-ctx-confirm">
                <div className="xm-ctx-warn">重新学《{menu.j.title}》会用新版本覆盖现在这版。</div>
                <div className="xm-ctx-actions">
                  <button onClick={() => setMenu({ ...menu, confirm: undefined })}>取消</button>
                  <button className="xm-ctx-ok" onClick={() => {
                    const j = menu.j; setMenu(null);
                    void engine.learn({ ...(j.bvid ? { bvid: j.bvid, page: j.page } : {}), ...(j.file ? { file: j.file } : {}), title: j.title, artist: j.artist || undefined, relearn: true });
                    setTab('jobs');
                  }}>重学</button>
                </div>
              </div>
            ) : (
              <>
                <button onClick={() => {
                  if (menu.j.state === 'done') { setMenu({ ...menu, confirm: true }); return; }
                  const j = menu.j; setMenu(null);
                  void engine.learn({ ...(j.bvid ? { bvid: j.bvid, page: j.page } : {}), ...(j.file ? { file: j.file } : {}), title: j.title, artist: j.artist || undefined, relearn: true });
                  setTab('jobs');
                }}><span className="xm-ctx-ico">↻</span>重新学</button>
                <button onClick={() => { void engine.removeJob(menu.j.id); setMenu(null); }}><span className="xm-ctx-ico">🗑</span>删除记录</button>
              </>
            )}
          </div>
        </>
      ) : null}
    </div>
  );
}
