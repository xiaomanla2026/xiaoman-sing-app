import { useEffect, useRef, useState } from 'react';
import { BASE, post } from './shared';
import { DirPick } from './DirPick';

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

export function TrainCard({ onOpenLearn }: { onOpenLearn?: () => void } = {}) {
  // 2026-12-18：进「训练」页默认直接展开（v2 键重置旧存档的收起状态）；用户手动收起后记住他的选择
  const [open, setOpen] = useState(true);
  useEffect(() => {
    try { localStorage.setItem('dsh-xiaoman-cover.traincard.v2', open ? '1' : '0'); } catch { /* 存不了就保持默认 */ }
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
  // 2026-12-30：训练高级项（验证间隔按步 / 随机变调增强 / 优化器）——默认跟 SVC Fusion 配置对齐（150 步、开、Muon）
  const [valEvery, setValEvery] = useState(150);
  const [optName, setOptName] = useState<'muon' | 'adamw'>('muon');
  const [pitchAug, setPitchAug] = useState(true);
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
  const trainingActive = jobs.some((j) => j.state === 'preparing' || j.state === 'training');
  // 2026-12-18：默认收起日志；一开始训练自动展开（训练期间手动收起后不再强行弹开）
  useEffect(() => { if (trainingActive) setLogOpen(true); }, [trainingActive]);
  useEffect(() => {
    void load();
    const tick = () => { void load(); timer.current = window.setTimeout(tick, trainingActive ? 2000 : 8000); };
    timer.current = window.setTimeout(tick, trainingActive ? 1500 : 8000);
    return () => window.clearTimeout(timer.current);
  }, [trainingActive]);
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
      const r = await post('train-start', { datasetDir: dataset, name: name.trim() || undefined, outDir: outRoot.trim() || undefined, epochs: Math.max(20, Math.min(2000, Math.round(epochs))), f0Min: Math.max(30, Math.min(300, Math.round(f0Min))), f0Max: Math.max(200, Math.min(2000, Math.round(f0Max))), intervalVal: Math.max(10, Math.min(2000, Math.round(valEvery || 150))), usePitchAug: pitchAug, optimizer: optName });
      setMsg(r.ok ? '开始了：' + r.job.name + '（后台跑，进度下面看）' : '没开始：' + r.error);
      void load();
    } finally { setStarting(false); }
  };
  const j = jobs[jobs.length - 1];
  const stateText = j ? (TRAIN_STATE[j.state] ?? j.state) : '';
  const lastPick = (k: string) => { try { return localStorage.getItem('dsh-xiaoman-cover.pick.' + k) || ''; } catch { return ''; } };
  return (
    <div className="xm-train-grid">
      <section className="xm-train-main" id="xm-train-card">
        {/* 2027-01-01 UX：合格可用的声音标准是时长；不要求用户自己准备干净干声（系统自动分离/拆主唱/去混响） */}
        <div className="xm-train-guide" aria-label="训练声音标准">
          <div className="xm-train-guide-h">合格可用的声音标准是<b>时长</b></div>
          <ul>
            <li><b>至少 3 段可用歌声</b>：系统自动切成 2–12 秒小段；<b>推荐累计 3–5 分钟</b>（约 30–60 段），声音会更稳更像本人。</li>
            <li><b>不用自己准备干声</b>：整首歌、带伴奏、带混响、KTV 录音、清唱都可以——系统自动 <b>分离人声 → 拆主唱 → 去混响</b> 后再切段。</li>
            <li><b>要用你自己唱的歌声</b>：别用原唱或别人的演唱（会学成别人的声音），尽量自然唱完整句。</li>
          </ul>
        </div>
        <div className="xm-train-status">
          <div>
            <div className="xm-train-state">
              {j ? stateText + (j.state === 'done' ? ' · ' + (j.label ?? '').replace(/^练好了：/, '') : '') : '还没开始'}
              {j && j.state === 'done' ? <span className="ok">可以学歌了</span> : null}
              <i className="xm-i" title="可以用自己唱过的歌（带伴奏也行）、自己的录音（带混响也行）或清唱；系统自动分离人声/拆主唱/去混响/切段。处理后至少 3 段（2–12 秒），推荐累计 3–5 分钟；训好的声音会自动出现在「我的声音」里。">i</i>
            </div>
          </div>
          {onOpenLearn && j && j.state === 'done' ? <button type="button" className="xm-btn xm-btn-sm" onClick={onOpenLearn}>去学歌 →</button> : null}
        </div>

        {true || open ? (
          <>
            <div className="xm-tstep">
              <div className="xm-tstep-h">
                <i>1</i><b>准备声音（不用自己准备干声）</b><i className="xm-i" title={dMode === 'song' ? '从你唱过的歌拆：Resurrection 人声分离 → 拆主唱 → 去混响，再切成 2–12 秒的小段。一首约 3 分钟，显卡越好越快。' : dMode === 'clean' ? '给自己的录音去混响：先分离人声/去掉房间混响，再切段。带混响、带伴奏的录音也行。' : '已经是清唱干声：只按 2–12 秒切段，最快。'}>i</i>
                <button type="button" style={{ display: 'none' }} className="xm-tertiary" onClick={() => setCorpusOpen((v) => !v)}>{corpusOpen ? '收起' : '展开'}</button>
              </div>
              {true || corpusOpen ? (
                <div className="xm-tstep-b xm-flow">
                  <div className="xm-corpus-tabs">
                    <button type="button" className={dMode === 'song' ? 'is-on' : ''} onClick={() => setDMode('song')}>我唱过的歌（带伴奏也行）</button>
                    <button type="button" className={dMode === 'clean' ? 'is-on' : ''} onClick={() => setDMode('clean')}>我的录音（自动去混响）</button>
                    <button type="button" className={dMode === 'slice' ? 'is-on' : ''} onClick={() => setDMode('slice')}>已有干声（只切段）</button>
                  </div>
                  <div className="xm-tstep-row">
                    <button className="xm-btn xm-btn-sm" onClick={() => setPick({ kind: 'src', title: dMode === 'song' ? '选你唱过的歌（可以勾多首）' : '选录音文件或文件夹', hint: dMode === 'song' ? '勾选你自己唱过的歌（带伴奏也行），或在文件夹里点「选文件夹」；别把整个音乐库倒进来，也别拿原唱歌手的歌（会学成别人的声音）' : '勾选录音的 wav/mp3/flac（带伴奏/混响也行），或点「选文件夹」整个目录一起处理' })}>{dMode === 'song' ? '选歌' : '选录音'}</button>
                    <span className="xm-tstep-path">{dSrc.trim() ? dSrc.split(/\r?\n/).map((x) => x.trim()).filter(Boolean).join(' · ') : '还没选'}</span>
                  </div>
                  {dOut.trim() ? <div className="xm-tstep-row"><span className="xm-tstep-path">输出到：{dOut.trim()}</span></div> : null}
                  <div className="xm-tstep-row">
                    <button className="xm-btn xm-btn-sm" disabled={dBusy || !dSrc.trim()} onClick={() => void startCorpus()} title="只做干声切片、不开始训练；直接点「开始训练」也会自动先拆">{dBusy ? '处理中…' : '只拆干声'}</button>
                  </div>
                  {dJob ? (
                    <div className="xm-tstep-path" style={{ marginTop: 8 }}>
                      {dJob.state === 'running'
                        ? '正在跑：' + dJob.step + (dJob.total ? '（第 ' + (dJob.index ?? 1) + '/' + dJob.total + ' 个文件）' : '') + (dJob.segs ? '，已切 ' + dJob.segs + ' 段' : '')
                        : dJob.state === 'done'
                          ? '完成：切出 ' + dJob.segs + ' 段，在 ' + dJob.out + '（已经填到下面的训练目录里）'
                          : '没成：' + (dJob.error ?? '看下面的日志')}
                    </div>
                  ) : null}
                </div>
              ) : null}
            </div>

            <div className="xm-tstep">
              <div className="xm-tstep-h">
                <i>2</i><b>选训练目录和底模</b><i className="xm-i" title="自动切好的片段会填进目录；也可以直接用你已有的干声目录。">i</i>
              </div>
              <div className="xm-tstep-b">
                <div className="xm-tstep-row" style={{ marginTop: 0 }}>
                  <button className="xm-btn xm-btn-sm" onClick={() => setPick({ kind: 'dataset', title: '选训练用的片段目录', hint: '你自己放进去的片段不会被删；从歌拆出来的语料练完可以清掉省空间' })}>{dir.trim() ? '换目录' : '选目录'}</button>
                  <span className="xm-tstep-path">{dir.trim() ? dir : '用刚拆好的语料（不用选）'}</span>
                </div>
                {outRoot.trim() ? <div className="xm-tsmall">保存到：{outRoot.trim()}</div> : null}
                <div className="xm-tfield-row">
                  <span className="xm-tstep-path">底模：{(() => { const p = packs.find((x) => x.id === pSel); return p ? prettyPack(p.id) + (p.ready ? '（已装 ' + fmtSize(p.size) + '）' : '（未装 ' + fmtSize(p.size) + '）') : '训练从它起步，结构自动对齐'; })()}</span>
                  <button type="button" className="xm-arrowbtn" aria-label={packsOpen ? '收起底模列表' : '展开底模列表'} aria-expanded={packsOpen} title="换底模：训练从它起步，结构自动对齐；没装底模就从零训，容易出杂音" onClick={() => setPacksOpen((v) => !v)}><svg className={packsOpen ? 'is-open' : ''} viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg></button>
                </div>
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
            </div>

            {pick ? <DirPick start={pick.kind === 'src' ? (lastPick('src') || '@drives') : pick.kind === 'dataset' ? (lastPick('dataset') || '@drives') : outRoot} title={pick.title} hint={pick.hint} multi={pick.kind === 'src' && dMode === 'song'}
              onPick={(p) => { if (pick.kind === 'src') { try { localStorage.setItem('dsh-xiaoman-cover.pick.src', p); } catch {} setDSrc((v) => (v.trim() ? v.replace(/\s+$/, '') + '\n' : '') + p); } else if (pick.kind === 'dataset') { try { localStorage.setItem('dsh-xiaoman-cover.pick.dataset', p); } catch {} setDir(p); } else { try { localStorage.setItem('dsh-xiaoman-cover.pick.out', p); } catch {} setOutRoot(p); } setPick(null); }}
              onClose={() => setPick(null)} /> : null}
            {msg ? <div className="xm-tmsg">{msg}</div> : null}
            {err ? <div className="xm-warn is-bad" style={{ marginTop: 8 }}>{err}</div> : null}
            {j ? (
              <div className="xm-train-job">
                <div className="xm-tsmall" style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap', marginTop: 0 }}>
                  <span title={j.label + (j.reason ? '（' + j.reason + '）' : '')}>{j.name} · {stateText}</span>
                  {j.tail.length ? <button type="button" className="xm-arrowbtn" aria-label={logOpen ? '收起日志' : '展开日志'} aria-expanded={logOpen} title={logOpen ? '收起日志' : '看日志'} onClick={() => setLogOpen((v) => !v)}><svg className={logOpen ? 'is-open' : ''} viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg></button> : null}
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
                      <div className="xm-tsmall">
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

      <aside className="xm-train-side" aria-label="训练参数">
        <section className="xm-sidecard">
          <div className="xm-rc-head">
            <span className="xm-sidecard-h">训练参数</span>
            <button type="button" style={{ display: 'none' }} className="xm-tertiary" onClick={() => setParamsOpen((v) => !v)}>{paramsOpen ? '收起' : '调整'}</button>
          </div>
          <div className="xm-sidecard-name">{epochs} 轮</div>
          <div className="xm-sidecard-note">{f0Min}–{f0Max} Hz · {name.trim() || '模型名自动编号'}</div>
          {true || paramsOpen ? (
            <div className="xm-tparams">
              <label className="xm-tfield2"><span>模型名（可选）<i className="xm-i" title="建议用英文或数字（如 voice-1）；中文名在部分环境会撞编码问题。不起名会自动排 voice-N。">i</i></span><input className="xm-input" value={name} onChange={(e) => setName(e.target.value)} placeholder="voice-1" aria-label="模型名" title="建议英文或数字：中文名有些环境会撞编码问题，起名 voice-1 这种最稳" /></label>
              <label className="xm-tfield2"><span>轮数<i className="xm-i" title="建议 200–250 轮（约 2400–3000 步），声音更清楚；100 轮约 20 分钟。段越多每轮越久。">i</i></span><input className="xm-input" type="number" min={20} max={2000} value={epochs} onChange={(e) => setEpochs(Number(e.target.value) || 100)} aria-label="训练轮数" title="每轮 = 训练段数 / batch；段少时别调太大，容易过拟合" /></label>
              <div className="xm-tfield2"><span>音高范围 Hz<i className="xm-i" title="普通女声 65–800；有海豚音调到 1300–1400。">i</i></span><span className="xm-tf0"><input className="xm-input" type="number" min={30} max={300} value={f0Min} onChange={(e) => setF0Min(Number(e.target.value) || 65)} aria-label="最低音高（Hz）" title="最低音高（Hz）" />–<input className="xm-input" type="number" min={200} max={2000} value={f0Max} onChange={(e) => setF0Max(Number(e.target.value) || 800)} aria-label="最高音高（Hz）" title="最高音高（Hz）" /></span></div>
              <label className="xm-tfield2"><span>验证间隔（步）<i className="xm-i" title="每多少步跑一次验证并保存模型（默认 150 步）。调太小（例如 5）会一直验证、存 1 GB 模型，训练时间全耗在这上面。">i</i></span><input className="xm-input" type="number" min={10} max={2000} step={10} value={valEvery} onChange={(e) => setValEvery(Number(e.target.value) || 150)} aria-label="验证间隔（步）" title="每多少步验证一次并保存模型（默认 150 步）" /></label>
              <label className="xm-tfield2"><span>优化器<i className="xm-i" title="Muon（默认）对 2D 权重做正交化更新，收敛快；AdamW 是常见基准。不清楚就用 Muon。">i</i></span><select className="xm-input" value={optName} onChange={(e) => setOptName(e.target.value === 'adamw' ? 'adamw' : 'muon')} aria-label="优化器"><option value="muon">Muon（默认）</option><option value="adamw">AdamW</option></select></label>
              <label className="xm-tfield2"><span>随机变调增强<i className="xm-i" title="训练时对音高做随机平移（pitch augmentation）的数据增强，让音域泛化更好；默认开。">i</i></span><span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}><input type="checkbox" checked={pitchAug} onChange={(e) => setPitchAug(e.target.checked)} aria-label="随机变调增强" /><span>{pitchAug ? '开' : '关'}</span></span></label>
            </div>
          ) : null}
          <button className="xm-btn xm-btn-primary xm-sidecard-btn xm-train-go" disabled={starting} onClick={() => void start()} title="会先自动拆干声再接着训；全程后台跑，可以去听歌">{starting ? '提交中…' : '开始训练'}</button>
        </section>
      </aside>
    </div>
  );
}
