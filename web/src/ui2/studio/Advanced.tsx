import React, { useEffect, useRef, useState } from 'react';
import { BASE, post, cleanName, gb, fmtSec, PITCH_ENGINES, optStyle, type StudioState } from './shared';
import { Workflow } from './Workflow';
import { effectiveSteps, type WfStep, type WfUse } from './workflowModel';
import type { StepSchema } from '../../stepSchema';

/** 旧后端没返回 stepSchema 时的名字兜底（正常情况全部来自 s.stepSchema，不再硬编码步骤库） */
const LEGACY_STEP_NAMES: Record<string, string> = {
  load: '取音频', separate: '分离人声', duet: '拆男女声', duet2: '第二声部换声', karaoke: '拆主唱', dereverb: '去混响', lyrics: '对歌词',
  opentune: 'OpenTune 修音准', pitch: '修音高', convert: '换成我的声音', analyze: '段落分析',
  mix: '混音', denoise: '降噪', deess: '去齿音', enhance: '人声增强', loudnorm: '响度统一',
};

const PATH_FIELDS: Array<{ key: string; label: string; hint: string }> = [
  { key: 'msstPython', label: '分离用的 python', hint: '留空 = 数据目录/msst 的 torch 环境' },
  { key: 'msstHome', label: '分离模型目录', hint: '留空 = 数据目录/msst' },
  { key: 'logicCkpt', label: '六轨分离权重', hint: 'logic_roformer.pt' },
  { key: 'logicCfg', label: '六轨分离配置', hint: 'logic_pro_config_v1.yaml' },
  { key: 'karaCkpt', label: '拆主唱权重', hint: '默认 mel_band_roformer_karaoke_becruily.ckpt（自定义 kara-becruily 用；推荐链路自动用 kara-anvuew）' },
  { key: 'karaCfg', label: '拆主唱配置', hint: '默认 config_karaoke_becruily.yaml' },
  { key: 'dereverbCkpt', label: '去混响权重', hint: 'dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt' },
  { key: 'dereverbCfg', label: '去混响配置', hint: 'dereverb_mel_band_roformer_anvuew.yaml' },
  { key: 'svcUrl', label: '换声桥地址', hint: '空 = http://127.0.0.1:9881' },
  { key: 'asrCli', label: 'ASR 程序', hint: '留空 = 数据目录/asr/' },
  { key: 'asrModel', label: 'ASR 模型', hint: 'qwen3-asr-1.7b-q8_0.gguf' },
  { key: 'asrAligner', label: '对时间模型', hint: 'qwen3-forced-aligner-0.6b-q8_0.gguf' },
  { key: 'whisperCli', label: 'Whisper 程序（兜底）', hint: 'whisper-cli.exe' },
  { key: 'whisperGgml', label: 'Whisper 模型（兜底）', hint: 'ggml-large-v3.bin' },
  { key: 'msstEntry', label: '启动脚本', hint: '留空用包里自带的 run_msst.py' },
  { key: 'modelsDir', label: '模型目录', hint: '留空 = 数据目录/models；改完要重启' },
  { key: 'uvr6Cli', label: 'UVR6 CLI（可选）', hint: '留空 = 用插件内置 UVR6 推理代码和学歌环境；也可填外部 UVR_CLI.exe' },
  { key: 'uvr6ModelsDir', label: 'UVR6 模型目录', hint: '留空 = UVR6 自带 models；也可填旧 UVR5 模型目录（如 <数据目录>\\models\\uvr5\\app\\models）' },
];

