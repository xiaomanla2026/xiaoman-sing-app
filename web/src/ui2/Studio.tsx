/**
 * 学歌设置（ui2）：就绪状态 / 一键准备 / 她的声音 / 配方 / 模型货架。
 * 只调插件自己的 /studio 接口；不引用旧 ui/ 的组件。
 */
import React, { useEffect, useRef, useState } from 'react';

const BASE = '/api/dsh-xiaoman-cover';
const post = (p: string, body: unknown) => fetch(BASE + '/' + p, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) }).then((r) => r.json());

/** 模型名里带的「，204MB / （163MB）」只在没下载时才有意义；已安装时去掉，免得看着像还没下 */
const cleanName = (n: string) => n
  .replace(/[（(]([^（）()]*?)[，,][0-9.]+\s*(?:MB|GB)\s*[）)]/gi, '（$1）')
  .replace(/[（(]\s*[0-9.]+\s*(?:MB|GB)\s*[）)]/gi, '')
  .replace(/\s+/g, ' ')
  .trim() || n;

/** 货架按用途分组（跟 MSST-GUI 的四类对齐：人声分离/和声分离/混响和声/其他） */
const SHELF_GROUPS: Array<{ step: string; title: string; hint: string }> = [
  { step: 'separate', title: '人声分离', hint: '把歌拆成「人声 + 伴奏」' },
  { step: 'karaoke', title: '拆主唱 / 和声', hint: '把主唱从和声、伴唱里拆出来' },
  { step: 'dereverb', title: '去混响', hint: '去掉房间回声，让干声更实' },
  { step: 'lyrics', title: '听词 / 歌词', hint: '认歌词、对时间' },
];

export interface StudioState {
  mode: 'recipe' | 'manual';
  ready: boolean;
  needs: Array<{ kind: string; id?: string; name: string; bytes?: number }>;
  preparing: boolean;
  prepareError: string | null;
  env: { ready: boolean; steps: Array<{ id: string; name: string; state: string; detail?: string; sec?: number }>; gpu: { name: string; memoryMB: number; vendor?: string } | null };
  recipe: { id: string; name: string; use: Record<string, unknown> };
  recipes: Array<{ id: string; name: string; note: string; use?: { separate: string; karaoke: string | null; dereverb: string | null; lyrics: string | null; pitch: boolean; key: 'auto' | 'none' | number; opentune?: boolean; steps?: Array<{ id: string }> } }>;
  models: Array<{ id: string; step: string; name: string; note: string; license: string; desc?: string; installed: boolean; bytes: number; downloading?: { done: number; total: number }; error?: string }>;
  voices: Array<{ id: string; name: string; index?: string }>;
  voice: string | null;
  /** 换声桥实际在用的 ckpt（可能和上面选的不一致） */
  bridgeCkpt?: string;
  /** 桥 ckpt 对应哪个声音（按文件大小认） */
  bridgeVoice?: string | null;
  mirror: boolean;
  paths: Record<string, string>;
  /** 留空时实际会用的默认路径（路径页直接填进输入框） */
  pathDefaults?: Record<string, string>;
  /** 换声用的音高提取器 */
  pitchEngine?: 'fcpe' | 'rmvpe';
  /** 伴唱（原曲和声）保留比例 */
  harmonyMix?: number;
  /** 伴奏相对人声的音量 */
  accompanimentMix?: number;
  /** 歌词实际走哪条线：Qwen3-ASR + 对齐器（首选）/ whisper.cpp / faster-whisper 兜底 */
  asr?: { route: 'qwen' | 'whisper-cpp' | 'faster-whisper'; missing?: string[] };
}

const gb = (b: number) => (b >= 1e9 ? (b / 1e9).toFixed(1) + ' GB' : Math.max(1, Math.round(b / 1e6)) + ' MB');
const fmtSec = (n: number) => (n < 60 ? n + ' 秒' : Math.floor(n / 60) + ' 分 ' + (n % 60) + ' 秒');

interface TrainJob { id: string; name: string; dataset: string; state: string; label: string; tail: string[]; dir: string; startedAt: number; reason?: string; step?: number; steps?: number; trainStartedAt?: number }

/** 秒数说成人话 */
function fmtLeft(sec: number): string {
  if (!Number.isFinite(sec) || sec <= 0) return '';
  if (sec < 90) return '不到 2 分钟';
  const m = Math.round(sec / 60);
  if (m < 60) return `约 ${m} 分钟`;
  return `约 ${Math.floor(m / 60)} 小时 ${m % 60} 分`;
}
const TRAIN_STATE: Record<string, string> = { queued: '排队', preparing: '准备数据', training: '训练中', done: '完成', failed: '失败' };

