/**
 * 「做一首翻唱」三步向导（2027-01-01 UX 首批）：选歌 → 选声音 → 开始唱。
 * 只复用现有 api.search / DirPick / settings / engine.learn；不新增后端。
 * 主页上的快捷条、歌库、修音、训练等全部保留为二级入口。
 */
import { useEffect, useRef, useState } from 'react';
import { api, type Hit } from '../core/api';
import { getEngine } from '../core/engine';
import { post, type StudioState } from './studio/shared';
import { DirPick } from './studio/DirPick';
import { fmtTime } from './theme';

interface Pick {
  bvid?: string;
  ytId?: string;
  page?: number;
  file?: string;
  title: string;
  artist: string;
}

export function CoverWizard({ onClose, onStarted, onTrain }: {
  onClose: () => void;
  onStarted: (title: string) => void;
  onTrain: () => void;
}) {
  const [step, setStep] = useState<1 | 2 | 3>(1);
  const [q, setQ] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const [hits, setHits] = useState<Hit[] | null>(null);
  const [hq, setHq] = useState('');
  const [pick, setPick] = useState<Pick | null>(null);
  const [localOpen, setLocalOpen] = useState(false);
  const [s, setS] = useState<StudioState | null>(null);
  const [voiceBusy, setVoiceBusy] = useState('');
  const [choice, setChoice] = useState<{ kind: 'solo'; voiceId: string } | { kind: 'duet' } | null>(null);
  const [saving, setSaving] = useState(false);
  const seq = useRef(0);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const engine = getEngine();

  const loadStudio = async () => {
    try {
      const r = await fetch('/api/dsh-xiaoman-cover/studio', { cache: 'no-store' }).then((x) => x.json());
      if (r && r.ok !== false && Array.isArray(r.voices)) setS(r as StudioState);
    } catch { /* 读不到就显示加载失败，不挡选歌 */ }
  };
  useEffect(() => {
    if (step !== 2) return;
    void loadStudio();
    // 下载在后台跑，进第 2 步时轮询声音的安装/进度/错误，下完才能选、才能开始
    const t = window.setInterval(() => { void loadStudio(); }, 1800);
    return () => window.clearInterval(t);
  }, [step]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') { if (localOpen || saving) return; onClose(); } };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose, localOpen, saving]);

  // 打开时把焦点移进弹层，关闭后还给原来的元素（无障碍）
  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    const el = rootRef.current;
    if (el && !el.contains(document.activeElement)) {
      const f = el.querySelector<HTMLElement>('button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled])');
      (f || el).focus({ preventScroll: true });
    }
    return () => { try { prev?.focus?.({ preventScroll: true }); } catch { /* ignore */ } };
  }, []);

  const searchBili = async () => {
    const t = q.trim();
    if (!t || busy) return;
    setBusy(true); setErr('');
    const my = ++seq.current;
    try {
      const list = await api.search(t);
      if (my === seq.current) { setHits(list.slice(0, 8)); setHq(t); }
    } catch (e) {
      if (my === seq.current) { setHits([]); setErr(String((e as Error)?.message ?? e)); }
    } finally {
      if (my === seq.current) setBusy(false);
    }
  };

  const official = s?.officialVoices;
  const voices = s?.voices ?? [];
  const officialDefaultId = official?.default?.id || 'xiaoman-dsvc';
  const officialMaleId = official?.male?.id || 'nansheng-tenor2';
  const defaultVoice = official?.default ?? { id: officialDefaultId, name: '小满（DDSP-SVC 6.3 · 3000 步）', installed: voices.some((v) => v.id === officialDefaultId) };
  const maleVoice = official?.male ?? { id: officialMaleId, name: 'nansheng-tenor2（男声）', installed: voices.some((v) => v.id === officialMaleId) };
  const pctOf = (d?: { done: number; total: number }) => Math.round(((d?.done ?? 0) / Math.max(1, d?.total ?? 1)) * 100);
  const voiceErr = [defaultVoice.error, maleVoice.error].filter(Boolean).join('；');
  const voiceName = (id: string) => voices.find((v) => v.id === id)?.name || (id === officialDefaultId ? defaultVoice.name : id === officialMaleId ? (official?.male?.name || '男声') : id);
  // 官方/自有音色（小满、opencpop 专业女声、男声等）不算「我的声音」；社区货架下载来的也不算自己训练的
  const officialIds = new Set<string>([
    officialDefaultId, officialMaleId, 'xiaoman-dsvc', 'opencpop-1500', 'nansheng-tenor2',
    ...((official?.voices ?? []).filter((x) => x.official).map((x) => x.id)),
  ]);
  const trained = voices.filter((v) => !officialIds.has(v.id));
  const selVoiceName = choice?.kind === 'duet' ? '双人合唱（男、女两个声部一起换）' : choice?.kind === 'solo' ? voiceName(choice.voiceId) : '还没选';

  const downloadVoice = async (id: string) => {
    setVoiceBusy(id); setErr('');
    try {
      const r = await post('voice-download', { id });
      if (!r || r.ok === false) { setErr('没开始下载：' + String((r && r.error) || '稍后再试')); return; }
      await loadStudio();
    } catch (e) { setErr('没开始下载：' + String((e as Error)?.message ?? e)); }
    finally { setVoiceBusy(''); }
  };

  const start = async () => {
    if (!pick || !choice || saving) return;
    if (s && s.ready === false) { setErr('学歌环境还没准备好：先点「去一键准备」把环境和模型装好，再回来开始唱'); return; }
    if (choice.kind === 'duet' && s && !maleVoice.installed) { setErr('双人合唱还需要男声音色：先点「下载男声」把 nansheng-tenor2（约 1.0 GB）下好，再开始唱'); return; }
    setSaving(true); setErr('');
    const oldVoice = s?.voice || officialDefaultId;
    const oldDuetMode = s?.duetMode || 'auto';
    const oldDuetTarget = s?.duetTarget || 'female';
    try {
      const patch = choice.kind === 'duet'
        ? { duetMode: 'on', duetTarget: 'both' }
        : { voice: choice.voiceId, duetMode: 'auto', duetTarget: 'female' };
      const r = await post('settings', patch);
      if (!r || r.ok === false) { setErr('声音设置没保存上：' + String((r && r.error) || '稍后再试')); return; }
      const ok = await engine.learn({
        ...(pick.bvid ? { bvid: pick.bvid, page: pick.page } : {}),
        ...(pick.ytId ? { ytId: pick.ytId } : {}),
        ...(pick.file ? { file: pick.file } : {}),
        title: pick.title,
        artist: pick.artist || undefined,
      });
      if (!ok) {
        // 没真正开始学：把刚改的声音设置恢复，别让用户稀里糊涂被切成对唱/换了音色
        try { await post('settings', { voice: oldVoice, duetMode: oldDuetMode, duetTarget: oldDuetTarget }); } catch { /* ignore */ }
        setErr('还没开始学：可能是环境/声音没装好，或网络抖了一下——看下提示，补齐后再点一次。');
        void loadStudio();
        return;
      }
      onStarted(pick.title);
    } finally { setSaving(false); }
  };

  return (
    <div className="xm-ux-modal" role="dialog" aria-modal="true" aria-label="做一首翻唱" ref={rootRef} tabIndex={-1}>
      <div className="xm-ux-card xm-ux-wizard">
        <div className="xm-ux-top">
          <button type="button" className="xm-btn xm-btn-sm" onClick={() => { setErr(''); if (step === 1) onClose(); else setStep((v) => (v === 3 ? 2 : 1) as 1 | 2); }}>{step === 1 ? '← 关闭' : '← 上一步'}</button>
          <div className="xm-ux-stepsbar" role="group" aria-label="步骤">
            {[{ n: 1, t: '选歌' }, { n: 2, t: '选声音' }, { n: 3, t: '开始唱' }].map((x) => (
              <button key={x.n} type="button" title={'切到第 ' + x.n + ' 步：' + x.t} aria-current={step === x.n ? 'step' : undefined}
                className={(step === x.n ? 'is-on' : '') + (step > x.n ? ' is-done' : '')}
                onClick={() => { setErr(''); setStep(x.n as 1 | 2 | 3); }}>{step > x.n && (x.n === 1 ? !!pick : x.n === 2 ? !!choice : true) ? '✓ ' : ''}{x.n} {x.t}</button>
            ))}
          </div>
          <button type="button" className="xm-x" onClick={onClose} aria-label="关闭" title="关闭">✕</button>
        </div>

        {step === 1 ? (
          <>
            <h1 className="xm-ux-h1">选一首歌</h1>
            <p className="xm-ux-sub">搜歌名/歌手，或者贴 BV 号 / B 站链接；也可以直接选电脑里的音频文件。</p>
            <div className="xm-ux-search">
              <input className="xm-input" value={q} onChange={(e) => setQ(e.target.value)} placeholder="歌名、歌手、BV 号或 B 站链接" aria-label="搜索歌曲"
                onKeyDown={(e) => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) void searchBili(); }} autoFocus />
              <button type="button" className="xm-btn xm-btn-primary" disabled={busy || !q.trim()} onClick={() => void searchBili()}>{busy ? '找…' : '去 B 站找'}</button>
            </div>
            <div className="xm-ux-or"><span>或者</span></div>
            <button type="button" className="xm-btn xm-ux-big xm-ux-localbtn" onClick={() => setLocalOpen(true)}>导入本地音频文件（wav / mp3 / flac / m4a）</button>
            {err ? <div className="xm-warn is-bad" role="alert">{err}</div> : null}
            {hits !== null && !hits.length && !err ? <div className="xm-empty">B 站上没搜到「{hq}」，换个关键词，或者直接导入本地音频文件。</div> : null}
            {hits && hits.length ? (
              <div className="xm-ux-hits">
                {hits.map((h) => {
                  const id = `${h.bvid || ('yt-' + (h.ytId ?? ''))}-p${h.page}`;
                  const p: Pick = h.ytId ? { ytId: h.ytId, title: h.guess || h.title, artist: '' } : { bvid: h.bvid, page: h.page, title: h.guess || h.title, artist: '' };
                  const on = !!pick && ((pick.bvid && pick.bvid === p.bvid && pick.page === p.page) || (pick.ytId && pick.ytId === p.ytId));
                  return (
                    <button key={id} type="button" className={'xm-ux-hit' + (on ? ' is-on' : '')} onClick={() => setPick(p)}>
                      <span className="xm-ux-hit-cover" style={h.cover ? { backgroundImage: `url(${api.imgUrl(h.cover)})` } : undefined}>{h.durationSec ? fmtTime(h.durationSec) : ''}</span>
                      <span className="xm-ux-hit-txt"><b>{p.title}</b><span>{h.up}{h.views ? ` · ${h.views >= 10000 ? (h.views / 10000).toFixed(h.views >= 100000 ? 0 : 1) + '万' : h.views} 播放` : ''}</span></span>
                      <i>{on ? '已选 ✓' : '选这首'}</i>
                    </button>
                  );
                })}
              </div>
            ) : null}
            {pick ? (
              <div className="xm-ux-picked">已选：<b>{pick.title}</b>{pick.file ? '（本地文件）' : pick.bvid ? `（BV ${pick.bvid}）` : ''}</div>
            ) : null}
            <div className="xm-ux-actions">
              <button type="button" className="xm-btn xm-btn-primary xm-ux-big" disabled={!pick} onClick={() => { setErr(''); setStep(2); }}>下一步：选声音 →</button>
            </div>
            {localOpen ? <DirPick start={(() => { try { return localStorage.getItem('dsh-xiaoman-cover.pick.local') || '@drives'; } catch { return '@drives'; } })()}
              title="选本地音频文件" hint="选一个电脑里的歌或录音（wav / mp3 / flac 等）" fileMode ext="mp3,wav,flac,m4a,aac,ogg,opus"
              onPick={(p) => {
                try { localStorage.setItem('dsh-xiaoman-cover.pick.local', p.replace(/[\\/][^\\/]*$/, '')); } catch { /* ignore */ }
                setPick({ file: p, title: p.split(/[\\/]/).pop()!.replace(/\.[^.]+$/, ''), artist: '' });
                setLocalOpen(false);
              }} onClose={() => setLocalOpen(false)} /> : null}
          </>
        ) : null}

        {step === 2 ? (
          <>
            <h1 className="xm-ux-h1">用哪个声音唱？</h1>
            <p className="xm-ux-sub">先选一个声音；之后随时可以在左上角「小满的歌」快捷条里换。</p>
            {!s ? <div className="xm-sub">正在读声音列表……</div> : null}
            {s && s.ready === false ? <div className="xm-warn is-tip" role="status">学歌环境还没准备好——可以先选声音；下一步能一键去准备。</div> : null}
            <div className="xm-ux-voices">
              <div className={'xm-ux-voice' + (choice?.kind === 'solo' && choice.voiceId === officialDefaultId ? ' is-on' : '')}>
                <button type="button" className="xm-ux-voice-main" disabled={!s || !defaultVoice.installed} onClick={() => setChoice({ kind: 'solo', voiceId: officialDefaultId })}>
                  <span className="xm-ux-voice-ico">🎤</span>
                  <span className="xm-ux-voice-txt"><b>{defaultVoice.name}</b><span>默认推荐 · 女声 · 独唱 / 对唱都能用</span></span>
                </button>
                {s && !defaultVoice.installed ? (
                  defaultVoice.downloading ? <span className="xm-mc-dl" role="status" aria-label={defaultVoice.name + ' 下载进度 ' + pctOf(defaultVoice.downloading) + '%'}><span>{pctOf(defaultVoice.downloading)}%</span><span className="xm-mc-bar"><i style={{ width: pctOf(defaultVoice.downloading) + '%' }} /></span></span>
                    : <button type="button" className="xm-btn xm-btn-sm" disabled={voiceBusy === officialDefaultId} onClick={() => void downloadVoice(officialDefaultId)}>{voiceBusy === officialDefaultId ? '开始下载…' : '下载'}</button>
                ) : <i>{choice?.kind === 'solo' && choice.voiceId === officialDefaultId ? '已选 ✓' : (s ? '选这个' : '…')}</i>}
              </div>
              {trained.map((v) => (
                <button key={v.id} type="button" className={'xm-ux-voice' + (choice?.kind === 'solo' && choice.voiceId === v.id ? ' is-on' : '')} onClick={() => setChoice({ kind: 'solo', voiceId: v.id })}>
                  <span className="xm-ux-voice-ico">🎙️</span>
                  <span className="xm-ux-voice-txt"><b>{v.name}</b><span>已装好的音色 · 独唱可用（自己训练的，或从货架下载的其他音色）</span></span>
                  <i>{choice?.kind === 'solo' && choice.voiceId === v.id ? '已选 ✓' : '选这个'}</i>
                </button>
              ))}
              <div className="xm-ux-voice xm-ux-voice-train">
                <span className="xm-ux-voice-ico">＋</span>
                <span className="xm-ux-voice-txt"><b>训练我的声音</b><span>用你自己唱过的歌 / 录音都行，系统自动分离人声、拆主唱、去混响再切段；至少 3 段可用歌声，推荐累计 3–5 分钟</span></span>
                <button type="button" className="xm-btn xm-btn-sm" onClick={onTrain}>去训练</button>
              </div>
              <div className={'xm-ux-voice' + (choice?.kind === 'duet' ? ' is-on' : '')}>
                <button type="button" className="xm-ux-voice-main" onClick={() => setChoice({ kind: 'duet' })}>
                  <span className="xm-ux-voice-ico">👥</span>
                  <span className="xm-ux-voice-txt"><b>双人合唱（两个声部一起换）</b><span>对唱曲自动拆男女声：女声用当前音色，男声用 {maleVoice.name}（约 1.0 GB，需要下载一次）</span></span>
                </button>
                {s && !maleVoice.installed ? (
                  maleVoice.downloading ? <span className="xm-mc-dl" role="status" aria-label={maleVoice.name + ' 下载进度 ' + pctOf(maleVoice.downloading) + '%'}><span>{pctOf(maleVoice.downloading)}%</span><span className="xm-mc-bar"><i style={{ width: pctOf(maleVoice.downloading) + '%' }} /></span></span>
                    : <button type="button" className="xm-btn xm-btn-sm" disabled={voiceBusy === officialMaleId} onClick={() => void downloadVoice(officialMaleId)}>{voiceBusy === officialMaleId ? '开始下载…' : '下载男声'}</button>
                ) : <i>{choice?.kind === 'duet' ? '已选 ✓' : '选这个'}</i>}
              </div>
            </div>
            {voiceErr ? <div className="xm-warn is-bad" role="alert">音色没下成：{voiceErr}</div> : null}
            {err ? <div className="xm-warn is-bad" role="alert">{err}</div> : null}
            <div className="xm-ux-actions">
              <button type="button" className="xm-btn xm-btn-primary xm-ux-big" disabled={!choice || (!!s && choice.kind === 'duet' && !maleVoice.installed)} onClick={() => { setErr(''); setStep(3); }}>下一步：开始唱 →</button>
            </div>
          </>
        ) : null}

        {step === 3 ? (
          <>
            <h1 className="xm-ux-h1">准备开唱</h1>
            <div className="xm-ux-summary">
              <div><span>歌</span><b>{pick?.title ?? '—'}</b><em>{pick?.file ? '本地音频' : pick?.bvid ? `BV ${pick.bvid}` : pick?.ytId ? 'YouTube' : ''}</em></div>
              <div><span>声音</span><b>{selVoiceName}</b><em>{choice?.kind === 'duet' ? '对唱：两个声部一起换' : '只换女声 / 独唱'}</em></div>
              <div><span>大概用时</span><b>约 3–9 分钟</b><em>看显卡；开始后可以离开这页去逛歌库</em></div>
            </div>
            {s && s.ready === false ? <div className="xm-warn is-bad" role="alert">学歌环境还没准备好{(s.needs || []).length ? '：还缺 ' + (s.needs || []).map((n) => n.name).slice(0, 3).join('、') + ((s.needs || []).length > 3 ? ' 等' : '') : ''}。先一键准备，装好就能唱。</div> : null}
            {choice?.kind === 'duet' && s && !maleVoice.installed ? <div className="xm-warn is-bad" role="alert">双人合唱还需要男声音色 nansheng-tenor2——回上一步点「下载男声」，下好再开始。</div> : null}
            {err ? <div className="xm-warn is-bad" role="alert">{err}</div> : null}
            <div className="xm-ux-actions">
              {s && s.ready === false ? <button type="button" className="xm-btn xm-btn-primary xm-ux-big" onClick={() => { onClose(); engine.openStudio(); }}>去一键准备 →</button> : null}
              <button type="button" className="xm-btn xm-btn-primary xm-ux-big" disabled={saving || !pick || !choice || (!!s && s.ready === false) || (choice?.kind === 'duet' && !!s && !maleVoice.installed)} onClick={() => void start()}>{saving ? '正在开始…' : '开始唱 →'}</button>
              <button type="button" className="xm-btn" onClick={() => setStep(2)}>再改声音</button>
            </div>
            <div className="xm-ux-fine">开始后学歌进度会显示在「学歌进度」里，完成后会自动播放，也可以随时回来听。</div>
          </>
        ) : null}
      </div>
    </div>
  );
}
