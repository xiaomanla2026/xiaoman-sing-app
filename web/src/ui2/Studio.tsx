/**
 * 学歌设置（ui2）：就绪状态 / 一键准备 / 我的声音 / 配方（模型统一在顶部「模型」页）。
 * 只调插件自己的 /studio 接口。大的子块拆到 ./studio/：
 *   shared.ts 接口与工具；TrainCard.tsx / DirPick.tsx 训练；Advanced.tsx 高级设置；Uvr6Panel.tsx UVR6 说明。
 */
import React, { useEffect, useRef, useState } from 'react';
import { IcoTrash, IcoBroom, IcoFolder, IcoVolume, IcoMusic, IcoDoc, IcoDisc, IcoCheck } from './icons';
import { BASE, post, cleanName, gb, fmtSec, PITCH_ENGINES, type StudioState } from './studio/shared';
import { checkUpdate } from './updates';
import { Advanced } from './studio/Advanced';
import { CacheCard } from './studio/CacheCard';
import { FineTune } from './studio/FineTune';
import { Uvr6Panel } from './studio/Uvr6Panel';
import { DirPick } from './studio/DirPick';

export type { StudioState } from './studio/shared';
export { TrainCard } from './studio/TrainCard';

/** 2026-12-20：一键准备页也可以先选链路（推荐 / 快速 / 轻量），不用再钻到常用设置里换配方。 */
const PRESET_META: Record<string, { tag: string; desc: string }> = {
  recommended: { tag: '质量最好', desc: 'Resurrection 人声分离（BS-RoFormer）+ anvuew 拆主唱（BS-RoFormer，ov2 加速）+ anvuew 去混响 + 轻修不移调 + 25 步换声 + 三裁判 F0；全新安装约 11.0 GB' },
  fast: { tag: '最快最省', desc: 'deux 双轨直出伴奏；不拆主唱、不去混响、不带歌词；全新安装约 6.5 GB' },
  light: { tag: '低配友好', desc: 'deux 双轨 + frazer 小模型拆主唱 + 去混响；省显存、不带歌词；全新安装约 7.6 GB' },
};
const PRESET_ORDER = ['recommended', 'fast', 'light'];

function RecipePresetPicker({ s, disabled, onPick }: { s: StudioState; disabled: boolean; onPick: (id: string) => void }) {
  const list = PRESET_ORDER.map((id) => (s.recipes ?? []).find((r) => r.id === id)).filter(Boolean) as StudioState['recipes'];
  return (
    <div className="xm-preset-list" role="radiogroup" aria-label="选学歌链路">
      {list.map((r) => {
        const on = s.recipe?.id === r.id;
        const meta = PRESET_META[r.id] ?? { tag: r.name, desc: r.note ?? '' };
        return (
          <button
            key={r.id}
            type="button"
            role="radio"
            aria-checked={on}
            disabled={disabled}
            className={'xm-preset-card' + (on ? ' is-on' : '')}
            title={disabled ? '正在准备中，等这次装完再换链路' : (r.note ?? meta.desc)}
            onClick={() => { if (!on && !disabled) onPick(r.id); }}
          >
            <span className="xm-preset-top"><b>{r.name}</b><em className="xm-preset-tag">{meta.tag}</em>{on ? <i className="xm-preset-cur">当前</i> : null}</span>
            <span className="xm-preset-desc">{meta.desc}</span>
          </button>
        );
      })}
    </div>
  );
}