export function TrainCard() {
  // 训练卡片展开状态也记住：只有刚装好插件时是收起的
  const [open, setOpen] = useState(() => {
    try { return localStorage.getItem('dsh-xiaoman-cover.traincard') === '1'; } catch { return false; }
  });
  useEffect(() => {
    try { localStorage.setItem('dsh-xiaoman-cover.traincard', open ? '1' : '0'); } catch { /* 存不了就收起 */ }
  }, [open]);
  const [jobs, setJobs] = useState<TrainJob[]>([]);
  // 训练一开跑就自动展开（要看进度）；练完保持用户自己的展开/收起选择
  const running = jobs.some((x) => x.state === 'preparing' || x.state === 'training');
  useEffect(() => { if (running) setOpen(true); }, [running]);
  // 记住上次选的干声目录：训练页关掉再开、切会话回来都还在（不然每次都变回默认）
  const [dir, setDir] = useState(() => {
    try { return localStorage.getItem('dsh-xiaoman-cover.dataset') ?? ''; } catch { return ''; }
  });
  const [name, setName] = useState('');
  const [msg, setMsg] = useState('');
  const [err, setErr] = useState('');
  const [starting, setStarting] = useState(false);
  useEffect(() => {
    try { localStorage.setItem('dsh-xiaoman-cover.dataset', dir); } catch { /* 存不了就算了 */ }
  }, [dir]);
  // 轮数：每轮步数 = 训练段数 / batch；161 段时 100 轮 ≈ 600 步，和 xiaoman63 的「每段看约 100 遍」相当
  const [epochs, setEpochs] = useState(100);
  // 音高范围：普通女声 65–800 就够；语料里有海豚音（>1000Hz）才把上限提到 1300–1400
  const [f0Min, setF0Min] = useState(65);
  const [f0Max, setF0Max] = useState(800);
  // 底模：训练从哪个结构起步（点了就下载、选中就记住）
  const [packs, setPacks] = useState<Array<{ id: string; size: number; ready: boolean }>>([]);
  // 分段折叠：每一段默认收起，用户打开过就记住他最后一次的样子
  const persist = (key: string, dflt: boolean) => {
    const [v, set] = useState(() => { try { const raw = localStorage.getItem(key); return raw === null ? dflt : raw === '1'; } catch { return dflt; } });
    useEffect(() => { try { localStorage.setItem(key, v ? '1' : '0'); } catch { /* 存不了就算了 */ } }, [v]);
    return [v, set] as const;
  };
  const [corpusOpen, setCorpusOpen] = persist('dsh-xiaoman-cover.corpus', false);
  const [packsOpen, setPacksOpen] = persist('dsh-xiaoman-cover.packs', false);
  const [paramsOpen, setParamsOpen] = persist('dsh-xiaoman-cover.params', false);
  // 训练日志也折叠：摘要行看结果，想看细节再展开
  const [logOpen, setLogOpen] = useState(false);
  const [pSel, setPSel] = useState('');
  const [pBusy, setPBusy] = useState('');
    // 干声语料：从歌里拆 / 自己的录音清洗 / 已经干净只切段
  const [dMode, setDMode] = useState<'song' | 'clean' | 'slice'>('song');
  // 选的歌也记住：切窗口/关训练页回来不丢（之前只存了干声目录）
  const [dSrc, setDSrc] = useState(() => {
    try { return localStorage.getItem('dsh-xiaoman-cover.songsrc') ?? ''; } catch { return ''; }
  });
  useEffect(() => {
    try { localStorage.setItem('dsh-xiaoman-cover.songsrc', dSrc); } catch { /* 存不了就算了 */ }
  }, [dSrc]);
  const [dOut, setDOut] = useState('');
  const [dJob, setDJob] = useState<{ state: string; step: string; segs: number; out: string; error?: string; index?: number; total?: number; name?: string } | null>(null);
  const [dBusy, setDBusy] = useState(false);
  // 目录选择：源文件夹 / 干声目录 / 模型保存位置
  const [pick, setPick] = useState<null | { kind: 'src' | 'dataset' | 'model'; title: string; hint?: string }>(null);
  const [outRoot, setOutRoot] = useState('');
  const prettyPack = (id: string) => {
    const m = /_(\d+)x(\d+)_(\d+)x(\d+)$/.exec(id);
    return m ? m[4] + '×' + m[3] + '（结构 ' + m[1] + '×' + m[2] + '_' + m[3] + '×' + m[4] + '）' : id;
  };
  const fmtSize = (n: number) => (n >= 1e9 ? (n / 1e9).toFixed(2) + ' GB' : Math.round(n / 1e6) + ' MB');
  const loadPacks = () => fetch(BASE + '/pretrain').then((r) => r.json()).then((r) => {
    if (!r.ok) return;
    setPacks(r.packs ?? []);
    setPSel((v) => v || r.current || '');
  }).catch(() => {});
  const pickPack = async (id: string) => {
    setPSel(id);
    await post('settings', { pretrainModel: id });
  };
  const dlPack = async (id: string) => {
    if (pBusy) return;
    setPBusy(id);
    setMsg('开始下载底模：' + prettyPack(id) + '，下完自动接上');
    try {
      const r = await post('pretrain-download', { id });
      if (!r.ok) { setMsg('没开始下载：' + r.error); return; }
      for (let i = 0; i < 600; i += 1) {
        await new Promise((done) => setTimeout(done, 3000));
        const st = await fetch(BASE + '/pretrain').then((x) => x.json()).catch(() => null);
        const pack = (st?.packs ?? []).find((p: any) => p.id === id);
        setPacks(st?.packs ?? []);
        if (pack?.ready) { setMsg('底模装好了：' + prettyPack(id)); return; }
      }
      setMsg('底模还在下（可以关掉这里，后台继续）');
    } finally { setPBusy(''); }
  };
  useEffect(() => { void loadPacks(); }, []);
    const loadCorpus = () => fetch(BASE + '/dataset').then((r) => r.json()).then((r) => {
    if (!r.ok) return;
    setDJob(r.job ?? null);
    // 页面刷新过也要能接着训：上次拆完的目录自动填回去
    if (r.job?.state === 'done' && r.job.out) setDir((v) => v || r.job.out);
  }).catch(() => {});
  useEffect(() => {
    void loadCorpus();
    const t = window.setInterval(() => { void loadCorpus(); }, dJob?.state === 'running' ? 2000 : 6000);
    return () => window.clearInterval(t);
  }, [dJob?.state]);
  const startCorpus = async () => {
    if (dBusy) return;
    if (!dSrc.trim()) { setMsg(dMode === 'song' ? '先填一个音频文件的路径' : '先填录音目录的路径'); return; }
    setDBusy(true); setMsg('开始处理……');
    try {
      const lines = dSrc.split(/\r?\n/).map((x) => x.trim()).filter(Boolean);
      const r = await post('dataset-start', { mode: dMode, src: lines, out: dOut.trim() || undefined });
      setMsg(r.ok ? '开始处理了，下面看进度' : '没开始：' + r.error);
      if (r.ok && r.job?.out) setDOut(r.job.out);
      void loadCorpus();
    } finally { setDBusy(false); }
  };
  const timer = useRef(0);
  const load = () => fetch(BASE + '/train').then((r) => r.json()).then((r) => {
    if (r.ok) { setJobs(r.jobs ?? []); setErr(''); } else setErr('训练状态读不到');
  }).catch(() => setErr('训练状态读不到'));
  useEffect(() => {
    void load();
    const tick = () => { void load(); timer.current = window.setTimeout(tick, jobs.length ? 2000 : 5000); };
    timer.current = window.setTimeout(tick, 2000);
    return () => window.clearTimeout(timer.current);
  }, [jobs.length]);
  const start = async () => {
    if (starting) return;
    setStarting(true);
    try {
      // 一次点完：给了歌曲文件夹就先拆干声，拆完直接开始训练；已经选好干声目录就跳过第一步
      let dataset = dir.trim();
      if (!dataset && dSrc.trim()) {
        const lines = dSrc.split(/\r?\n/).map((x) => x.trim()).filter(Boolean);
        setMsg('先拆干声：' + lines.length + ' 个位置……');
        const r = await post('dataset-start', { mode: dMode, src: lines, out: dOut.trim() || undefined });
        if (!r.ok) { setMsg('没开始：' + r.error); return; }
        for (;;) {
          await new Promise((done) => setTimeout(done, 2500));
          const st = await fetch(BASE + '/dataset').then((x) => x.json()).catch(() => null);
          const cj = st?.job;
          if (!cj) continue;
          if (cj.state === 'done') { dataset = cj.out; setDir(cj.out); setDOut(cj.out); break; }
          if (cj.state === 'failed') { setMsg('拆干声失败：' + (cj.error ?? '看下面的日志')); return; }
        }
      }
      if (!dataset) { setMsg('先选歌曲文件夹，或者选一个已经切好的干声目录'); return; }
      setMsg('开始训练……');
      const r = await post('train-start', { datasetDir: dataset, name: name.trim() || undefined, outDir: outRoot.trim() || undefined, epochs: Math.max(20, Math.min(2000, Math.round(epochs))), f0Min: Math.max(30, Math.min(300, Math.round(f0Min))), f0Max: Math.max(200, Math.min(2000, Math.round(f0Max))) });
      setMsg(r.ok ? '开始了：' + r.job.name + '（后台跑，进度下面看）' : '没开始：' + r.error);
      void load();
    } finally { setStarting(false); }
  };
  const j = jobs[jobs.length - 1];
  const stateText = j ? (TRAIN_STATE[j.state] ?? j.state) : '';
  return (
    <section className="xm-panel" id="xm-train-card">
      <div className="xm-panel-h xm-train-head" onClick={() => setOpen((v) => !v)}>
        <span>训练音色模型{j ? ' · ' + stateText : ''}{j && j.state === 'done' ? '（' + (j.label ?? '').replace(/^练好了：/, '') + '，已经可以开始学歌）' : ''}</span>
        <span className="xm-sub xm-toggle" style={{ margin: 0 }}>{open ? '收起' : '展开'}</span>
      </div>
      {open ? (
        <>
          <div className="xm-sub">给她一段干净的干声：可以从歌里拆出来，也可以直接选手机录音/清唱/朗读（至少 3 个 wav）。用官方 DDSP-SVC 6.3 在这台电脑上训。要显卡：N 卡、A 卡都能跑；没独立显卡不建议训（要几个小时）。</div>

          <div className="xm-corpus">
            <div className="xm-corpus-h" style={{ cursor: 'pointer', display: 'flex', justifyContent: 'space-between', alignItems: 'center' }} onClick={() => setCorpusOpen((v) => !v)}>
              <span>准备干声语料{dSrc.trim() ? '（已选 ' + dSrc.split(/\r?\n/).filter(Boolean).length + ' 个位置）' : ''}</span>
              <span className="xm-sub xm-toggle" style={{ margin: 0 }}>{corpusOpen ? '收起' : '展开'}</span>
            </div>
            {corpusOpen ? <>
            <div className="xm-corpus-tabs">
              <button className={'xm-btn xm-btn-sm' + (dMode === 'song' ? ' is-on' : '')} onClick={() => setDMode('song')}>从歌曲拆</button>
              <button className={'xm-btn xm-btn-sm' + (dMode === 'clean' ? ' is-on' : '')} onClick={() => setDMode('clean')}>录音去混响</button>
              <button className={'xm-btn xm-btn-sm' + (dMode === 'slice' ? ' is-on' : '')} onClick={() => setDMode('slice')}>只切段</button>
            </div>
            <div className="xm-sub" style={{ marginTop: 6 }}>
              {dMode === 'song'
                ? '一条走推荐链路：六轨分离 → 拆主唱 → 去混响，再切成 2–12 秒的小段。一首约 3 分钟，显卡越好越快。'
                : dMode === 'clean'
                  ? '给一份自己录的干声：先去掉房间混响，再切段。房混重、有回声的录音用它。'
                  : '录音已经够干净：只按 2–12 秒切段，不做任何处理。'}
            </div>
            <div className="xm-row" style={{ marginTop: 8 }}>
              <button className="xm-btn xm-btn-sm" onClick={() => setPick({ kind: 'src', title: dMode === 'song' ? '选要处理的歌（可以勾多首）' : '选录音文件或文件夹', hint: dMode === 'song' ? '勾选要拆干的歌，或在文件夹里点「选文件夹」；别把整个音乐库倒进来' : '勾选录音的 wav/mp3/flac，或点「选文件夹」整个目录一起处理' })}>{dMode === 'song' ? '选歌' : '选录音 / 文件夹'}</button>
              <span className="xm-sub xm-path">{dSrc.trim() ? dSrc.split(/\r?\n/).map((x) => x.trim()).filter(Boolean).join(' · ') : '还没选'}</span>
            </div>
            <div className="xm-row" style={{ marginTop: 6 }}>
              <span className="xm-sub xm-path">输出到：{dOut.trim() || '默认（数据目录 / voices/train/corpus-日期）'}</span>
            </div>

            <div className="xm-row" style={{ marginTop: 8 }}>
              <button className="xm-btn xm-btn-sm" disabled={dBusy || !dSrc.trim()} onClick={() => void startCorpus()}>{dBusy ? '处理中…' : '只拆干声（先检查语料）'}</button>
              <span className="xm-sub" style={{ margin: 0 }}>想先看拆得干不干净就点这个；直接点「开始训练」也会自动先拆。</span>
            </div>
            {dJob ? (
              <div className="xm-sub" style={{ marginTop: 8 }}>
                {dJob.state === 'running'
                  ? '正在跑：' + dJob.step + (dJob.total ? '（第 ' + (dJob.index ?? 1) + '/' + dJob.total + ' 个文件）' : '') + (dJob.segs ? '，已切 ' + dJob.segs + ' 段' : '')
                  : dJob.state === 'done'
                    ? '完成：切出 ' + dJob.segs + ' 段，在 ' + dJob.out + '（已经填到下面的训练目录里）'
                    : '没成：' + (dJob.error ?? '看下面的日志')}
              </div>
            ) : null}
            </> : null}

          </div>
          <div className="xm-row" style={{ marginTop: 10 }}>
              <button className="xm-btn xm-btn-sm" onClick={() => setPick({ kind: 'dataset', title: '选训练用的干声目录', hint: '你自己放进去的干声不会被删；从歌拆出来的语料练完可以清掉省空间' })}>选干声目录</button>
              <input className="xm-input xm-path" style={{ flex: 1, minWidth: 0 }} value={dir} onChange={(e) => setDir(e.target.value)} placeholder="留空 = 用最近切好的语料；自己处理好的干声直接填目录，参数用默认就能训" />
            </div>
          <div className="xm-row" style={{ marginTop: 8 }}>
            <span className="xm-sub xm-path">保存位置：{outRoot.trim() || '默认（数据目录里的换声引擎 exp/，训完会自动出现在「她的声音」里）'}</span>
          </div>
          <div className="xm-pretrain">
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginTop: 10, flexWrap: 'wrap' }}>
              <span className="xm-sub" style={{ margin: 0 }}>
                底模：{(() => { const p = packs.find((x) => x.id === pSel); return p ? prettyPack(p.id) + (p.ready ? '（已装 ' + fmtSize(p.size) + '）' : '（未装 ' + fmtSize(p.size) + '）') : '训练从它起步，网络结构自动跟它对齐'; })()}
              </span>
              <button className="xm-btn xm-btn-sm" onClick={() => setPacksOpen((v) => !v)}>{packsOpen ? '收起底模' : '换底模'}</button>
            </div>
            {packsOpen ? <div className="xm-sub" style={{ marginTop: 4 }}>训练从它起步，网络结构自动跟它对齐；没装底模就从零训，几分钟语料容易出杂音。</div> : null}
            {packsOpen ? <div className="xm-packs">
              {packs.map((p) => (
                <div key={p.id} className={'xm-pack' + (p.id === pSel ? ' is-on' : '')} onClick={() => void pickPack(p.id)}>
                  <div className="xm-pack-t">{prettyPack(p.id)}</div>
                  <div className="xm-pack-s">{p.ready ? '已装（' + fmtSize(p.size) + '）' : fmtSize(p.size)}</div>
                  {!p.ready ? (
                    <button className="xm-btn xm-btn-sm xm-pack-dl" disabled={!!pBusy} onClick={(e) => { e.stopPropagation(); void dlPack(p.id); }}>{pBusy === p.id ? '下载中…' : '下载'}</button>
                  ) : null}
                </div>
              ))}
            </div> : null}
          </div>
          <div className="xm-corpus-h" style={{ cursor: 'pointer', marginTop: '12px', display: 'flex', justifyContent: 'space-between', alignItems: 'center' }} onClick={() => setParamsOpen((v) => !v)}>
            <span>训练参数 · {epochs} 轮 · {f0Min}–{f0Max} Hz{name.trim() ? ' · ' + name.trim() : ''}</span>
            <span className="xm-sub xm-toggle" style={{ margin: 0 }}>{paramsOpen ? '收起' : '展开'}</span>
          </div>
          {paramsOpen ? <>
          <div style={{ display: 'flex', gap: 8, marginTop: 8, alignItems: 'center' }}>
            <input className="xm-input" value={name} onChange={(e) => setName(e.target.value)} placeholder="模型名（可选，建议用英文/数字）" title="建议英文或数字：中文名有些环境会撞编码问题，起名 voice-1 这种最稳" style={{ flex: 1 }} />
            <span className="xm-sub" style={{ margin: 0 }}>轮数</span>
            <input className="xm-input" type="number" min={20} max={2000} value={epochs} onChange={(e) => setEpochs(Number(e.target.value) || 100)} style={{ width: 76 }} title="每轮 = 训练段数 / batch；段少时别调太大，容易过拟合" />
          </div>
          <div className="xm-sub" style={{ marginTop: 4 }}>建议 200–250 轮（约 2400–3000 步）。太少（如 100 轮）声音会糊、发音像不敢唱；段越多每轮越久，250 段时 100 轮约 20 分钟</div>
          <div className="xm-sub" style={{ marginTop: 4 }}>模型名建议用英文或数字（如 voice-1）；中文名在部分环境会撞编码问题。不起名就自动排 voice-N。</div>
          <div className="xm-row" style={{ marginTop: 6, alignItems: 'center' }}>
            <span className="xm-sub" style={{ margin: 0 }}>音高范围</span>
            <input className="xm-input" type="number" min={30} max={300} value={f0Min} onChange={(e) => setF0Min(Number(e.target.value) || 65)} style={{ width: 70 }} title="最低音高（Hz）" />
            <span className="xm-sub" style={{ margin: 0 }}>–</span>
            <input className="xm-input" type="number" min={200} max={2000} value={f0Max} onChange={(e) => setF0Max(Number(e.target.value) || 800)} style={{ width: 80 }} title="最高音高（Hz）" />
            <span className="xm-sub" style={{ margin: 0 }}>Hz · 普通女声 65–800；有海豚音调到 1300–1400</span>
          </div>
          </> : null}
          <div style={{ display: 'flex', gap: 8, marginTop: 10 }}>
            <button className="xm-btn xm-btn-sm" disabled={starting} onClick={() => void start()}>{starting ? '提交中…' : '开始训练'}</button>
          </div>
          {pick ? <DirPick start={pick.kind === 'src' ? (dSrc.split(/\r?\n/).map((x) => x.trim()).filter(Boolean).pop() ?? '') : pick.kind === 'dataset' ? (dir || '@corpus') : outRoot} title={pick.title} hint={pick.hint} multi={pick.kind === 'src' && dMode === 'song'}
            onPick={(p) => { if (pick.kind === 'src') setDSrc((v) => (v.trim() ? v.replace(/\s+$/, '') + '\n' : '') + p); else if (pick.kind === 'dataset') setDir(p); else setOutRoot(p); setPick(null); }}
            onClose={() => setPick(null)} /> : null}
          {msg ? <div className="xm-sub" style={{ marginTop: 8 }}>{msg}</div> : null}
          {err ? <div className="xm-warn is-bad" style={{ marginTop: 8 }}>{err}</div> : null}
          {j ? (
            <div style={{ marginTop: 10 }}>
              <div className="xm-sub" style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                <span>{j.name}：{stateText} · {j.label}{j.reason ? '（' + j.reason + '）' : ''}</span>
                {j.tail.length ? <button className="xm-btn xm-btn-sm" onClick={() => setLogOpen((v) => !v)}>{logOpen ? '收起日志' : '看日志'}</button> : null}
              </div>
              {j.state === 'training' && j.steps ? (() => {
                const done = Math.max(0, j.step ?? 0);
                const total = j.steps;
                const pct = Math.min(100, Math.round((done / total) * 100));
                const spent = j.trainStartedAt ? (Date.now() - j.trainStartedAt) / 1000 : 0;
                const per = done > 0 ? spent / done : 0;
                const left = done > 0 ? (total - done) * per : 0;
                return (
                  <div style={{ marginTop: 8 }}>
                    <div className="xm-progress"><div className="xm-progress-in" style={{ width: pct + '%' }} /></div>
                    <div className="xm-sub" style={{ marginTop: 4 }}>
                      {pct}% · 第 {done} / {total} 步{done > 0 ? ` · 已跑 ${fmtLeft(spent)}` : ''}{left > 0 ? ` · 还剩${fmtLeft(left)}` : ''}
                    </div>
                    <button className="xm-btn xm-btn-sm" style={{ marginTop: 6 }} onClick={() => { void post('train-stop', {}); void load(); }}>取消训练</button>
                  </div>
                );
              })() : null}
              {j.tail.length && logOpen ? <pre className="xm-tail">{j.tail.slice(-12).join('\n')}</pre> : null}
            </div>
          ) : null}
        </>
      ) : null}
    </section>
  );
}

