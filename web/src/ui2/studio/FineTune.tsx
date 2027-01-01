/**
 * 内核精调层（2026-12-20 实验副本）：左链路 + 右检查器，苹果式外壳里的「强内核」。
 * 只复用 workflowModel 的纯函数与 shared 的接口，不改现有 Advanced / Workflow。
 *
 * 数据流：savedSteps = effectiveSteps(s.recipe.use)；draftSteps 为本地草稿；
 * 参数/开关/全局项改动先进草稿，点「保存」一次性 POST /recipe + /settings。
 */
import { useEffect, useMemo, useRef, useState } from 'react';
import { BASE, post, cleanName, gb, PITCH_ENGINES, isCaution, optStyle, type StudioState } from './shared';
import { CacheCard } from './CacheCard';
import { effectiveSteps, canToggle, setStepParam, resetNodeParams, effectiveParamValue, isParamOverridden, formatParamValue, diffSteps, orderSteps, GROUP_LABEL, type WfStep, type WfUse } from './workflowModel';
import type { StepSchema, StepParamDef, StepParamValue } from '../../stepSchema';

interface FineTuneProps {
  s: StudioState;
  reload: () => void;
  onNote?: (msg: string) => void;
  /** 2026-12-31：跳去「训练我的声音」页面（从拆男女声页直接去训练自己的音色） */
  onTrain?: () => void;
}

const PRESETS: Array<{ id: string; name: string; brief: string }> = [
  { id: 'recommended', name: '推荐', brief: '质量最好 · 分离最干净' },
  { id: 'fast', name: '快速', brief: '学得快 · 伴奏可能略残留' },
  { id: 'light', name: '轻量', brief: '最省显存 · 音质降一档' },
  { id: 'custom', name: '自定义', brief: '按你自己选的链路走' },
];

/** 常用设置里「路径」的字段（与旧 Advanced 一致；一般不用填，留空=默认位置） */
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
  { key: 'whisperCli', label: 'Whisper 程序（兜底）', hint: 'whisper-cli' },
  { key: 'whisperGgml', label: 'Whisper 模型（兜底）', hint: 'ggml-large-v3.bin' },
  { key: 'msstEntry', label: '启动脚本', hint: '留空用包里自带的 run_msst.py' },
  { key: 'modelsDir', label: '模型目录', hint: '留空 = 数据目录/models；改完要重启' },
  { key: 'uvr6Cli', label: 'UVR6 CLI（可选）', hint: '留空 = 用插件内置 UVR6 推理代码和学歌环境' },
  { key: 'uvr6ModelsDir', label: 'UVR6 模型目录', hint: '留空 = UVR6 自带 models' },
];

/** UVR6 合奏合并算法（值必须与 UVR6 CLI 的 --algorithm 名称一致） */
const ALGS: Array<{ value: string; label: string }> = [
  { value: 'Max Spec/Min Spec', label: '推荐 · 人声更清楚（默认）' },
  { value: 'Average/Average', label: '平均 · 更自然柔和' },
  { value: 'Max Spec/Max Spec', label: '保留最多细节（可能带点杂音）' },
  { value: 'Min Spec/Min Spec', label: '最保守 · 更干净（可能偏闷）' },
];
const archOf = (method: string) => method === 'vr' ? 'VR Arc' : method === 'demucs' ? 'Demucs' : 'MDX-Net';

/** 数字参数：滑杆 + 数字框，松手/回车才提交（与 Workflow 的 NumberParam 同思路）。 */
function NumField({ pd, value, fallback, onCommit }: {
  pd: StepParamDef; value: number; fallback?: number; onCommit: (v: number) => void;
}) {
  const [text, setText] = useState<string | null>(null);
  const lo = pd.min ?? 0, hi = pd.max ?? 100;
  const typed = text !== null && text.trim() !== '' && Number.isFinite(Number(text)) ? Number(text) : value;
  const commit = () => {
    if (text === null) return;
    const trimmed = text.trim();
    setText(null);
    // 2026-12-20：清空数字框后失焦/回车 = 放弃这次输入（回显原值），绝不能把空串当 0 提交成下限（强度会变 0 = 不修音）
    if (!trimmed) return;
    const raw = Number(trimmed);
    if (!Number.isFinite(raw)) return;
    onCommit(Math.max(lo, Math.min(hi, raw)));
  };
  return (
    <div className="xm-ft-field">
      <div className="xm-ft-field-h">
        <label>{pd.label}{pd.unit ? `（${pd.unit}）` : ''}</label>
        <span className="xm-ft-val">{formatParamValue(typed)}{pd.unit ?? ''}</span>
        {fallback !== undefined ? <button type="button" className="xm-ft-mini" onClick={() => onCommit(fallback)}>默认</button> : null}
      </div>
      <div className="xm-ft-ctl">
        <input type="range" className="xm-ft-range" aria-label={pd.label} min={lo} max={hi} step={pd.step ?? 1}
          value={Math.max(lo, Math.min(hi, typed))}
          onChange={(e) => setText(e.target.value)} onPointerUp={commit} onBlur={commit}
          onKeyUp={(e) => { if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(e.key)) commit(); }} />
        <input type="number" className="xm-ft-num" aria-label={pd.label + '数值'} min={lo} max={hi} step={pd.step ?? 1}
          value={text ?? formatParamValue(value)}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); if (e.key === 'Escape') setText(null); }}
          onBlur={commit} />
      </div>
      {pd.desc ? <div className="xm-ft-hint">{pd.desc}</div> : null}
    </div>
  );
}

/** 开关参数（如「保留颤音」）：开关行 + 说明。 */
function SwitchField({ pd, value, onCommit }: {
  pd: StepParamDef; value: boolean; onCommit: (v: boolean) => void;
}) {
  return (
    <div className="xm-ft-field">
      <div className="xm-ft-field-h">
        <label>{pd.label}</label>
        <button type="button" className={'xm-ft-sw' + (value ? '' : ' is-off')} role="switch" aria-checked={value}
          aria-label={pd.label} onClick={() => onCommit(!value)}><i /></button>
        <span className="xm-ft-val">{value ? '开' : '关'}</span>
      </div>
      {pd.desc ? <div className="xm-ft-hint">{pd.desc}</div> : null}
    </div>
  );
}

