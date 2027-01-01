/**
 * 新用户首次引导（2027-01-01 UX 首批）：
 * 先试听真实示例成品 → 两个小问题（用途 / 显卡）→ 推荐配方（大小/能不能跑/耗时）→ 一键准备（可后台）→ 直接开始第一首翻唱。
 * 只走现有 /studio、/recipe、/prepare 接口；不新增后端。引导结束后主页回到原来的简洁主页。
 */
import { useEffect, useRef, useState } from 'react';
import { BASE, post, gb, fmtSec, type StudioState } from './studio/shared';
// 2027-01-01 示例音频随 UI 打包：app（Vite）产出 hashed 资源；DSH 插件（esbuild dataurl）内嵌进 lib/client.js，
// 插件页面挂在 DSH 宿主路径下也能直接播，不依赖额外静态路由。
import demoTaiyang from '../assets/demo/taiyang.mp3';
import demoQingtian from '../assets/demo/qingtian.mp3';
import demoAiqing from '../assets/demo/aiqing.mp3';

const DEMOS: Array<{ title: string; artist: string; tag: string; url: string }> = [
  { title: '太阳', artist: '陈绮贞', tag: '小满翻唱', url: demoTaiyang },
  { title: '晴天', artist: '周杰伦', tag: '小满翻唱', url: demoQingtian },
  { title: '如果这就是爱情', artist: '张靓颖', tag: '小满翻唱', url: demoAiqing },
];

type Purpose = 'listen' | 'video' | 'duet';
type Gpu = 'auto' | '8gb' | 'unknown' | 'none';

const RECIPE_LABEL: Record<string, { tag: string; desc: string }> = {
  recommended: { tag: '质量最好', desc: '分离最干净 · 有独立显卡优先（全新约 11 GB）' },
  fast: { tag: '最快最省', desc: '学得快一些 · 伴奏可能略残留 · 不需要拆主唱（全新约 6.5 GB）' },
  light: { tag: '低配友好', desc: '省显存 · 音质降一档（全新约 7.6 GB）' },
};