function DirPick({ start, title, hint, multi, onPick, onClose }: { start: string; title: string; hint?: string; multi?: boolean; onPick: (p: string) => void; onClose: () => void }) {
  const [list, setList] = useState<{ dir: string; parent: string; dirs: string[]; places?: { name: string; path: string; audios: number; dirs: number }[]; files?: { name: string; path: string }[] }>({ dir: '', parent: '', dirs: [] });
  // 多选：从歌曲拆的时候一次勾几首歌（files 是这个目录里的音频文件）
  const [sel, setSel] = useState<string[]>([]);
  const [err, setErr] = useState('');
  const go = (p: string) => fetch(BASE + '/browse?path=' + encodeURIComponent(p)).then((r) => r.json()).then((r) => {
    if (r.ok) { setList({ dir: r.dir, parent: r.parent, dirs: r.dirs ?? [], places: r.places, files: r.files ?? [] }); setErr(''); } else setErr(r.error ?? '读不了这个目录');
  }).catch(() => setErr('连不上插件接口'));
  useEffect(() => { void go(start || '@drives'); }, []);
  const shortName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() || p;
  const atPlaces = !list.dir && (list.places?.length ?? 0) > 0;
  return (
    <div className="xm-overlay">
      <div className="xm-scrim" title="点右上角 ✕ 关闭" />
      <div className="xm-drawer xm-pick">
        <div className="xm-drawer-head">
          <div className="xm-drawer-title">{title}</div>
          <button className="xm-x" onClick={onClose}>✕</button>
        </div>
        {hint ? <div className="xm-sub" style={{ marginTop: 2 }}>{hint}</div> : null}
        {err ? <div className="xm-warn is-bad">{err}</div> : null}
        {atPlaces ? (
          <div className="xm-place-grid">
            {(list.places ?? []).map((p) => (
              <button key={p.path} className="xm-place-card" onClick={() => void go(p.path)}>
                <span className="xm-place-ico">{p.name === '音乐' ? '🎵' : '💽'}</span>
                <span className="xm-place-name">{p.name}</span>
                <span className="xm-place-sub">{p.audios > 0 ? `${p.audios} 首音频` : p.dirs > 0 ? `${p.dirs} 个文件夹` : '空'}</span>
              </button>
            ))}
          </div>
        ) : (
          <>
            <div className="xm-crumb-bar">
              <button className="xm-btn xm-btn-sm" onClick={() => void go(list.parent || '@drives')}>← 返回</button>
              <span className="xm-crumb-now">{shortName(list.dir)}</span>
            </div>
            <div className="xm-pick-grid">
              {list.dirs.map((d) => (
                <button key={d} className="xm-pick-card" onClick={() => void go(d)}>
                  <span>📁</span>
                  <span className="xm-pick-card-name">{shortName(d)}</span>
                </button>
              ))}
            </div>
            {multi && (list.files ?? []).length ? (
              <div className="xm-pick-list" style={{ marginTop: 8 }}>
                {(list.files ?? []).map((f) => {
                  const on = sel.includes(f.path);
                  return (
                    <button key={f.path} className={'xm-pick-item' + (on ? ' is-on' : '')}
                      onClick={() => setSel((v) => (on ? v.filter((x) => x !== f.path) : [...v, f.path]))}>
                      <span className="xm-pick-ico">{on ? '☑' : '☐'}</span>
                      <span>{f.name}</span>
                    </button>
                  );
                })}
              </div>
            ) : null}
            {!list.dirs.length && !(multi && (list.files ?? []).length) ? <div className="xm-sub">{multi ? '这里没有音频文件' : '这里没有子文件夹'}</div> : null}
          </>
        )}
        <div className="xm-pick-foot">
          {!atPlaces ? (
            <button className="xm-btn" onClick={() => onPick(multi ? sel.join('\n') : list.dir)} disabled={multi ? !sel.length : !list.dir}>
              {multi ? (sel.length ? `选这些（${sel.length} 首）` : '先勾选歌') : '就放这里'}
            </button>
          ) : null}
          <button className="xm-btn xm-btn-sm" onClick={onClose}>取消</button>
        </div>
      </div>
    </div>
  );
}