type AdvTab = 'common' | 'workflow';
export function Advanced({ s, reload, tab: tabProp }: { s: StudioState; reload: () => void; tab?: AdvTab }) {
  const [msg, setMsg] = useState('');
  // 第 10 步（哥哥要求精简常用设置页）：音高提取 / 混音比例 / 路径 / 匿名统计默认收起进「更多设置」
  const [moreOpen, setMoreOpen] = useState(false);
  // 2026-12-20：常用与工作流已拆成两个独立入口，这里不再有分页条；tab 由 Studio 决定（设置页传 common，「高级设置 → 工作流」传 workflow）
  const tab = tabProp ?? 'common';
  const schemas = s.stepSchema ?? [];
  const stepDef = (id: string): StepSchema | undefined => schemas.find((x) => x.id === id);
  const stepNeeds = (id: string) => stepDef(id)?.needs ?? [];
  const chainOk = (ids: string[]) => ids.every((id, i) => stepNeeds(id).every((n) => !ids.includes(n) || ids.indexOf(n) < i));
  const stepName = (id: string) => stepDef(id)?.name ?? LEGACY_STEP_NAMES[id] ?? id;
  // 混音比例拖动时的临时值（松手才保存，拖动过程中不刷接口）
  const [mixH, setMixH] = useState<number | null>(null);
  const [mixA, setMixA] = useState<number | null>(null);
  const [mixHText, setMixHText] = useState<string | null>(null);
  const [mixAText, setMixAText] = useState<string | null>(null);
  const saveMix = (key: 'harmonyMix' | 'accompanimentMix', v: number, clear: () => void) => {
    void post('settings', { [key]: v }).then((r) => {
      clear();
      if (!r.ok) { setNote(r.error ?? '没存上'); reload(); return; }
      // 工作流里 mix 节点显式覆盖过这一项时一起改，常用页与工作流始终是同一个值
      const prev = effectiveSteps(localRef.current as WfUse);
      const mixStep = prev.find((x) => x.id === 'mix');
      if (mixStep?.params && key in mixStep.params) {
        const next = prev.map((x) => x.id === 'mix' ? { ...x, params: { ...(x.params ?? {}), [key]: v } } : x);
        setCustom({ steps: next });
      } else {
        reload();
      }
    });
  };
  const [telemetry, setTelemetry] = useState<{ enabled: boolean; sentAt?: string } | null>(null);
  useEffect(() => { fetch(BASE + '/telemetry').then((r) => r.json()).then((r) => setTelemetry(r.telemetry)).catch(() => {}); }, []);
  const toggleTelemetry = (enabled: boolean) => {
    void post('telemetry', { enabled, asked: true }).then((r) => setTelemetry(r.telemetry)).catch(() => {});
  };
  // 2026-12-30 0.4.8：AI 访问（MCP）——默认关；打开后支持 MCP 的 AI 客户端可用 `xiaoman-rust-shell.exe --mcp` 操作
  const mcpConfig = JSON.stringify({ mcpServers: { 'xiaoman-sing': { command: s.mcpExe || 'xiaoman-rust-shell.exe', args: ['--mcp'] } } }, null, 2);
  const [openStep, setOpenStep] = useState<Record<string, boolean>>({});
  const [pathOpen, setPathOpen] = useState(false);
  const propUse = s.recipe.use as Record<string, unknown>;
  // 乐观本地配方 + 串行保存队列：连续点「↓/开关/下拉」时每次都基于上一次未落盘的结果，且请求按顺序发，不会被 2 秒轮询的旧值覆盖
  const [localUse, setLocalUse] = useState<Record<string, unknown>>(propUse);
  const localRef = useRef(localUse);
  const pendingRef = useRef(0);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  // 保存失败时不拿轮询的旧值盖掉本地改动；切到别的预设后恢复同步
  const failedRef = useRef(false);
  const failRecipeRef = useRef('');
  const [saveState, setSaveState] = useState<'idle' | 'saving' | 'saved' | 'error'>('saved');
  const [saveError, setSaveError] = useState('');
  useEffect(() => {
    if (pendingRef.current > 0) return;
    if (failedRef.current && s.recipe.id === failRecipeRef.current) return;
    failedRef.current = false;
    localRef.current = propUse;
    setLocalUse(propUse);
  }, [propUse]);
  const setCustom = (patch: Record<string, unknown>) => {
    failedRef.current = false;
    const next = { ...localRef.current, ...patch };
    localRef.current = next;
    setLocalUse(next);
    pendingRef.current += 1;
    setSaveState('saving');
    setSaveError('');
    queueRef.current = queueRef.current.then(async () => {
      let ok = false;
      try {
        const r = await post('recipe', { id: 'custom', custom: next });
        if (!r || r.ok === false) {
          failedRef.current = true;
          failRecipeRef.current = s.recipe.id;
          setSaveState('error');
          setSaveError(String(r?.error ?? '配方没保存上'));
        } else {
          ok = true;
          failedRef.current = false;
          await reload();
        }
      } catch (e) {
        failedRef.current = true;
        failRecipeRef.current = s.recipe.id;
        setSaveState('error');
        setSaveError(String((e as Error)?.message ?? e));
      } finally {
        pendingRef.current -= 1;
        if (ok && pendingRef.current === 0) { setSaveState('saved'); setSaveError(''); }
      }
    });
  };
  // 常用页与工作流页读写同一份 localUse.steps：这里从生效链推导显示顺序，写回时保留每一步已有的 params/backend
  const wfUse = localUse as WfUse;
  const chain = effectiveSteps(wfUse).map((x) => x.id);
  const mixNow = effectiveSteps(wfUse).find((x) => x.id === 'mix');
  const mixP = (mixNow?.params ?? {}) as Record<string, unknown>;
  const savedMixH = typeof mixP.harmonyMix === 'number' ? mixP.harmonyMix : (s.harmonyMix ?? 0.4);
  const savedMixA = typeof mixP.accompanimentMix === 'number' ? mixP.accompanimentMix : (s.accompanimentMix ?? 0.8);
  const currentSteps = (): WfStep[] => effectiveSteps(localRef.current as WfUse);
  const fillModels = (patch: Record<string, unknown>, ids: string[]) => {
    for (const id of ['karaoke', 'dereverb']) {
      if (ids.includes(id) && !(id in patch ? patch[id] : localRef.current[id])) {
        const m = s.models.find((x) => x.step === id && x.installed) ?? s.models.find((x) => x.step === id);
        if (m) patch[id] = m.id;
      }
    }
    if (ids.includes('pitch') && !localRef.current.pitch) patch.pitch = true;
    return patch;
  };
  const saveChain = (ids: string[]) => {
    const prev = currentSteps();
    const next = ids.map((id) => prev.find((x) => x.id === id) ?? { id });
    const patch = fillModels({ steps: next }, ids);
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
    const prev = currentSteps();
    const on = !!value;
    // 必选步骤不能关闭（例如「修音高」的开关；缺了它保存会被后端拒绝）
    if (!on && stepDef(id)?.optional === false) {
      const t = '「' + stepName(id) + '」是必选步骤，不能关闭';
      setNote(t);
      setMsg(t);
      return;
    }
    let next = prev;
    if (!on && prev.some((x) => x.id === id)) {
      next = prev.filter((x) => x.id !== id);
      if (!chainOk(next.map((x) => x.id))) { setNote('去不掉：后面有步骤要「' + stepName(id) + '」的结果'); return; }
    }
    if (on && !prev.some((x) => x.id === id)) {
      // 插到它所有依赖的后面；别人加优化步骤也一样，按 needs 放，不靠猜
      const ids = prev.map((x) => x.id);
      const needs = stepNeeds(id).filter((n) => ids.includes(n));
      const at = needs.length ? Math.max(...needs.map((n) => ids.indexOf(n))) + 1 : ids.length;
      next = [...prev];
      next.splice(at, 0, { id });
      if (!chainOk(next.map((x) => x.id))) { setNote('加不进去：它依赖的步骤不在链路里'); return; }
    }
    const patch: Record<string, unknown> = { steps: next };
    // 下拉里选的具体模型/开关值写回 use[id]（true/false/null 是由 steps 表达开关，不写）
    if (value !== true && value !== false && value !== null && value !== undefined) patch[id] = value;
    fillModels(patch, next.map((x) => x.id));
    setNote('');
    setCustom(patch);
    setMsg('链路已保存：下次学歌按新链路，不用重启');
  };
  const candidates = schemas.filter((d) => !chain.includes(d.id));
  // convert 的步数：工作流节点显式覆盖优先，否则用 use.svc.step（跟随配方）
  const convStepOverride = (effectiveSteps(wfUse).find((x) => x.id === 'convert')?.params as Record<string, unknown> | undefined)?.step;
  const convStepShown = typeof convStepOverride === 'number' && convStepOverride > 0 ? convStepOverride : (((localUse as { svc?: { step?: number } }).svc?.step) ?? '');
  const setConvStep = (v: string) => {
    const svc = { ...((localRef.current as { svc?: { step?: number; chunkSec?: number } }).svc), step: v ? Number(v) : undefined };
    const prev = currentSteps();
    const next = prev.map((x) => {
      if (x.id !== 'convert' || !x.params) return x;
      const params = { ...x.params };
      delete params.step;
      const out: WfStep = { ...x };
      if (Object.keys(params).length) out.params = params;
      else delete out.params;
      return out;
    });
    setCustom({ svc, steps: next });
  };
  const uvrField = (id: string) => id === 'separate' ? 'uvr6Model' : id === 'karaoke' ? 'uvr6KaraokeModel' : 'uvr6DereverbModel';
  const uvrCurrent = (id: string) => id === 'separate' ? (s.uvr6Model || 'MB-Roformer-Kim')
    : id === 'karaoke' ? (s.uvr6KaraokeModel || 'mel_band_roformer_karaoke_becruily.ckpt') : (s.uvr6DereverbModel || 'dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt');
  const stepText = (id: string, val: unknown): string => {
    if (id === 'pitch') return val ? '开' : '关';
    if (s.separatorEngine === 'uvr6') {
      if (id === 'separate') return (s.uvr6EnsembleModels?.length ?? 0) >= 2 ? 'UVR6 · 合奏（' + s.uvr6EnsembleModels!.length + ' 个模型）' : 'UVR6 · ' + (s.uvr6Model || 'MB-Roformer-Kim');
      if (id === 'karaoke' && val) return 'UVR6 · ' + (s.uvr6KaraokeModel || 'mel_band_roformer_karaoke_becruily.ckpt');
      if (id === 'dereverb' && val) return 'UVR6 · ' + (s.uvr6DereverbModel || 'dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt');
    }
    if (id === 'convert') {
      const st = (localUse as { svc?: { step?: number } }).svc?.step;
      const fast = localUse.separate !== 'logic-roformer';
      return 'SVC 桥 · ' + (st ? st + ' 步' : fast ? '25 步' : '50 步');
    }
    if (id === 'lyrics') return s.asr?.route === 'qwen' ? 'Qwen3-ASR（Whisper 兜底）' : s.asr?.route === 'whisper-cpp' ? 'Whisper（兜底）' : '还没装听词组件';
    const opts = s.models.filter((m) => m.step === id && (m.installed || m.id === val));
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
    <div className={'xm-panel xm-adv-embedded' + (tab === 'workflow' ? ' is-wf' : '')}>
      {tab === 'common' ? (
        <>
          <div className="xm-wf-tabnote xm-set-msg" style={{ marginBottom: 6 }}>{msg || (s.recipe.id === 'custom' ? '当前：自定义配方' : `当前：${s.recipe.name || '推荐'}预设`)}</div>
          <div className="xm-panel-h xm-train-head">
            <span>链路步骤</span>
          </div>
          <div className="xm-sub">每一步用什么模型；换配方会回到推荐路线。</div>
          <div className="xm-chain">
            {chain.map((id, i) => {
              const def = stepDef(id);
              const nm = def?.name ?? stepName(id);
              const opt = def?.optional === true;
              const val = localUse[id];
              const options = s.models.filter((m) => m.step === id && (m.installed || m.id === val));
              const canOpen = id === 'pitch' || id === 'convert' || options.length > 0 || opt;
              const toggleOpen = () => { if (canOpen) setOpenStep((o) => ({ ...o, [id]: !o[id] })); };
              return (
                <div key={id} className="xm-link" role={canOpen ? 'button' : undefined} tabIndex={canOpen ? 0 : undefined}
                  aria-expanded={canOpen ? !!openStep[id] : undefined} aria-label={canOpen ? (nm + ' 设置') : undefined}
                  title={canOpen ? '点击展开或收起设置' : undefined}
                  onClick={toggleOpen}
                  onKeyDown={(e) => { if (e.target !== e.currentTarget) return; if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); toggleOpen(); } }}>
                  <span className="xm-link-n">{i + 1}</span>
                  <span className="xm-link-name">{nm}</span>
                  {!openStep[id] ? <span className="xm-link-now">{stepText(id, val)}</span> : null}
                  <span className="xm-link-ctl" style={{ display: openStep[id] ? undefined : 'none' }} onClick={(e) => e.stopPropagation()}>
                    {id === 'pitch' ? (
                      <label className="xm-switch"><input type="checkbox" aria-label="开启修音高" checked={!!val} onChange={(e) => applyStep('pitch', e.target.checked)} /><i /></label>
                    ) : s.separatorEngine === 'uvr6' && (id === 'separate' || id === 'karaoke' || id === 'dereverb') ? (
                      <select aria-label={nm + ' UVR6 模型'} value={id !== 'separate' && !val ? '' : uvrCurrent(id)} onChange={(e) => {
                        const next = e.target.value;
                        if (!next) { applyStep(id, null); return; }
                        const key = uvrField(id);
                        void post('settings', { [key]: next }).then((r) => { if (r.ok) reload(); else setNote(r.error ?? '没存上'); });
                      }}>
                        {opt ? <option value="">关掉</option> : null}
                        {(() => {
                          const names = (s.uvrModels ?? []).filter((m) => m.use === id).map((m) => m.name);
                          const cur = uvrCurrent(id);
                          if (cur && !names.includes(cur)) names.unshift(cur);
                          if (!names.length) return <option value={cur}>{cur}</option>;
                          return names.map((n) => <option key={n} value={n}>{n}</option>);
                        })()}
                      </select>
                    ) : options.length ? (
                      <select aria-label={nm + ' 模型'} value={val ? String(val) : ''} onChange={(e) => applyStep(id, e.target.value || null)}>
                        {opt ? <option value="">关掉</option> : null}
                        {options.map((m) => <option key={m.id} value={m.id} style={optStyle(m)}>{cleanName(m.name)}</option>)}
                      </select>
                    ) : opt ? (
                      <button className="xm-mini-btn" onClick={() => applyStep(id, false)}>去掉这一步</button>
                    ) : <span className="xm-link-fixed">{s.separatorEngine === 'uvr6' && id === 'separate' ? ('UVR6 · ' + (s.uvr6Model || 'MB-Roformer-Kim')) : s.separatorEngine === 'uvr6' && id === 'karaoke' ? ('UVR6 · ' + (s.uvr6KaraokeModel || 'mel_band_roformer_karaoke_becruily.ckpt')) : s.separatorEngine === 'uvr6' && id === 'dereverb' ? ('UVR6 · ' + (s.uvr6DereverbModel || 'dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt')) : id === 'convert' ? (
                      <span className="xm-key">SVC 桥 ·
                        <select value={String(convStepShown)} onChange={(e) => setConvStep(e.target.value)}>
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
              <select aria-label="添加链路步骤" defaultValue="" onChange={(e) => {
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
            <span>AI 访问（MCP）</span>
            <span className="xm-sub" style={{ margin: 0 }}>{s.aiAccess ? '开' : '关'}</span>
          </div>
          <div className="xm-sub">
            默认关。打开后，支持 MCP 的 AI 客户端可以运行 <code>xiaoman-rust-shell.exe --mcp</code> 来操作小满的歌（查状态、学歌、播放、修音等，和 DSH 里的 music_* 工具一样）；用的时候软件（或 DSH 唱歌插件）要开着。关掉后立刻不响应。
          </div>
          <div className="xm-row" style={{ marginTop: 8 }}>
            <label className="xm-switch">
              <input type="checkbox" aria-label="允许 AI 客户端访问（MCP）" checked={!!s.aiAccess} onChange={(e) => {
                const on = e.target.checked;
                void post('settings', { aiAccess: on }).then((r) => { if (r.ok) reload(); else setNote(r.error ?? '没存上'); });
              }} />
              <i />
            </label>
            <span className="xm-sub" style={{ margin: 0 }}>{s.aiAccess ? '开：AI 客户端可以操作' : '关：AI 客户端连上也不会执行'}</span>
          </div>
          <div className="xm-sub" style={{ marginTop: 10 }}>MCP 配置（复制到 AI 客户端）：</div>
          <textarea className="xm-input" readOnly rows={6} aria-label="MCP 配置" style={{ fontFamily: 'monospace', fontSize: 12, lineHeight: 1.5, resize: 'none' }} value={mcpConfig} />
          <div className="xm-row" style={{ marginTop: 6, gap: 8 }}>
            <button className="xm-btn xm-btn-sm" onClick={() => {
              if (navigator.clipboard?.writeText) {
                void navigator.clipboard.writeText(mcpConfig).then(() => setMsg('MCP 配置复制好了')).catch(() => setMsg('复制没成，手动复制框里的文字'));
              } else setMsg('复制没成，手动复制框里的文字');
            }}>复制配置</button>
            <span className="xm-sub" style={{ margin: 0 }}>command 是当前这份程序的完整路径</span>
          </div>

          <button type="button" className="xm-panel-h xm-train-head xm-cfg-fold" style={{ marginTop: 16 }} aria-expanded={moreOpen} onClick={() => setMoreOpen((x) => !x)}>
            <span>更多设置</span>
            <span className="xm-sub">{moreOpen ? '收起 ▴' : '音高提取 · 混音比例 · 路径 · 匿名安装统计 · AI 访问（MCP）　展开 ▾'}</span>
          </button>
          {moreOpen ? (<div className="xm-cfg-more-body">

          <div className="xm-panel-h xm-train-head" style={{ marginTop: 16 }}>
            <span>音高提取</span>
            <span className="xm-sub" style={{ margin: 0 }}>{PITCH_ENGINES.find((x) => x.id === (s.pitchEngine ?? 'judge'))?.label ?? 'RMVPE（稳，默认）'}</span>
          </div>
          <div className="xm-sub">换声时用什么听音高。默认三裁判 F0（RMVPE + FCPE 先判，差超过 300 音分时 SwiftF0 / Pitchy-Sing / PESTO 多数投票）；RMVPE 稳定，可手动选。</div>
          <div className="xm-row" style={{ marginTop: 8 }}>
            <select className="xm-input" aria-label="音高提取器" value={s.pitchEngine ?? 'judge'} onChange={(e) => {
              const v = e.target.value;
              void post('settings', { pitchEngine: v }).then((r) => { if (r.ok) reload(); else setNote(r.error ?? '没存上'); });
            }}>
              {PITCH_ENGINES.map((x) => <option key={x.id} value={x.id}>{x.label}</option>)}
            </select>
          </div>
          <div className="xm-sub">{PITCH_ENGINES.find((x) => x.id === (s.pitchEngine ?? 'judge'))?.note}</div>
          <div className="xm-sub">改完，下一首新学的歌生效。</div>

          <div className="xm-panel-h xm-train-head" style={{ marginTop: 16 }}>
            <span>混音比例</span>
            <span className="xm-sub" style={{ margin: 0 }}>伴唱 {Math.round((mixH ?? savedMixH) * 100)}% · 伴奏 {Math.round((mixA ?? savedMixA) * 100)}%</span>
          </div>
          <div className="xm-sub">伴唱 = 原曲和声（不换声），0 为不要；人声 1、伴奏 0.8 时伴奏稍收、人声更突出（默认 0.8，滑块可调）。</div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginTop: 10 }}>
            <span style={{ width: 40, fontSize: 12 }}>伴唱</span>
            <input type="range" aria-label="伴唱比例" min={0} max={1} step={0.05} style={{ flex: 1 }} value={mixH ?? savedMixH}
              onChange={(e) => setMixH(Number(e.target.value))}
              onPointerUp={(e) => saveMix('harmonyMix', Number((e.target as HTMLInputElement).value), () => setMixH(null))}
              onKeyUp={(e) => { if (['ArrowLeft','ArrowRight','ArrowUp','ArrowDown','Home','End','PageUp','PageDown'].includes(e.key)) saveMix('harmonyMix', Number((e.target as HTMLInputElement).value), () => setMixH(null)); }}
              onBlur={(e) => { if (mixH !== null) saveMix('harmonyMix', Number(e.currentTarget.value), () => setMixH(null)); }} />
            <input className="xm-input xm-num" aria-label="伴唱比例数值" type="number" min={0} max={1} step={0.05} value={mixHText ?? String(mixH ?? savedMixH)}
              onChange={(e) => setMixHText(e.target.value)}
              onBlur={(e) => {
                const raw = e.target.value.trim(); setMixHText(null);
                const n = Number(raw); if (!raw || !Number.isFinite(n)) { reload(); return; }
                const v2 = Math.max(0, Math.min(1, n)); setMixH(v2); saveMix('harmonyMix', v2, () => setMixH(null));
              }} />
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginTop: 6 }}>
            <span style={{ width: 40, fontSize: 12 }}>伴奏</span>
            <input type="range" aria-label="伴奏比例" min={0} max={1.5} step={0.05} style={{ flex: 1 }} value={mixA ?? savedMixA}
              onChange={(e) => setMixA(Number(e.target.value))}
              onPointerUp={(e) => saveMix('accompanimentMix', Number((e.target as HTMLInputElement).value), () => setMixA(null))}
              onKeyUp={(e) => { if (['ArrowLeft','ArrowRight','ArrowUp','ArrowDown','Home','End','PageUp','PageDown'].includes(e.key)) saveMix('accompanimentMix', Number((e.target as HTMLInputElement).value), () => setMixA(null)); }}
              onBlur={(e) => { if (mixA !== null) saveMix('accompanimentMix', Number(e.currentTarget.value), () => setMixA(null)); }} />
            <input className="xm-input xm-num" aria-label="伴奏比例数值" type="number" min={0} max={1.5} step={0.05} value={mixAText ?? String(mixA ?? savedMixA)}
              onChange={(e) => setMixAText(e.target.value)}
              onBlur={(e) => {
                const raw = e.target.value.trim(); setMixAText(null);
                const n = Number(raw); if (!raw || !Number.isFinite(n)) { reload(); return; }
                const v2 = Math.max(0, Math.min(1.5, n)); setMixA(v2); saveMix('accompanimentMix', v2, () => setMixA(null));
              }} />
          </div>

          <button type="button" className="xm-panel-h xm-train-head" style={{ marginTop: 16, width: '100%', textAlign: 'left' }} aria-expanded={pathOpen} onClick={() => setPathOpen((x) => !x)}>
            <span>路径</span>
            <span className="xm-sub xm-toggle" style={{ margin: 0 }}>{pathOpen ? '收起' : '展开'}</span>
          </button>
          {pathOpen ? (<>
            <div className="xm-sub">一般不用填，留空就用插件默认位置。</div>
            <div className="xm-sub" style={{ lineHeight: 1.7 }}>
              模型都在这几处：分离权重 <code>{s.pathDefaults?.msstHome ?? ''}/pretrain</code>、分离配置 <code>{s.pathDefaults?.msstHome ?? ''}/configs</code>、其他模型 <code>{s.pathDefaults?.modelsDir ?? ''}</code>。
            </div>
            <div className="xm-row" style={{ marginTop: 8, gap: 8 }}>
              <button className="xm-btn xm-btn-sm" onClick={() => void post('open-dir', { which: 'pretrain' })}>打开分离权重目录</button>
              <button className="xm-btn xm-btn-sm" onClick={() => void post('open-dir', { which: 'models' })}>打开模型目录</button>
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
          <input type="checkbox" aria-label="匿名安装统计" checked={!!telemetry?.enabled} onChange={(e) => toggleTelemetry(e.target.checked)} />
          <i />
        </label>
        <span className="xm-sub" style={{ margin: 0 }}>{telemetry?.enabled ? '开' : '关'}</span>
      </div>
          </div>
          ) : null}
        </>
      ) : (
        <Workflow s={s} localUse={wfUse} setCustom={setCustom} reload={reload} saveState={saveState} saveError={saveError} />
      )}
      {tab === 'common' && msg ? <div className="xm-sub">{msg}</div> : null}
    </div>
  );
}