export function UxGuide({ onClose, onStartWizard, onTrain, onPreparingStarted }: {
  onClose: (telemetry?: boolean) => void;
  onStartWizard: (telemetry?: boolean) => void;
  onTrain: () => void;
  onPreparingStarted?: () => void;
}) {
  const [step, setStep] = useState<'welcome' | 'quiz' | 'recommend' | 'prepare' | 'done'>('welcome');
  const [s, setS] = useState<StudioState | null>(null);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const [purpose, setPurpose] = useState<Purpose>('listen');
  const [gpu, setGpu] = useState<Gpu>('auto');
  const [recipe, setRecipe] = useState('');
  const [playing, setPlaying] = useState<string | null>(null);
  const [telemetry, setTelemetry] = useState(false);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);

  const load = async () => {
    try {
      const r = await fetch(BASE + '/studio', { cache: 'no-store' }).then((x) => x.json());
      if (r && r.ok !== false && typeof r.ready === 'boolean') setS(r as StudioState);
    } catch { /* 读不到就保持上一份，不挡流程 */ }
  };
  useEffect(() => { void load(); }, []);
  useEffect(() => {
    if (step !== 'prepare' && step !== 'done' && step !== 'recommend') return;
    const t = window.setInterval(() => { void load(); }, step === 'prepare' ? 2000 : 6000);
    return () => window.clearInterval(t);
  }, [step]);
  useEffect(() => () => { audioRef.current?.pause(); }, []);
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
  useEffect(() => {
    if (step === 'prepare' && s && s.ready && !s.preparing) setStep('done');
  }, [step, s]);

  const toggleDemo = (d: { title: string; url: string }) => {
    const key = d.title;
    if (playing === key) { audioRef.current?.pause(); setPlaying(null); return; }
    audioRef.current?.pause();
    const a = new Audio(d.url);
    audioRef.current = a;
    a.onended = () => setPlaying((p) => (p === key ? null : p));
    a.onerror = () => { setPlaying(null); setErr('示例音频没加载出来（可能不是从软件里打开）；不影响后面的流程'); };
    setPlaying(key);
    void a.play().catch(() => setPlaying(null));
  };

  const gpuInfo = s?.env?.gpu ?? null;
  const gpuText = gpu === 'auto'
    ? (gpuInfo ? `${gpuInfo.name}${gpuInfo.memoryMB ? ` · ${Math.round(gpuInfo.memoryMB / 1024)} GB 显存` : ''}` : '没读到显卡信息（按 8GB 以下处理）')
    : gpu === '8gb' ? '8GB 显存左右' : gpu === 'unknown' ? '不清楚显卡型号' : '没有独立显卡';
  const canRun = gpu === 'none' ? '可以试轻量配方（较慢，不保证能跑）'
    : gpu === '8gb' ? '可以跑：建议轻量配方，推荐配方要留够显存'
      : gpu === 'unknown' ? '不清楚也没关系：先按轻量配方试，装的时候会按清单提示'
        : gpuInfo ? (gpuInfo.memoryMB >= 8000 ? '可以流畅运行' : gpuInfo.memoryMB >= 6000 ? '可以跑，建议轻量配方' : '显存偏小，建议轻量配方') : '可以跑，建议轻量配方';

  // 2027-01-01：有 8GB+ 独立显卡（自动检测到显存）就推荐「推荐」配方（质量最好，也是软件默认配方；
  // 之前按用途把「自己听」推成「快速」是错的——那会让好显卡的新用户默认装到低配链路上）。低配/无独显/不清楚才推荐「轻量」。
  const suggested: 'recommended' | 'light' = gpu === 'auto' && !!gpuInfo && gpuInfo.memoryMB >= 8000 ? 'recommended' : 'light';

  const goRecommend = async () => {
    const id = suggested;
    setRecipe(id);
    setErr('');
    setStep('recommend');
    if (s?.recipe?.id !== id) {
      setBusy(true);
      const r = await post('recipe', { id });
      setBusy(false);
      if (!r || r.ok === false) { setErr('推荐配方没换成：' + String((r && r.error) || '稍后再试')); setRecipe(s?.recipe?.id || ''); }
      await load();
    }
  };
  const chooseRecipe = async (id: string) => {
    if (busy || s?.preparing) return;
    setErr('');
    setRecipe(id);
    setBusy(true);
    const r = await post('recipe', { id });
    setBusy(false);
    if (!r || r.ok === false) { setErr('配方没换成：' + String((r && r.error) || '稍后再试')); setRecipe(s?.recipe?.id || ''); return; }
    await load();
  };
  const startPrepare = async () => {
    if (busy || s?.preparing) return;
    setBusy(true); setErr('');
    const r = await post('prepare', {});
    setBusy(false);
    if (!r || r.ok === false) { setErr('准备没开始：' + String((r && r.error) || '可能已经有一个准备在进行')); return; }
    onPreparingStarted?.();
    setStep('prepare');
    void load();
  };

  const needBytes = (s?.needs ?? []).reduce((sum, n) => sum + (n.bytes ?? 0), 0);
  const currentRecipe = recipe || s?.recipe?.id || suggested;
  const closeTop = () => { audioRef.current?.pause(); onClose(telemetry); };

  return (
    <div className="xm-ux-modal" role="dialog" aria-modal="true" aria-label="小满的歌新手引导" ref={rootRef} tabIndex={-1}>
      <div className="xm-ux-card">
        <div className="xm-ux-top">
          {step !== 'welcome' ? (
            <button type="button" className="xm-btn xm-btn-sm" onClick={() => { setErr(''); setStep(step === 'prepare' || step === 'done' ? 'welcome' : step === 'recommend' ? 'quiz' : 'welcome'); }}>← 上一步</button>
          ) : <span className="xm-ux-brand">小满的歌</span>}
          {step === 'welcome' ? (
            <button type="button" className="xm-btn xm-btn-sm" data-xm-close onClick={closeTop}>先逛逛 →</button>
          ) : null}
        </div>

        {step === 'welcome' ? (
          <>
            <div className="xm-ux-kicker">本地运行 · 不上传云端</div>
            <h1 className="xm-ux-h1">用你的声音，唱喜欢的歌</h1>
            <p className="xm-ux-sub">不用会唱歌，也不用上传给谁。先听几首效果，再决定要不要准备。</p>
            <div className="xm-ux-demos">
              {DEMOS.map((d, i) => (
                <button key={d.title} type="button" className={'xm-ux-demo' + (playing === d.title ? ' is-playing' : '')}
                  onClick={() => toggleDemo(d)} aria-label={(playing === d.title ? '暂停试听 ' : '试听 ') + d.title}>
                  <span className="xm-ux-demo-cover"><i>{i + 1}</i><b>{playing === d.title ? '⏸' : '▶'}</b></span>
                  <span className="xm-ux-demo-txt"><b>{d.title}</b><span>{d.artist} · {d.tag}</span></span>
                  <em>{playing === d.title ? '正在放…' : '点一下听'}</em>
                </button>
              ))}
            </div>
            {err ? <div className="xm-warn is-bad" role="alert">{err}</div> : null}
            <div className="xm-ux-actions">
              <button type="button" className="xm-btn xm-btn-primary xm-ux-big" onClick={() => {
                if (s?.ready) onStartWizard(telemetry);
                else setStep('quiz');
              }}>做一首翻唱 →</button>
            </div>
            <label className="xm-ux-telemetry"><input type="checkbox" checked={telemetry} onChange={(e) => setTelemetry(e.target.checked)} />
              顺手帮小满匿名 +1 安装计数（只发一个 +1，不带任何信息）</label>
          </>
        ) : null}

        {step === 'quiz' ? (
          <>
            <h1 className="xm-ux-h1">先问两个小问题，给你推荐最合适的方案</h1>
            <p className="xm-ux-sub">只是帮你挑配方，之后随时能在设置里改。</p>
            <div className="xm-ux-q">
              <div className="xm-ux-q-t">主要想用来做什么？</div>
              <div className="xm-ux-opts">
                {([
                  ['listen', '自己听', '先听效果 · 推荐质量最好的配方'],
                  ['video', '做翻唱视频', '画质音质更好 · 推荐完整配方'],
                  ['duet', '和朋友对唱', '会自动拆男女声 · 推荐完整配方'],
                ] as Array<[Purpose, string, string]>).map(([id, label, note]) => (
                  <button key={id} type="button" className={'xm-ux-opt' + (purpose === id ? ' is-on' : '')} onClick={() => setPurpose(id)}>
                    <b>{label}</b><span>{note}</span>
                  </button>
                ))}
              </div>
            </div>
            <div className="xm-ux-q">
              <div className="xm-ux-q-t">你的显卡情况？</div>
              <div className="xm-ux-opts xm-ux-opts-4">
                {([
                  ['auto', '自动检测', gpuText],
                  ['8gb', '8GB 左右', '笔记本/入门独显'],
                  ['unknown', '不清楚', '没关系，按保守推荐'],
                  ['none', '没有独显', '集成显卡也能试轻量'],
                ] as Array<[Gpu, string, string]>).map(([id, label, note]) => (
                  <button key={id} type="button" className={'xm-ux-opt' + (gpu === id ? ' is-on' : '')} onClick={() => setGpu(id)}>
                    <b>{label}</b><span>{note}</span>
                  </button>
                ))}
              </div>
              <div className="xm-ux-fit">你的显卡：{gpuText} —— <b>{canRun}</b></div>
            </div>
            <div className="xm-ux-actions">
              <button type="button" className="xm-btn xm-btn-primary xm-ux-big" onClick={() => void goRecommend()}>看看适合我的方案 →</button>
            </div>
          </>
        ) : null}

        {step === 'recommend' ? (
          <>
            <h1 className="xm-ux-h1">适合你的方案</h1>
            <p className="xm-ux-sub">{gpuText} · {canRun} · 首次准备大约 10–30 分钟（看网速），学一首歌约 3–9 分钟</p>
            <div className="xm-ux-recipes">
              {(['recommended', 'fast', 'light'] as const).map((id) => {
                const meta = RECIPE_LABEL[id];
                const on = currentRecipe === id;
                const isSuggested = id === suggested;
                return (
                  <button key={id} type="button" className={'xm-ux-recipe' + (on ? ' is-on' : '')} disabled={busy || !!s?.preparing} onClick={() => void chooseRecipe(id)}>
                    <span className="xm-ux-recipe-top"><b>{id === 'recommended' ? '推荐' : id === 'fast' ? '快速' : '轻量'}</b><em>{meta.tag}</em>{isSuggested ? <i>推荐给你</i> : null}{on ? <u>当前</u> : null}</span>
                    <span className="xm-ux-recipe-desc">{meta.desc}</span>
                  </button>
                );
              })}
            </div>
            {err ? <div className="xm-warn is-bad" role="alert">{err}</div> : null}
            {s?.ready ? (
              <div className="xm-ux-ready-note">环境已经准备好了，可以直接开始唱。</div>
            ) : s?.needs?.length ? (
              <div className="xm-ux-needs">
                <div className="xm-ux-needs-h">还需要装 <b>{s.needs.length}</b> 项，约 <b>{gb(needBytes || 0)}</b></div>
                <ul>{s.needs.slice(0, 6).map((n, i) => <li key={i}>{n.name}{n.bytes ? `（${gb(n.bytes)}）` : ''}</li>)}{s.needs.length > 6 ? <li>…还有 {s.needs.length - 6} 项</li> : null}</ul>
              </div>
            ) : null}
            <div className="xm-ux-actions">
              {s?.ready ? (
                <button type="button" className="xm-btn xm-btn-primary xm-ux-big" onClick={() => onStartWizard(telemetry)}>开始第一首翻唱 →</button>
              ) : (
                <button type="button" className="xm-btn xm-btn-primary xm-ux-big" disabled={busy || !!s?.preparing} onClick={() => void startPrepare()}>
                  {s?.preparing ? '正在准备……' : '一键准备'}
                </button>
              )}
              <button type="button" className="xm-btn" onClick={closeTop}>先逛逛（之后在设置里准备）</button>
            </div>
            <div className="xm-ux-fine">准备过程全程后台，可以离开这页去逛歌库；装好了主页会提示你。</div>
          </>
        ) : null}

        {step === 'prepare' ? (
          <>
            <h1 className="xm-ux-h1">正在准备学歌环境…</h1>
            <p className="xm-ux-sub">可以离开这页去逛歌库，准备会在后台继续；装好了主页会提示你。下载默认走国内源优先（ModelScope 国内 → 国际站 → hf-mirror / Hugging Face → GitHub → 加速代理），每一步的耗时记在列表后面。</p>
            {s?.prepareError ? <div className="xm-warn is-bad" role="alert">准备没成功：{s.prepareError}</div> : null}
            <div className="xm-ux-steps">
              {(s?.env?.steps ?? []).map((st, i) => (
                <div key={st.id || i} className={'xm-ux-step is-' + (st.state || 'pending')}>
                  <i>{st.state === 'done' ? '✓' : st.state === 'running' ? '◔' : '○'}</i>
                  <div><b>{st.name}</b><span>{st.detail || (st.state === 'done' ? '完成' : st.state === 'running' ? '进行中…' : '等待')}</span></div>
                  {st.sec != null ? <em className="xm-ux-step-sec">{fmtSec(st.sec)}</em> : null}
                </div>
              ))}
              {!s?.env?.steps?.length ? <div className="xm-sub">正在读取准备步骤……</div> : null}
            </div>
            {err ? <div className="xm-warn is-bad" role="alert">{err}</div> : null}
            <div className="xm-ux-actions">
              <button type="button" className="xm-btn xm-btn-primary xm-ux-big" onClick={closeTop}>先去逛逛（后台继续）</button>
            </div>
          </>
        ) : null}

        {step === 'done' ? (
          <>
            <h1 className="xm-ux-h1">准备好了！</h1>
            <p className="xm-ux-sub">环境、模型都装好了，现在就可以做第一首翻唱。</p>
            <div className="xm-ux-actions">
              <button type="button" className="xm-btn xm-btn-primary xm-ux-big" onClick={() => onStartWizard(telemetry)}>开始第一首翻唱 →</button>
              <button type="button" className="xm-btn" onClick={closeTop}>先逛逛主页</button>
            </div>
          </>
        ) : null}

        <div className="xm-ux-foot">
          <span>本地运行 · 不上传云端 · 声音和数据都在你自己电脑上</span>
          {step === 'welcome' ? <button type="button" className="xm-ux-link" onClick={() => { onClose(telemetry); onTrain(); }}>已经会唱了？去训练我的声音</button> : null}
        </div>
      </div>
    </div>
  );
}