const STEP_LIB: Array<{ id: string; name: string; required?: boolean; needs?: string[] }> = [
  { id: 'load', name: '取音频', required: true },
  { id: 'separate', name: '分离人声', required: true, needs: ['load'] },
  { id: 'karaoke', name: '拆主唱', needs: ['separate'] },
  { id: 'dereverb', name: '去混响', needs: ['karaoke'] },
  { id: 'lyrics', name: '对歌词', needs: ['dereverb'] },
  { id: 'opentune', name: 'OpenTune 修音准', needs: ['convert'] },
  { id: 'pitch', name: '修音高', needs: ['dereverb'] },
  { id: 'key', name: '定调', needs: ['pitch'] },
  { id: 'convert', name: '换成她的声音', required: true, needs: ['dereverb', 'key'] },
  { id: 'analyze', name: '段落分析', needs: ['convert'] },
  { id: 'mix', name: '混音', required: true, needs: ['convert', 'separate'] },
  { id: 'denoise', name: '降噪', needs: ['convert'] },
  { id: 'deess', name: '去齿音', needs: ['convert'] },
  { id: 'enhance', name: '人声增强', needs: ['convert'] },
  { id: 'loudnorm', name: '响度统一', needs: ['mix'] },
];
const stepNeeds = (id: string) => STEP_LIB.find((x) => x.id === id)?.needs ?? [];
const chainOk = (ids: string[]) => ids.every((id, i) => stepNeeds(id).every((n) => !ids.includes(n) || ids.indexOf(n) < i));
const stepName = (id: string) => STEP_LIB.find((x) => x.id === id)?.name ?? id;

const PATH_FIELDS: Array<{ key: string; label: string; hint: string }> = [
  { key: 'msstPython', label: '分离用的 python', hint: '留空 = 数据目录/msst 的 torch 环境' },
  { key: 'msstHome', label: '分离模型目录', hint: '留空 = 数据目录/msst' },
  { key: 'logicCkpt', label: '六轨分离权重', hint: 'logic_roformer.pt' },
  { key: 'logicCfg', label: '六轨分离配置', hint: 'logic_pro_config_v1.yaml' },
  { key: 'karaCkpt', label: '拆主唱权重', hint: '默认 bs_roformer_karaoke_frazer_becruily.ckpt（也可填旧版 becruily）' },
  { key: 'karaCfg', label: '拆主唱配置', hint: 'config_karaoke_frazer_becruily.yaml' },
  { key: 'dereverbCkpt', label: '去混响权重', hint: 'dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt' },
  { key: 'dereverbCfg', label: '去混响配置', hint: 'dereverb_mel_band_roformer_anvuew.yaml' },
  { key: 'svcUrl', label: '换声桥地址', hint: '空 = http://127.0.0.1:9881' },
  { key: 'asrCli', label: 'ASR 程序', hint: '留空 = 数据目录/asr/' },
  { key: 'asrModel', label: 'ASR 模型', hint: 'qwen3-asr-1.7b-q8_0.gguf' },
  { key: 'asrAligner', label: '对时间模型', hint: 'qwen3-forced-aligner-0.6b-q8_0.gguf' },
  { key: 'whisperCli', label: 'Whisper 程序（兜底）', hint: 'whisper-cli.exe' },
  { key: 'whisperGgml', label: 'Whisper 模型（兜底）', hint: 'ggml-large-v3.bin' },
  { key: 'msstEntry', label: '启动脚本', hint: '留空用包里自带的 run_msst.py' },
  { key: 'modelsDir', label: '模型目录（货架）', hint: '留空 = 数据目录/models；改完要重启' },
];