/** 参数行统一分发：number → 滑杆；switch → 开关；其它类型（select/text）→ 下拉/输入框。 */
function ParamField({ pd, value, fallback, onCommit }: {
  pd: StepParamDef; value: StepParamValue; fallback?: StepParamValue;
  onCommit: (v: StepParamValue) => void;
}) {
  if (pd.type === 'switch') return <SwitchField pd={pd} value={value === true} onCommit={(v) => onCommit(v)} />;
  if (pd.type === 'select' && pd.options?.length) {
    return (
      <div className="xm-ft-field">
        <div className="xm-ft-field-h"><label>{pd.label}</label></div>
        <select className="xm-ft-select" aria-label={pd.label} value={String(value)} onChange={(e) => onCommit(e.target.value)}>
          {pd.options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
        </select>
        {pd.desc ? <div className="xm-ft-hint">{pd.desc}</div> : null}
      </div>
    );
  }
  if (pd.type === 'text') {
    return (
      <div className="xm-ft-field">
        <div className="xm-ft-field-h"><label>{pd.label}</label></div>
        <input className="xm-ft-select" aria-label={pd.label} value={String(value)} onChange={(e) => onCommit(e.target.value)} />
        {pd.desc ? <div className="xm-ft-hint">{pd.desc}</div> : null}
      </div>
    );
  }
  return <NumField pd={pd} value={typeof value === 'number' ? value : Number(value) || 0}
    fallback={typeof fallback === 'number' ? fallback : undefined} onCommit={(v) => onCommit(v)} />;
}

export function FineTune({ s, reload, onNote, onBack, onTrain }: FineTuneProps & { onBack?: () => void }) {
  const schemas: StepSchema[] = s.stepSchema ?? [];
  const byId = useMemo(() => new Map(schemas.map((x) => [x.id, x])), [schemas]);
  const savedSteps = useMemo(() => effectiveSteps(s.recipe.use as WfUse), [s.recipe.use]);
  const [draftSteps, setDraftSteps] = useState<WfStep[] | null>(null);
  const steps = draftSteps ?? savedSteps;
  const [selectedId, setSelectedId] = useState('pitch');
  const [saving, setSaving] = useState(false);
  const [note, setNote] = useState('');
  const [err, setErr] = useState('');
  // 全局项草稿（模型/声音/引擎/音高提取/歌词线路），与 steps 一起保存
  const [pend, setPend] = useState<Record<string, unknown>>({});
  const pendRef = useRef(pend);
  pendRef.current = pend;
  // 路径（全局）：本地副本，点「保存路径」才写 settings.paths
  const [pv, setPv] = useState<Record<string, string>>({});
  const pvInit = useRef(false);
  useEffect(() => {
    if (pvInit.current || !s.paths) return;
    pvInit.current = true;
    const d = s.pathDefaults ?? {};
    const merged: Record<string, string> = { ...(s.paths ?? {}) };
    for (const k of Object.keys(d)) if (!String(merged[k] ?? '').trim()) merged[k] = d[k];
    setPv(merged);
  }, [s.paths]);
  // 匿名安装统计（默认关；只发一次计数）
  const [telemetry, setTelemetry] = useState<{ enabled: boolean; sentAt?: string } | null>(null);
  useEffect(() => { fetch(BASE + '/telemetry').then((r) => r.json()).then((r) => setTelemetry(r.telemetry)).catch(() => {}); }, []);
  const toggleTelemetry = (enabled: boolean) => {
    void post('telemetry', { enabled, asked: true }).then((r) => setTelemetry(r.telemetry)).catch(() => {});
  };

  // s 变化时若没有草稿，选中项保持在链里（允许选中未启用的步骤看检查器——它能解释怎么开启）
  useEffect(() => {
    if (selectedId !== '__global' && !schemas.some((x) => x.id === selectedId)) setSelectedId(steps[0]?.id ?? 'load');
  }, [steps, schemas, selectedId]);

  const settingsMix = { harmonyMix: s.harmonyMix, accompanimentMix: s.accompanimentMix };
  // 2026-12-25：拆男女声不是普通步骤开关——它是全局三态 duetMode（自动/开/关）+ 换声对象 duetTarget（女声/男声/两边都换）。
  // 学歌配置里「拆男女声」行与检查器里的选项都直接改这两个全局项，保存时随 settings 落盘；Rust build_config 再按它重排执行链。
  const duetModeNow = String(pend.duetMode ?? s.duetMode ?? 'auto') as 'auto' | 'on' | 'off';
  const duetTargetNow = String(pend.duetTarget ?? s.duetTarget ?? 'female') as 'female' | 'male' | 'both';
  // 2026-12-25：对唱双音色——两轨各自可指定音色（空=跟随当前换声音色），选项来自 s.voices
  const duetVoiceFemaleNow = String(pend.duetVoiceFemale ?? s.duetVoiceFemale ?? '');
  const duetVoiceMaleNow = String(pend.duetVoiceMale ?? s.duetVoiceMale ?? '');
  // 2026-12-25：对唱模型没装时检查器里直接给「立即下载」按钮（POST /model，跟模型页同一个接口），下载中显示进度。
  const duetModel = (s.models ?? []).find((m) => m.id === 'duet-mf-aufr33');
  const duetModelInstalled = !!duetModel?.installed;
  const duetDownloading = !!duetModel?.downloading;
  const duetDlPct = duetModel?.downloading
    ? Math.max(0, Math.min(100, Math.round((duetModel.downloading.done / Math.max(1, duetModel.downloading.total)) * 100)))
    : 0;
  const [duetDlBusy, setDuetDlBusy] = useState(false);
  const [duetDlErr, setDuetDlErr] = useState('');
  // 下载中：Studio 空闲轮询 8 秒太慢，这里 1.5 秒刷一次状态（下好或失败就停）
  useEffect(() => {
    if (!duetDlBusy && !duetDownloading) return;
    const t = window.setInterval(() => reload(), 1500);
    return () => window.clearInterval(t);
  }, [duetDlBusy, duetDownloading]);
  const downloadDuetModel = async () => {
    if (duetDlBusy) return;
    setDuetDlBusy(true);
    setDuetDlErr('');
    try {
      const r = await post('model', { id: 'duet-mf-aufr33' });
      if (!r || r.ok === false) { setDuetDlErr('没开始下载：' + String((r && r.error) || '稍后再试')); return; }
      reload();
    } catch (e) {
      setDuetDlErr(String((e as Error)?.message ?? e));
    } finally {
      window.setTimeout(() => setDuetDlBusy(false), 2000);
    }
  };
  // 2027-01-01：官方/自有音色（默认小满 3000 步 / 专业女声 opencpop-1500 / 男声 nansheng-tenor2）的安装状态 + 按需下载（POST /voice-download）。
  const offDefault = s.officialVoices?.default ?? { id: 'xiaoman-dsvc', name: '小满（DDSP-SVC 6.3 · 3000 步）', installed: s.voices.some((v) => v.id === 'xiaoman-dsvc') };
  const offMale = s.officialVoices?.male ?? { id: 'nansheng-tenor2', name: 'nansheng-tenor2（男声）', installed: s.voices.some((v) => v.id === 'nansheng-tenor2') };
  const [voiceDlBusy, setVoiceDlBusy] = useState<Record<string, boolean>>({});
  const [voiceDlErr, setVoiceDlErr] = useState<Record<string, string>>({});
  const anyVoiceDownloading = !!offDefault.downloading || !!offMale.downloading || Object.values(voiceDlBusy).some(Boolean);
  useEffect(() => {
    if (!anyVoiceDownloading) return;
    const t = window.setInterval(() => reload(), 1500);
    return () => window.clearInterval(t);
  }, [anyVoiceDownloading]);
  const downloadVoice = async (id: string) => {
    if (voiceDlBusy[id]) return;
    setVoiceDlBusy((m) => ({ ...m, [id]: true }));
    setVoiceDlErr((m) => ({ ...m, [id]: '' }));
    try {
      const r = await post('voice-download', { id });
      if (!r || r.ok === false) { setVoiceDlErr((m) => ({ ...m, [id]: '没开始下载：' + String((r && r.error) || '稍后再试') })); return; }
      reload();
    } catch (e) {
      setVoiceDlErr((m) => ({ ...m, [id]: String((e as Error)?.message ?? e) }));
    } finally {
      window.setTimeout(() => setVoiceDlBusy((m) => ({ ...m, [id]: false })), 2000);
    }
  };
  const voiceDlBtn = (info: { id: string; name: string; installed: boolean; downloading?: { done: number; total: number }; error?: string }) => {
    const dl = info.downloading;
    const busy = !!voiceDlBusy[info.id];
    if (dl || busy) {
      const pct = dl ? Math.max(0, Math.min(100, Math.round((dl.done / Math.max(1, dl.total)) * 100))) : 0;
      return (
        <span className="xm-mc-dl" role="status" aria-label={`下载 ${info.name} ${pct}%`}>
          <span>下载 {info.name}{dl ? ` ${pct}%（${gb(dl.done)} / ${gb(dl.total)}）` : '…'}</span>
          <span className="xm-mc-bar" style={{ width: 90, height: 6 }}><i style={{ width: pct + '%' }} /></span>
        </span>
      );
    }
    if (!info.installed) {
      return (
        <button type="button" className="xm-btn xm-btn-sm xm-ft-dlbtn" disabled={busy} onClick={() => void downloadVoice(info.id)}>
          {busy ? '正在开始…' : `下载 ${info.name}`}
        </button>
      );
    }
    return <span className="xm-ft-dltag" title={`官方音色 ${info.name} 已下载`}>已下载</span>;
  };
  // 展示用链：duetMode 不是「关」时把拆男女声算作已启用（执行端按 duetMode 把它插在拆主唱的位置）；关时不显示它。
  // 2026-12-25：第二声部换声（duet2）也不是普通开关——只有「换声谁 = 两个声部一起换」时才启用（执行端 build_config 同样按 duetTarget 在 convert 后插 duet2），
  // 其余情况（女声/男声/拆男女声关）不进启用链，只留在列表尾部当说明项。
  const stepsView = useMemo(() => {
    const has = steps.some((x) => x.id === 'duet');
    let out = duetModeNow !== 'off' ? (has ? steps : orderSteps([...steps, { id: 'duet' }])) : steps.filter((x) => x.id !== 'duet' && x.id !== 'duet2');
    if (duetModeNow !== 'off' && duetTargetNow === 'both') {
      if (!out.some((x) => x.id === 'duet2')) out = orderSteps([...out, { id: 'duet2' }]);
    } else {
      out = out.filter((x) => x.id !== 'duet2');
    }
    return out;
  }, [steps, duetModeNow, duetTargetNow]);
  const workingUse = { ...(s.recipe.use as WfUse), ...pend, ...(draftSteps ? { steps: draftSteps } : {}) } as WfUse;
  const changes = useMemo(
    () => diffSteps(savedSteps, steps, schemas, workingUse, settingsMix),
    [savedSteps, steps, schemas, workingUse, s.harmonyMix, s.accompanimentMix],
  );
  const globalChanges: string[] = [];
  for (const [k, v] of Object.entries(pend)) {
    if (k === 'duetMode') { globalChanges.push(`拆男女声 → ${v === 'off' ? '关' : v === 'on' ? '开' : '自动'}`); continue; }
    if (k === 'duetTarget') { globalChanges.push(`换声谁 → ${v === 'male' ? '男声' : v === 'both' ? '两个声部一起换' : '女声'}`); continue; }
    if (k === 'duetVoiceFemale' || k === 'duetVoiceMale') {
      const id = String(v || '');
      const vo = s.voices.find((x) => x.id === id);
      globalChanges.push(`${k === 'duetVoiceFemale' ? '女声轨音色' : '男声轨音色'} → ${vo ? vo.name : (id || '跟随当前换声音色')}`);
      continue;
    }
    const labelMap: Record<string, string> = {
      voice: '我的声音', pitchEngine: '音高提取', separatorEngine: '分离引擎', lyricsEngine: '歌词听词',
      uvr6Model: 'UVR6 主模型', uvr6KaraokeModel: 'UVR6 拆主唱', uvr6DereverbModel: 'UVR6 去混响',
      uvr6EnsembleModels: 'UVR6 合奏模型', uvr6EnsembleAlgorithm: 'UVR6 合奏算法',
    };
    globalChanges.push(`${labelMap[k] ?? k} → ${String(v)}`);
  }
  const totalChanges = changes.length + globalChanges.length;
  const dirty = totalChanges > 0;

  const show = (m: string) => { setNote(m); onNote?.(m); };

  const toggleStep = (id: string, on: boolean) => {
    if (id === 'duet') {
      // 对唱：开 = 自动（默认，装了模型才拆、不是对唱自动回退拆主唱）；关 = 不走拆男女声
      setGlobal('duetMode', on ? 'auto' : 'off');
      return;
    }
    if (id === 'duet2') {
      // 第二声部换声跟着「换声谁」走：开 = 两个声部一起换（拆男女声若关着就一起打开成自动）；关 = 回到女声（默认）
      if (on) setPend((p) => ({ ...p, duetTarget: 'both', ...(duetModeNow === 'off' ? { duetMode: 'auto' } : {}) }));
      else setGlobal('duetTarget', 'female');
      return;
    }
    const r = canToggle(steps, schemas, id, on);
    if (!r.ok) { setErr(r.reason ?? '改不了'); return; }
    setErr('');
    if (on) {
      // 2026-12-20：快速/轻量等预设里 use.karaoke/dereverb 是 null；开启步骤时要顺手补一个模型（同 Workflow.toggleStep），
      // 否则保存时后端会报「链路里有『拆主唱』，但配方没选拆主唱模型」400。
      const savedUse = s.recipe.use as unknown as Record<string, unknown>;
      if ((id === 'karaoke' || id === 'dereverb' || id === 'separate') && !savedUse[id]) {
        const m = s.models.find((x) => x.step === id && x.installed) ?? s.models.find((x) => x.step === id);
        if (!m) { setErr(`还没有可用的「${byId.get(id)?.name ?? id}」模型，先去「模型」页下载一个`); return; }
        setPend((p) => ({ ...p, [id]: m.id }));
      }
      if (id === 'pitch' && !savedUse.pitch) setPend((p) => ({ ...p, pitch: true }));
    }
    setDraftSteps(r.steps ?? steps);
  };

  const changeParam = (pd: StepParamDef, val: StepParamValue) => {
    const fallback = pd.key === 'harmonyMix' ? s.harmonyMix : pd.key === 'accompanimentMix' ? s.accompanimentMix : undefined;
    setDraftSteps(setStepParam(steps, selectedId, pd.key, val, pd, fallback as StepParamValue | undefined));
  };

  const setGlobal = (key: string, val: unknown) => setPend((p) => ({ ...p, [key]: val }));

  const discard = () => {
    setDraftSteps(null); setPend({}); setErr(''); setNote(''); show('已放弃未保存的改动');
  };

  const choosePreset = async (id: string) => {
    if (saving) return;
    setErr('');
    try {
      // 2026-12-20：选「自定义」必须带上 custom 结构（后端校验 custom 必须有对象），并且要检查 r.ok 再清草稿，不能谎报成功
      const r = id === 'custom'
        ? await post('recipe', { id: 'custom', custom: (s.recipes.find((x) => x.id === 'custom')?.use ?? { ...(s.recipe.use as WfUse), steps: effectiveSteps(s.recipe.use as WfUse) }) })
        : await post('recipe', { id });
      if (!r || r.ok === false) { setErr(String((r as { error?: string })?.error ?? '没切成')); return; }
      setDraftSteps(null); setPend({});
      reload();
      show(`已切到「${PRESETS.find((x) => x.id === id)?.name ?? id}」配方`);
    } catch (e) { setErr(String((e as Error)?.message ?? e)); }
  };

  const savePaths = async () => {
    const rest = { ...pv };
    delete rest.svcCkpt;
    const r = await post('settings', { paths: rest });
    show(r.ok ? '路径存好了，下一首学歌就用这些' : (r.error ?? '没存上'));
    reload();
  };

  const save = async () => {
    if (saving || !dirty) return;
    setSaving(true); setErr(''); setNote('');
    try {
      // 只有 MSST 模型字段（separate/karaoke/dereverb）属于配方 use；引擎/音高提取/歌词/UVR6 模型都是全局 settings
      const RECIPE_KEYS = new Set(['separate', 'karaoke', 'dereverb']);
      const usePatch: Record<string, unknown> = {};
      for (const [k, v] of Object.entries(pend)) if (RECIPE_KEYS.has(k)) usePatch[k] = v;
      if (draftSteps) usePatch.steps = draftSteps;
      const wroteCustom = Object.keys(usePatch).length > 0;
      if (wroteCustom) {
        const r = await post('recipe', { id: 'custom', custom: { ...(s.recipe.use as WfUse), ...usePatch } });
        if (!r || r.ok === false) { setErr(String(r?.error ?? '没保存上')); return; }
      }
      // 全局项：模型/声音/引擎/音高提取/歌词线路走 settings；声音走 voice-use
      const sp: Record<string, unknown> = {};
      for (const [k, v] of Object.entries(pend)) {
        if (k === 'voice' || RECIPE_KEYS.has(k)) continue;
        sp[k] = v;
      }
      // 2026-12-20：混音比例同时写进全局 settings（状态栏/旧常用页/一键准备都读它），别只留在自定义配方里导致界面显示旧值
      const mixStepDefNow = byId.get('mix');
      const mixStepNow = steps.find((x) => x.id === 'mix');
      if (mixStepDefNow && mixStepNow) {
        for (const key of ['harmonyMix', 'accompanimentMix'] as const) {
          const pd = mixStepDefNow.params.find((p) => p.key === key);
          if (!pd) continue;
          const eff = effectiveParamValue(workingUse, mixStepNow, pd, { harmonyMix: s.harmonyMix, accompanimentMix: s.accompanimentMix });
          const savedVal = key === 'harmonyMix' ? s.harmonyMix : s.accompanimentMix;
          if (typeof eff === 'number' && Number.isFinite(eff) && eff !== savedVal) sp[key] = eff;
        }
      }
      if (Object.keys(sp).length) {
        const r = await post('settings', sp);
        if (!r || r.ok === false) { setErr(String(r?.error ?? '全局设置没保存上')); reload(); return; }
      }
      // 切到 UVR6 沿用 Studio 的规则：配方回推荐（自定义步骤/参数会被清掉）
      // 2026-12-20：判断要用「这次保存后」的配方状态——本次已写自定义（wroteCustom）时，即使原本是推荐也要回推荐
      let backToRecommended = false;
      if (pend.separatorEngine === 'uvr6' && (s.recipe.id !== 'recommended' || wroteCustom)) {
        const rr = await post('recipe', { id: 'recommended' });
        if (!rr || rr.ok === false) { setErr('引擎切了，但配方没换回推荐：' + String(rr?.error ?? '')); reload(); return; }
        backToRecommended = true;
      }
      if (pend.voice) {
        const r = await post('voice-use', { id: pend.voice });
        if (!r || r.ok === false) { setErr(String(r?.error ?? '我的声音没换成')); reload(); return; }
      }
      setDraftSteps(null); setPend({});
      reload();
      show(backToRecommended ? '已保存：切到 UVR6，配方回到「推荐」（自定义步骤/参数已清掉）；下一首新歌生效' : '已保存，下一首新学的歌生效');
    } catch (e) { setErr(String((e as Error)?.message ?? e)); reload(); }
    finally { setSaving(false); }
  };

  const sel = stepsView.find((x) => x.id === selectedId);
  const selDef = byId.get(selectedId);
  const selEnabled = !!sel;
  const mixSettings = settingsMix;

  // 键盘 ↑/↓ 切换步骤（输入框/下拉框里不抢键）
  const rowIdsRef = useRef<string[]>([]);
  {
    const onIds = new Set(stepsView.map((x) => x.id));
    rowIdsRef.current = [...stepsView.map((x) => x.id), ...schemas.filter((x) => !onIds.has(x.id)).map((x) => x.id)];
  }
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === 'INPUT' || t.tagName === 'SELECT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return;
      const rows = rowIdsRef.current;
      const i = rows.indexOf(selectedId);
      const ni = e.key === 'ArrowDown' ? Math.min(rows.length - 1, i + 1) : Math.max(0, i - 1);
      if (ni !== i) { e.preventDefault(); setSelectedId(rows[ni]); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [selectedId]);

  return (
    <div className="xm-ft">
      <div className="xm-ft-bar">
        <button type="button" className="xm-ft-back" onClick={() => onBack?.()}>← 学歌配置</button>
        <span className="xm-ft-crumb"><b>常用设置</b></span>
        <span className="xm-ft-sub">默认给结果；想精调，逐项展开</span>
        <div className="xm-ft-bar-r">
          <span className="xm-ft-kbd">⌘ K</span>
          <button type="button" className={'xm-ft-save' + (dirty ? ' is-dirty' : '')} disabled={saving || !dirty} onClick={() => void save()}>
            {saving ? '正在保存…' : dirty ? `保存改动（${totalChanges}）` : '保存'}
          </button>
        </div>
      </div>

      <div className="xm-ft-cols">
        <section className="xm-ft-left">
          <div className="xm-ft-ph">
            <span>链路步骤</span>
            <small>{stepsView.length} 步 · {stepsView.filter((x) => byId.get(x.id)?.optional).length} 可选</small>
            <em>{dirty ? `${totalChanges} 项待保存` : '已就绪 · 下一首生效'}</em>
          </div>
          <div className="xm-ft-presets" role="group" aria-label="配方预设">
            {PRESETS.map((p) => (
              <button key={p.id} type="button" className={s.recipe.id === p.id ? 'is-on' : ''} title={p.brief}
                onClick={() => { void choosePreset(p.id); }}>
                {p.name}
              </button>
            ))}
          </div>
          <div className="xm-ft-tip">点一行看参数；右侧开关只改这一步，保存后对下一首新学的歌生效。</div>
          <div className="xm-ft-steps">
            {(() => {
              const onIds = new Set(stepsView.map((x) => x.id));
              const offSteps: WfStep[] = schemas.filter((x) => !onIds.has(x.id)).map((x) => ({ id: x.id }));
              const rows = [...stepsView.map((st) => ({ st, enabled: true })), ...offSteps.map((st) => ({ st, enabled: false }))];
              return rows.map(({ st, enabled }, i) => {
              const def = byId.get(st.id);
              const nm = def?.name ?? st.id;
              const optional = def?.optional === true;
              const selected = !!sel && sel.id === st.id;
              const meta = def ? def.params.slice(0, 2).map((pd) => `${formatParamValue(effectiveParamValue(workingUse, st, pd, mixSettings))}${pd.unit ?? ''}`).join(' · ') : '';
              return (
                <div key={st.id} className={'xm-ft-step' + (selected ? ' is-on' : '') + (enabled ? '' : ' is-off')} onClick={() => setSelectedId(st.id)} role="button" tabIndex={0}
                  onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); setSelectedId(st.id); } }}>
                  <span className="xm-ft-n">{i + 1}</span>
                  <span className={'xm-ft-dot ' + (optional ? 'is-opt' : 'is-req')} />
                  <span className="xm-ft-name">{nm}</span>
                  <span className="xm-ft-meta">{enabled ? (meta || GROUP_LABEL[def?.group ?? ''] || def?.group || '') : '已关闭'}</span>
                  <span className={'xm-ft-sw' + (enabled ? '' : ' is-off') + (optional || !enabled ? '' : ' is-locked')} role="switch" aria-checked={enabled} aria-label={nm + '开关'} tabIndex={0}
                    title={optional || !enabled ? (enabled ? '可关闭' : '点一下开启') : '必选步骤'}
                    onClick={(e) => {
                      e.stopPropagation();
                      if (enabled && !optional) { show(`「${nm}」是必选步骤，不能关`); return; }
                      toggleStep(st.id, !enabled);
                    }}
                    onKeyDown={(e) => {
                      if (e.key !== 'Enter' && e.key !== ' ') return;
                      e.preventDefault(); e.stopPropagation();
                      if (enabled && !optional) { show(`「${nm}」是必选步骤，不能关`); return; }
                      toggleStep(st.id, !enabled);
                    }}>
                    <i />
                  </span>
                </div>
              );
              });
            })()}
          </div>
          <button type="button" className={'xm-ft-more' + (selectedId === '__global' ? ' is-on' : '')} onClick={() => setSelectedId('__global')}>
            更多设置 · 路径 / 缓存 / 匿名统计
          </button>
        </section>

        <section className="xm-ft-right">
          <div className="xm-ft-ph">
            <span>检查器</span>
            <small>{selectedId === '__global' ? '全局' : `${selDef?.group ? GROUP_LABEL[selDef.group] ?? selDef.group : ''} · ${selDef?.optional ? '可选' : '必选'}`}</small>
          </div>
          <div className="xm-ft-inspect">
            {selectedId === '__global' ? (
              <>
                <div className="xm-ft-insp-h"><h3>更多设置</h3><span className="xm-ft-tag">全局</span></div>
                <div className="xm-ft-insp-sub">路径、缓存与匿名安装统计。不属于学歌步骤，改完点各自按钮生效。</div>
                <div className="xm-ft-group">路径</div>
                <div className="xm-ft-hint">一般不用填，留空就用插件默认位置。</div>
                <div className="xm-ft-paths">
                  {PATH_FIELDS.map((f) => (
                    <label key={f.key} className="xm-ft-pathrow">
                      <span>{f.label}</span>
                      <input className="xm-ft-select" value={pv[f.key] ?? ''} placeholder={s.pathDefaults?.[f.key] ?? f.hint}
                        onChange={(e) => setPv({ ...pv, [f.key]: e.target.value })} />
                    </label>
                  ))}
                </div>
                <button type="button" className="xm-ft-reset" onClick={() => void savePaths()}>保存路径</button>
                <div className="xm-ft-group">学歌分步缓存</div>
                <CacheCard />
                <div className="xm-ft-group">匿名安装统计</div>
                <div className="xm-ft-field">
                  <div className="xm-ft-field-h">
                    <label>匿名安装统计</label>
                    <button type="button" className={'xm-ft-sw' + (telemetry?.enabled ? '' : ' is-off')} role="switch" aria-checked={!!telemetry?.enabled}
                      aria-label="匿名安装统计" onClick={() => toggleTelemetry(!telemetry?.enabled)}><i /></button>
                    <span className="xm-ft-val">{telemetry?.enabled ? '开' : '关'}</span>
                  </div>
                  <div className="xm-ft-hint">默认关。打开后只发一次：给计数器加一，不带机器码、路径、账号、版本。{telemetry?.sentAt ? ' 已发过这一次。' : ''}</div>
                </div>
              </>
            ) : (
            <>
            <div className="xm-ft-insp-h"><h3>{selDef?.name ?? selectedId}</h3><span className="xm-ft-tag">{selDef?.group ?? 'step'}</span></div>
            <div className="xm-ft-insp-sub">{selDef?.desc ? selDef.desc + '。' : '这一步没有额外说明。'}改动只影响下一首新学的歌，不会重算已有成品。</div>

            {!selEnabled && selectedId !== 'duet2' ? (
              <div className="xm-ft-off">这一步目前没启用。要开启它，先确认它的前置步骤都在链路里。</div>
            ) : null}

            {/* 对唱拆男女声：模式 + 换声谁（全局 settings：duetMode / duetTarget） */}
            {selectedId === 'duet' ? (
              <>
                <div className="xm-ft-group">对唱设置</div>
                <div className="xm-ft-field">
                  <div className="xm-ft-field-h"><label>拆男女声</label><span className="xm-ft-val">{duetModeNow === 'off' ? '关' : duetModeNow === 'on' ? '开（强制）' : '自动（默认）'}</span></div>
                  <div className="xm-ft-seg" role="group" aria-label="对唱拆男女声模式">
                    {([['auto', '自动（默认）'], ['on', '开'], ['off', '关']] as const).map(([v, lab]) => (
                      <button key={v} type="button" className={duetModeNow === v ? 'is-on' : ''} aria-pressed={duetModeNow === v}
                        onClick={() => setGlobal('duetMode', v)}>{lab}</button>
                    ))}
                  </div>
                  <div className="xm-ft-hint">自动：先按男女声拆开，两轨都有连续唱段才启用；不是对唱就回退原来的拆主唱链路。开：一律按对唱拆。关：不走拆男女声。</div>
                </div>
                <div className="xm-ft-field">
                  <div className="xm-ft-field-h"><label>换声谁（对唱启用时）</label><span className="xm-ft-val">{duetTargetNow === 'female' ? '女声（默认）' : duetTargetNow === 'male' ? '男声' : '两个声部一起换'}</span></div>
                  <div className="xm-ft-seg" role="group" aria-label="对唱换声谁">
                    {([['female', '女声（默认）'], ['male', '男声'], ['both', '两个声部一起换']] as const).map(([v, lab]) => (
                      <button key={v} type="button" className={duetTargetNow === v ? 'is-on' : ''} aria-pressed={duetTargetNow === v}
                        onClick={() => setGlobal('duetTarget', v)}>{lab}</button>
                    ))}
                  </div>
                  <div className="xm-ft-hint">女声：女声轨换成所选的音色（默认跟随当前换声音色），男声保留原唱。男声：男声轨换成所选的音色，女声保留原唱。两个声部一起换：女、男两轨各按自己的音色换（没分别选音色时都是当前换声音色；多走一步「第二声部换声」）。</div>
                  <div className="xm-ft-field" style={{ marginTop: 10 }}>
                    <div className="xm-ft-field-h">
                      <label>女声轨音色</label>
                      <span className="xm-ft-dlrow">
                        <span className="xm-ft-val">{(() => { const id = duetVoiceFemaleNow || String(pend.voice ?? s.voice ?? ''); const v = s.voices.find((x) => x.id === id); return v ? v.name : (id === offDefault.id ? offDefault.name : "跟随当前换声音色"); })()}</span>
                        {voiceDlBtn(offDefault)}
                      </span>
                    </div>
                    <select className="xm-adj-select" aria-label="对唱女声轨音色" value={duetVoiceFemaleNow} onChange={(e) => setGlobal("duetVoiceFemale", e.target.value)}>
                      <option value="">跟随当前换声音色</option>
                      {s.voices.map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
                      {!offDefault.installed && !s.voices.some((v) => v.id === offDefault.id) ? <option value={offDefault.id}>{offDefault.name}（未下载）</option> : null}
                    </select>
                    <div className="xm-ft-hint">只换女声 / 两边都换时，女声轨用这个音色；留空 = 跟着「我的声音」当前用的音色（默认是官方女声 {offDefault.name}）。</div>
                    {voiceDlErr[offDefault.id] ? <span role="alert" style={{ color: '#ff8f8f' }}>{voiceDlErr[offDefault.id]}</span> : null}
                    {!offDefault.downloading && offDefault.error ? <span role="alert" style={{ color: '#ff8f8f' }}>上次没下成：{offDefault.error}</span> : null}
                  </div>
                  <div className="xm-ft-field" style={{ marginTop: 10 }}>
                    <div className="xm-ft-field-h">
                      <label>男声轨音色</label>
                      <span className="xm-ft-dlrow">
                        <span className="xm-ft-val">{(() => { const id = duetVoiceMaleNow || offMale.id; const v = s.voices.find((x) => x.id === id); return v ? v.name : (id === offMale.id ? offMale.name : id === offDefault.id ? offDefault.name : id); })()}</span>
                        {voiceDlBtn(offMale)}
                      </span>
                    </div>
                    <select className="xm-adj-select" aria-label="对唱男声轨音色" value={duetVoiceMaleNow || offMale.id} onChange={(e) => setGlobal("duetVoiceMale", e.target.value)}>
                      {s.voices.map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
                      {!offMale.installed && !s.voices.some((v) => v.id === offMale.id) ? <option value={offMale.id}>{offMale.name}（未下载）</option> : null}
                      {!!duetVoiceMaleNow && !s.voices.some((v) => v.id === duetVoiceMaleNow) && duetVoiceMaleNow !== offMale.id ? <option value={duetVoiceMaleNow}>{duetVoiceMaleNow}（已不在声音库）</option> : null}
                    </select>
                    <div className="xm-ft-hint">换男声 / 两边都换时，男声轨用这个音色（默认官方男声 {offMale.name}；没下载会提示你下载）。也可以在上面「我的声音」里导入或训练好自己/别的音色后选它。</div>
                    {voiceDlErr[offMale.id] ? <span role="alert" style={{ color: '#ff8f8f' }}>{voiceDlErr[offMale.id]}</span> : null}
                    {!offMale.downloading && offMale.error ? <span role="alert" style={{ color: '#ff8f8f' }}>上次没下成：{offMale.error}</span> : null}
                  </div>
                  <div className="xm-ft-hint" style={{ marginTop: 4 }}>
                    音色分配：女声轨 → {(() => { const id = duetVoiceFemaleNow || String(pend.voice ?? s.voice ?? ''); const v = s.voices.find((x) => x.id === id); return v ? v.name : (id === offDefault.id ? offDefault.name : '当前换声音色'); })()}；男声轨 → {(() => { const id = duetVoiceMaleNow || offMale.id; const v = s.voices.find((x) => x.id === id); return v ? v.name : (id === offMale.id ? offMale.name : id === offDefault.id ? offDefault.name : id); })()}。（按上面选好的音色换；改动点右上角「保存」后对下一首新学的歌生效）
                  </div>
                  {(() => {
                    const effF = duetVoiceFemaleNow || String(pend.voice ?? s.voice ?? '') || s.voices[0]?.id || '';
                    const effM = duetVoiceMaleNow || offMale.id;
                    const hasF = (effF === offDefault.id ? offDefault.installed : s.voices.some((x) => x.id === effF));
                    const hasM = (effM === offMale.id ? offMale.installed : effM === offDefault.id ? offDefault.installed : s.voices.some((x) => x.id === effM));
                    const needF = (duetTargetNow === 'female' || duetTargetNow === 'both') && !hasF;
                    const needM = (duetTargetNow === 'male' || duetTargetNow === 'both') && !hasM;
                    if (!needF && !needM) return null;
                    return (
                      <div className="xm-ft-off" role="status" style={{ marginTop: 10 }}>
                        {needF ? <div>还缺女声轨音色{effF === offDefault.id ? `：${offDefault.name}` : (effF ? `「${effF}」（已不在声音库）` : '')}，需要下载或换一个已装好的音色。</div> : null}
                        {needM ? <div style={{ marginTop: needF ? 4 : 0 }}>缺少男声音色{effM === offMale.id ? `：${offMale.name}` : `「${effM}」（已不在声音库）`}，需要下载——只有选了「两个声部一起换 / 只换男声」才会用到它；默认只换女声时不用下载。</div> : null}
                        {needF && effF === offDefault.id ? (<div style={{ marginTop: 8 }}>{voiceDlBtn(offDefault)}</div>) : null}
                        {needM && effM === offMale.id ? (<div style={{ marginTop: 8 }}>{voiceDlBtn(offMale)}</div>) : null}
                      </div>
                    );
                  })()}
                  {onTrain ? (
                    <div style={{ marginTop: 10, display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                      <button type="button" className="xm-btn xm-btn-sm" onClick={onTrain}>训练我的声音 →</button>
                      <span className="xm-ft-hint" style={{ marginTop: 0 }}>想用自己的声音？去训练页面训练一个音色，训练好后在这里的「女声轨音色 / 男声轨音色」里选它，就不用下载官方音色了。</span>
                    </div>
                  ) : null}
                </div>
                {!duetModelInstalled ? (
                  <div className="xm-ft-off">
                    <div>还缺「男/女声分离（aufr33，527MB）」模型。没装模型时，自动/关照旧走拆主唱链路；「开」在学歌时会提示先下载模型。</div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginTop: 8, flexWrap: 'wrap' }}>
                      {duetDownloading ? (
                        <span className="xm-mc-dl" role="status" aria-label={'男/女声分离模型下载进度 ' + duetDlPct + '%'}>
                          <span>正在下载 {duetDlPct}%（{gb(duetModel?.downloading?.done ?? 0)} / {gb(duetModel?.downloading?.total ?? 0)}）</span>
                          <span className="xm-mc-bar" style={{ width: 120, height: 6 }}><i style={{ width: duetDlPct + '%' }} /></span>
                        </span>
                      ) : (
                        <button type="button" className="xm-btn xm-btn-sm" disabled={duetDlBusy} onClick={() => void downloadDuetModel()}>
                          {duetDlBusy ? '正在开始…' : '立即下载（527MB）'}
                        </button>
                      )}
                      {duetDlErr ? <span role="alert" style={{ color: '#ff8f8f' }}>{duetDlErr}</span> : null}
                      {!duetDownloading && duetModel?.error ? <span role="alert" style={{ color: '#ff8f8f' }}>上次没下成：{duetModel.error}</span> : null}
                    </div>
                  </div>
                ) : (
                  <div className="xm-ft-hint" style={{ marginBottom: 12 }}>男/女声分离模型已装好。</div>
                )}
              </>
            ) : null}

            {/* 第二声部换声（duet2）：不是单独开关，跟着「拆男女声 → 换声谁」走 */}
            {selectedId === 'duet2' ? (
              <>
                <div className="xm-ft-group">这一步是做什么的</div>
                <div className="xm-ft-hint" style={{ marginBottom: 10 }}>
                  只有当「拆男女声 → 换声谁」选了<b>「两个声部一起换」</b>时才会用到它：男、女两条人声轨都换成选定的音色（默认女声轨 opencpop-专业女声（1500步）、男声轨 nansheng-tenor2（男声））——第一轨按正常流程「去混响 → 修音 → 换声」，另一轨再走一遍「去混响 → 修音 → 换声」（就是这一步），最后一起混音。
                </div>
                <div className="xm-ft-hint" style={{ marginBottom: 10 }}>
                  只换女声（默认）或只换男声时，另一条轨保留原唱，用不到这一步。它没有自己的参数，也不用单独开：在「拆男女声」里选「两个声部一起换」，它就会自动启用。
                </div>
                <div className="xm-ft-field-h">
                  <label>现在</label>
                  <span className="xm-ft-val">{duetModeNow !== 'off' && duetTargetNow === 'both' ? '已启用（两个声部一起换）' : duetModeNow === 'off' ? '未启用（拆男女声是关）' : '未启用（换声谁 = ' + (duetTargetNow === 'male' ? '男声' : '女声') + '）'}</span>
                </div>
                {!(duetModeNow !== 'off' && duetTargetNow === 'both') ? (
                  <div style={{ marginTop: 8, display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                    <button type="button" className="xm-btn xm-btn-sm"
                      onClick={() => setPend((p) => ({ ...p, duetTarget: 'both', ...(duetModeNow === 'off' ? { duetMode: 'auto' } : {}) }))}>
                      改成「两个声部一起换」
                    </button>
                    <span className="xm-ft-hint">改完点右上角「保存」才生效（下一首新学的歌）。</span>
                  </div>
                ) : null}
              </>
            ) : null}

            {/* 修音参数（pitch）：schema 的 4 个参数 */}
            {selectedId === 'pitch' && selDef ? (
              <>
                <div className="xm-ft-group">修音参数</div>
                {selDef.params.map((pd) => (
                  <ParamField key={pd.key} pd={pd}
                    value={effectiveParamValue(workingUse, sel, pd, mixSettings)}
                    fallback={pd.key === 'harmonyMix' ? s.harmonyMix : pd.key === 'accompanimentMix' ? s.accompanimentMix : undefined}
                    onCommit={(v) => changeParam(pd, v)} />
                ))}
                <div className="xm-ft-hint">默认值：容差 10 · 强度 0.2 · 最大修正 30 · 保留颤音开（默认不移调）。</div>
              </>
            ) : null}

            {/* 换声：音色 / 音高提取 / 步数——全局项 */}
            {selectedId === 'convert' ? (
              <>
                <div className="xm-ft-group">换声</div>
                <div className="xm-ft-field">
                  <div className="xm-ft-field-h"><label>我的声音</label><span className="xm-ft-val">{s.voices.find((v) => v.id === (pend.voice ?? s.voice))?.name ?? '还没选'}</span></div>
                  <select className="xm-ft-select" aria-label="我的声音" value={String(pend.voice ?? s.voice ?? '')}
                    onChange={(e) => setGlobal('voice', e.target.value)}>
                    {s.voices.map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
                    {!s.voices.length ? <option value="">还没导入声音</option> : null}
                  </select>
                  <div className="xm-ft-hint">这是全局音色，切换后下一首生效。</div>
                </div>
                <div className="xm-ft-field">
                  <div className="xm-ft-field-h"><label>音高提取</label></div>
                  <select className="xm-ft-select" aria-label="音高提取" value={String(pend.pitchEngine ?? s.pitchEngine ?? 'judge')}
                    onChange={(e) => setGlobal('pitchEngine', e.target.value)}>
                    {PITCH_ENGINES.map((x) => <option key={x.id} value={x.id}>{x.label}</option>)}
                  </select>
                  <div className="xm-ft-hint">{PITCH_ENGINES.find((x) => x.id === (pend.pitchEngine ?? s.pitchEngine ?? 'judge'))?.note ?? ''}</div>
                </div>
                {selDef?.params.map((pd) => (
                  <ParamField key={pd.key} pd={pd}
                    value={effectiveParamValue(workingUse, sel, pd, mixSettings)}
                    onCommit={(v) => changeParam(pd, v)} />
                ))}
              </>
            ) : null}

            {/* 混音：和声/伴奏比例（schema 参数 + 全局设置联动） */}
            {selectedId === 'mix' && selDef ? (
              <>
                <div className="xm-ft-group">混音比例</div>
                {selDef.params.map((pd) => (
                  <ParamField key={pd.key} pd={pd}
                    value={effectiveParamValue(workingUse, sel, pd, mixSettings)}
                    fallback={pd.key === 'harmonyMix' ? s.harmonyMix : pd.key === 'accompanimentMix' ? s.accompanimentMix : undefined}
                    onCommit={(v) => changeParam(pd, v)} />
                ))}
              </>
            ) : null}

            {/* 分离/拆主唱/去混响：模型选择（MSST 用配方字段、UVR6 用 settings 字段） */}
            {['separate', 'karaoke', 'dereverb'].includes(selectedId) && selDef ? (
              <>
                <div className="xm-ft-group">模型选择</div>
                <div className="xm-ft-field">
                  <div className="xm-ft-field-h"><label>分离引擎</label></div>
                  <div className="xm-ft-seg">
                    <button type="button" className={(pend.separatorEngine ?? s.separatorEngine ?? 'msst') === 'msst' ? 'is-on' : ''}
                      onClick={() => { if ((s.separatorEngine ?? 'msst') === 'msst') setPend((p) => { const q = { ...p }; delete q.separatorEngine; return q; }); else setGlobal('separatorEngine', 'msst'); }}>MSST</button>
                    <button type="button" className={(pend.separatorEngine ?? s.separatorEngine) === 'uvr6' ? 'is-on' : ''}
                      onClick={() => { if ((s.separatorEngine ?? 'msst') === 'uvr6') setPend((p) => { const q = { ...p }; delete q.separatorEngine; return q; }); else setGlobal('separatorEngine', 'uvr6'); }}>UVR6</button>
                  </div>
                </div>
                {(pend.separatorEngine ?? s.separatorEngine) === 'uvr6' ? (
                  <>
                  <div className="xm-ft-field">
                    <div className="xm-ft-field-h"><label>UVR6 模型</label></div>
                    <select className="xm-ft-select" aria-label="UVR6 模型"
                      value={String((pend as Record<string, string>)[selectedId === 'separate' ? 'uvr6Model' : selectedId === 'karaoke' ? 'uvr6KaraokeModel' : 'uvr6DereverbModel']
                        ?? (selectedId === 'separate' ? s.uvr6Model : selectedId === 'karaoke' ? s.uvr6KaraokeModel : s.uvr6DereverbModel) ?? '')}
                      onChange={(e) => {
                        // 2026-12-20：UVR6 的模型名必须和对应架构 method 一起写（VR/Demucs/MDX），只改模型名会被按旧 method 加载 → Model not found
                        const name = e.target.value;
                        const mField = selectedId === 'separate' ? 'uvr6Model' : selectedId === 'karaoke' ? 'uvr6KaraokeModel' : 'uvr6DereverbModel';
                        const methField = selectedId === 'separate' ? 'uvr6Method' : selectedId === 'karaoke' ? 'uvr6KaraokeMethod' : 'uvr6DereverbMethod';
                        const sState = s as unknown as Record<string, unknown>;
                        const mm = (s.uvrModels ?? []).find((x) => x.name === name);
                        setPend((p) => {
                          const q = { ...p };
                          if (name === String(sState[mField] ?? '') && (!mm || mm.method === String(sState[methField] ?? ''))) { delete q[mField]; delete q[methField]; }
                          else { q[mField] = name; if (mm) q[methField] = mm.method; }
                          return q;
                        });
                      }}>
                      {(s.uvrModels ?? []).filter((m) => m.use === selectedId || m.use === 'other').map((m) => <option key={m.name} value={m.name}>{m.name}</option>)}
                    </select>
                    <div className="xm-ft-hint">这是全局引擎设置，三个分离环节共用同一套 UVR6 模型。</div>
                  </div>
                  {selectedId === 'separate' ? (() => {
                    const multi = new Set((s.models ?? [])
                      .filter((m) => (m as { uvr6Model?: string }).uvr6Model && /multi-stem/i.test(m.note || ''))
                      .map((m) => `${archOf((m as { uvr6Method?: string }).uvr6Method || 'mdx')}: ${(m as { uvr6Model?: string }).uvr6Model}`));
                    const candidates = (s.uvrModels ?? []).filter((m) => m.use === 'separate')
                      .map((m) => ({ name: m.name, tag: `${archOf(m.method)}: ${m.name}` }))
                      .filter((m) => !multi.has(m.tag));
                    const curSel: string[] = Array.isArray(pend.uvr6EnsembleModels) ? (pend.uvr6EnsembleModels as string[]) : (s.uvr6EnsembleModels ?? []);
                    const curAlg = String(pend.uvr6EnsembleAlgorithm ?? s.uvr6EnsembleAlgorithm ?? 'Max Spec/Min Spec');
                    return (
                      <div className="xm-ft-field">
                        <div className="xm-ft-field-h">
                          <label>主分离合奏</label>
                          <span className="xm-ft-val">{curSel.length >= 2 ? `合奏中 · ${curSel.length} 个模型` : '未启用'}</span>
                        </div>
                        {candidates.length < 2 ? (
                          <div className="xm-ft-hint">合奏要两个以上「主分离模型」同时上。本机现在可合奏的只有 {candidates.length} 个{candidates.length ? `（${candidates.map((c) => c.name).join('、')}）` : ''}——去「模型」页再下一个主分离模型，这里就能勾第二个了。</div>
                        ) : (
                          <>
                            <div className="xm-ft-checks">
                              {candidates.map((c) => (
                                <label key={c.tag} className="xm-ft-check">
                                  <input type="checkbox" checked={curSel.includes(c.tag)}
                                    onChange={() => setGlobal('uvr6EnsembleModels', curSel.includes(c.tag) ? curSel.filter((x) => x !== c.tag) : [...curSel, c.tag])} />
                                  {c.name}
                                </label>
                              ))}
                            </div>
                            <select className="xm-ft-select" aria-label="合奏合并方式" value={curAlg}
                              onChange={(e) => setGlobal('uvr6EnsembleAlgorithm', e.target.value)}>
                              {ALGS.some((a) => a.value === curAlg) ? null : <option value={curAlg}>{curAlg}（当前设置）</option>}
                              {ALGS.map((a) => <option key={a.value} value={a.value}>{a.label}</option>)}
                            </select>
                            <div className="xm-ft-hint">勾两个以上模型才启用合奏；怎么合并不是选模型。只作用于主分离。</div>
                          </>
                        )}
                      </div>
                    );
                  })() : null}
                  </>
                ) : (
                  <div className="xm-ft-field">
                    <div className="xm-ft-field-h"><label>MSST 模型</label></div>
                    <select className="xm-ft-select" aria-label="MSST 模型" value={String((pend[selectedId] as string | undefined) ?? (s.recipe.use[selectedId] as string | undefined) ?? '')}
                      onChange={(e) => {
                        const v = e.target.value;
                        const savedId = String((s.recipe.use[selectedId] as string | undefined) ?? '');
                        if (v === savedId) setPend((p) => { const q = { ...p }; delete q[selectedId]; return q; });
                        else setGlobal(selectedId, v);
                      }}>
                      {s.models.filter((m) => m.step === selectedId && (m.installed || m.id === s.recipe.use[selectedId]))
                        .map((m) => <option key={m.id} value={m.id} style={optStyle(m)}>{cleanName(m.name)}{m.installed ? '' : '（未下载）'}</option>)}
                    </select>
                    {(() => {
                      const curId = String((pend[selectedId] as string | undefined) ?? (s.recipe.use[selectedId] as string | undefined) ?? '');
                      const curM = s.models.find((m) => m.id === curId);
                      return curM && isCaution(curM) ? <div className="xm-ft-hint" style={{ color: '#f0c078' }}>{curM.desc}</div> : null;
                    })()}
                  </div>
                )}
              </>
            ) : null}

            {/* 对歌词：听词线路 */}
            {selectedId === 'lyrics' ? (
              <>
                <div className="xm-ft-group">歌词听词</div>
                <div className="xm-ft-field">
                  <div className="xm-ft-field-h"><label>线路</label></div>
                  <select className="xm-ft-select" aria-label="歌词听词线路" value={String(pend.lyricsEngine ?? s.lyricsEngine ?? 'auto')}
                    onChange={(e) => setGlobal('lyricsEngine', e.target.value)}>
                    <option value="auto">自动（Qwen3-ASR 优先，Whisper 兜底）</option>
                    <option value="qwen">Qwen3-ASR</option>
                    <option value="whisper">Whisper</option>
                  </select>
                  <div className="xm-ft-hint">当前实际线路：{s.asr?.route === 'qwen' ? 'Qwen3-ASR + 对齐器' : s.asr?.route === 'whisper-cpp' ? 'Whisper（兜底）' : s.asr?.route ?? '—'}</div>
                </div>
              </>
            ) : null}

            {/* 其它步骤：把 schema 里的参数都渲染出来（通用兜底） */}
            {selDef && !['pitch', 'convert', 'mix', 'separate', 'karaoke', 'dereverb', 'lyrics'].includes(selectedId) && selDef.params.length ? (
              <>
                <div className="xm-ft-group">参数</div>
                {selDef.params.map((pd) => (
                  <ParamField key={pd.key} pd={pd}
                    value={effectiveParamValue(workingUse, sel, pd, mixSettings)}
                    onCommit={(v) => changeParam(pd, v)} />
                ))}
              </>
            ) : null}

            {sel && selDef && selDef.params.some((pd) => isParamOverridden(sel, pd)) ? (
              <button type="button" className="xm-ft-reset" onClick={() => setDraftSteps(resetNodeParams(steps, selectedId))}>恢复此节点默认</button>
            ) : null}

            <div className="xm-ft-spacer" />
            <div className="xm-ft-footline">
              {dirty ? <><b>{totalChanges} 项待保存</b>：{changes.slice(0, 2).concat(globalChanges).slice(0, 3).join('；')}</> : '没有待保存的改动；改完点右上角「保存」才生效。'}
            </div>
            </>
            )}
          </div>
        </section>
      </div>

      <div className="xm-ft-status">
        <span><i className="xm-ft-sdot" />链路完整</span>
        <span className="xm-ft-sep">·</span>
        <span>修音 <b>{formatParamValue(effectiveParamValue(workingUse, steps.find((x) => x.id === 'pitch'), byId.get('pitch')?.params.find((p) => p.key === 'toleranceCents') ?? ({} as StepParamDef), mixSettings))} / {formatParamValue(effectiveParamValue(workingUse, steps.find((x) => x.id === 'pitch'), byId.get('pitch')?.params.find((p) => p.key === 'strength') ?? ({} as StepParamDef), mixSettings))}</b></span>
        <span className="xm-ft-sep">·</span>
        <span>换声 <b>{formatParamValue(effectiveParamValue(workingUse, steps.find((x) => x.id === 'convert'), byId.get('convert')?.params.find((p) => p.key === 'step') ?? ({} as StepParamDef), mixSettings))} 步</b></span>
        <span className="xm-ft-sep">·</span>
        <span>混音 <b>{(() => {
          const mixDefS = byId.get('mix'); const mixSt = steps.find((x) => x.id === 'mix');
          const eff = (key: 'harmonyMix' | 'accompanimentMix', fallback: number) => {
            const pd = mixDefS?.params.find((p) => p.key === key);
            return (!pd || !mixSt) ? formatParamValue(fallback) : formatParamValue(effectiveParamValue(workingUse, mixSt, pd, mixSettings));
          };
          return `${eff('harmonyMix', s.harmonyMix ?? 0.4)} / ${eff('accompanimentMix', s.accompanimentMix ?? 0.8)}`;
        })()}</b></span>
        <span className="xm-ft-sep">·</span>
        <span>模型 <b>{s.models.filter((m) => m.installed).length} 个已装</b></span>
        <div className="xm-ft-status-r">
          {dirty ? <button type="button" className="xm-ft-discard" onClick={discard}>放弃改动</button> : null}
          {note ? <span className="xm-ft-note">{note}</span> : null}
          {err ? <span className="xm-ft-err">{err}</span> : null}
        </div>
      </div>
    </div>
  );
}