export function StudioSheet({ onClose, focus, embedded, initialPanel, onPrepareStart }: { onClose: () => void; focus?: 'train' | null; embedded?: boolean; initialPanel?: '' | 'advanced' | 'voice' | 'common' | 'workflow' | 'finetune'; onPrepareStart?: () => void }) {
  const [s, setS] = useState<StudioState | null>(null);
  const [err, setErr] = useState('');
  const [msg, setMsg] = useState('');
  const [msgBad, setMsgBad] = useState(false);
  const [recipeBusy, setRecipeBusy] = useState(false);
  const [voiceBusy, setVoiceBusy] = useState('');
  const [dirBusy, setDirBusy] = useState(false);
  // 2026-12-23：错误提示统一走 badMsg（红色 + role=alert），成功/进行中走 okMsg
  const okMsg = (t: string) => { setMsg(t); setMsgBad(false); };
  const badMsg = (t: string) => { setMsg(t); setMsgBad(true); };
  const [prepBusy, setPrepBusy] = useState(false);
  // 2026-12-18 设置页重做：默认只显示三块摘要；旧的引擎/配方/链路/路径与声音导入分别收进两个抽屉
  const [panel, setPanel] = useState<'' | 'common' | 'workflow' | 'voice' | 'finetune'>(initialPanel === 'advanced' ? 'workflow' : (initialPanel ?? ''));
  // 2026-12-20 第 10 步：常用设置页精简——安装与准备默认只一行摘要，点开才看清单/换盘/补装
  const [prepOpen, setPrepOpen] = useState(false);
  // 2026-12-20 哥哥要求把两个入口分开：「常用设置」进原来的常用页（学歌与引擎：安装与准备/配方/链路步骤/修音高/混音）；「工作流」只进工作流页。
  // 2026-12-20 03:55 哥哥定称谓：主页总标题「学歌配置」（涵盖我的声音 / 常用设置 / 模型与存放位置+工作流）；卡片「常用设置」「工作流」不再叫「设置」「高级设置」。
  // panel: ''=学歌配置主页摘要；'common'=原常用页（标题「常用设置」）；'workflow'=工作流页（隐藏安装与准备，只留大画布）；'voice'=声音导入抽屉
  const [voiceBrowse, setVoiceBrowse] = useState(false);
  const [engBusy, setEngBusy] = useState<'' | 'msst' | 'uvr6'>('');
  const [duetBusy, setDuetBusy] = useState(false);
  // 配方明细的展开状态也记住（不自动折叠）
  const [detailOpen, setDetailOpen] = useState(() => {
    try { return localStorage.getItem('dsh-xiaoman-cover.detail') === '1'; } catch { return false; }
  });
  useEffect(() => {
    try { localStorage.setItem('dsh-xiaoman-cover.detail', detailOpen ? '1' : '0'); } catch { /* 存不了就收起 */ }
  }, [detailOpen]);
  const [importing, setImporting] = useState(false);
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
  const sRef = useRef<StudioState | null>(null);
  sRef.current = s;

  // 2026-12-23 Batch 47：复用 updates.ts（桌面构建只走 /api/version、不回退 npm 线；插件构建带 __SING_VERSION__ 兜底）。
  const [ver, setVer] = useState<{ local: string; latest: string | null; update: boolean } | null>(null);
  useEffect(() => {
    let alive = true;
    void checkUpdate(false).then((u) => {
      if (alive && u) setVer({ local: u.local, latest: u.latest, update: u.update });
    }).catch(() => {});
    return () => { alive = false; };
  }, []);

  const load = () => fetch(BASE + '/studio').then((r) => r.json()).then((r) => {
    if (r.ok) { setS(r); setErr(''); } else setErr('读不到设置，等一下重试');
  }).catch(() => setErr('连不上插件接口'));

  // 打开设置页时把桥正在用的模型收进声音列表：只做一次，不跟 2 秒轮询（轮询里做重 IO 会把 1GB 模型反复复制）
  useEffect(() => { void post('voice-sync', {}).then(() => void load()).catch(() => {}); }, []);

  // 2026-12-18 审计 P2-6：轮询自适应 —— 页面隐藏不请求（20s 醒来一次再判断）、空闲 8s、正在准备 2s；in-flight 防重叠
  useEffect(() => {
    let stopped = false;
    let inflight = false;
    const busyNow = () => {
      const cur = sRef.current;
      return !!cur && (cur.preparing || !!cur.env?.steps?.some((x) => x.state === 'running'));
    };
    const tick = async () => {
      if (stopped) return;
      if (!document.hidden && !inflight) {
        inflight = true;
        try { await load(); } finally { inflight = false; }
      }
      if (stopped) return;
      const delay = document.hidden ? 20000 : busyNow() ? 2000 : 8000;
      timer.current = window.setTimeout(() => void tick(), delay);
    };
    const onVis = () => {
      if (document.hidden) return;
      window.clearTimeout(timer.current);
      void tick();
    };
    document.addEventListener('visibilitychange', onVis);
    void tick();
    return () => { stopped = true; window.clearTimeout(timer.current); document.removeEventListener('visibilitychange', onVis); };
  }, []);


  const importPath = async (pth: string) => {
    const raw = String(pth ?? '').trim().replace(/^["']|["']$/g, '');
    if (!raw) return;
    setImporting(true);
    okMsg('正在从本机导入……');
    try {
      const chk = await post('voice-check', { path: raw }).catch(() => null);
      const kind = String(chk?.kind ?? 'unknown');
      if (kind === 'rvc' || kind === 'sovits') {
        badMsg((kind === 'rvc' ? '没导入：这个像 RVC 的模型' : '没导入：这个像 SoVITS 的模型') + '，DDSP 换声引擎加载不了。要用这个音色，得拿它的干声重新训练一版 DDSP-SVC。');
        return;
      }
      if (kind === 'unreadable') { badMsg('没导入：读不出这个模型的结构，可能不是 DDSP-SVC 的 .pt。'); return; }
      const r = await post('voice-import', { path: raw });
      if (!r.ok) { badMsg('导入失败：' + (r.error ?? '路径不对，或者不是 DDSP-SVC 的 .pt')); return; }
      if (kind === 'unknown') okMsg('导入了，但没认出模型结构，不确定能不能换声；不行就用干声重训一版。');
      else okMsg('导入好了：' + raw.split(/[\\/]/).pop());
      void load();
    } catch (e) {
      badMsg('导入失败：' + String((e as Error)?.message ?? e));
    } finally {
      setImporting(false);
    }
  };

  const needBytes = (s?.needs ?? []).reduce((sum, n) => sum + (n.bytes ?? 0), 0);
  // 2026-12-23 Batch 36：正在某个准备步骤里下载的模型，进度已写在那一步的 detail 里，别在列表下面再重复一行「下载 xxx」
  const inlineDl = (s as { inlineDownloads?: string[] } | null)?.inlineDownloads ?? [];
  const downloading = s?.models.filter((m) => m.downloading && !inlineDl.includes(m.id)) ?? [];
  // 2026-12-19 新用户引导：需求名里自带的「约 X GB」去掉，体积统一用 bytes 显示，免得重复
  const needLabel = (name: string) => String(name)
    .replace(/[，,]\s*约\s*[0-9.]+\s*(?:MB|GB)/gi, '')
    .replace(/[（(]\s*约\s*[0-9.]+\s*(?:MB|GB)\s*[）)]/gi, '')
    .replace(/\s+/g, ' ').trim();
  const startPrepare = () => {
    if (prepBusy || sRef.current?.preparing) return;
    setPrepBusy(true);
    onPrepareStart?.(); // 2026-12-20：告诉外层开始盯准备进度，完成后跳主页并脉冲高亮「学歌」
    // 2026-12-23 Batch 46：准备请求失败/没启动不再静默（之前不看返回，按钮恢复但页面毫无反应）。
    void post('prepare', {}).then((r) => {
      if (!r || r.ok === false) {
        badMsg((r && r.error) || '准备没开始（可能已经有一个准备在进行，或接口暂时不可用）');
        setPrepBusy(false);
        return;
      }
      setTimeout(load, 500);
    });
    setTimeout(() => setPrepBusy(false), 3000);
  };

  // 2026-12-20：一键准备页直接换链路；换完重新拉 /studio，缺失清单和约多少 GB 会按新链路重算
  const pickRecipe = async (id: string, customUse?: Record<string, unknown>) => {
    if (prepBusy || sRef.current?.preparing || recipeBusy) return;
    setRecipeBusy(true);
    setMsg(''); setMsgBad(false);
    try {
      const r = await post('recipe', customUse ? { id, custom: customUse } : { id });
      if (!r || !r.ok) { badMsg((r && r.error) || '没换成这条链路'); return; }
      await load();
    } catch (e) {
      badMsg('切换没成：' + String((e as Error)?.message ?? e));
    } finally { setRecipeBusy(false); }
  };

  // 2026-12-18 一键切换引擎：UVR6 走和 MSST 同一套「推荐」步骤，由它接管分离 / 拆主唱 / 去混响；切换后下一首新学的歌生效
  const switchEngine = async (eng: 'msst' | 'uvr6') => {
    if (engBusy) return;
    const cur = s?.separatorEngine === 'uvr6' ? 'uvr6' : 'msst';
    if (cur === eng) return;
    setEngBusy(eng); setMsg(''); setMsgBad(false);
    try {
      const r = await post('settings', { separatorEngine: eng });
      if (!r || !r.ok) { badMsg((r && r.error) || '引擎没切成'); return; }
      if (eng === 'uvr6' && s?.recipe?.id !== 'recommended') {
        const rr = await post('recipe', { id: 'recommended' });
        if (!rr || !rr.ok) { badMsg('引擎已切到 UVR6，但推荐链路没戴上：' + ((rr && rr.error) || '稍后再试')); void load(); return; }
      }
      void load();
      window.setTimeout(load, 1200);
      okMsg(eng === 'uvr6' ? '已切到 UVR6：用「推荐」链路，由它接管分离、拆主唱、去混响；下一首新学的歌生效。' : '已切到 MSST：照当前配方跑；下一首新学的歌生效。');
    } catch (e) { badMsg('切换没成：' + String((e as Error)?.message ?? e)); }
    finally { setEngBusy(''); }
  };

  // 对唱拆男女声：自动/开/关 + 换声谁（女/男/都换）；下一首新学的歌生效
  const saveDuet = async (patch: { duetMode?: 'auto' | 'on' | 'off'; duetTarget?: 'female' | 'male' | 'both'; duetVoiceFemale?: string; duetVoiceMale?: string }) => {
    if (duetBusy) return;
    setDuetBusy(true); setMsg(''); setMsgBad(false);
    try {
      const r = await post('settings', patch);
      if (!r || !r.ok) { badMsg((r && r.error) || '对唱设置没保存上'); return; }
      await load();
      okMsg('对唱设置已保存；下一首新学的歌生效。');
    } catch (e) { badMsg('保存没成：' + String((e as Error)?.message ?? e)); }
    finally { setDuetBusy(false); }
  };

  // 2026-12-23：写操作都带 busy/防重复/失败提示（保存目录、换轻量配方、换/删声音）
  const saveDir = async () => {
    if (dirBusy) return;
    setDirBusy(true);
    const patch: Record<string, string> = { installDir };
    if (!s?.paths?.modelsDir) patch.modelsDir = installDir.trim() ? installDir.trim().replace(/[\\/]+$/, '') + '/models' : '';
    const r = await post('settings', { paths: patch });
    setDirBusy(false);
    if (!r || !r.ok) { badMsg((r && r.error) || '没存上'); return; }
    okMsg('存好了：模型装这里（重启生效）');
  };
  const switchLight = async () => {
    if (recipeBusy) return;
    setRecipeBusy(true);
    const r = await post('recipe', { id: 'light' });
    setRecipeBusy(false);
    if (!r || !r.ok) { badMsg((r && r.error) || '没换成'); return; }
    okMsg('已换成「轻量」配方，清单会跟着变，重新点一键准备');
    void load();
  };
  const useVoice = async (v: { id: string; name: string }) => {
    if (voiceBusy) return;
    setVoiceBusy(v.id);
    const r = await post('voice-use', { id: v.id });
    setVoiceBusy('');
    if (!r || !r.ok) { badMsg('没换成声音：' + String((r && r.error) || '稍后再试')); return; }
    okMsg('已换成「' + v.name + '」');
    void load();
  };
  const removeVoice = async (v: { id: string; name: string }) => {
    if (voiceBusy) return;
    setVoiceBusy(v.id);
    const r = await post('voice-remove', { id: v.id });
    setVoiceBusy('');
    if (!r || !r.ok) { badMsg('没删掉声音：' + String((r && r.error) || '稍后再试')); return; }
    okMsg('已删掉「' + v.name + '」');
    void load();
  };

  return (
    <div className={'xm-overlay' + (embedded ? ' is-embedded' : '')}>
      <div className="xm-scrim" title="点右上角 ✕ 关闭" onClick={onClose} />
      <div className="xm-drawer xm-studio">
        <div className="xm-page-head xm-learn-head">
          <div>
              <div className="xm-page-title">学歌配置</div>
            <div className="xm-page-sub">{ver?.local ? `v${ver.local} · ` : ''}{s ? (s.ready ? '一切就绪，可以学歌了' : `还差 ${s.needs.length} 项，按下面提示准备一下就能学歌`) : '……'}</div>
          </div>
          <div className="xm-page-actions">
            <button type="button" className="xm-btn xm-btn-sm" onClick={onClose}>← 更多</button>
          </div>
        </div>
        {err ? <div className="xm-warn is-bad" role="alert">{err} <button className="xm-btn xm-btn-sm" onClick={() => { setErr(''); void load(); }}>重试</button></div> : null}
        {ver?.update ? (
          <div className="xm-warn is-tip" style={{ marginTop: 0, marginBottom: 10 }}>
            插件有新版本 <b>{ver.latest}</b>（当前 {ver.local}）：去插件市场点更新，或用 npm 装最新版（npm install dsh-xiaoman-cover）。
          </div>
        ) : null}

        {msg ? <div className={msgBad ? 'xm-warn is-bad xm-set-msg' : 'xm-sub xm-set-msg'} role={msgBad ? 'alert' : 'status'}>{msg}</div> : null}
        {panel === 'finetune' && s ? (
          <div className="xm-advpage">
            <FineTune s={s} reload={load} onNote={(m: string) => { setMsg(m); setMsgBad(/失败|没存上|没换成|不能关|没连上|没存|不对|错误/.test(m)); }} onBack={() => setPanel('')} />
          </div>
        ) : null}
        {(panel === 'common' || panel === 'workflow') && s ? (
          <div className="xm-advpage">
            <div className="xm-advpage-head">
              <button type="button" className="xm-btn xm-btn-sm" onClick={() => setPanel('')}>← 学歌配置</button>
              <div>
                <div className="xm-setdrawer-t">{panel === 'workflow' ? '工作流' : '常用设置'}</div>
                <div className="xm-set-sub" style={{ marginTop: 2 }}>{panel === 'workflow' ? '节点式学歌链路：滚轮缩放、拖空白平移；改动只影响下一首新学的歌。' : '准备、引擎与链路；改完对下一首新学的歌生效。'}</div>
              </div>
            </div>
        {s ? (
        <section className={'xm-panel' + (panel === 'workflow' ? ' is-wf-page' : '')}>
          {/* 第 10 步（哥哥要求精简常用设置页）：安装与准备只留一行摘要，点开才看清单/换盘/补装 */}
          <div className="xm-cfg-sum">
            <span className="xm-panel-h">安装与准备</span>
            <span className="xm-cfg-sum-v">{s.preparing ? '正在准备…（后台继续）' : s.ready ? '都装好了' : `还差 ${s.needs.length} 项${needBytes ? `，约 ${gb(needBytes)}` : ''}`}</span>
            <button type="button" className="xm-btn xm-btn-sm" aria-expanded={prepOpen} onClick={() => setPrepOpen((x) => !x)}>
              {prepOpen ? '收起 ▴' : s.ready ? '查看 ▾' : '查看 / 补装 ▾'}
            </button>
          </div>
          {prepOpen ? (
            <div className="xm-cfg-prep">
              <div className="xm-install">
                <span className="xm-install-label">装到</span>
                <input className="xm-input" value={installDir} placeholder="留空 = 数据目录" onChange={(e) => setInstallDir(e.target.value)} onBlur={normalizeDir} aria-label="安装目录" />
                <button className="xm-btn xm-btn-sm" disabled={dirBusy} onClick={() => { void saveDir(); }}>{dirBusy ? '在存…' : '保存'}</button>
              </div>
              <div className="xm-sub" style={{ marginTop: 4 }}>模型目录最多约 15G（推荐配方约 11GB）：建议放在空间充足的分区。只填目录（如 /home/用户）会自动建「DSH-唱歌」文件夹，下次准备装这里。</div>
              {(s.separatorEngine ?? 'msst') !== 'uvr6' ? (
                <div className="xm-prep-presets">
                  <div className="xm-preset-pick-h">准备哪条链路 <span>（切换后清单和大小跟着变）</span></div>
                  <RecipePresetPicker s={s} disabled={s.preparing || prepBusy || recipeBusy} onPick={(id) => void pickRecipe(id)} />
                </div>
              ) : null}
              <div className="xm-needs">
                {s.needs.length ? s.needs.map((n, i) => (
                  <div key={n.kind + (n.id ?? String(i))} className="xm-need"><i />{needLabel(n.name)}{n.bytes ? <em>{gb(n.bytes)}</em> : null}</div>
                )) : <div className="xm-need">该有的都有，可以学歌了</div>}
              </div>
              {!s.ready ? <button className="xm-btn xm-btn-primary xm-big" disabled={s.preparing || prepBusy} onClick={startPrepare}>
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
            </div>
          ) : null}

          {/* 学歌与引擎方案：MSST/UVR6 + 配方（默认可见） */}
          <div className="xm-cfg-eng">
            <div className="xm-panel-h">学歌与引擎方案</div>
            <div className="xm-seg">
              <button className={(s.separatorEngine ?? 'msst') === 'msst' ? 'is-on' : ''} disabled={!!engBusy || s.preparing} onClick={() => void switchEngine('msst')}>MSST（默认）</button>
              <button className={(s.separatorEngine ?? 'msst') === 'uvr6' ? 'is-on' : ''} disabled={!!engBusy || s.preparing} onClick={() => void switchEngine('uvr6')}>UVR6（内置）</button>
            </div>
            <div className="xm-sub">{(s.separatorEngine ?? 'msst') === 'msst' ? 'MSST：负责主分离、拆主唱、去混响。' : '主分离、拆主唱、去混响用 UVR6；听词、修音高、换声共用。'}</div>
            {(s.separatorEngine ?? 'msst') === 'msst' ? (<>
              <div className="xm-seg">
                {s?.recipes.map((r) => (
                  <button key={r.id} className={r.id === s?.recipe.id ? 'is-on' : ''} disabled={!!recipeBusy || s.preparing || prepBusy} onClick={() => void pickRecipe(r.id, r.id === 'custom' ? r.use : undefined)} title={r.note}>{r.name}</button>
                ))}
              </div>
              <div className="xm-sub">{s?.recipe.id === 'recommended' ? '推荐路线：质量最好，分离最干净。' : s?.recipe.id === 'fast' ? '快速：学得快一些，伴奏可能略残留。' : s?.recipe.id === 'light' ? '轻量：最省显存，音质降一档。' : '自定义：按你自己选的链路走。'}</div>
              {!s.env.gpu ? (
                <div className="xm-warn" style={{ marginTop: 8 }}>
                  没检测到独立显卡（只有核显或没有）。推荐配方大约要下 11GB，分离和换声都会走 CPU，一首歌要很久。
                  {s.recipe.id !== 'light' ? (
                    <button className="xm-btn xm-btn-sm" style={{ marginLeft: 8 }} disabled={!!recipeBusy || s.preparing || prepBusy} onClick={() => void switchLight()}>换成轻量配方</button>
                  ) : null}
                </div>
              ) : s.env.gpu.vendor === 'amd' && /6\d{3}/.test(s.env.gpu.name) ? (
                <div className="xm-warn" style={{ marginTop: 8 }}>
                  显卡是 {s.env.gpu.name}（RDNA2 / 6000 系）。Windows 上的 ROCm 对 RDNA2 是实验性支持，学歌时可能驱动崩溃、甚至电脑重启——先在驱动里把显卡功耗限到 80%、关掉其他程序再学；想稳定跑 GPU 建议换 RDNA3（7000 系）或改用 Linux。
                </div>
              ) : s.env.gpu.memoryMB < 8000 && s.recipe.id !== 'light' ? (
                <div className="xm-warn is-tip" style={{ marginTop: 8 }}>
                  显卡是 {s.env.gpu.name}（{Math.round(s.env.gpu.memoryMB / 1024)} GB 显存），推荐配方的分离/拆主唱/去混响和换声会吃紧；换成「轻量」更稳（换声 75 秒一段）。
                  <button className="xm-btn xm-btn-sm" style={{ marginLeft: 8 }} disabled={!!recipeBusy || s.preparing || prepBusy} onClick={() => void switchLight()}>换成轻量配方</button>
                </div>
              ) : null}
            </>) : (<>
              <Uvr6Panel s={s} reload={load} />
              {!s.ready ? <div className="xm-sub" style={{ marginTop: 8 }}>共用组件还缺：{s.needs.map((n) => n.name).join('、')}。切回 MSST 页点「一键准备」补装。</div> : <div className="xm-sub" style={{ marginTop: 8 }}>听词 / 修音高 / 换声这些共用组件都齐了。</div>}
            </>)}
          </div>
          {panel === 'common' ? (
            <div className="xm-cfg-eng" style={{ marginTop: 10 }}>
              <div className="xm-panel-h">对唱歌曲 · 拆男女声</div>
              <div className="xm-sub">自动：先按男女声拆开，两轨都有连续唱段才启用（女声或男声换成小满，另一方保留原唱）；单人歌自动回退原来的拆主唱链路。需要「男/女声分离（aufr33）」模型（模型页下载，527MB）。</div>
              <div className="xm-seg" role="group" aria-label="对唱拆男女声模式">
                {(['auto', 'on', 'off'] as const).map((v) => (
                  <button key={v} type="button" className={(s.duetMode ?? 'auto') === v ? 'is-on' : ''} aria-pressed={(s.duetMode ?? 'auto') === v} disabled={duetBusy} onClick={() => void saveDuet({ duetMode: v })}>{v === 'auto' ? '自动（默认）' : v === 'on' ? '开' : '关'}</button>
                ))}
              </div>
              <div className="xm-sub" style={{ marginTop: 8 }}>换声谁（对唱启用时）</div>
              <div className="xm-seg" role="group" aria-label="对唱换声谁">
                {(['female', 'male', 'both'] as const).map((v) => (
                  <button key={v} type="button" className={(s.duetTarget ?? 'female') === v ? 'is-on' : ''} aria-pressed={(s.duetTarget ?? 'female') === v} disabled={duetBusy} onClick={() => void saveDuet({ duetTarget: v })}>{v === 'female' ? '女声（默认）' : v === 'male' ? '男声' : '两边都换'}</button>
                ))}
              </div>
              <div className="xm-sub" style={{ marginTop: 8 }}>对唱双音色（可选）：女声轨、男声轨可以各用一个音色；不选就跟随当前「我的声音」（{(() => { const v = s.voices.find((x) => x.id === s.voice); return v ? v.name : '默认音色'; })()}）。换女声/两边都换时用女声轨音色，换男声/两边都换时用男声轨音色。</div>
              <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap', marginTop: 6 }}>
                <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <span>女声轨音色</span>
                  <select className="xm-adj-select" aria-label="对唱女声轨音色" value={s.duetVoiceFemale ?? ''} disabled={duetBusy} onChange={(e) => void saveDuet({ duetVoiceFemale: e.target.value })}>
                    <option value="">跟随当前换声音色</option>
                    {s.voices.map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
                  </select>
                </label>
                <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <span>男声轨音色</span>
                  <select className="xm-adj-select" aria-label="对唱男声轨音色" value={s.duetVoiceMale ?? ''} disabled={duetBusy} onChange={(e) => void saveDuet({ duetVoiceMale: e.target.value })}>
                    <option value="">跟随当前换声音色</option>
                    {s.voices.map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
                  </select>
                </label>
              </div>
            </div>
          ) : null}
          {s ? <Advanced s={s} reload={load} tab={panel === 'workflow' ? 'workflow' : 'common'} /> : null}
          {panel === 'common' ? <CacheCard /> : null}
        </section>
        ) : null}
          </div>
        ) : null}
        {(panel === 'common' || panel === 'workflow' || panel === 'finetune') ? null : !s ? (err ? <div className="xm-sub">没读到设置，点上面的「重试」</div> : <div className="xm-sub">正在读设置…</div>) : (
          <div className="xm-set">
            {(!s.ready || s.preparing) ? (
              <section className={'xm-onboard' + (s.preparing ? ' is-busy' : '')} aria-label="准备学歌环境">
                <div className="xm-onboard-kicker">{s.preparing ? '正在准备 · 后台进行中' : '第一次使用 · 还差一步'}</div>
                <div className="xm-onboard-title">{s.preparing ? '正在准备学歌环境…' : prepBusy ? '正在开始准备…' : `还差 ${s.needs.length} 项，点一下就能准备好`}</div>
                {(s.separatorEngine ?? 'msst') !== 'uvr6' ? (
                  <>
                    <div className="xm-preset-pick-h">选哪条链路？<span>{s.preparing || prepBusy || recipeBusy ? '正在准备中，等这次装完再换' : s.recipe?.id === 'custom' ? '当前是自定义链路；点任一预设会换成预置链路' : '切换后下面的清单和大小会跟着变'}</span></div>
                    <RecipePresetPicker s={s} disabled={s.preparing || prepBusy || recipeBusy} onPick={(id) => void pickRecipe(id)} />
                  </>
                ) : null}
                {s.preparing ? (
                  <>
                    <div className="xm-onboard-desc">下载在后台进行，可以关掉这个页面去忙别的；回来再看进度就行。</div>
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
                  </>
                ) : (
                  <>
                    <div className="xm-onboard-desc">按「{s.recipe?.name ?? '推荐'}」链路，把学歌要用的环境和模型一次装齐，共约 {gb(needBytes)}。不用一项项点：点下面按钮会自动下载，下完就能学第一首歌。</div>
                    <div className="xm-onboard-needs">
                      {s.needs.map((n, i) => (
                        <span key={n.kind + (n.id ?? String(i))} className="xm-onboard-need">{needLabel(n.name)}{n.bytes ? <em>{gb(n.bytes)}</em> : null}</span>
                      ))}
                    </div>
                    {s.prepareError ? <div className="xm-warn is-bad" style={{ marginTop: 10 }}>上次没装成：{s.prepareError}。网络不好时再点一次会接着装。</div> : null}
                    <div className="xm-onboard-actions">
                      <button type="button" className="xm-onboard-go" disabled={prepBusy} onClick={startPrepare}>
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M12 3v12M7 11l5 5 5-5M4 20h16" /></svg>
                        {prepBusy ? '正在开始…' : `一键准备 · ${s.recipe?.name ?? '推荐'}（补 ${s.needs.length} 项 · 约 ${gb(needBytes)}）`}
                      </button>
                      <span className="xm-onboard-tip">下载在后台进行，不用守着；网断了再点一次会接着装。想换盘装，点上面的「工作流 →」，在里面的「安装与准备」改目录。</span>
                    </div>
                  </>
                )}
              </section>
            ) : null}
            <section className="xm-setcard">
              <div className="xm-setcard-h">
                <span className="xm-setcard-k">我的声音</span>
              </div>
              <div className="xm-set-current">{(() => { const v = s.voices.find((x) => x.id === s.voice); return v ? v.name : '还没选声音'; })()}<span className="xm-set-badge">{s.voices.length ? '正在用' : '未导入'}</span></div>
              {!s.voices.length ? <div className="xm-set-sub">还没导入声音。点上面的「一键准备」会自动装好默认音色小满；想换别的声音再点右边导入。</div> : null}
              <div className="xm-setcard-actions"><button type="button" className="xm-btn xm-btn-sm" onClick={() => setPanel('voice')}>换声音 / 导入</button></div>
            </section>

            <section className="xm-setcard">
              <div className="xm-setcard-h">
                <span className="xm-setcard-k">常用设置</span>
              </div>
              <div className="xm-engseg" role="group" aria-label="分离引擎">
                <button type="button" className={s.separatorEngine !== 'uvr6' ? 'is-on' : ''} disabled={!!engBusy} aria-pressed={s.separatorEngine !== 'uvr6'} onClick={() => void switchEngine('msst')}>MSST<span>默认</span></button>
                <button type="button" className={s.separatorEngine === 'uvr6' ? 'is-on' : ''} disabled={!!engBusy} aria-pressed={s.separatorEngine === 'uvr6'} onClick={() => void switchEngine('uvr6')}>UVR6<span>内置</span></button>
              </div>
              {engBusy ? <div className="xm-set-sub" style={{ marginTop: 6 }}>正在切换到 {engBusy.toUpperCase()}…（切到 UVR6 第一次可能要准备一会儿）</div> : null}
              <div className="xm-set-current" style={{ marginTop: 10 }}>{s.recipe?.name ?? '推荐'}链路</div>
              <div className="xm-set-sub">{s.recipe?.id === 'recommended' || !s.recipe?.id
                ? (s.separatorEngine === 'uvr6'
                  ? 'UVR6 接管分离、拆主唱、去混响；后面照旧修音高 → 定调 → 换声 → 对歌词。'
                  : 'Resurrection 人声分离（BS-RoFormer）→ anvuew 拆主唱（ov2 加速）→ anvuew 去混响 → 修音高（轻修、三裁判 F0、不自动移调）→ 25 步换声 → 节拍/歌词。')
                : s.recipe?.id === 'fast'
                  ? '快速：deux 双轨直出伴奏（不拆主唱、不去混响）→ 修音高 → 定调 → 换声；不带歌词，最快最省。'
                  : s.recipe?.id === 'light'
                    ? '轻量：deux 双轨 → frazer 拆主唱 → anvuew 去混响 → 修音高 → 定调 → 换声；省显存、不带歌词。'
                    : `自定义链路 + ${s.separatorEngine === 'uvr6' ? 'UVR6' : 'MSST'} 引擎；步骤按你在工作流里选的走。`}</div>
              <div className="xm-setcard-actions"><button type="button" className="xm-btn xm-btn-sm" onClick={() => setPanel('finetune')}>常用设置 →</button></div>
            </section>

            <section className="xm-setcard">
              <div className="xm-setcard-h">
                <span className="xm-setcard-k">模型与存放位置</span>
              </div>
              <div className="xm-set-current">{s.preparing ? '正在准备……（后台继续）' : s.ready ? '都装好了' : `还缺 ${s.needs.length} 项`}</div>
              <div className="xm-set-sub">模型装在：{s.paths?.modelsDir || '默认位置（数据目录）'}{s.prepareError ? `。上次没装成：${s.prepareError}，再点一次会接着装。` : ''}</div>
              <div className="xm-setcard-actions"><button type="button" className="xm-btn xm-btn-sm" onClick={() => setPanel('workflow')}>工作流 →</button></div>
            </section>

            <div className="xm-cfg-foot" style={{ marginTop: 2 }}>改完从下一首新学的歌生效；要调引擎、链路、音高、混音，点「常用设置」；要改节点流程，点「工作流」。</div>
          </div>
        )}


        {panel === 'voice' ? (
          <div className="xm-overlay" role="dialog" aria-modal="true" aria-label="我的声音">
            <div className="xm-scrim" title="点空白处关闭" onClick={() => setPanel('')} />
            <div className="xm-drawer xm-setdrawer is-narrow">
              <div className="xm-setdrawer-h">
                <div>
                <div className="xm-setdrawer-t">换声音</div>
                </div>
                <button type="button" className="xm-rp-close" aria-label="关闭" title="关闭" autoFocus onClick={() => setPanel('')}>✕</button>
              </div>
        <section className="xm-vset">
          {s?.bridgeCkpt ? (() => {
            const bv = s.bridgeVoice ? s.voices.find((v) => v.id === s.bridgeVoice) : undefined;
            const label = bv?.name ?? String(s.bridgeCkpt).split(/[\\/]/).pop() ?? '';
            const mismatch = !bv || s.voice !== s.bridgeVoice;
            return <div className="xm-set-sub" style={{ marginTop: 0 }}>正在用：{label}{mismatch ? '（点下面那个就同步）' : ''}</div>;
          })() : null}
          <div className="xm-vset-label">我的声音<span>点一下切换 · × 删除</span></div>
          {s?.voices.length ? (
            <div className="xm-vset-chips">
              {s.voices.map((v) => (
                <span key={v.id} className={'xm-vchip' + (v.id === s.voice ? ' is-on' : '')}>
                  <button type="button" className="xm-vchip-main" disabled={!!voiceBusy} onClick={() => void useVoice(v)}>{v.name}{v.id === s.voice ? <em>正在用</em> : null}</button>
                  <button
                    type="button"
                    className="xm-vchip-x"
                    aria-label={'删掉「' + v.name + '」'}
                    title="删掉这个声音（模型文件一起删）"
                    disabled={!!voiceBusy}
                    onClick={(e) => {
                      e.stopPropagation();
                      if (!confirm('删掉「' + v.name + '」？模型文件（约 1GB）会一起删掉，删了要重新训练或导入。')) return;
                      void removeVoice(v);
                    }}
                  >×</button>
                </span>
              ))}
            </div>
          ) : <div className="xm-set-sub">还没导入声音。学歌要一个 DDSP-SVC 6.3 练出来的 .pt。</div>}

          <div className="xm-vset-div" />
          <div className="xm-vset-label">换声音 / 导入新声音<span>选 .pt 或 .pth 文件</span></div>
          <div className="xm-vset-file">
            <span className="xm-vset-file-ico">{ckptPath.trim() ? <IcoMusic /> : <IcoDoc />}</span>
            <div className="xm-vset-file-text">
              {ckptPath.trim()
                ? (<><b>{ckptPath.split(/[\\/]/).pop()}</b><small title={ckptPath}>{ckptPath.replace(/[\\/][^\\/]*$/, '') || '根目录'}</small></>)
                : (<><b>还没选文件</b><small>点「浏览」选 .pt / .pth</small></>)}
            </div>
            <button type="button" className="xm-btn xm-btn-sm" onClick={() => setVoiceBrowse(true)}>浏览</button>
            <button type="button" className="xm-btn xm-btn-sm xm-btn-primary" disabled={!ckptPath.trim()} onClick={() => void useBridgeCkpt()}>确定</button>
          </div>
          {ckptNote ? <div className="xm-set-sub" style={{ marginTop: 6 }}>{ckptNote}</div> : null}
          {msg ? <div className={msgBad ? 'xm-warn is-bad' : 'xm-sub'} role={msgBad ? 'alert' : 'status'}>{msg}</div> : null}
        </section>
            </div>
          </div>
        ) : null}
        {voiceBrowse ? <DirPick start={(() => { try { return localStorage.getItem('dsh-xiaoman-cover.voiceDir') || '@drives'; } catch { return '@drives'; } })()} title="选声音模型文件" hint="选 .pt / .pth；点一下文件就选中" fileMode ext="pt,pth,index" onPick={(p) => { setCkptPath(p); try { localStorage.setItem('dsh-xiaoman-cover.voiceDir', p.replace(/[\\/][^\\/]*$/, '')); } catch { /* ignore */ } }} onClose={() => setVoiceBrowse(false)} /> : null}
      </div>
    </div>
  );
}