function Advanced({ s, reload }: { s: StudioState; reload: () => void }) {
  const [msg, setMsg] = useState('');
  // 混音比例拖动时的临时值（松手才保存，拖动过程中不刷接口）
  const [mixH, setMixH] = useState<number | null>(null);
  const [mixA, setMixA] = useState<number | null>(null);
  const [advOpen, setAdvOpen] = useState(false);
  const [telemetry, setTelemetry] = useState<{ enabled: boolean; sentAt?: string } | null>(null);
  useEffect(() => { fetch(BASE + '/telemetry').then((r) => r.json()).then((r) => setTelemetry(r.telemetry)).catch(() => {}); }, []);
  const toggleTelemetry = (enabled: boolean) => {
    void post('telemetry', { enabled, asked: true }).then((r) => setTelemetry(r.telemetry)).catch(() => {});
  };
  const [openStep, setOpenStep] = useState<Record<string, boolean>>({});
  const [pathOpen, setPathOpen] = useState(false);
  const use = s.recipe.use;
  const setCustom = (patch: Record<string, unknown>) => void post('recipe', { id: 'custom', custom: { ...use, ...patch } }).then(reload);
  const chain = (use.steps as Array<{ id: string }> | undefined)?.length
    ? (use.steps as Array<{ id: string }>).map((x) => x.id)
    : ['load', 'separate', ...(use.karaoke ? ['karaoke'] : []), ...(use.dereverb ? ['dereverb'] : []), ...(use.pitch ? ['pitch'] : []), 'key', 'convert', ...(use.opentune ? ['opentune'] : []), 'analyze', 'mix', 'lyrics'];
  const saveChain = (ids: string[]) => {
    const patch: Record<string, unknown> = { steps: ids.map((id) => ({ id })) };
    for (const id of ['karaoke', 'dereverb']) {
      if (ids.includes(id) && !use[id]) {
        const m = s.models.find((x) => x.step === id && x.installed) ?? s.models.find((x) => x.step === id);
        if (m) patch[id] = m.id;
      }
    }
    if (ids.includes('pitch') && !use.pitch) patch.pitch = true;
    setCustom(patch);
    setMsg('链路已保存：下次学歌按新顺序，不用重启');
  };
  const move = (i: number, d: number) => {
    const j = i + d;
    if (j < 0 || j >= chain.length) return;
    const next = [...chain];
    [next[i], next[j]] = [next[j], next[i]];
    // 顺序由依赖决定：换完只要还有步骤排在它依赖的前面，就不让换（不然换声会直接跑不起来）
    if (!chainOk(next)) { setNote('换不了：这一步要排在它依赖的步骤后面，反过来唱不了'); return; }
    setNote('');
    saveChain(next);
  };
  const applyStep = (id: string, value: unknown) => {
    const patch: Record<string, unknown> = { [id]: value };
    const on = !!value;
    if (!on && chain.includes(id)) {
      const next = chain.filter((x) => x !== id);
      if (!chainOk(next)) { setNote('去不掉：后面有步骤要「' + stepName(id) + '」的结果'); return; }
      patch.steps = next.map((x) => ({ id: x }));
    }
    if (on && !chain.includes(id)) {
      // 插到它所有依赖的后面；别人加优化步骤也一样，按 needs 放，不靠猜
      let at = 0;
      for (const n of stepNeeds(id)) {
        const k = chain.indexOf(n);
        if (k >= 0) at = Math.max(at, k + 1);
      }
      const next = [...chain];
      next.splice(at, 0, id);
      if (!chainOk(next)) { setNote('加不进去：它依赖的步骤不在链路里'); return; }
      patch.steps = next.map((x) => ({ id: x }));
    }
    setNote('');
    setCustom(patch);
  };
  const candidates = STEP_LIB.filter((d) => !chain.includes(d.id));
  const stepText = (id: string, val: unknown): string => {
    if (id === 'pitch') return val ? '开' : '关';
    if (id === 'convert') {
      const st = (use as { svc?: { step?: number } }).svc?.step;
      const fast = use.separate !== 'logic-roformer';
      return 'SVC 桥 · ' + (st ? st + ' 步' : fast ? '25 步' : '50 步');
    }
    if (id === 'lyrics') return s.asr?.route === 'qwen' ? 'Qwen3-ASR（Whisper 兜底）' : s.asr?.route === 'whisper-cpp' ? 'Whisper（兜底）' : '还没装听词组件';
    if (id === 'key') return typeof val === 'number' ? '定 ' + val + ' 半音' : val === 'none' ? '不移调' : '自动';
    const opts = s.models.filter((m) => m.step === id);
    if (!opts.length) return id === 'convert' ? 'SVC 桥' : id === 'load' ? '从本地或搜索' : id === 'analyze' ? '自动' : '—';
    if (!val) return '关掉';
    const m = opts.find((x) => x.id === val);
    return m ? cleanName(m.name) : String(val);
  };
  const [v, setV] = useState<Record<string, string>>({});
  const [ckpt, setCkpt] = useState('');
  const [note, setNote] = useState('');
  const inited = useRef(false);
  useEffect(() => {
    if (inited.current || !s.paths) return;
    inited.current = true;
    // 把默认路径直接填进输入框：用户能看到去哪找模型、能改，保存后链路就用这份
    const d = s.pathDefaults ?? {};
    const merged: Record<string, string> = { ...(s.paths ?? {}) };
    for (const k of Object.keys(d)) if (!String(merged[k] ?? '').trim()) merged[k] = d[k];
    setV(merged);
    setCkpt(s.paths?.svcCkpt ?? '');
  }, [s.paths]);
  const save = async () => {
    setNote('在存……');
    const rest = { ...v };
    delete rest.svcCkpt;
    const r = await post('settings', { paths: rest });
    setNote(r.ok ? '路径存好了，下一首学歌就用这些' : (r.error ?? '没存上'));
    reload();
  };
  const useCkpt = async () => {
    if (!ckpt.trim()) { setNote('先填训练出来的 .pt 路径'); return; }
    setNote('在换……桥会在后台重新加载模型，第一次约半分钟');
    const r = await post('svc-model', { path: ckpt.trim() });
    setNote(r.ok ? '桥换好了，下一次学歌就用这个音色' : (r.error ?? '没换成'));
    reload();
  };
  return (
    <div className="xm-panel xm-adv-embedded">
      <div className="xm-panel-h xm-train-head" onClick={() => setAdvOpen((x) => !x)}>
        <span>高级设置：链路步骤、路径</span>
        <span className="xm-sub xm-toggle" style={{ margin: 0 }}>{advOpen ? '收起' : '展开'}</span>
      </div>
      {advOpen ? (
        <>
          <div className="xm-sub">链路：每一步的顺序和用哪个模型。加减只改链路，换配方就回到推荐路线。</div>
          <div className="xm-chain">
            {chain.map((id, i) => {
              const def = STEP_LIB.find((x) => x.id === id) ?? { id, name: id };
              const options = s.models.filter((m) => m.step === id);
              const val = use[id];
              return (
                <div key={id} className="xm-link" onClick={() => { if (id === 'pitch' || id === 'key' || id === 'convert' || options.length || def.required !== true) setOpenStep((o) => ({ ...o, [id]: !o[id] })); }}>
                  <span className="xm-link-n">{i + 1}</span>
                  <span className="xm-link-name">{def.name}</span>
                  {!openStep[id] ? <span className="xm-link-now">{stepText(id, val)}</span> : null}
                  <span className="xm-link-ctl" style={{ display: openStep[id] ? undefined : 'none' }} onClick={(e) => e.stopPropagation()}>
                    {id === 'pitch' ? (
                      <label className="xm-switch"><input type="checkbox" checked={!!val} onChange={(e) => applyStep('pitch', e.target.checked)} /><i /></label>
                    ) : id === 'key' ? (
                      <span className="xm-key">
                        <select value={typeof val === 'number' ? 'fixed' : String(val || 'auto')} onChange={(e) => setCustom({ key: e.target.value === 'fixed' ? 0 : e.target.value })}>
                          <option value="auto">自动挑她舒服的调</option>
                          <option value="none">不移调</option>
                          <option value="fixed">自己定</option>
                        </select>
                        {typeof val === 'number' ? <input className="xm-input xm-num" type="number" min={-6} max={6} value={val} onChange={(e) => setCustom({ key: Math.max(-6, Math.min(6, Number(e.target.value) || 0)) })} /> : null}
                      </span>
                    ) : options.length ? (
                      <select value={val ? String(val) : ''} onChange={(e) => applyStep(id, e.target.value || null)}>
                        {def.required ? null : <option value="">关掉</option>}
                        {options.map((m) => <option key={m.id} value={m.id}>{cleanName(m.name)}{m.installed ? '' : '（要下 ' + gb(m.bytes) + '）'}</option>)}
                      </select>
                    ) : def.required !== true ? (
                      <button className="xm-mini-btn" onClick={() => applyStep(id, false)}>去掉这一步</button>
                    ) : <span className="xm-link-fixed">{id === 'convert' ? (
                      <span className="xm-key">SVC 桥 ·
                        <select value={String(((use as { svc?: { step?: number } }).svc?.step) ?? '')} onChange={(e) => setCustom({ svc: { ...((use as { svc?: { step?: number; chunkSec?: number } }).svc), step: e.target.value ? Number(e.target.value) : undefined } })}>
                          <option value="">跟随配方（推荐 50 / 快速 25）</option>
                          <option value="50">50 步（更细，慢）</option>
                          <option value="25">25 步（更快，略薄）</option>
                        </select>
                      </span>
                    ) : id === 'load' ? '从本地或搜索' : '—'}</span>}
                  </span>
                </div>
              );
            })}
            <div className="xm-chain-add">
              <select defaultValue="" onChange={(e) => {
                const id = e.target.value;
                if (!id) return;
                const m = s.models.find((x) => x.step === id && x.installed) ?? s.models.find((x) => x.step === id);
                applyStep(id, id === 'pitch' ? true : (m ? m.id : true));
                e.currentTarget.value = '';
              }}>
                <option value="">＋ 加一步……</option>
                {candidates.map((d) => <option key={d.id} value={d.id}>{d.name}</option>)}
              </select>
            </div>
          </div>

          <div className="xm-panel-h xm-train-head" style={{ marginTop: 16 }}>
            <span>音高提取</span>
            <span className="xm-sub" style={{ margin: 0 }}>{s.pitchEngine === 'rmvpe' ? 'RMVPE（更稳）' : 'FCPE（快）'}</span>
          </div>
          <div className="xm-sub">换声时听她唱的音高用什么。FCPE 快、够用；RMVPE 八度错少一半，第一次要多下 368MB 模型。</div>
          <div className="xm-row" style={{ marginTop: 8 }}>
            <select className="xm-input" value={s.pitchEngine ?? 'fcpe'} onChange={(e) => {
              const v = e.target.value;
              void post('settings', { pitchEngine: v }).then((r) => { if (r.ok) reload(); else setNote(r.error ?? '没存上'); });
            }}>
              <option value="fcpe">FCPE（快，默认）</option>
              <option value="rmvpe">RMVPE（稳，少八度错）</option>
            </select>
          </div>
          <div className="xm-sub">改完要<b>重启软件端</b>才生效（换声桥会按新的方式重开）；选 RMVPE 时下次一键准备会补下模型。</div>

          <div className="xm-panel-h xm-train-head" style={{ marginTop: 16 }}>
            <span>混音比例</span>
            <span className="xm-sub" style={{ margin: 0 }}>伴唱 {Math.round((mixH ?? s.harmonyMix ?? 0.6) * 100)}% · 伴奏 {Math.round((mixA ?? s.accompanimentMix ?? 0.9) * 100)}%</span>
          </div>
          <div className="xm-sub">伴唱是原曲里的和声（原唱的声音），不换声。0 = 不要和声；伴奏相对人声：人声 1、伴奏 0.9 时人声略突出。改完下一首学歌生效。</div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginTop: 10 }}>
            <span style={{ width: 40, fontSize: 12 }}>伴唱</span>
            <input type="range" min={0} max={1} step={0.05} style={{ flex: 1 }} value={mixH ?? s.harmonyMix ?? 0.6}
              onChange={(e) => setMixH(Number(e.target.value))}
              onPointerUp={(e) => { const v2 = (e.target as HTMLInputElement).value; void post('settings', { harmonyMix: Number(v2) }).then((r) => { if (r.ok) { setMixH(null); reload(); } else setNote(r.error ?? '没存上'); }); }} />
            <input className="xm-input xm-num" type="number" min={0} max={1} step={0.05} value={mixH ?? s.harmonyMix ?? 0.6}
              onChange={(e) => setMixH(Math.max(0, Math.min(1, Number(e.target.value) || 0)))}
              onBlur={(e) => { const v2 = Math.max(0, Math.min(1, Number(e.target.value) || 0)); void post('settings', { harmonyMix: v2 }).then((r) => { if (r.ok) { setMixH(null); reload(); } else setNote(r.error ?? '没存上'); }); }} />
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginTop: 6 }}>
            <span style={{ width: 40, fontSize: 12 }}>伴奏</span>
            <input type="range" min={0} max={1.5} step={0.05} style={{ flex: 1 }} value={mixA ?? s.accompanimentMix ?? 0.9}
              onChange={(e) => setMixA(Number(e.target.value))}
              onPointerUp={(e) => { const v2 = (e.target as HTMLInputElement).value; void post('settings', { accompanimentMix: Number(v2) }).then((r) => { if (r.ok) { setMixA(null); reload(); } else setNote(r.error ?? '没存上'); }); }} />
            <input className="xm-input xm-num" type="number" min={0} max={1.5} step={0.05} value={mixA ?? s.accompanimentMix ?? 0.9}
              onChange={(e) => setMixA(Math.max(0, Math.min(1.5, Number(e.target.value) || 0)))}
              onBlur={(e) => { const v2 = Math.max(0, Math.min(1.5, Number(e.target.value) || 0)); void post('settings', { accompanimentMix: v2 }).then((r) => { if (r.ok) { setMixA(null); reload(); } else setNote(r.error ?? '没存上'); }); }} />
          </div>

          <div className="xm-panel-h xm-train-head" style={{ marginTop: 16 }} onClick={() => setPathOpen((x) => !x)}>
            <span>路径</span>
            <span className="xm-sub xm-toggle" style={{ margin: 0 }}>{pathOpen ? '收起' : '展开'}</span>
          </div>
          {pathOpen ? (<>
            <div className="xm-sub">一般不用填：留空就是插件自己装好的位置。下面已经填的是实际会用到的路径。</div>
            <div className="xm-sub" style={{ lineHeight: 1.7 }}>
              模型都在这几处：分离权重 <code>{s.pathDefaults?.msstHome ?? ''}/pretrain</code>、分离配置 <code>{s.pathDefaults?.msstHome ?? ''}/configs</code>、货架其他模型 <code>{s.pathDefaults?.modelsDir ?? ''}</code>。
            </div>
            <div className="xm-row" style={{ marginTop: 8, gap: 8 }}>
              <button className="xm-btn xm-btn-sm" onClick={() => void post('open-dir', { which: 'pretrain' })}>打开分离权重目录</button>
              <button className="xm-btn xm-btn-sm" onClick={() => void post('open-dir', { which: 'models' })}>打开货架模型目录</button>
            </div>
            {PATH_FIELDS.map((f) => (
              <label key={f.key} className="xm-path-row">
                <span>{f.label}</span>
                <input className="xm-input" value={v[f.key] ?? ''} placeholder={s.pathDefaults?.[f.key] ?? f.hint} onChange={(e) => setV({ ...v, [f.key]: e.target.value })} />
              </label>
            ))}
            <button className="xm-btn xm-btn-sm xm-btn-primary" style={{ marginTop: 8 }} onClick={() => void save()}>保存路径</button>
          </>) : null}

          <div className="xm-panel-h" style={{ marginTop: 16 }}>匿名安装统计</div>
      <div className="xm-sub">
        默认关。打开后只发一次：给计数器加一，不带任何能认出你的东西（没有机器码、路径、账号、版本）。想停就关掉，之后永远不发。
        {telemetry?.sentAt ? ' 已经发过这一次。' : ''}
      </div>
      <div className="xm-row" style={{ marginTop: 8 }}>
        <label className="xm-switch">
          <input type="checkbox" checked={!!telemetry?.enabled} onChange={(e) => toggleTelemetry(e.target.checked)} />
          <i />
        </label>
        <span className="xm-sub" style={{ margin: 0 }}>{telemetry?.enabled ? '开' : '关'}</span>
      </div>
        </>
      ) : null}
      {msg ? <div className="xm-sub">{msg}</div> : null}
    </div>
  );
}

