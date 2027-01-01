/**
 * 2026-12-31：主页左上角品牌条（「小满的歌」LOGO）可展开的「声音与双人合唱」快捷条。
 * 收起：只有 LOGO + 「小满的歌」(+ 学歌时显示 独唱/对唱 标记) + → 箭头；
 * 点箭头/LOGO：像播放条一样动画拉长，露出 我的声音 / 双人合唱 两段；点 ← 缩回；8 秒不操作自动缩回。
 * 点声音/双人合唱段：在条下方展开设置面板（模式 自动/双人合唱/独唱、我的声音、换哪个声部、第二人声音色/模型下载、训练我的声音）。
 * 自动识别到对唱时（job.duet.enabled=true）：条下方弹气泡 5.5 秒 + 标记「对唱」。
 */
import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { Job } from '../core/jobTypes';

type Voice = { id: string; name: string };
type OfficialVoice = {
  id: string; name: string; installed: boolean;
  downloading?: { done: number; total: number };
  error?: string;
};
type StudioLite = {
  voice?: string;
  duetMode?: string;
  duetTarget?: string;
  duetVoiceFemale?: string;
  duetVoiceMale?: string;
  voices?: Voice[];
  officialVoices?: { default?: OfficialVoice; male?: OfficialVoice };
  models?: Array<{ id: string; installed?: boolean; downloading?: { done: number; total: number }; error?: string }>;
};

const FALLBACK_DEFAULT: OfficialVoice = { id: 'xiaoman-dsvc', name: '小满（DDSP-SVC 6.3 · 3000 步）', installed: false };
const FALLBACK_MALE: OfficialVoice = { id: 'nansheng-tenor2', name: 'nansheng-tenor2（男声）', installed: false };
const IDLE_MS = 8000;

const gb = (n: number) => (n >= 1073741824 ? (n / 1073741824).toFixed(2) + ' GB' : (n / 1048576).toFixed(0) + ' MB');
const pctOf = (d?: { done: number; total: number } | null) => (d ? Math.max(0, Math.min(100, Math.round((d.done / Math.max(1, d.total)) * 100))) : 0);

function VoiceDownloadBtn({ info, busy, onDownload }: { info: OfficialVoice; busy: boolean; onDownload: () => void }) {
  const dl = info.downloading;
  if (dl || busy) {
    const p = dl ? pctOf(dl) : 0;
    return (
      <span className="xm-island-dl" role="status" aria-label={`下载 ${info.name} ${p}%`}>
        <span>下载 {info.name} {dl ? `${p}%（${gb(dl.done)} / ${gb(dl.total)}）` : '…'}</span>
        <span className="xm-island-dlbar" aria-hidden><i style={{ width: p + '%' }} /></span>
      </span>
    );
  }
  if (!info.installed) {
    return <button type="button" className="xm-island-dlbtn" disabled={busy} onClick={onDownload}>下载 {info.name}</button>;
  }
  return <span className="xm-island-ok">已下载</span>;
}

