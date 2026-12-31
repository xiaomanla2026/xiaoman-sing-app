/**
 * 2026-12-31：主页灵动岛（快捷设置胶囊）。
 * 收起时一行：模式（自动/对唱/双人/独唱）· 换谁 · 当前声音；点开是磨砂小面板：
 * 模式（自动/双人合唱/独唱）、我的声音、换哪个声部（女声/男声/两个一起换）、
 * 第二人声音色（缺官方音色原地下载）、训练我的声音。
 * 自动识别到双人合唱时（job.duet.enabled=true），胶囊展开气泡提示 5.5 秒并保留「对唱」徽标直到学完。
 */
import React, { useEffect, useRef, useState } from 'react';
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

const FALLBACK_DEFAULT: OfficialVoice = { id: 'opencpop-1500', name: 'opencpop-专业女声（1500步）', installed: false };
const FALLBACK_MALE: OfficialVoice = { id: 'nansheng-tenor2', name: 'nansheng-tenor2（男声）', installed: false };

const gb = (n: number) => (n >= 1073741824 ? (n / 1073741824).toFixed(2) + ' GB' : (n / 1048576).toFixed(0) + ' MB');

function VoiceDownloadBtn({ info, busy, onDownload }: {
  info: OfficialVoice; busy: boolean; onDownload: () => void;
}) {
  const dl = info.downloading;
  if (dl || busy) {
    const p = dl ? Math.max(0, Math.min(100, Math.round((dl.done / Math.max(1, dl.total)) * 100))) : 0;
    return (
      <span className="xm-island-dl" role="status" aria-label={`下载 ${info.name} ${p}%`}>
        <span>下载 {info.name} {dl ? `${p}%（${gb(dl.done)} / ${gb(dl.total)}）` : '…'}</span>
        <span className="xm-island-dlbar" aria-hidden><i style={{ width: p + '%' }} /></span>
      </span>
    );
  }
  if (!info.installed) {
    return (
      <button type="button" className="xm-island-dlbtn" disabled={busy} onClick={onDownload}>
        下载 {info.name}
      </button>
    );
  }
  return <span className="xm-island-ok">已下载</span>;
}

