/**
 * 歌库页（ui2）：一张大图 + 全部歌曲网格。
 * 数据来自 api.library()；点歌走 engine.playSong；删除走 api.songDelete。
 */
import React, { useEffect, useMemo, useState, useSyncExternalStore } from 'react';
import { api, type SongSummary } from '../core/api';
import { getEngine } from '../core/engine';
import type { ThemePref } from './theme';

type Sort = 'recent' | 'name';

export function Library({ heroImage, onOpenNow, onOpenLearn, onOpenStudio, onOpenTrain, pref, onTheme }: { heroImage: string | null; onOpenNow: () => void; onOpenLearn: (tab: 'bili' | 'local' | 'jobs') => void; onOpenStudio: () => void; onOpenTrain: () => void; pref: ThemePref; onTheme: () => void }) {
  const engine = getEngine();
  const st = useSyncExternalStore(engine.subscribe, engine.getState);
  const [songs, setSongs] = useState<SongSummary[] | null>(null);
  const [sort, setSort] = useState<Sort>('recent');
  const [q, setQ] = useState('');
  const [err, setErr] = useState<string | null>(null);
  const [redoId, setRedoId] = useState<string | null>(null);
  // 正在学/重学的歌：从 job 状态拿，刷新页面、别处开的任务也能看到（不然按钮照样能点）
  const [busyIds, setBusyIds] = useState<Set<string>>(new Set());

  const load = () => {
    api.library().then(setSongs).catch((e) => setErr(String(e?.message ?? e)));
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

  const playRandom = () => {
    if (!songs?.length) return;
    const pick = songs[Math.floor(Math.random() * songs.length)];
    play(pick.id);
  };

  const del = async (s: SongSummary) => {
    if (!window.confirm(`从歌库删掉《${s.title}》？\n（只删这个歌库里的副本，不动你电脑上的原文件）`)) return;
    try {
      await api.songDelete(s.id);
      setSongs((prev) => (prev ? prev.filter((x) => x.id !== s.id) : prev));
    } catch (e) {
      setErr(`删不掉：${String((e as Error)?.message ?? e)}`);
    }
  };

  const relearn = async (s: SongSummary) => {
    if (redoId || busyIds.has(s.id)) return;
    setRedoId(s.id);
    setErr(`正在重新学《${s.title}》…可以关掉这页，学完会回来`);
    try {
      const r = await api.learn({ ...(s.bvid ? { bvid: s.bvid } : { file: s.source }), title: s.title, artist: s.artist, relearn: true });
      if (r && (r as { ok?: boolean }).ok === false) throw new Error((r as { error?: string }).error ?? '排不上队');
    } catch (e) {
      setRedoId(null);
      setErr(`重学没开始：${String((e as Error)?.message ?? e)}`);
      return;
    }
    // 学习是后台队列，接口立刻返回：轮询到这条任务结束再放开按钮，防止重复开任务
    const timer = window.setInterval(() => {
      api.jobs().then((x) => {
        const active = (x.jobs ?? []).some((j) => (j.state === 'queued' || j.state === 'running') && j.title === s.title);
        if (!active) done();
      }).catch(() => { /* 接口抖一下继续等 */ });
    }, 4000);
    const done = () => {
      window.clearInterval(timer);
      setRedoId((v) => (v === s.id ? null : v));
      setErr(null); // 学完了，横幅收掉
      load();
    };
    window.setTimeout(done, 25 * 60 * 1000);
  };

  const first = songs?.[0];

  return (
    <div className="xm-lib">
      <div className="xm-lib-hero" style={heroImage ? { backgroundImage: `url(${heroImage})` } : undefined}>
        <div className="xm-hero-copy">
          <div className="xm-hero-kicker">小满的歌库</div>
          <div className="xm-hero-title">点一首，让小满唱给你听。</div>
          <div className="xm-hero-sub">她已经学会 {songs?.length ?? 0} 首了</div>
          <div className="xm-hero-actions">
            {first ? <button className="xm-hero-btn" onClick={() => play(first.id)}>▶ 开始听</button> : null}
            <button className="xm-hero-btn ghost" onClick={playRandom} disabled={!songs?.length}>随便来一首</button>
            <button className="xm-hero-btn ghost" onClick={onOpenTrain} title="训练一个她自己的音色（用干声，在这台电脑上）">🎙 训练音色</button>
          </div>
        </div>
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
          <span>歌库还是空的 —— 点 <b>「＋ 学一首」</b> 挑一首，她会换成你的声音唱给你听。</span>
          <button className="xm-btn xm-btn-sm xm-btn-primary" onClick={() => onOpenLearn('bili')}>去学一首</button>
        </div>
      ) : null}
      <div className="xm-lib-head">
        <div className="xm-lib-title">全部歌曲{songs ? <span className="xm-lib-count"> · {songs.length}</span> : null}</div>
        <input className="xm-input xm-lib-search" placeholder="找歌：她会唱的" value={q} onChange={(e) => setQ(e.target.value)} />
        <select className="xm-sort" value={sort} onChange={(e) => setSort(e.target.value as Sort)} aria-label="排序">
          <option value="recent">最近学会</option>
          <option value="name">按歌名</option>
        </select>
        <button className={'xm-btn xm-btn-sm xm-btn-primary' + (songs && songs.length === 0 ? ' xm-learn-hint' : '')} onClick={() => onOpenLearn('bili')}>＋ 学一首</button>
        <button className="xm-btn xm-btn-sm" onClick={() => onOpenStudio()}>设置</button>
      </div>

      {err ? <div className="xm-warn is-bad" style={{ margin: '0 26px 12px' }}>{err}</div> : null}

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
            <div key={s.id} className="xm-card">
              <button className="xm-card-cover" style={{ backgroundImage: `url(${api.coverUrl(s.id)})` }} onClick={() => play(s.id)} title={s.title}>
                {s.kind === 'original' ? <span className="xm-card-tag">原唱</span> : null}
                <span className="xm-play">▶</span>
              </button>
              <button className="xm-card-redo" title="重新学一遍（正在学或重学中会禁用，避免重复开任务）" disabled={!!redoId || busyIds.has(s.id)} onClick={(e) => { e.stopPropagation(); void relearn(s); }}>{redoId === s.id ? "…" : "↻"}</button>
              <button className="xm-card-del" title="删掉这首" onClick={(e) => { e.stopPropagation(); void del(s); }}>×</button>
              <div className="xm-card-title" title={s.title}>{s.title}</div>
              <div className="xm-card-sub">{s.kind === 'original' ? '原曲' : (s.artist || s.who || '本地')}</div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