export function StudioSheet({ onClose, focus, embedded }: { onClose: () => void; focus?: 'train' | null; embedded?: boolean }) {
  const [s, setS] = useState<StudioState | null>(null);
  // 一键准备刚跑完（自检通过）就自动回到歌库：不用再手动关这个页面
  const wasPreparing = useRef(false);
  useEffect(() => {
    if (s?.preparing) wasPreparing.current = true;
    if (wasPreparing.current && s && !s.preparing && s.ready) { wasPreparing.current = false; onClose(); }
  }, [s?.preparing, s?.ready]);
  const [err, setErr] = useState('');
  const [msg, setMsg] = useState('');
  const [prepBusy, setPrepBusy] = useState(false);
  // 配方明细的展开状态也记住（不自动折叠）
  const [detailOpen, setDetailOpen] = useState(() => {
    try { return localStorage.getItem('dsh-xiaoman-cover.detail') === '1'; } catch { return false; }
  });
  useEffect(() => {
    try { localStorage.setItem('dsh-xiaoman-cover.detail', detailOpen ? '1' : '0'); } catch { /* 存不了就收起 */ }
  }, [detailOpen]);
  const [importing, setImporting] = useState(false);
  const [vPick, setVPick] = useState<null | { dir: string; parent: string; dirs: string[]; files: { name: string; path: string }[] }>(null);
  const [installDir, setInstallDir] = useState('');
  const normalizeDir = () => {
    const v = installDir.trim();
    if (/^[A-Za-z]:[\\/]?$/.test(v)) setInstallDir(v.replace(/[\\/]+$/, '') + '/DSH-唱歌');
  };
  useEffect(() => { if (s?.paths) setInstallDir(s.paths.installDir ?? ''); }, [s?.paths?.installDir]);
  // 从歌库点「训练」进来：等设置加载出来，直接滚到训练卡片
  useEffect(() => {
    if (focus !== 'train' || !s) return;
    const t = window.setTimeout(() => document.getElementById('xm-train-card')?.scrollIntoView({ block: 'start', behavior: 'smooth' }), 120);
    return () => window.clearTimeout(t);
  }, [focus, s]);
  const [shelfOpen, setShelfOpen] = useState(false);
  const [shelfGroups, setShelfGroups] = useState<Record<string, boolean>>({});   // 每组默认折叠
  // 换声桥直接加载某个 .pt（桥只认它自己的 ckpt 目录；这里只是把路径交给桥并记住）
  const [ckptPath, setCkptPath] = useState('');
  const [ckptNote, setCkptNote] = useState('');
  const useBridgeCkpt = async () => {
    if (!ckptPath.trim()) { setCkptNote('先填一个 .pt 的绝对路径'); return; }
    setCkptNote('在换……桥会在后台重新加载模型');
    try {
      const r = await post('svc-model', { path: ckptPath.trim() });
      setCkptNote(r.ok ? '桥换好了，下一首学歌就用这个音色' : (r.error ?? '没换成'));
    } catch { setCkptNote('没连上插件接口'); }
  };
  const timer = useRef(0);

  // 2026-12-14: 版本检查（设置页显示插件有新版本的提示；查 npm 最新版，走插件路由 /update）
  const [ver, setVer] = useState<{ local: string; latest: string | null; update: boolean } | null>(null);
  useEffect(() => {
    fetch(BASE + '/update').then((r) => r.json()).then((r) => {
      if (r.ok) setVer({ local: String(r.local || ''), latest: r.latest ? String(r.latest) : null, update: !!r.update });
    }).catch(() => {});
  }, []);

  const load = () => {
    fetch(BASE + '/studio').then((r) => r.json()).then((r) => {
      if (r.ok) { setS(r); setErr(''); } else setErr('读不到设置，等一下重试');
    }).catch(() => setErr('连不上插件接口'));
  };

  // 打开设置页时把桥正在用的模型收进声音列表：只做一次，不跟 2 秒轮询（轮询里做重 IO 会把 1GB 模型反复复制）
  useEffect(() => { void post('voice-sync', {}).then(() => void load()).catch(() => {}); }, []);

  useEffect(() => {
    void load();
    const tick = () => { void load(); timer.current = window.setTimeout(tick, 2000); };
    timer.current = window.setTimeout(tick, 1500);
    return () => window.clearTimeout(timer.current);
  }, []);

  const upload = async (files: FileList | File[] | null) => {
    if (!files?.length) return;
    const pth = Array.from(files).find((f) => /\.(pth|pt)$/i.test(f.name));
    const idx = Array.from(files).find((f) => /\.index$/i.test(f.name));
    if (!pth) { setMsg('要一个声音模型：DDSP-SVC 6.3 练出来的 .pt'); return; }
    const localPath = (pth as File & { path?: string }).path;
    if (localPath) { void importPath(localPath); return; }
    setMsg('正在导入 ' + pth.name + '……');
    const up = (f: File, kind: string, id?: string) => fetch(BASE + '/voice?kind=' + kind + '&name=' + encodeURIComponent(f.name) + (id ? '&id=' + id : ''), { method: 'POST', body: f }).then((r) => r.json());
    const a = await up(pth, 'model');
    if (!a.ok) { setMsg('导入失败：' + a.error); return; }
    if (idx) await up(idx, 'index', a.id);
    setMsg('导入好了：' + pth.name.replace(/\.(pth|pt)$/i, ''));
    void load();
  };

  const openVPick = (p?: string) => {
    // 没指定就回到上次选过的目录（第一次才落到系统默认，省得每次从头翻）
    let start = p ?? '';
    if (!start) { try { start = localStorage.getItem('dsh-xiaoman-cover.voiceDir') ?? ''; } catch { /* ignore */ } }
    if (!start) start = '@drives';
    const url = BASE + '/browse?path=' + encodeURIComponent(start) + '&ext=pt,pth,index';
    fetch(url).then((r) => r.json()).then((r) => { if (r.ok) setVPick({ dir: r.dir, parent: r.parent, dirs: r.dirs ?? [], files: r.files ?? [] }); else setMsg(r.error ?? '读不了这个目录'); }).catch(() => setMsg('连不上插件接口'));
  };
  const importPath = async (pth: string) => {
    const raw = String(pth ?? '').trim().replace(/^["']|["']$/g, '');
    if (!raw) return;
    setImporting(true);
    setMsg('正在从本机导入……');
    try {
      const chk = await post('voice-check', { path: raw }).catch(() => null);
      const kind = String(chk?.kind ?? 'unknown');
      if (kind === 'rvc' || kind === 'sovits') {
        setMsg((kind === 'rvc' ? '没导入：这个像 RVC 的模型' : '没导入：这个像 SoVITS 的模型') + '，DDSP 换声引擎加载不了。要用这个音色，得拿它的干声重新训练一版 DDSP-SVC。');
        return;
      }
      if (kind === 'unreadable') { setMsg('没导入：读不出这个模型的结构，可能不是 DDSP-SVC 的 .pt。'); return; }
      const r = await post('voice-import', { path: raw });
      if (!r.ok) { setMsg('导入失败：' + (r.error ?? '路径不对，或者不是 DDSP-SVC 的 .pt')); return; }
      if (kind === 'unknown') setMsg('导入了，但没认出模型结构，不确定能不能换声；不行就用干声重训一版。');
      else setMsg('导入好了：' + raw.split(/[\\/]/).pop());
      void load();
    } catch (e) {
      setMsg('导入失败：' + String((e as Error)?.message ?? e));
    } finally {
      setImporting(false);
    }
  };

  const needBytes = (s?.needs ?? []).reduce((sum, n) => sum + (n.bytes ?? 0), 0);
  const downloading = s?.models.filter((m) => m.downloading) ?? [];

  return (
    <div className={'xm-overlay' + (embedded ? ' is-embedded' : '')}>
      <div className="xm-scrim" title="点右上角 ✕ 关闭" />
      <div className="xm-drawer xm-studio">
        <div className="xm-drawer-head">
          <div className="xm-drawer-title">学歌设置</div>
          <div className="xm-drawer-sub" style={{ margin: 0 }}>{ver?.local ? `v${ver.local} · ` : ''}{s ? (s.ready ? '一切就绪，可以学歌了' : '还缺：' + s.needs.map((n) => n.name).join('、')) : '……'}</div>
          <button className="xm-x" onClick={onClose}>✕</button>
        </div>
        {err ? <div className="xm-warn is-bad">{err}</div> : null}
        {ver?.update ? (
          <div className="xm-warn is-tip" style={{ marginTop: 0, marginBottom: 10 }}>
            插件有新版本 <b>{ver.latest}</b>（当前 {ver.local}）：去插件市场点更新，或用 npm 装最新版（npm install dsh-xiaoman-cover）。
          </div>
        ) : null}

        {s ? (
        <section className="xm-panel">
          <div className="xm-panel-h" style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span>配方</span>
            <span style={{ marginLeft: 'auto' }}>
              {s.needs.length ? (
                s.preparing ? (
                  <span className="xm-sub" style={{ margin: 0 }}>正在准备…（后台继续）</span>
                ) : (
                  s.ready ? <button className="xm-btn xm-btn-sm" disabled={prepBusy} onClick={() => { if (prepBusy) return; setPrepBusy(true); void post('prepare', {}).then(() => setTimeout(load, 500)); setTimeout(() => setPrepBusy(false), 3000); }}>补装缺的（{s.needs.length} 项，约 {gb(needBytes)}）</button> : null
                )
              ) : (
                <span className="xm-sub" style={{ margin: 0 }}>要装的都装好了</span>
              )}
            </span>
          </div>
          <div className="xm-seg">
            {s?.recipes.map((r) => (
              <button key={r.id} className={r.id === s?.recipe.id ? 'is-on' : ''} onClick={() => { void post('recipe', r.id === 'custom' ? { id: 'custom', custom: r.use } : { id: r.id }).then(load); }} title={r.note}>{r.name}</button>
            ))}
          </div>
          <div className="xm-sub" style={{ marginTop: 8 }}>{s?.recipes.find((r) => r.id === s?.recipe.id)?.note ?? '每一步自己选。'}</div>
            {!s.env.gpu ? (
              <div className="xm-warn" style={{ marginTop: 8 }}>
                没检测到独立显卡（只有核显或没有）。推荐配方最多要下约 15GB，分离和换声都会走 CPU，一首歌要很久。
                {s.recipe.id !== 'light' ? (
                  <button className="xm-btn xm-btn-sm" style={{ marginLeft: 8 }} onClick={() => { void post('recipe', { id: 'light' }).then((r) => { if (r.ok) { setMsg('已换成「轻量」配方，清单会跟着变，重新点一键准备'); void load(); } else setMsg(r.error ?? '没换成'); }); }}>换成轻量配方</button>
                ) : null}
              </div>
            ) : s.env.gpu.vendor === 'amd' && /6\d{3}/.test(s.env.gpu.name) ? (
              <div className="xm-warn" style={{ marginTop: 8 }}>
                显卡是 {s.env.gpu.name}（RDNA2 / 6000 系）。Windows 上的 ROCm 对 RDNA2 是实验性支持，学歌时可能驱动崩溃、甚至电脑重启——先在驱动里把显卡功耗限到 80%、关掉其他程序再学；想稳定跑 GPU 建议换 RDNA3（7000 系）或改用 Linux。
              </div>
            ) : s.env.gpu.memoryMB < 8000 && s.recipe.id !== 'light' ? (
              <div className="xm-warn is-tip" style={{ marginTop: 8 }}>
                显卡是 {s.env.gpu.name}（{Math.round(s.env.gpu.memoryMB / 1024)} GB 显存），推荐配方的六轨分离和换声会吃紧；换成「轻量」更稳（换声 75 秒一段）。
                <button className="xm-btn xm-btn-sm" style={{ marginLeft: 8 }} onClick={() => { void post('recipe', { id: 'light' }).then((r) => { if (r.ok) { setMsg('已换成「轻量」配方，清单会跟着变，重新点一键准备'); void load(); } else setMsg(r.error ?? '没换成'); }); }}>换成轻量配方</button>
              </div>
            ) : null}
            {s.ready ? (
              <div className="xm-sub">都好了：学歌环境、分离模型、歌词模型都在。只有第一次要装，以后学歌不用再管。</div>
            ) : (<>
            <div className="xm-install">
              <span className="xm-install-label">装到</span>
              <input className="xm-input" value={installDir} placeholder="留空 = 数据目录" onChange={(e) => setInstallDir(e.target.value)} onBlur={normalizeDir} />
              <button className="xm-btn xm-btn-sm" onClick={() => {
                const patch: Record<string, string> = { installDir };
                if (!s?.paths?.modelsDir) patch.modelsDir = installDir.trim() ? installDir.trim().replace(/[\\/]+$/, '') + '/models' : '';
                void post('settings', { paths: patch }).then((r) => setMsg(r.ok ? '存好了：六轨/听词装这里，货架模型也放这（重启生效）' : (r.error ?? '没存上')));
              }}>保存</button>
            </div>
            <div className="xm-sub" style={{ marginTop: 4 }}>大模型最多约 15G：建议放在空间充足的分区。只填目录（如 /home/用户）会自动建「DSH-唱歌」文件夹，下次准备装这里。</div>
            <div className="xm-needs">
              {s.needs.length ? s.needs.map((n, i) => (
                <div key={n.kind + (n.id ?? String(i))} className="xm-need"><i />{n.name}{n.bytes ? <em>{gb(n.bytes)}</em> : null}</div>
              )) : <div className="xm-need">该有的都有，可以学歌了</div>}
            </div>
            {!s.ready ? <button className="xm-btn xm-btn-primary xm-big" disabled={s.preparing || prepBusy} onClick={() => {
              if (prepBusy) return;
              setPrepBusy(true);
              void post('prepare', {}).then(() => setTimeout(load, 500));
              setTimeout(() => setPrepBusy(false), 3000);
            }}>
              {s.preparing ? '正在准备……（可以关掉这里，后台继续）' : '一键准备（补 ' + s.needs.length + ' 项，约 ' + gb(needBytes) + '）'}
            </button> : null}
            {s.prepareError ? <div className="xm-warn is-bad" style={{ marginTop: 10 }}>没装成：{s.prepareError}。网络不好时再点一次会接着装。</div> : null}
            {s.preparing ? (
              <div className="xm-steps">
                {s.env.steps.map((x) => (
                  <div key={x.id} className="xm-step"><i className={'is-' + x.state} />{x.name}{x.detail ? <span>{x.detail}</span> : null}{x.sec != null ? <em className="xm-step-sec">{fmtSec(x.sec)}</em> : null}</div>
                ))}
                {downloading.map((m) => (
                  <div key={m.id} className="xm-step">
                    <i className="is-running" />下载 {m.name}
                    <span>{gb(m.downloading!.done)} / {gb(m.downloading!.total)}</span>
                    <div className="xm-job-bar" style={{ width: '100%', marginTop: 4 }}><i style={{ width: (m.downloading!.done / Math.max(1, m.downloading!.total)) * 100 + '%' }} /></div>
                  </div>
                ))}
              </div>
            ) : null}
            </>)}
          {s ? <Advanced s={s} reload={load} /> : null}
        </section>
        ) : null}

        <section className="xm-panel">
          <div className="xm-panel-h">她的声音</div>
          {s?.bridgeCkpt ? (() => {
            const bv = s.bridgeVoice ? s.voices.find((v) => v.id === s.bridgeVoice) : undefined;
            const label = bv?.name ?? String(s.bridgeCkpt).split(/[\\/]/).pop() ?? '';
            const mismatch = !bv || s.voice !== s.bridgeVoice;
            return (
              <div className="xm-sub" style={{ marginTop: 6 }}>
                桥正在用：{label}{mismatch ? '（和下面选的不一样：点一下下面那个声音会同步过去）' : ''}
              </div>
            );
          })() : null}
          {s?.voices.length ? (
            <div className="xm-voices">
              {s.voices.map((v) => (
                <span key={v.id} style={{ position: 'relative', display: 'inline-flex' }}>
                  <button className={'xm-voice' + (v.id === s.voice ? ' is-on' : '')} onClick={() => { void post('voice-use', { id: v.id }).then(load); }}>🎤 {v.name}</button>
                  <button
                    title="删掉这个声音（模型文件一起删）"
                    style={{ border: 0, background: 'transparent', color: 'rgba(255,255,255,.45)', cursor: 'pointer', fontSize: 14, lineHeight: 1, padding: '0 2px', marginLeft: -2 }}
                    onClick={(e) => {
                      e.stopPropagation();
                      if (!confirm('删掉「' + v.name + '」？模型文件（约 1GB）会一起删掉，删了要重新训练或导入。')) return;
                      void post('voice-remove', { id: v.id }).then(load);
                    }}
                  >×</button>
                </span>
              ))}
            </div>
          ) : <div className="xm-sub">还没导入声音。学歌要一个 DDSP-SVC 6.3 练出来的 .pt。</div>}
          <label className="xm-drop" onDragOver={(e) => e.preventDefault()} onDrop={(e) => { e.preventDefault(); const f = Array.from(e.dataTransfer.files).find((x) => /\.(pth|pt)$/i.test(x.name)); if (f) void upload([f]); }}>
            <input type="file" multiple accept=".pth,.pt,.index" onChange={(e) => void upload(Array.from(e.target.files ?? []))} />
            不建议拖进来或点这里：会走浏览器上传，1GB 很慢。请用下面的「从本机选 .pt」
          </label>
          <div className="xm-row" style={{ marginTop: 8 }}>
            <input className="xm-input" style={{ flex: 1, minWidth: 0 }} value={ckptPath} onChange={(e) => setCkptPath(e.target.value)} placeholder="填 .pt 的完整路径，或点「浏览」选（选完点「用这个」）" />
            <button className="xm-btn xm-btn-sm" onClick={() => { if (vPick) setVPick(null); else void openVPick(); }}>{vPick ? '关闭' : '浏览…'}</button>
            <button className="xm-btn xm-btn-sm xm-btn-primary" onClick={() => void useBridgeCkpt()}>用这个</button>
          </div>
          {ckptNote ? <div className="xm-sub" style={{ marginTop: 4 }}>{ckptNote}</div> : null}
          {vPick ? (
            <div style={{ marginTop: 8, border: '1px solid rgba(255,255,255,.12)', borderRadius: 10, padding: 8 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 6 }}>
                <button className="xm-btn xm-btn-sm" onClick={() => void openVPick('@drives')}>我的电脑</button>
                <button className="xm-btn xm-btn-sm" onClick={() => void openVPick(vPick.parent || '@drives')}>↑ 上级</button>
                <span className="xm-sub" style={{ margin: 0, flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={vPick.dir}>{vPick.dir || '我的电脑'}</span>
              </div>
              <div style={{ maxHeight: 220, overflow: 'auto', display: 'flex', flexDirection: 'column', gap: 2 }}>
                {vPick.dirs.map((d) => (
                  <button key={d} className="xm-btn xm-btn-sm" style={{ justifyContent: 'flex-start' }} onClick={() => void openVPick(d)}>📁 {d.split(/[\\/]/).filter(Boolean).pop() || d}</button>
                ))}
                {vPick.files.map((f) => (
                  <button key={f.path} className="xm-btn xm-btn-sm" style={{ justifyContent: 'flex-start' }} title={f.path} onClick={() => { setVPick(null); setCkptPath(f.path); try { localStorage.setItem('dsh-xiaoman-cover.voiceDir', f.path.replace(/[\\/][^\\/]*$/, '')); } catch { /* ignore */ } }}>📄 {f.name}</button>
                ))}
                {!vPick.dirs.length && !vPick.files.length ? <div className="xm-sub">这个目录里没有 .pt 文件</div> : null}
              </div>
            </div>
          ) : null}
          {msg ? <div className="xm-sub">{msg}</div> : null}
        </section>

        <section className="xm-panel">
          <div className="xm-panel-h xm-train-head" onClick={() => setShelfOpen((v) => !v)}>
            <span>模型货架（{(s?.models ?? []).length} 个）</span>
            <span className="xm-sub xm-toggle" style={{ margin: 0 }}>{shelfOpen ? '收起' : '展开'}</span>
          </div>
          {shelfOpen ? (<>
          <div className="xm-sub">「一键准备」按当前配方装好那几样；货架里其他模型是给想折腾的人。</div>
          <div className="xm-models">
            {(() => {
              const list = s?.models ?? [];
              const groups = [...SHELF_GROUPS, { step: '__other', title: '其他 / 训练底模', hint: '' }].map((g) => ({
                ...g,
                items: g.step === '__other'
                  ? list.filter((m) => !SHELF_GROUPS.some((x) => x.step === m.step))
                  : list.filter((m) => m.step === g.step),
              })).filter((g) => g.items.length);
              return groups.map((g) => (
                <div key={g.step} className="xm-model-group">
                  <div className="xm-model-group-h" style={{ cursor: 'pointer' }} onClick={() => setShelfGroups((o) => ({ ...o, [g.step]: !o[g.step] }))}>
                    <b>{g.title}</b>{g.hint ? <span className="xm-sub" style={{ margin: 0 }}>{g.hint}</span> : null}
                    <span className="xm-sub xm-toggle" style={{ marginLeft: 'auto', marginRight: 0 }}>{shelfGroups[g.step] ? '收起' : '展开'}</span>
                  </div>
                  {shelfGroups[g.step] ? g.items.map((m) => (
                    <div key={m.id} className="xm-model">
                      <div className="xm-model-text">
                        <div className="xm-model-name">{cleanName(m.name)}{m.installed ? null : <em>{gb(m.bytes)}</em>}</div>
                        <div className="xm-model-note">{m.desc ? m.desc + ' · ' + m.license : m.note + ' · ' + m.license}</div>
                        {m.error ? <div className="xm-warn is-bad" style={{ marginTop: 6 }}>{m.error}</div> : null}
                      </div>
                      {m.installed ? <span className="xm-model-ok">已下好</span>
                        : m.downloading ? <span className="xm-model-ok">{Math.round((m.downloading.done / Math.max(1, m.downloading.total)) * 100)}%</span>
                          : <button className="xm-btn xm-btn-sm" onClick={() => { void post('model', { id: m.id }).then(load); }}>下载</button>}
                    </div>
                  )) : null}
                </div>
              ));
            })()}
          </div>
          </>) : null}
        </section>

      </div>
    </div>
  );
}