export function HomeIsland({ liveJob, onTrain }: { liveJob?: Job | null; onTrain: () => void }) {
  const [s, setS] = useState<StudioLite | null>(null);
  const [open, setOpen] = useState(false);
  const [msg, setMsg] = useState('');
  const [dlBusy, setDlBusy] = useState<Record<string, boolean>>({});
  const [dlErr, setDlErr] = useState<Record<string, string>>({});
  const [mdlBusy, setMdlBusy] = useState(false);
  const [mdlErr, setMdlErr] = useState('');
  const [bubble, setBubble] = useState<string>('');
  const wrapRef = useRef<HTMLDivElement>(null);
  const seenRef = useRef('');
  const bubbleTimer = useRef(0);

  const load = async () => {
    try {
      const r = await fetch('/api/dsh-xiaoman-cover/studio', { cache: 'no-store' }).then((x) => x.json());
      if (r && Array.isArray(r.voices)) setS(r as StudioLite);
    } catch { /* 读不到就先不显示面板内容，胶囊仍可用 */ }
  };

  useEffect(() => { void load(); }, []);
  useEffect(() => () => window.clearTimeout(bubbleTimer.current), []);

  // 下载中 1.5 秒刷新状态（和修音页一致）
  const offDefault = s?.officialVoices?.default ?? FALLBACK_DEFAULT;
  const offMale = s?.officialVoices?.male ?? FALLBACK_MALE;
  const duetModel = (s?.models ?? []).find((m) => m.id === 'duet-mf-aufr33');
  const downloading = !!offDefault.downloading || !!offMale.downloading || !!duetModel?.downloading || Object.values(dlBusy).some(Boolean);
  useEffect(() => {
    if (!downloading) return;
    const t = window.setInterval(() => { void load(); }, 1500);
    return () => window.clearInterval(t);
  }, [downloading]);

  // 点外面 / Esc 收起面板
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      const t = e.target as Node | null;
      if (t && wrapRef.current && !wrapRef.current.contains(t)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); setOpen(false); } };
    window.addEventListener('mousedown', onDown, true);
    window.addEventListener('keydown', onKey);
    return () => { window.removeEventListener('mousedown', onDown, true); window.removeEventListener('keydown', onKey); };
  }, [open]);

  // 对唱识别气泡（只在第一次看到该任务的 duet.enabled=true 时弹一次，5.5 秒自动收）
  const duet = liveJob?.duet;
  const jobKey = liveJob ? `${liveJob.id}|${liveJob.startedAt ?? ''}` : '';
  const whoOf = (target?: string) => (target === 'male' ? '只换男声' : target === 'both' ? '两个声部一起换' : '只换女声');
  useEffect(() => {
    if (!liveJob || !duet || duet.enabled !== true) return;
    if (seenRef.current === jobKey) return;
    seenRef.current = jobKey;
    const auto = String(duet.mode ?? s?.duetMode ?? 'auto') === 'auto';
    const text = auto
      ? `检测到双人合唱 · 已按对唱处理：${whoOf(String(duet.target ?? s?.duetTarget ?? 'female'))}`
      : `已按双人合唱处理：${whoOf(String(duet.target ?? s?.duetTarget ?? 'female'))}`;
    setBubble(text);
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
  const modeLabel = mode === 'off' ? '独唱' : mode === 'on' ? '双人合唱' : (duet?.enabled === true ? '对唱' : '自动');
  const targetLabel = target === 'male' ? '换男声' : target === 'both' ? '换双声部' : '换女声';

  const save = async (patch: Record<string, unknown>) => {
    setMsg('');
    setS((prev) => (prev ? { ...prev, ...patch } as StudioLite : prev));
    try {
      const r = await fetch('/api/dsh-xiaoman-cover/settings', {
        method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(patch),
      }).then((x) => x.json());
      if (!r || r.ok === false) {
        setMsg('没保存上：' + String((r && r.error) || '稍后再试'));
        void load();
        return;
      }
      if (r.settings) setS((prev) => (prev ? { ...prev, ...r.settings } as StudioLite : prev));
    } catch (e) {
      setMsg('没保存上：' + String((e as Error)?.message ?? e));
      void load();
    }
  };

  const downloadVoice = async (id: string) => {
    if (dlBusy[id]) return;
    setDlBusy((m) => ({ ...m, [id]: true }));
    setDlErr((m) => ({ ...m, [id]: '' }));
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

  const voiceDlProps = (info: OfficialVoice) => ({
    info,
    busy: !!dlBusy[info.id],
    onDownload: () => void downloadVoice(info.id),
  });

  const duetVoiceMaleNow = String(s?.duetVoiceMale ?? '');
  const duetVoiceFemaleNow = String(s?.duetVoiceFemale ?? '');
  const effF = duetVoiceFemaleNow || String(s?.voice ?? '') || (s?.voices ?? [])[0]?.id || offDefault.id;
  const effM = duetVoiceMaleNow || offMale.id;
  const hasF = effF === offDefault.id ? offDefault.installed : (s?.voices ?? []).some((v) => v.id === effF);
  const hasM = effM === offMale.id ? offMale.installed : effM === offDefault.id ? offDefault.installed : (s?.voices ?? []).some((v) => v.id === effM);
  const needF = duetOn && (target === 'female' || target === 'both') && !hasF;
  const needM = duetOn && (target === 'male' || target === 'both') && !hasM;
  const maxPct = (o?: OfficialVoice) => (o?.downloading ? Math.max(0, Math.min(100, Math.round((o.downloading.done / Math.max(1, o.downloading.total)) * 100))) : 0);

  const chevron = (open: boolean) => (
    <svg className={'xm-island-chev' + (open ? ' is-open' : '')} viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M6 9l6 6 6-6" />
    </svg>
  );
  const waveIco = (
    <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
      <path d="M4 12v2M8 8v8M12 5v14M16 8v8M20 12v2" />
    </svg>
  );

  return (
    <div className={'xm-island-wrap' + (open ? ' is-open' : '') + (bubble ? ' is-alert' : '')} ref={wrapRef}>
      <button type="button" className="xm-island" aria-expanded={open} aria-controls="xm-island-panel"
        title="声音与双人合唱快捷设置" onClick={() => { setOpen((o) => !o); setBubble(''); }}>
        <span className={'xm-island-dot' + (modeLabel === '对唱' || modeLabel === '双人合唱' ? ' is-duet' : '')} aria-hidden />
        <span className="xm-island-mode">{modeLabel}</span>
        {duetOn ? <span className="xm-island-target">{targetLabel}</span> : null}
        {bubble ? <span className="xm-island-badge">对唱</span> : null}
        <span className="xm-island-sep" aria-hidden>·</span>
        <span className="xm-island-voice" title={curVoiceName}>{curVoiceName}</span>
        {chevron(open)}
      </button>

      {bubble && !open ? (
        <div className="xm-island-toast" role="status" aria-live="polite">
          <span className="xm-island-toast-ico" aria-hidden>{waveIco}</span>
          <span className="xm-island-toast-txt">{bubble}</span>
          <button type="button" className="xm-island-toast-btn" onClick={() => { setOpen(true); setBubble(''); void load(); }}>换声部</button>
          <button type="button" className="xm-island-toast-x" aria-label="关闭提示" onClick={() => setBubble('')}>×</button>
        </div>
      ) : null}

      {open ? (
        <div id="xm-island-panel" className="xm-island-panel" role="dialog" aria-label="声音与双人合唱快捷设置">
          <div className="xm-island-panel-h">
            <b>快捷设置</b>
            <span>点一下就生效 · 下一首新学的歌</span>
            <button type="button" className="xm-island-x" aria-label="收起" onClick={() => setOpen(false)}>×</button>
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
              ? <div className="xm-island-alertline"><span>官方默认女声还没下载：</span><VoiceDownloadBtn {...voiceDlProps(offDefault)} />{offDefault.error ? <span role="alert" className="xm-island-err">{offDefault.error}</span> : null}</div>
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
                      <VoiceDownloadBtn {...voiceDlProps(offMale)} />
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
                      <VoiceDownloadBtn {...voiceDlProps(offDefault)} />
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
                    {needF && effF === offDefault.id ? <VoiceDownloadBtn {...voiceDlProps(offDefault)} /> : null}
                    {needM && effM === offMale.id ? <VoiceDownloadBtn {...voiceDlProps(offMale)} /> : null}
                  </div>
                </div>
              ) : null}

              {mode === 'on' && duetModel && !duetModel.installed ? (
                <div className="xm-island-alert" role="status">
                  <div>还缺「男/女声分离（aufr33，527MB）」模型，没有它无法按双人合唱拆。
                    {duetModel.downloading ? ` 下载中 ${maxPct({ ...offDefault, downloading: duetModel.downloading })}%` : ''}
                  </div>
                  <div className="xm-island-alert-acts">
                    {duetModel.downloading ? (
                      <span className="xm-island-dlbar" style={{ width: 140 }} aria-hidden><i style={{ width: maxPct({ ...offDefault, downloading: duetModel.downloading }) + '%' }} /></span>
                    ) : <button type="button" className="xm-island-dlbtn" disabled={mdlBusy} onClick={() => void downloadDuetModel()}>{mdlBusy ? '正在开始…' : '立即下载（527MB）'}</button>}
                    {mdlErr || duetModel.error ? <span role="alert" className="xm-island-err">{mdlErr || ('上次没下成：' + duetModel.error)}</span> : null}
                  </div>
                </div>
              ) : null}
            </div>
          ) : null}

          <div className="xm-island-foot">
            <button type="button" className="xm-island-train" onClick={() => { setOpen(false); onTrain(); }}>训练我的声音 →</button>
            <span className="xm-island-hint">自己训练/导入音色后，可以在这里选它来代替官方音色。</span>
          </div>
          {msg ? <div className="xm-island-err" role="alert">{msg}</div> : null}
        </div>
      ) : null}
    </div>
  );
}