export function HomeIsland({ liveJob, onTrain }: { liveJob?: Job | null; onTrain: () => void }) {
  const [s, setS] = useState<StudioLite | null>(null);
  const [expanded, setExpanded] = useState(false);
  const [open, setOpen] = useState(false);
  const [msg, setMsg] = useState('');
  const [dlBusy, setDlBusy] = useState<Record<string, boolean>>({});
  const [dlErr, setDlErr] = useState<Record<string, string>>({});
  const [mdlBusy, setMdlBusy] = useState(false);
  const [mdlErr, setMdlErr] = useState('');
  const [bubble, setBubble] = useState<string>('');
  const barRef = useRef<HTMLDivElement>(null);
  const mainRef = useRef<HTMLButtonElement>(null);
  const arrowRef = useRef<HTMLButtonElement>(null);
  const extraRef = useRef<HTMLDivElement>(null);
  const extraInnerRef = useRef<HTMLDivElement>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const seenRef = useRef('');
  const bubbleTimer = useRef(0);
  const idleTimer = useRef(0);

  const load = async () => {
    try {
      const r = await fetch('/api/dsh-xiaoman-cover/studio', { cache: 'no-store' }).then((x) => x.json());
      if (r && Array.isArray(r.voices)) setS(r as StudioLite);
    } catch { /* 读不到就先不显示面板内容，条仍可用 */ }
  };
  useEffect(() => { void load(); }, []);
  useEffect(() => () => { window.clearTimeout(bubbleTimer.current); window.clearTimeout(idleTimer.current); }, []);

  // 8 秒不操作自动缩回（收起条 + 关闭面板；在条/面板里点一下会重新计时）
  const bumpIdle = () => {
    if (!expanded) return;
    window.clearTimeout(idleTimer.current);
    idleTimer.current = window.setTimeout(() => { setOpen(false); setExpanded(false); }, IDLE_MS);
  };
  useEffect(() => {
    if (expanded) bumpIdle(); else window.clearTimeout(idleTimer.current);
  }, [expanded]);

  // 2026-12-31：像主页底部播放条一样用 rAF 逐帧改宽（环境开了「减少动画」时 CSS transition 会被压成 0，
  // 所以不用 transition，手动一点点拉长/收回）；展开 900ms、收回 480ms，和播放条同一套缓动。
  const anim = useRef(0);
  const firstAnim = useRef(true);
  useLayoutEffect(() => {
    const bar = barRef.current, main = mainRef.current, arrow = arrowRef.current;
    const extra = extraRef.current, inner = extraInnerRef.current;
    if (!bar || !main || !arrow || !extra || !inner) return;
    const base = main.offsetWidth + arrow.offsetWidth + 10;
    // 插件端面板可能很窄：拉长后的条不能挤动右上角两个圆按钮，按顶栏可用宽度上限收窄（多余文字省略）
    const header = wrapRef.current?.parentElement as HTMLElement | null;
    const acts = header?.querySelector('.xm-home-top-acts') as HTMLElement | null;
    const actsW = acts ? acts.offsetWidth : 84;
    const avail = header ? Math.max(base, header.clientWidth - actsW - 14) : base + inner.scrollWidth;
    const extraW = Math.max(0, Math.min(inner.scrollWidth, avail - base));
    cancelAnimationFrame(anim.current);
    if (firstAnim.current) {
      firstAnim.current = false;
      extra.style.width = '0px';
      extra.style.opacity = '0';
      extra.style.pointerEvents = 'none';
      bar.style.width = base + 'px';
      return;
    }
    const target = expanded ? base + extraW : base;
    const curW = parseFloat(bar.style.width) || bar.getBoundingClientRect().width;
    const curE = parseFloat(extra.style.width) || 0;
    const curOp = parseFloat(extra.style.opacity) || 0;
    const toE = expanded ? extraW : 0;
    const toOp = expanded ? 1 : 0;
    const dur = expanded ? 1200 : 720;
    const t0 = performance.now();
    const ease = (x: number) => (x < .5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);
    const step = (now: number) => {
      const k = Math.min(1, (now - t0) / dur);
      const e = ease(k);
      bar.style.width = (curW + (target - curW) * e) + 'px';
      extra.style.width = (curE + (toE - curE) * e) + 'px';
      extra.style.opacity = String(curOp + (toOp - curOp) * e);
      extra.style.pointerEvents = expanded && e > .55 ? 'auto' : (curOp > .55 && !expanded && k < .4 ? 'auto' : 'none');
      if (k < 1) anim.current = requestAnimationFrame(step);
    };
    anim.current = requestAnimationFrame(step);
    return () => cancelAnimationFrame(anim.current);
  }, [expanded]);
  useEffect(() => () => cancelAnimationFrame(anim.current), []);

  const toggleExpand = () => {
    if (expanded) { setOpen(false); setExpanded(false); return; }
    setExpanded(true); setBubble(''); void load();
  };
  const togglePanel = () => {
    if (!expanded) { setExpanded(true); void load(); setBubble(''); }
    else if (!open) void load();
    setOpen((o) => !o);
  };

  // 点外面 / Esc：收起面板和条
  useEffect(() => {
    if (!expanded) return;
    const onDown = (e: MouseEvent) => {
      const t = e.target as Node | null;
      if (t && !(wrapRef.current && wrapRef.current.contains(t))) { setOpen(false); setExpanded(false); }
    };
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); setOpen(false); setExpanded(false); } };
    window.addEventListener('mousedown', onDown, true);
    window.addEventListener('keydown', onKey);
    return () => { window.removeEventListener('mousedown', onDown, true); window.removeEventListener('keydown', onKey); };
  }, [expanded]);

  // 下载中 1.5 秒刷新状态
  const offDefault = s?.officialVoices?.default ?? FALLBACK_DEFAULT;
  const offMale = s?.officialVoices?.male ?? FALLBACK_MALE;
  const duetModel = (s?.models ?? []).find((m) => m.id === 'duet-mf-aufr33');
  const downloading = !!offDefault.downloading || !!offMale.downloading || !!duetModel?.downloading || Object.values(dlBusy).some(Boolean);
  useEffect(() => {
    if (!downloading) return;
    const t = window.setInterval(() => { void load(); }, 1500);
    return () => window.clearInterval(t);
  }, [downloading]);

  // 对唱识别气泡（每个任务第一次看到 duet.enabled=true 弹一次，5.5 秒自动收）
  const duet = liveJob?.duet;
  const jobKey = liveJob ? `${liveJob.id}|${liveJob.startedAt ?? ''}` : '';
  const whoOf = (target?: string) => (target === 'male' ? '只换男声' : target === 'both' ? '两个声部一起换' : '只换女声');
  useEffect(() => {
    if (!liveJob || !duet || duet.enabled !== true) return;
    if (seenRef.current === jobKey) return;
    seenRef.current = jobKey;
    const auto = String(duet.mode ?? s?.duetMode ?? 'auto') === 'auto';
    setBubble(auto
      ? `检测到双人合唱 · 已按对唱处理：${whoOf(String(duet.target ?? s?.duetTarget ?? 'female'))}`
      : `已按双人合唱处理：${whoOf(String(duet.target ?? s?.duetTarget ?? 'female'))}`);
    window.clearTimeout(bubbleTimer.current);
    bubbleTimer.current = window.setTimeout(() => setBubble(''), 5500);
  }, [jobKey, duet?.enabled, duet?.mode, duet?.target]);

  const voiceNameOf = (id?: string) => {
    if (!id) return '';
    const v = (s?.voices ?? []).find((x) => x.id === id);
    return v ? v.name : id === offDefault.id ? offDefault.name : id;
  };
  const curVoiceName = voiceNameOf(s?.voice) || offDefault.name;
  const mode = String(s?.duetMode ?? 'auto');
  const target = String(s?.duetTarget ?? 'female');
  const duetOn = mode !== 'off';
  const targetLong = target === 'male' ? '换男声' : target === 'both' ? '两个声部一起换' : '换女声';
  const targetShort = target === 'male' ? '换男声' : target === 'both' ? '换双声部' : '换女声';
  const detected = duetOn && duet?.enabled === true;
  const modeShort = mode === 'off' ? '独唱' : mode === 'on' ? '双人' : (detected ? '对唱' : '自动');
  const duetSummary = mode === 'off'
    ? '独唱 · 不拆男女声'
    : mode === 'on'
      ? `双人合唱 · ${targetLong}`
      : (detected ? `识别到对唱 · ${targetLong}` : `自动识别 · ${targetLong}`);
  // 翻唱（学歌/重唱）进行中，在 LOGO 条上标出 独唱/对唱
  const liveTag = liveJob
    ? (duet ? (duet.enabled === true ? '对唱' : '独唱') : (mode === 'off' ? '独唱' : (mode === 'on' ? '对唱' : '')))
    : '';
  const liveTagDuet = liveTag === '对唱';
  // 学歌开始/结束出现 独唱·对唱 标记时，收起状态下重新量一次宽度，免得被固定宽度裁掉
  useLayoutEffect(() => {
    if (expanded) return;
    const bar = barRef.current, main = mainRef.current, arrow = arrowRef.current;
    if (bar && main && arrow) bar.style.width = (main.offsetWidth + arrow.offsetWidth + 10) + 'px';
  }, [liveTag]);

  const save = async (patch: Record<string, unknown>) => {
    setMsg('');
    setS((prev) => (prev ? { ...prev, ...patch } as StudioLite : prev));
    try {
      const r = await fetch('/api/dsh-xiaoman-cover/settings', {
        method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(patch),
      }).then((x) => x.json());
      if (!r || r.ok === false) {
        setMsg('没保存上：' + String((r && r.error) || '稍后再试'));
        void load(); return;
      }
      if (r.settings) setS((prev) => (prev ? { ...prev, ...r.settings } as StudioLite : prev));
      bumpIdle();
    } catch (e) {
      setMsg('没保存上：' + String((e as Error)?.message ?? e));
      void load();
    }
  };

  const downloadVoice = async (id: string) => {
    if (dlBusy[id]) return;
    setDlBusy((m) => ({ ...m, [id]: true }));
    setDlErr((m) => ({ ...m, [id]: '' }));
    bumpIdle();
    try {
      const r = await fetch('/api/dsh-xiaoman-cover/voice-download', {
        method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ id }),
      }).then((x) => x.json());
      if (!r || r.ok === false) { setDlErr((m) => ({ ...m, [id]: '没开始下载：' + String((r && r.error) || '稍后再试') })); return; }
      void load();
    } catch (e) {
      setDlErr((m) => ({ ...m, [id]: String((e as Error)?.message ?? e) }));
    } finally {
      window.setTimeout(() => setDlBusy((m) => ({ ...m, [id]: false })), 2000);
    }
  };

  const downloadDuetModel = async () => {
    if (mdlBusy) return;
    setMdlBusy(true); setMdlErr('');
    bumpIdle();
    try {
      const r = await fetch('/api/dsh-xiaoman-cover/model', {
        method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ id: 'duet-mf-aufr33' }),
      }).then((x) => x.json());
      if (!r || r.ok === false) { setMdlErr('没开始下载：' + String((r && r.error) || '稍后再试')); return; }
      void load();
    } catch (e) {
      setMdlErr(String((e as Error)?.message ?? e));
    } finally {
      window.setTimeout(() => setMdlBusy(false), 2000);
    }
  };

  const duetVoiceMaleNow = String(s?.duetVoiceMale ?? '');
  const duetVoiceFemaleNow = String(s?.duetVoiceFemale ?? '');
  const effF = duetVoiceFemaleNow || String(s?.voice ?? '') || (s?.voices ?? [])[0]?.id || offDefault.id;
  const effM = duetVoiceMaleNow || offMale.id;
  const hasF = effF === offDefault.id ? offDefault.installed : (s?.voices ?? []).some((v) => v.id === effF);
  const hasM = effM === offMale.id ? offMale.installed : effM === offDefault.id ? offDefault.installed : (s?.voices ?? []).some((v) => v.id === effM);
  const needF = duetOn && (target === 'female' || target === 'both') && !hasF;
  const needM = duetOn && (target === 'male' || target === 'both') && !hasM;

  const waveIco = (
    <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
      <path d="M4 12v2M8 8v8M12 5v14M16 8v8M20 12v2" />
    </svg>
  );
  const micIco = (
    <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="9" y="3" width="6" height="11" rx="3" /><path d="M5 11a7 7 0 0 0 14 0M12 18v3M8.5 21h7" />
    </svg>
  );
  const arrowIco = (open: boolean) => (
    <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {open ? <><path d="M19 12H5" /><path d="M11 6l-6 6 6 6" /></> : <><path d="M5 12h14" /><path d="M13 6l6 6-6 6" /></>}
    </svg>
  );

  return (
    <div ref={wrapRef} className={'xm-brandbar-wrap' + (expanded ? ' xm-bb-open' : '') + (open ? ' xm-bb-panel' : '') + (bubble ? ' xm-bb-alert' : '')}
      onPointerDown={() => bumpIdle()} onKeyDown={() => bumpIdle()}>
      <div className="xm-brandbar" ref={barRef}>
        <button type="button" className="xm-brand-main" ref={mainRef} aria-expanded={expanded} aria-label={expanded ? '收起声音与双人合唱快捷条' : '展开声音与双人合唱快捷条'}
          title={expanded ? '收起' : '我的声音 · 双人合唱'} onClick={toggleExpand}>
          <span className="xm-brandbar-logo" aria-hidden>♪</span>
          <span className="xm-brandbar-name">小满的歌</span>
          {liveTag ? <span className={'xm-brandbar-tag' + (liveTagDuet ? ' is-duet' : '')}>{liveTag}</span> : null}
        </button>

        <div className={'xm-brand-extra' + (expanded ? ' is-on' : '')} ref={extraRef} aria-hidden={!expanded}>
          <div className="xm-brand-extra-in" ref={extraInnerRef}>
            <span className="xm-brandbar-sep" aria-hidden />
            <button type="button" className="xm-brand-part" tabIndex={expanded ? 0 : -1} aria-expanded={open} aria-label={`我的声音：${curVoiceName}，点击修改`}
              onClick={togglePanel}>
              <span className="xm-brand-part-ico" aria-hidden>{micIco}</span>
              <span className="xm-brand-part-txt">
                <span className="xm-brand-part-k">我的声音</span>
                <span className="xm-brand-part-v" title={curVoiceName}>{curVoiceName}</span>
              </span>
            </button>
            <span className="xm-brandbar-sep" aria-hidden />
            <button type="button" className="xm-brand-part" tabIndex={expanded ? 0 : -1} aria-expanded={open} aria-label={`双人合唱：${duetSummary}，点击修改`}
              onClick={togglePanel}>
              <span className="xm-brand-part-ico is-duet" aria-hidden>{waveIco}</span>
              <span className="xm-brand-part-txt">
                <span className="xm-brand-part-k">双人合唱 <i className={'xm-brandbar-dot' + (duetOn && (detected || mode === 'on') ? ' is-duet' : '')} aria-hidden /></span>
                <span className="xm-brand-part-v">{duetSummary}</span>
              </span>
            </button>
          </div>
        </div>

        <button type="button" className="xm-brand-arrow" ref={arrowRef} aria-expanded={expanded} aria-label={expanded ? '缩回去' : '展开'} title={expanded ? '缩回去' : '展开'}
          onClick={toggleExpand}>{arrowIco(expanded)}</button>
      </div>

      {bubble && !open ? (
        <div className="xm-island-toast" role="status" aria-live="polite">
          <span className="xm-island-toast-ico" aria-hidden>{waveIco}</span>
          <span className="xm-island-toast-txt">{bubble}</span>
          <button type="button" className="xm-island-toast-btn" onClick={() => { setBubble(''); setExpanded(true); setOpen(true); void load(); }}>换声部</button>
          <button type="button" className="xm-island-toast-x" aria-label="关闭提示" onClick={() => setBubble('')}>×</button>
        </div>
      ) : null}

      {open ? (
        <div id="xm-island-panel" className="xm-island-panel" role="dialog" aria-label="声音与双人合唱快捷设置">
          <div className="xm-island-panel-h">
            <b>快捷设置</b>
            <span>点一下就生效 · 下一首新学的歌</span>
            <button type="button" className="xm-island-x" aria-label="收起" onClick={() => { setOpen(false); setExpanded(false); }}>×</button>
          </div>

          <div className="xm-island-sec">
            <div className="xm-island-h"><b>双人合唱</b><span>{mode === 'auto' ? '自动识别（默认）' : mode === 'on' ? '按双人合唱处理' : '按独唱处理'}</span></div>
            <div className="xm-island-seg" role="group" aria-label="双人合唱模式">
              {([['auto', '自动'], ['on', '双人合唱'], ['off', '独唱']] as const).map(([v, lab]) => (
                <button key={v} type="button" className={mode === v ? 'is-on' : ''} aria-pressed={mode === v}
                  onClick={() => void save({ duetMode: v })}>{lab}</button>
              ))}
            </div>
            <div className="xm-island-hint">自动：独唱走独唱，对唱自动拆男女声；识别到对唱会在主页提示。</div>
          </div>

          <div className="xm-island-sec">
            <div className="xm-island-h"><b>我的声音</b><span>{curVoiceName}</span></div>
            <select className="xm-island-select" aria-label="我的声音" value={String(s?.voice ?? '')}
              onChange={(e) => void save({ voice: e.target.value })}>
              {(s?.voices ?? []).map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
              {s && !s.voices?.some((v) => v.id === offDefault.id) && s.voice === offDefault.id
                ? <option value={offDefault.id}>{offDefault.name}（未下载）</option> : null}
            </select>
            {!offDefault.installed
              ? <div className="xm-island-alertline"><span>官方默认女声还没下载：</span><VoiceDownloadBtn info={offDefault} busy={!!dlBusy[offDefault.id]} onDownload={() => void downloadVoice(offDefault.id)} />{dlErr[offDefault.id] || offDefault.error ? <span role="alert" className="xm-island-err">{dlErr[offDefault.id] || offDefault.error}</span> : null}</div>
              : null}
          </div>

          {duetOn ? (
            <div className="xm-island-sec">
              <div className="xm-island-h"><b>对唱换哪个声部</b><span>{target === 'female' ? '女声（默认）' : target === 'male' ? '男声' : '两个声部一起换'}</span></div>
              <div className="xm-island-seg" role="group" aria-label="对唱换哪个声部">
                {([['female', '女声'], ['male', '男声'], ['both', '两个一起换']] as const).map(([v, lab]) => (
                  <button key={v} type="button" className={target === v ? 'is-on' : ''} aria-pressed={target === v}
                    onClick={() => void save({ duetTarget: v })}>{lab}</button>
                ))}
              </div>

              {target !== 'female' ? (
                <div className="xm-island-field">
                  <div className="xm-island-h"><label htmlFor="xm-island-male">男声轨音色</label>
                    <span className="xm-island-row-r">
                      <span>{voiceNameOf(effM)}</span>
                      <VoiceDownloadBtn info={offMale} busy={!!dlBusy[offMale.id]} onDownload={() => void downloadVoice(offMale.id)} />
                    </span>
                  </div>
                  <select id="xm-island-male" className="xm-island-select" aria-label="男声轨音色" value={duetVoiceMaleNow || offMale.id}
                    onChange={(e) => void save({ duetVoiceMale: e.target.value })}>
                    {(s?.voices ?? []).map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
                    {!offMale.installed && !(s?.voices ?? []).some((v) => v.id === offMale.id) ? <option value={offMale.id}>{offMale.name}（未下载）</option> : null}
                    {!!duetVoiceMaleNow && !(s?.voices ?? []).some((v) => v.id === duetVoiceMaleNow) && duetVoiceMaleNow !== offMale.id && duetVoiceMaleNow !== offDefault.id
                      ? <option value={duetVoiceMaleNow}>{duetVoiceMaleNow}（已不在声音库）</option> : null}
                  </select>
                  {dlErr[offMale.id] || offMale.error ? <span role="alert" className="xm-island-err">{dlErr[offMale.id] || ('上次没下成：' + offMale.error)}</span> : null}
                </div>
              ) : null}

              {target === 'both' ? (
                <div className="xm-island-field">
                  <div className="xm-island-h"><label htmlFor="xm-island-female">女声轨音色</label>
                    <span className="xm-island-row-r">
                      <span>{voiceNameOf(effF) || '跟随当前换声音色'}</span>
                      <VoiceDownloadBtn info={offDefault} busy={!!dlBusy[offDefault.id]} onDownload={() => void downloadVoice(offDefault.id)} />
                    </span>
                  </div>
                  <select id="xm-island-female" className="xm-island-select" aria-label="女声轨音色" value={duetVoiceFemaleNow}
                    onChange={(e) => void save({ duetVoiceFemale: e.target.value })}>
                    <option value="">跟随当前换声音色</option>
                    {(s?.voices ?? []).map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
                    {!offDefault.installed && !(s?.voices ?? []).some((v) => v.id === offDefault.id) ? <option value={offDefault.id}>{offDefault.name}（未下载）</option> : null}
                  </select>
                  {dlErr[offDefault.id] || offDefault.error ? <span role="alert" className="xm-island-err">{dlErr[offDefault.id] || ('上次没下成：' + offDefault.error)}</span> : null}
                </div>
              ) : null}

              {(needF || needM) ? (
                <div className="xm-island-alert" role="status">
                  {needF ? <div>缺女声轨音色{effF === offDefault.id ? `：${offDefault.name}` : `「${effF}」`}，需要下载或换一个已装好的音色。</div> : null}
                  {needM ? <div>缺男声音色{effM === offMale.id ? `：${offMale.name}` : `「${effM}」`}，只有选「两个一起换 / 只换男声」才会用到它。</div> : null}
                  <div className="xm-island-alert-acts">
                    {needF && effF === offDefault.id ? <VoiceDownloadBtn info={offDefault} busy={!!dlBusy[offDefault.id]} onDownload={() => void downloadVoice(offDefault.id)} /> : null}
                    {needM && effM === offMale.id ? <VoiceDownloadBtn info={offMale} busy={!!dlBusy[offMale.id]} onDownload={() => void downloadVoice(offMale.id)} /> : null}
                  </div>
                </div>
              ) : null}

              {mode === 'on' && duetModel && !duetModel.installed ? (
                <div className="xm-island-alert" role="status">
                  <div>还缺「男/女声分离（aufr33，527MB）」模型，没有它无法按双人合唱拆。
                    {duetModel.downloading ? ` 下载中 ${pctOf(duetModel.downloading)}%` : ''}
                  </div>
                  <div className="xm-island-alert-acts">
                    {duetModel.downloading ? (
                      <span className="xm-island-dlbar" style={{ width: 140 }} aria-hidden><i style={{ width: pctOf(duetModel.downloading) + '%' }} /></span>
                    ) : <button type="button" className="xm-island-dlbtn" disabled={mdlBusy} onClick={() => void downloadDuetModel()}>{mdlBusy ? '正在开始…' : '立即下载（527MB）'}</button>}
                    {mdlErr || duetModel.error ? <span role="alert" className="xm-island-err">{mdlErr || ('上次没下成：' + duetModel.error)}</span> : null}
                  </div>
                </div>
              ) : null}
            </div>
          ) : null}

          <div className="xm-island-foot">
            <button type="button" className="xm-island-train" onClick={() => { setOpen(false); setExpanded(false); onTrain(); }}>训练我的声音 →</button>
            <span className="xm-island-hint">自己训练/导入音色后，可以在这里选它来代替官方音色。</span>
          </div>
          {msg ? <div className="xm-island-err" role="alert">{msg}</div> : null}
        </div>
      ) : null}
    </div>
  );
}
