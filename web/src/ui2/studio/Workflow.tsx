import React, { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { getEngine } from '../../core/engine';
import { api } from '../../core/api';
import { jobNodeName, jobNodeStateLabel, jobShortReason, jobShortSec } from '../jobNodes';
import { post, cleanName, gb, PITCH_ENGINES, optStyle, type StudioState } from './shared';
import type { StepParamDef, StepParamValue, StepSchema } from '../../stepSchema';
import {
  autoLayout, canToggle, clearStepParam, diffSteps, effectiveParamValue, effectiveSteps, enableAll,
  formatParamValue, GROUP_LABEL, isCustomSteps, isParamOverridden, onlyRequired, orderSteps,
  paramsSummary, resetNodeParams, setStepParam, validateWorkflow,
  type WfMixSettings, type WfStep, type WfUse,
} from './workflowModel';

type SaveState = 'idle' | 'saving' | 'saved' | 'error';
const MIN_ZOOM = 0.3;
const MAX_ZOOM = 2.4;
const EMPTY: StepSchema[] = [];
const BACKEND_LABEL: Record<string, string> = {
  msst: 'MSST', uvr6: 'UVR6', whisper: 'Whisper', 'qwen3-asr': 'Qwen3-ASR',
  pitch_engine: '独立修音引擎', ddsp63: 'DDSP-SVC 6.3', opentune: 'OpenTune', ffmpeg: 'FFmpeg',
};
const LYRICS_ENGINE_LABEL: Record<string, string> = {
  auto: '自动（Qwen3-ASR 优先，Whisper 兜底）', qwen: 'Qwen3-ASR', whisper: 'Whisper',
};
/** 下载进度百分比（s.models[].downloading） */
const dlPct = (m: { downloading?: { done: number; total: number } }) => Math.max(0, Math.min(100, Math.round(((m.downloading?.done ?? 0) / Math.max(1, m.downloading?.total ?? 1)) * 100)));
const ARROW_KEYS = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'];

interface WorkflowProps {
  s: StudioState;
  localUse: WfUse;
  setCustom: (patch: Record<string, unknown>) => void;
  reload: () => void;
  saveState: SaveState;
  saveError: string;
}

function NumberParam({ pd, value, disabled, onCommit }: { pd: StepParamDef; value: number; disabled: boolean; onCommit: (v: number) => void }) {
  const [text, setText] = useState<string | null>(null);
  const typed = text !== null && text.trim() !== '' && Number.isFinite(Number(text)) ? Number(text) : value;
  const lo = pd.min ?? value - 1000;
  const hi = pd.max ?? value + 1000;
  const commit = () => {
    if (text === null) return;
    const raw = text.trim() === '' ? NaN : Number(text);
    setText(null);
    if (!Number.isFinite(raw)) return;
    onCommit(Math.max(lo, Math.min(hi, raw)));
  };
  return (
    <>
      <input type="range" className="xm-wf-range" aria-label={pd.label} min={lo} max={hi} step={pd.step ?? 1}
        value={Math.max(lo, Math.min(hi, typed))} disabled={disabled}
        onChange={(e) => setText(e.target.value)} onPointerUp={commit} onBlur={commit}
        onKeyUp={(e) => { if (ARROW_KEYS.includes(e.key)) commit(); }} />
      <input type="number" className="xm-wf-num" aria-label={pd.label + '数值'} min={lo} max={hi} step={pd.step ?? 1}
        value={text ?? formatParamValue(value)} disabled={disabled}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); if (e.key === 'Escape') setText(null); }}
        onBlur={commit} />
      {pd.unit ? <span className="xm-wf-unit">{pd.unit}</span> : null}
    </>
  );
}

function TextParam({ pd, value, disabled, onCommit }: { pd: StepParamDef; value: string; disabled: boolean; onCommit: (v: string) => void }) {
  const [text, setText] = useState<string | null>(null);
  return (
    <input className="xm-input xm-wf-text" type="text" aria-label={pd.label} value={text ?? value} disabled={disabled}
      onChange={(e) => setText(e.target.value)}
      onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); if (e.key === 'Escape') setText(null); }}
      onBlur={() => { if (text !== null) { onCommit(text); setText(null); } }} />
  );
}

function ParamRow({ pd, value, overridden, disabled, onCommit, onReset }: {
  pd: StepParamDef; value: StepParamValue; overridden: boolean; disabled: boolean;
  onCommit: (v: StepParamValue) => void; onReset: () => void;
}) {
  const range = pd.type === 'number' && pd.min !== undefined && pd.max !== undefined
    ? `范围 ${pd.min}–${pd.max}${pd.unit ? ' ' + pd.unit : ''}` : '';
  return (
    <div className="xm-wf-param">
      <div className="xm-wf-param-top">
        <span className="xm-wf-param-l">{pd.label}{pd.unit ? `（${pd.unit}）` : ''}</span>
        <span className="xm-wf-param-tags">
          {overridden ? <span className="xm-wf-tag is-mod">已改</span> : pd.inherit ? <span className="xm-wf-tag">跟随配方</span> : null}
          {overridden && !disabled ? <button type="button" className="xm-wf-mini" onClick={onReset}>默认</button> : null}
        </span>
      </div>
      <div className="xm-wf-ctl">
        {pd.type === 'number' ? (
          <NumberParam pd={pd} value={typeof value === 'number' ? value : Number(value) || 0} disabled={disabled} onCommit={(v) => onCommit(v)} />
        ) : pd.type === 'switch' ? (
          <label className="xm-wf-sw">
            <input type="checkbox" aria-label={pd.label} checked={value === true} disabled={disabled} onChange={(e) => onCommit(e.target.checked)} /><i />
          </label>
        ) : pd.type === 'select' ? (
          <select className="xm-input xm-wf-select" aria-label={pd.label} value={String(value)} disabled={disabled} onChange={(e) => onCommit(e.target.value)}>
            {(pd.options ?? []).map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
          </select>
        ) : (
          <TextParam pd={pd} value={String(value)} disabled={disabled} onCommit={onCommit} />
        )}
      </div>
      {pd.desc || range ? (
        <div className="xm-wf-param-desc">{pd.desc}{pd.desc && range ? ' · ' : ''}{range}</div>
      ) : null}
    </div>
  );
}

// M4-3（2026-12-20）：节点输出预览——这几个节点的产物是修音页已有的分轨频谱图（edit-spec）；修音高另画 F0 曲线
const NODE_PREVIEW: Record<string, { layer: string; label: string }> = {
  load: { layer: 'orig', label: '原曲频谱' },
  separate: { layer: 'vocals', label: '人声（含和声）频谱' },
  karaoke: { layer: 'lead', label: '主唱人声频谱' },
  dereverb: { layer: 'dry', label: '干声（去混响后）频谱' },
};

/** 修音高节点预览：从 /edit 的 raw/plan（base64 float32，每 10ms 一帧 Hz）画一张 F0 曲线小图 */
function F0Preview({ songId }: { songId: string }) {
  const ref = useRef<HTMLCanvasElement | null>(null);
  const [err, setErr] = useState('');
  const [info, setInfo] = useState('');
  useEffect(() => {
    let dead = false;
    setErr(''); setInfo('');
    (async () => {
      try {
        const d = await api.edit(songId);
        if (dead) return;
        const cv = ref.current; if (!cv) return;
        const dec = (b: string): Float32Array => {
          const bin = atob(b); const u8 = new Uint8Array(bin.length);
          for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
          return new Float32Array(u8.buffer.slice(0, Math.floor(bin.length / 4) * 4));
        };
        const raw = dec(d.raw);
        const plan = d.plan ? dec(d.plan) : null;
        const W = 320, H = 96, dpr = Math.min(2, window.devicePixelRatio || 1);
        cv.width = W * dpr; cv.height = H * dpr;
        const g = cv.getContext('2d'); if (!g) return;
        g.scale(dpr, dpr); g.clearRect(0, 0, W, H);
        const n = raw.length;
        const midi = (f: number) => (f > 0 ? 69 + 12 * Math.log2(f / 440) : NaN);
        const vals: number[] = [];
        for (let i = 0; i < n; i += 2) { const a = midi(raw[i]); if (Number.isFinite(a)) vals.push(a); if (plan && i < plan.length && Number.isFinite(midi(plan[i]))) vals.push(midi(plan[i])); }
        let lo = 48, hi = 84; // 默认 C3–C6，按数据收窄
        if (vals.length) { vals.sort((x, y) => x - y); lo = Math.max(24, Math.floor(vals[Math.floor(vals.length * 0.02)] - 2)); hi = Math.min(100, Math.ceil(vals[Math.floor(vals.length * 0.98)] + 2)); if (hi - lo < 12) { hi += 6; lo -= 6; } }
        const yOf = (m: number) => H - 6 - ((m - lo) / (hi - lo)) * (H - 12);
        g.strokeStyle = 'rgba(120,130,150,.18)'; g.lineWidth = 1;
        for (let k = 1; k < 4; k++) { g.beginPath(); g.moveTo(0, (H * k) / 4); g.lineTo(W, (H * k) / 4); g.stroke(); }
        const draw = (arr: Float32Array, color: string, width: number) => {
          g.strokeStyle = color; g.lineWidth = width; g.beginPath(); let pen = false;
          for (let i = 0; i < arr.length; i++) {
            const m = midi(arr[i]); if (!Number.isFinite(m)) { pen = false; continue; }
            const x = (i / Math.max(1, arr.length - 1)) * W, y = yOf(m);
            if (!pen) { g.moveTo(x, y); pen = true; } else g.lineTo(x, y);
          }
          g.stroke();
        };
        draw(raw, 'rgba(90,120,160,.35)', 1);
        if (plan) draw(plan, '#2f6fed', 1.4);
        setInfo(plan ? 'F0 曲线：蓝 = 修音后的目标，淡色 = 原来的音高' : 'F0 曲线：原曲测到的音高');
      } catch {
        if (!dead) setErr('这首歌没有保留修音数据（旧歌或清理过），看不了 F0 曲线');
      }
    })();
    return () => { dead = true; };
  }, [songId]);
  return err ? <div className="xm-wf-globalhint">{err}</div> : (
    <div className="xm-wf-pv">
      <canvas ref={ref} className="xm-wf-pv-img" style={{ height: 96 }} aria-label="修音前后的 F0 曲线" />
      {info ? <div className="xm-wf-globalhint">{info}</div> : null}
    </div>
  );
}

export function Workflow({ s, localUse, reload, saveState, saveError }: WorkflowProps) {
  const schemas = s.stepSchema ?? EMPTY;
  const hasSchema = schemas.length > 0;
  const [selectedId, setSelectedId] = useState('pitch');
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState('');
  const [err, setErr] = useState('');
  const [showValidate, setShowValidate] = useState(false);
  // M4-1（2026-12-20）：画布上也能看到最近一次学歌的节点运行态（与任务页「学歌进度」同一份 jobs）
  const engine = getEngine();
  const est = useSyncExternalStore(engine.subscribe, engine.getState);
  const jobsWithNodes = (est.jobs ?? []).filter((j) => j.nodes && j.nodes.length > 0);
  const runJob = jobsWithNodes.slice().sort((a, b) => ((b.state === 'running' ? 1 : 0) - (a.state === 'running' ? 1 : 0)) || ((b.startedAt ?? 0) - (a.startedAt ?? 0)))[0];
  const runNodes = new Map((runJob?.nodes ?? []).map((n) => [n.id, n]));
  // M4-2（2026-12-20）：单节点重跑（对最近学完的歌，从选中节点起重算）
  const [rerunBusy, setRerunBusy] = useState(false);
  const [rerunNote, setRerunNote] = useState('');
  // 第 2 步（2026-12-20）：选到未下载的货架模型时先记在这里，不写进配方；点「下载」才真的下载
  const [pendingDl, setPendingDl] = useState<{ step: string; id: string; name: string; kind: 'msst' | 'uvr6' } | null>(null);
  const [dlBusy, setDlBusy] = useState('');
  // 2026-12-20 哥哥要求：工作流页所有改动（参数/开关/模型/全局设置/布局）先暂存（草稿），页面出现「保存」按钮，点保存才真正生效
  const [pendModels, setPendModels] = useState<Record<string, string | boolean>>({});
  const [pendUvr, setPendUvr] = useState<Record<string, { name: string; method?: string }>>({});
  const [pendVoice, setPendVoice] = useState<string | null>(null);
  const [pendPitch, setPendPitch] = useState<string | null>(null);
  const [pendBackend, setPendBackend] = useState<'msst' | 'uvr6' | null>(null);
  const [pendLyrics, setPendLyrics] = useState<'auto' | 'qwen' | 'whisper' | null>(null);
  const [savingPend, setSavingPend] = useState(false);
  // 第 7 步（03:25 哥哥要求）：步骤草稿（参数/开关/全部启用/只留必选）与画布布局草稿——都不立即写配方
  const [draftSteps, setDraftSteps] = useState<WfStep[] | null>(null);
  const [pendLayout, setPendLayout] = useState<Record<string, { x: number; y: number }> | null>(null);
  // 工作流是独立页面：进来时回到页头（「← 高级设置 / 工作流」+ 分页条），别让页头被滚出视野
  useEffect(() => {
    const t = window.setTimeout(() => {
      const head = document.querySelector('.xm-advpage-head');
      if (head) head.scrollIntoView({ block: 'start' });
    }, 60);
    return () => window.clearTimeout(t);
  }, []);
  // 正在下载模型时 1.5 秒刷一次进度；只在确实 downloading 时加速（其余时候仍走 Studio 自己的 8 秒轮询）
  useEffect(() => {
    if (!pendingDl) return;
    const m = s.models.find((x) => x.id === pendingDl.id);
    if (!m?.downloading) return;
    const t = window.setInterval(() => reload(), 1500);
    return () => window.clearInterval(t);
  }, [pendingDl, s.models]);
  const editing = s.recipe.id === 'custom' && isCustomSteps(localUse);
  const savedSteps = useMemo(() => effectiveSteps(localUse), [localUse]);
  // 第 7 步：工作流页所有设置先改草稿，点「保存」才写进去；「放弃」回到已保存状态
  const steps = draftSteps ?? savedSteps;
  const stepById = useMemo(() => new Map(steps.map((x) => [x.id, x])), [steps]);
  const mixSettings: WfMixSettings = { harmonyMix: s.harmonyMix, accompanimentMix: s.accompanimentMix };
  const workingUse = useMemo<WfUse>(() => (draftSteps ? { ...localUse, steps: draftSteps } : localUse), [localUse, draftSteps]);
  const v = useMemo(() => validateWorkflow(workingUse, schemas), [workingUse, schemas]);
  const preview = s.stepSchema ? '' : '（旧版后端没返回步骤库，刷新页面或更新插件）';

  // ── 画布布局：自动分层 + 用户拖动坐标（workflowLayout） ──
  const auto = useMemo(() => autoLayout(schemas), [schemas]);
  const layout: Record<string, { x: number; y: number }> = { ...auto.positions };
  const savedLayout = pendLayout ?? localUse.workflowLayout;
  if (savedLayout && typeof savedLayout === 'object') {
    for (const [id, p] of Object.entries(savedLayout)) {
      if (p && Number.isFinite(p.x) && Number.isFinite(p.y) && auto.positions[id]) layout[id] = { x: p.x, y: p.y };
    }
  }
  const [dragPos, setDragPos] = useState<{ id: string; x: number; y: number } | null>(null);
  const dragRef = useRef<{ id: string; pointerId: number; startX: number; startY: number; origX: number; origY: number; moved: boolean } | null>(null);
  const posOf = (id: string) => (dragPos && dragPos.id === id ? { x: dragPos.x, y: dragPos.y } : layout[id] ?? { x: auto.padX, y: auto.padY });
  let maxX = auto.width;
  let maxY = auto.height;
  for (const def of schemas) {
    const p = posOf(def.id);
    maxX = Math.max(maxX, p.x + auto.nodeW + auto.padX);
    maxY = Math.max(maxY, p.y + auto.nodeH + auto.padY);
  }
  const contentW = Math.ceil(maxX);
  const contentH = Math.ceil(maxY);

  // ── 视图：缩放 / 平移（只存在本地，不写配方） ──
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 12, y: 8 });
  const viewRef = useRef<HTMLDivElement | null>(null);
  const zoomStateRef = useRef(zoom);
  zoomStateRef.current = zoom;
  const panStateRef = useRef(pan);
  panStateRef.current = pan;
  const viewManualRef = useRef(false);
  const viewSizeRef = useRef({ w: 700, h: 440 });
  const panRef = useRef<{ pointerId: number; startX: number; startY: number; panX: number; panY: number } | null>(null);
  const fit = () => {
    const el = viewRef.current;
    const vw = el?.clientWidth || 700;
    const vh = el?.clientHeight || 440;
    viewSizeRef.current = { w: vw, h: vh };
    const z = Math.max(MIN_ZOOM, Math.min(1, Math.min((vw - 20) / contentW, (vh - 16) / contentH)));
    setZoom(Math.round(z * 100) / 100);
    setPan({ x: Math.max(6, (vw - contentW * z) / 2), y: Math.max(6, (vh - contentH * z) / 2) });
  };
  const fitRef = useRef(fit);
  fitRef.current = fit;
  useEffect(() => {
    if (!hasSchema) return;
    const el = viewRef.current;
    if (!el) return;
    fitRef.current();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => { if (!viewManualRef.current) fitRef.current(); });
    ro.observe(el);
    return () => ro.disconnect();
  }, [hasSchema]);
  useEffect(() => {
    if (!viewManualRef.current) fitRef.current();
  }, [pendLayout, localUse.workflowLayout]);

  const zoomBy = (d: number) => {
    viewManualRef.current = true;
    setZoom((z) => Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, Math.round((z + d) * 100) / 100)));
  };
  const resetView = () => { viewManualRef.current = false; fit(); };

  // 2026-12-20 哥哥要「能放大看」：画布上滚轮以鼠标位置为锚点缩放（0.3×–2.4×），页面不跟着滚
  useEffect(() => {
    if (!hasSchema) return;
    const el = viewRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const z = zoomStateRef.current;
      const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
      const nz = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, Math.round(z * factor * 100) / 100));
      if (nz === z) return;
      const p = panStateRef.current;
      const rect = el.getBoundingClientRect();
      const px = e.clientX - rect.left;
      const py = e.clientY - rect.top;
      viewManualRef.current = true;
      setZoom(nz);
      setPan({ x: px - (px - p.x) * (nz / z), y: py - (py - p.y) * (nz / z) });
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [hasSchema]);

  const onViewDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement;
    if (target.closest('[data-wf-node]')) return;
    viewManualRef.current = true;
    panRef.current = { pointerId: e.pointerId, startX: e.clientX, startY: e.clientY, panX: pan.x, panY: pan.y };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onViewMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const p = panRef.current;
    if (!p || p.pointerId !== e.pointerId) return;
    setPan({ x: p.panX + (e.clientX - p.startX), y: p.panY + (e.clientY - p.startY) });
  };
  const onViewUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const p = panRef.current;
    if (p && p.pointerId === e.pointerId) panRef.current = null;
  };

  // ── 节点拖动（只改画布位置，不改执行顺序；只读预设不可拖） ──
  const onNodeDown = (e: React.PointerEvent<HTMLDivElement>, id: string) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    setSelectedId(id);
    if (!editing) return;
    const p = posOf(id);
    viewManualRef.current = true;
    dragRef.current = { id, pointerId: e.pointerId, startX: e.clientX, startY: e.clientY, origX: p.x, origY: p.y, moved: false };
    try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch { /* ignore */ }
  };
  const onNodeMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d || d.pointerId !== e.pointerId) return;
    const dx = (e.clientX - d.startX) / zoom;
    const dy = (e.clientY - d.startY) / zoom;
    if (!d.moved && Math.abs(dx) + Math.abs(dy) < 3) return;
    d.moved = true;
    setDragPos({ id: d.id, x: Math.max(0, Math.round(d.origX + dx)), y: Math.max(0, Math.round(d.origY + dy)) });
  };
  const onNodeUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d || d.pointerId !== e.pointerId) return;
    dragRef.current = null;
    const cur = dragPos && dragPos.id === d.id ? dragPos : null;
    setDragPos(null);
    if (d.moved && cur && (cur.x !== d.origX || cur.y !== d.origY)) {
      const nextLayout: Record<string, { x: number; y: number }> = { ...(pendLayout ?? localUse.workflowLayout ?? {}) };
      for (const def of schemas) {
        const base = auto.positions[def.id];
        if (base && !nextLayout[def.id]) nextLayout[def.id] = layout[def.id] ?? base;
      }
      nextLayout[d.id] = { x: cur.x, y: cur.y };
      setPendLayout(nextLayout);
      setNote(`已移动「${schemas.find((x) => x.id === d.id)?.name ?? d.id}」；位置只影响画布，不改执行顺序（点「保存」才生效）`);
    }
  };

  // ── 预设 / 全局操作 ──
  const choosePreset = async (id: string) => {
    if (busy || saveState === 'saving' || id === s.recipe.id) return;
    setBusy(true); setErr(''); setNote('');
    try {
      let r: { ok?: boolean; error?: string };
      if (id === 'custom') {
        const use: WfUse = { ...localUse, steps: effectiveSteps(localUse) };
        r = await post('recipe', { id: 'custom', custom: use });
      } else {
        r = await post('recipe', { id });
      }
      if (!r?.ok) { setErr(String(r?.error ?? '没切成')); return; }
      reload();
      setNote(id === 'custom' ? '已切到自定义：改节点开关、参数、模型和全局设置后，点「保存」才生效（只影响下一次学歌）' : `已切到「${s.recipes.find((x) => x.id === id)?.name ?? id}」预设`);
    } catch (e) { setErr(String((e as Error)?.message ?? e)); } finally { setBusy(false); }
  };
  const resetDefault = async () => {
    if (busy || saveState === 'saving' || s.recipe.id === 'recommended') return;
    setBusy(true); setErr(''); setNote('');
    try {
      const r = await post('recipe', { id: 'recommended' });
      if (!r?.ok) { setErr(String(r?.error ?? '没切成')); return; }
      reload();
      setNote('已恢复默认：回到「推荐」预设，自定义步骤和参数已清掉');
    } catch (e) { setErr(String((e as Error)?.message ?? e)); } finally { setBusy(false); }
  };
  const relayout = () => {
    if (!editing) return;
    viewManualRef.current = false;
    setPendLayout({});
    setNote('已恢复自动布局（点「保存」才生效）');
  };
  const toggleStep = (id: string) => {
    if (!editing || busy) return;
    const def = schemas.find((x) => x.id === id);
    if (!def) return;
    const on = steps.some((x) => x.id === id);
    const r = canToggle(steps, schemas, id, !on);
    if (!r.ok || !r.steps) { setNote(r.reason ?? '现在不能这样改'); return; }
    const extra: Record<string, unknown> = {};
    if (!on) {
      if ((id === 'karaoke' || id === 'dereverb') && !localUse[id]) {
        const m = s.models.find((x) => x.step === id && x.installed) ?? s.models.find((x) => x.step === id);
        if (!m) { setNote(`还没有可用的「${def.name}」模型，先去模型页下载一个`); return; }
        extra[id] = m.id;
      }
      if (id === 'pitch' && localUse.pitch !== true) extra.pitch = true;
    }
    setDraftSteps(orderSteps(r.steps));
    if (Object.keys(extra).length) setPendModels((prev) => ({ ...prev, ...(extra as Record<string, string | boolean>) }));
    setNote(on ? `已关闭「${def.name}」（点「保存」才生效）` : `已开启「${def.name}」（点「保存」才生效）`);
  };
  const doOnlyRequired = () => {
    if (!editing) return;
    setDraftSteps(onlyRequired(steps));
    setNote('已只留 5 个必选步骤（点「保存」才生效）');
  };
  const doEnableAll = () => {
    if (!editing) return;
    const extra: Record<string, unknown> = {};
    for (const id of ['karaoke', 'dereverb'] as const) {
      if (!localUse[id]) {
        const m = s.models.find((x) => x.step === id && x.installed) ?? s.models.find((x) => x.step === id);
        if (!m) { setNote(`「${id === 'karaoke' ? '拆主唱' : '去混响'}」还没有模型，先去模型页下载一个再试`); return; }
        extra[id] = m.id;
      }
    }
    if (localUse.pitch !== true) extra.pitch = true;
    setDraftSteps(enableAll(steps, schemas));
    if (Object.keys(extra).length) setPendModels((prev) => ({ ...prev, ...(extra as Record<string, string | boolean>) }));
    setNote('已启用全部 14 个步骤（点「保存」才生效）；已有的参数改动保留');
  };
  // ── 2026-12-20：工作流页所有改动先暂存（草稿），出现「保存」按钮，点了才真正保存 ──
  const stepChanges = diffSteps(savedSteps, steps, schemas, localUse, mixSettings);
  const layoutDirty = pendLayout !== null && JSON.stringify(pendLayout) !== JSON.stringify(localUse.workflowLayout ?? {});
  const pendCount = stepChanges.length + Object.keys(pendModels).length + Object.keys(pendUvr).length + (pendVoice !== null ? 1 : 0) + (pendPitch !== null ? 1 : 0) + (pendBackend !== null ? 1 : 0) + (pendLyrics !== null ? 1 : 0) + (layoutDirty ? 1 : 0);
  const hasPend = pendCount > 0;
  // 草稿改回和已保存一样时丢掉草稿引用（之后继续跟着已保存的走）
  useEffect(() => {
    if (draftSteps && diffSteps(savedSteps, draftSteps, schemas, localUse, { harmonyMix: s.harmonyMix, accompanimentMix: s.accompanimentMix }).length === 0) setDraftSteps(null);
  }, [draftSteps, savedSteps, schemas, localUse, s.harmonyMix, s.accompanimentMix]);
  const modelNameOf = (stepId: string, modelId: string) => {
    const m = s.models.find((x) => x.id === modelId && x.step === stepId);
    return m ? cleanName(m.name) : modelId;
  };
  const pendSummary = (() => {
    const parts: string[] = [...stepChanges];
    for (const [stepId, modelId] of Object.entries(pendModels)) {
      const nm = schemas.find((x) => x.id === stepId)?.name ?? stepId;
      parts.push(typeof modelId === 'boolean' ? `${nm} → ${modelId ? '开' : '关'}` : `${nm} → ${modelNameOf(stepId, modelId)}`);
    }
    for (const [stepId, v] of Object.entries(pendUvr)) parts.push(`${schemas.find((x) => x.id === stepId)?.name ?? stepId} → ${v.name}`);
    if (pendVoice !== null) parts.push(`我的声音 → ${s.voices.find((v) => v.id === pendVoice)?.name ?? pendVoice}`);
    if (pendPitch !== null) parts.push(`音高提取 → ${PITCH_ENGINES.find((x) => x.id === pendPitch)?.label ?? pendPitch}`);
    if (pendBackend !== null) parts.push(`分离后端 → ${BACKEND_LABEL[pendBackend] ?? pendBackend}`);
    if (pendLyrics !== null) parts.push(`歌词听词 → ${LYRICS_ENGINE_LABEL[pendLyrics] ?? pendLyrics}`);
    if (layoutDirty) parts.push('画布布局');
    return parts.join('；');
  })();
  const chooseBackend = (eng: string) => {
    if (busy || savingPend || (eng !== 'msst' && eng !== 'uvr6')) return;
    const cur = s.separatorEngine === 'uvr6' ? 'uvr6' : 'msst';
    setPendBackend(eng === cur ? null : eng);
    setNote(eng === cur ? '' : `已选择 ${BACKEND_LABEL[eng] ?? eng} 后端；点「保存」才切换`);
  };
  // 第 1 步（2026-12-20）：UVR6 后端下模型选择也留在节点里；写的是全局 UVR6 引擎设置（不是自定义配方）
  const chooseUvrModel = (id: string, name: string) => {
    if (!name || savingPend) return;
    const curName = id === 'separate' ? (s.uvr6Model || 'Kim Vocal 2') : id === 'karaoke' ? (s.uvr6KaraokeModel || 'UVR-MDX-NET Karaoke') : (s.uvr6DereverbModel || 'UVR-DeEcho-DeReverb');
    const info = (s.uvrModels ?? []).find((m) => m.name === name && m.use === id);
    setPendUvr((prev) => {
      const next = { ...prev };
      if (name === curName) delete next[id]; else next[id] = { name, method: info?.method };
      return next;
    });
    setNote(name === curName ? '' : `已选择「${name}」；点「保存」才生效（全局引擎设置）`);
  };
  // 第 5 步（03:30 继续推进）：货架上的 UVR6 模型并进节点下拉。
  // list-models 的模型名与货架 uvr6Model 可能写法不同（空格/下划线/扩展名），按字母数字归一化匹配；list-models 还会把个别拆主唱模型归错类，所以以货架 step 为准把匹配到的名字补进本节点。
  const matchUvrLive = (m: { name: string; uvr6Model?: string }) => {
    const norm = (v: string) => String(v || '').toLowerCase().replace(/[^a-z0-9]/g, '');
    const base = cleanName(m.name).replace(/^UVR6\s*·\s*/i, '');
    const targets = [norm(m.uvr6Model ?? ''), norm(base)].filter((t) => t.length >= 4);
    return (s.uvrModels ?? []).find((u) => {
      const n = norm(u.name);
      return targets.some((t) => n === t || (t.length >= 8 && (n.includes(t) || t.includes(n))));
    }) ?? null;
  };
  const chooseUvrShelfModel = (stepId: string, modelId: string) => {
    if (savingPend) return;
    const m = s.models.find((x) => x.id === modelId && x.step === 'uvr6-' + stepId);
    if (!m) return;
    if (m.installed) {
      const mf = matchUvrLive(m);
      if (mf) { chooseUvrModel(stepId, mf.name); return; }
      reload();
      setNote(`「${cleanName(m.name)}」已下载，但 UVR6 的模型列表还没列出它：稍等一下再下拉选（或去常用页的 UVR6 模型里选）`);
      return;
    }
    setPendingDl({ step: stepId, id: m.id, name: cleanName(m.name), kind: 'uvr6' });
    setNote(`「${cleanName(m.name)}」还没下载：点下面「下载」，下好后再选它（不会把没装好的模型先写进配方）`);
  };
  const usePendingModel = () => {
    if (!pendingDl) return;
    if (pendingDl.kind === 'uvr6') {
      const m = s.models.find((x) => x.id === pendingDl.id);
      const mf = m ? matchUvrLive(m) : null;
      if (mf) { setPendingDl(null); chooseUvrModel(pendingDl.step, mf.name); }
      else { reload(); setNote('模型已下载，但 UVR6 的模型列表还没列出它：稍等几秒再点「用这个模型」（或去常用页的 UVR6 模型里选）'); }
      return;
    }
    chooseMsstModel(pendingDl.step, pendingDl.id);
  };
  // 第 2 步（2026-12-20）：MSST 模型下拉列全货架；选到未下载的不写配方，提示 + 下载按钮，下好后再用
  const chooseMsstModel = (stepId: string, modelId: string) => {
    if (savingPend) return;
    const m = s.models.find((x) => x.id === modelId && x.step === stepId);
    if (!m) return;
    if (!m.installed) {
      setPendingDl({ step: stepId, id: m.id, name: cleanName(m.name), kind: 'msst' });
      setNote(`「${cleanName(m.name)}」还没下载：点下面「下载」，下好后再选它（不会把没装好的模型先写进配方）`);
      return;
    }
    setPendingDl(null);
    const cur = (localUse[stepId] ?? null) as string | null;
    setPendModels((prev) => {
      const next = { ...prev };
      if (modelId === cur) delete next[stepId]; else next[stepId] = modelId;
      return next;
    });
    setNote(modelId === cur ? '' : `已选择「${cleanName(m.name)}」；点「保存」才生效`);
  };
  const downloadModel = async (modelId: string) => {
    setDlBusy(modelId);
    try {
      const r = await post('model', { id: modelId });
      if (!r?.ok) { setErr(String(r?.error ?? '没开始下载')); return; }
      setNote('已开始下载模型：进度会显示在这里，下好就能选');
      reload();
    } catch (e) { setErr(String((e as Error)?.message ?? e)); } finally { setDlBusy(''); }
  };
  // 第 3 步（2026-12-20）：换声节点的两个「全局设置」——我的声音、音高提取（所有配方共用）；现在也是先暂存、点「保存」才生效
  const chooseVoice = (id: string) => {
    if (!id || savingPend) return;
    setPendVoice(id === s.voice ? null : id);
    setNote(id === s.voice ? '' : `已选择「${s.voices.find((v) => v.id === id)?.name ?? id}」；点「保存」才换（全局设置）`);
  };
  const choosePitchEngine = (id: string) => {
    if (!id || savingPend) return;
    setPendPitch(id === (s.pitchEngine ?? 'judge') ? null : id);
    setNote(id === (s.pitchEngine ?? 'judge') ? '' : `已选择「${PITCH_ENGINES.find((x) => x.id === id)?.label ?? id}」；点「保存」才换（全局设置）`);
  };
  // 第 6 步（03:30 继续推进）：歌词听词线路（全局设置；先待保存，点「保存」才写 settings.lyricsEngine）
  const chooseLyricsEngine = (id: string) => {
    if (savingPend || !id) return;
    const v = id === 'qwen' || id === 'whisper' ? id : 'auto';
    const cur = s.lyricsEngine ?? 'auto';
    setPendLyrics(v === cur ? null : v);
    setNote(v === cur ? '' : `已选择「${LYRICS_ENGINE_LABEL[v]}」；点「保存」才切换（全局设置）`);
  };
  const discardPending = () => {
    if (savingPend) return;
    setDraftSteps(null); setPendLayout(null);
    setPendModels({}); setPendUvr({}); setPendVoice(null); setPendPitch(null); setPendBackend(null); setPendLyrics(null); setPendingDl(null);
    setErr(''); setNote('已放弃未保存的改动：全部回到上次保存的状态');
  };
  const savePending = async () => {
    if (!editing || !hasPend || savingPend || busy || saveState === 'saving') return;
    const whisperMissing = pendLyrics === 'whisper' && s.models.filter((m) => m.step === 'lyrics').every((m) => !m.installed);
    setSavingPend(true); setErr(''); setNote('');
    try {
      // 1) 配方：一次写入——草稿 steps（开关/参数/全部启用/只留必选）+ MSST 模型字段 + 画布布局
      const usePatch: Record<string, unknown> = { ...pendModels };
      if (draftSteps) usePatch.steps = draftSteps;
      if (layoutDirty) usePatch.workflowLayout = pendLayout;
      if (Object.keys(usePatch).length) {
        const r = await post('recipe', { id: 'custom', custom: { ...localUse, ...usePatch } });
        if (!r || r.ok === false) { setErr(String(r?.error ?? '没保存上')); return; }
        setDraftSteps(null);
        setPendModels({});
        setPendLayout(null);
      }
      // 2) 全局 settings：UVR6 模型（含 method）+ 音高提取 + 分离后端 + 歌词听词
      const sp: Record<string, unknown> = {};
      for (const [id, v] of Object.entries(pendUvr)) {
        if (id === 'separate') { sp.uvr6Model = v.name; if (v.method) sp.uvr6Method = v.method; }
        else if (id === 'karaoke') { sp.uvr6KaraokeModel = v.name; if (v.method) sp.uvr6KaraokeMethod = v.method; }
        else { sp.uvr6DereverbModel = v.name; if (v.method) sp.uvr6DereverbMethod = v.method; }
      }
      if (pendPitch !== null) sp.pitchEngine = pendPitch;
      if (pendBackend !== null) sp.separatorEngine = pendBackend;
      if (pendLyrics !== null) sp.lyricsEngine = pendLyrics;
      if (Object.keys(sp).length) {
        const r = await post('settings', sp);
        if (!r || r.ok === false) { setErr(String(r?.error ?? '全局设置没保存上')); reload(); return; }
        setPendUvr({}); setPendPitch(null); setPendLyrics(null);
      }
      // 3) 我的声音（走现有 voice-use 路由：会同步桥用的 ckpt）
      if (pendVoice !== null) {
        const r = await post('voice-use', { id: pendVoice });
        if (!r || r.ok === false) { setErr(String(r?.error ?? '我的声音没换成')); reload(); return; }
        setPendVoice(null);
      }
      // 4) 切到 UVR6 沿用 Studio 的规则：配方回推荐（自定义步骤/参数会被清掉）
      let backToRecommended = false;
      if (pendBackend === 'uvr6' && s.recipe.id !== 'recommended') {
        const rr = await post('recipe', { id: 'recommended' });
        if (!rr || rr.ok === false) { setErr('引擎切了，但配方没换回推荐：' + String(rr?.error ?? '')); reload(); return; }
        backToRecommended = true;
      }
      setPendBackend(null);
      reload();
      setNote(backToRecommended ? '已保存：切到 UVR6 后端，配方回到「推荐」；下一首新歌生效'
        : pendBackend === 'msst' ? '已保存：切回 MSST 后端；下一首新歌生效'
        : whisperMissing ? '已保存：歌词听词改用 Whisper（还没下载 whisper-large-v3 模型，去模型页下一个；否则对歌词会提示缺模型）'
        : '已保存：全部设置已写入，下一首新学的歌生效');
    } catch (e) { setErr(String((e as Error)?.message ?? e)); reload(); }
    finally { setSavingPend(false); }
  };

  // ── 节点检查器 ──
  const selectedDef = schemas.find((x) => x.id === selectedId) ?? schemas[0];
  const doRerun = async () => {
    if (!runJob || runJob.state !== 'done' || rerunBusy || !selectedDef) return;
    setRerunBusy(true); setRerunNote(''); setErr(''); setNote('');
    try {
      const r = await engine.rerunStep(runJob.id, selectedDef.id);
      if (r.ok) { setRerunNote(`已排进学歌队列：重跑「${selectedDef.name}」和它后面的步骤（前面的用缓存）；跑完会在学歌进度里看到结果。`); setNote(`已开始重跑「${selectedDef.name}」`); }
      else setErr(r.error ?? '没跑成');
    } catch (e) { setErr(String((e as Error)?.message ?? e)); } finally { setRerunBusy(false); }
  };
  const selectedStep = selectedDef ? stepById.get(selectedDef.id) : undefined;
  const selectedOn = !!selectedStep;
  const commitParam = (id: string, pd: StepParamDef, val: StepParamValue) => {
    if (!editing || !selectedStep) return;
    const cur = effectiveParamValue(localUse, selectedStep, pd, mixSettings);
    if (cur === val) return;
    const fallback = id === 'mix' && pd.key === 'harmonyMix' ? (s.harmonyMix ?? pd.default)
      : id === 'mix' && pd.key === 'accompanimentMix' ? (s.accompanimentMix ?? pd.default) : pd.default;
    setDraftSteps(setStepParam(steps, id, pd.key, val, pd, fallback));
  };
  const resetParam = (id: string, pd: StepParamDef) => {
    if (!editing || !isParamOverridden(selectedStep, pd)) return;
    setDraftSteps(clearStepParam(steps, id, pd.key));
  };
  const resetSelectedParams = () => {
    if (!editing || !selectedDef || !selectedStep?.params) return;
    setDraftSteps(resetNodeParams(steps, selectedDef.id));
    setNote(`「${selectedDef.name}」的参数已恢复默认（点「保存」才生效）`);
  };

  const onSet = useMemo(() => new Set(steps.map((x) => x.id)), [steps]);
  const edges: React.ReactNode[] = [];
  for (const def of schemas) {
    const toOn = onSet.has(def.id);
    for (const n of def.needs) {
      if (!auto.positions[n]) continue;
      const a = posOf(n);
      const b = posOf(def.id);
      const fromOn = onSet.has(n);
      const x1 = a.x + auto.nodeW, y1 = a.y + auto.nodeH / 2;
      const x2 = b.x, y2 = b.y + auto.nodeH / 2;
      const dx = Math.max(22, Math.abs(x2 - x1) * 0.45);
      const cls = toOn && fromOn ? 'is-on' : toOn ? 'is-skip' : 'is-off';
      edges.push(
        <path key={`${n}->${def.id}`} d={`M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`}
          className={`xm-wf-edge ${cls}`} markerEnd={cls === 'is-on' ? 'url(#xm-wf-arrow-on)' : 'url(#xm-wf-arrow-off)'} />,
      );
    }
  }

  const curBackend = (def: StepSchema): string => {
    if (def.id === 'separate' || def.id === 'karaoke' || def.id === 'dereverb') return s.separatorEngine === 'uvr6' ? 'uvr6' : 'msst';
    if (def.id === 'lyrics') return s.asr?.route === 'qwen' ? 'qwen3-asr' : 'whisper';
    return def.backends[0] ?? '';
  };
  const lyricsBackendText = (): string => {
    const le = s.lyricsEngine ?? 'auto';
    if (le === 'qwen') return 'Qwen3-ASR（只用听词组件）';
    if (le === 'whisper') return 'Whisper（只用 Whisper 听词）';
    return s.asr?.route === 'qwen' ? 'Qwen3-ASR（Whisper 兜底）' : s.asr?.route === 'whisper-cpp' ? 'Whisper.cpp' : s.asr?.route === 'faster-whisper' ? 'faster-whisper' : '还没装听词组件';
  };
  const errorCount = v.issues.filter((i) => i.level === 'error').length;

  if (!hasSchema) {
    return (
      <div className="xm-wf">
        <div className="xm-wf-empty">步骤库还没读到，刷新一下页面再试。{preview}</div>
      </div>
    );
  }

  return (
    <div className="xm-wf">
      <div className="xm-wf-head">
        <div className="xm-wf-head-t">
          <span className="xm-wf-title">节点工作流</span>
          <span className={'xm-wf-badge ' + (editing ? 'is-custom' : 'is-preset')}>
            {editing ? '自定义 · 可编辑' : `${s.recipe.name || '推荐'} · 只读预览`}
          </span>
        </div>
        <div className="xm-wf-head-ops">
          <select className="xm-wf-sel" aria-label="工作流预设" value={s.recipe.id}
            disabled={busy || saveState === 'saving' || hasPend || savingPend}
            onChange={(e) => void choosePreset(e.target.value)}>
            {(s.recipes ?? []).map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
          </select>
          <button type="button" className="xm-wf-btn" disabled={busy || saveState === 'saving' || hasPend || savingPend || s.recipe.id === 'recommended'}
            onClick={() => void resetDefault()} title={hasPend ? '有未保存的改动：先保存或放弃' : '回到「推荐」预设，清掉自定义步骤和参数'}>恢复默认</button>
          {!editing ? (
            <button type="button" className="xm-wf-btn is-primary" disabled={busy || saveState === 'saving'}
              onClick={() => void choosePreset('custom')} title="把当前链路复制成自定义配方，之后可改节点和参数">
              {busy ? '切换中…' : '自定义编辑'}
            </button>
          ) : null}
        </div>
      </div>

      {runJob ? (
        <div className={'xm-wf-run is-' + runJob.state} role="status" aria-label="最近一次学歌的节点运行态">
          <span className="xm-wf-run-t">最近一次学歌</span>
          <span className="xm-wf-run-title">{runJob.title}</span>
          <span className="xm-wf-run-state">{runJob.state === 'running' ? `${runJob.rerun ? `重跑「${jobNodeName(runJob.rerun.step)}」` : runJob.label} · ${Math.round(runJob.progress * 100)}%` : runJob.state === 'done' ? (runJob.rerun ? '重跑完成' : '已完成') : runJob.state === 'failed' ? `失败：${jobShortReason(runJob.reason, 160)}` : runJob.state === 'queued' ? (runJob.rerun ? `排队重跑「${jobNodeName(runJob.rerun.step)}」` : '排队中') : runJob.state}</span>
        </div>
      ) : null}
      <div className={'xm-wf-hint' + (editing ? ' is-edit' : '')}>
        {editing
          ? '正在编辑「自定义」配方：这里的所有改动——节点开关、参数、模型、全局设置、画布布局——都先放进待保存条，点「保存」后才一次性生效（只影响下一次学歌，推荐 / 快速 / 轻量预设不受影响）；点「放弃」回到上次保存的状态。'
          : `当前是「${s.recipe.name || '推荐'}」预设，只读预览。能看到完整链路、开关和当前参数；点「自定义编辑」后可逐个节点调整，只影响下一次学歌。`}
      </div>

      {editing && hasPend ? (
        <div className="xm-wf-pendbar" role="alert">
          <div className="xm-wf-pendbar-t">
            <span className="xm-wf-pendbar-k">待保存 {pendCount} 项</span>
            <span className="xm-wf-pendbar-sum">{pendSummary}</span>
          </div>
          <div className="xm-wf-pendbar-ops">
            <button type="button" className="xm-wf-btn" disabled={savingPend} onClick={discardPending}>放弃</button>
            <button type="button" className="xm-wf-btn is-primary xm-wf-pendbar-save" disabled={savingPend || saveState === 'saving' || busy} onClick={() => void savePending()}>{savingPend ? '保存中…' : '保存'}</button>
          </div>
        </div>
      ) : null}

      <div className="xm-wf-grid">
        <div className="xm-wf-main">
          <div className="xm-wf-toolbar" role="toolbar" aria-label="画布工具">
            <button type="button" className="xm-wf-tb" onClick={() => zoomBy(-0.1)} aria-label="缩小" title="缩小">−</button>
            <button type="button" className="xm-wf-zoom" aria-live="polite" title="点一下回到 100% 实际大小"
              onClick={() => { viewManualRef.current = true; setZoom(1); }}>{Math.round(zoom * 100)}%</button>
            <button type="button" className="xm-wf-tb" onClick={() => zoomBy(0.1)} aria-label="放大" title="放大">＋</button>
            <button type="button" className="xm-wf-tb" onClick={resetView} title="缩放到能看到整条链路">适应</button>
            <span className="xm-wf-tgap" />
            <button type="button" className="xm-wf-tb" onClick={relayout} disabled={!editing || savingPend} title={editing ? '恢复自动布局' : '先点「自定义编辑」'}>重新布局</button>
            <button type="button" className="xm-wf-tb" onClick={doOnlyRequired} disabled={!editing || savingPend} title={editing ? '只保留 5 个必选步骤' : '先点「自定义编辑」'}>只留必选</button>
            <button type="button" className="xm-wf-tb" onClick={doEnableAll} disabled={!editing || savingPend} title={editing ? '14 个步骤全部启用' : '先点「自定义编辑」'}>全部启用</button>
            <span className="xm-wf-zoomit">滚轮缩放 · 拖空白平移</span>
          </div>

          <div className={'xm-wf-viewport' + (editing ? ' is-editing' : '')} ref={viewRef}
            onPointerDown={onViewDown} onPointerMove={onViewMove} onPointerUp={onViewUp} onPointerCancel={onViewUp}
            aria-label="工作流画布">
            <div className="xm-wf-stage" style={{ width: contentW, height: contentH, transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})` }}>
              <svg className="xm-wf-edges" width={contentW} height={contentH} aria-hidden="true">
                <defs>
                  <marker id="xm-wf-arrow-on" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
                    <path d="M0,0 L8,4 L0,8 z" className="xm-wf-arrow-on" />
                  </marker>
                  <marker id="xm-wf-arrow-off" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
                    <path d="M0,0 L8,4 L0,8 z" className="xm-wf-arrow-off" />
                  </marker>
                </defs>
                {edges}
              </svg>
              {schemas.map((def) => {
                const on = onSet.has(def.id);
                const p = posOf(def.id);
                const sel = selectedDef?.id === def.id;
                const st = stepById.get(def.id);
                const rn = runNodes.get(def.id);
                return (
                  <div key={def.id} data-wf-node={def.id} role="button" tabIndex={0} aria-pressed={sel}
                    aria-label={`${def.name}，${def.optional ? '可选' : '必选'}，${on ? '已启用' : '未启用'}`}
                    className={'xm-wf-node' + (sel ? ' is-sel' : '') + (on ? '' : ' is-off') + (def.optional ? ' is-opt' : ' is-req') + (rn ? ' is-run-' + rn.state : '')}
                    style={{ transform: `translate(${p.x}px, ${p.y}px)`, width: auto.nodeW, height: auto.nodeH }}
                    title={`${def.name}：${def.desc}`}
                    onPointerDown={(e) => onNodeDown(e, def.id)} onPointerMove={onNodeMove} onPointerUp={onNodeUp} onPointerCancel={onNodeUp}
                    onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); setSelectedId(def.id); } }}>
                    <div className="xm-wf-node-top">
                      <i className={`xm-wf-gdot is-${def.group}`} aria-hidden="true" />
                      <span className="xm-wf-node-g">{GROUP_LABEL[def.group] ?? def.group}</span>
                      {rn ? <span className={'xm-wf-runflag is-' + rn.state} title={`${jobNodeName(def.id)}：${jobNodeStateLabel(rn.state, rn.sec)}${rn.reason ? ' · ' + jobShortReason(rn.reason) : ''}`}>{jobNodeStateLabel(rn.state, rn.sec)}</span> : <span className="xm-wf-node-flag">{on ? (def.optional ? '可选' : '必选') : '未启用'}</span>}
                    </div>
                    <div className="xm-wf-node-name">{def.name}</div>
                    <div className="xm-wf-node-sum">{on ? paramsSummary(localUse, st, def, mixSettings) : '已关闭 · 点开查看'}</div>
                  </div>
                );
              })}
            </div>
          </div>

          <div className="xm-wf-status">
            <div className="xm-wf-status-l">
              <span className={'xm-wf-dot2 ' + (v.ok ? 'is-ok' : 'is-err')} aria-hidden="true" />
              <span>{v.ok ? '链路完整' : `${errorCount} 个问题`}</span>
              <span className="xm-wf-sep">·</span>
              <span>{v.requiredOn}/5 必选 · {v.optionalOn} 个可选</span>
              <span className="xm-wf-sep">·</span>
              <span className={'xm-wf-save ' + (hasPend ? 'is-pending' : saveState === 'error' ? 'xm-wf-error' : 'is-' + saveState)}>
                {savingPend ? '保存中…' : hasPend ? `${pendCount} 项待保存` : saveState === 'saving' ? '保存中…' : saveState === 'error' ? '保存失败' : editing ? '已保存' : '只读'}
              </span>
            </div>
            <button type="button" className="xm-wf-linkbtn" aria-expanded={showValidate} onClick={() => setShowValidate((x) => !x)}>
              校验结果{errorCount ? `（${errorCount}）` : ''} {showValidate ? '▴' : '▾'}
            </button>
          </div>
          {showValidate ? (
            <ul className="xm-wf-issues">
              {v.issues.map((it, i) => <li key={i} className={it.level === 'error' ? 'xm-wf-error' : 'is-' + it.level}>{it.text}</li>)}
            </ul>
          ) : null}
          {saveState === 'error' && saveError ? (
            <div className="xm-wf-alert" role="alert">没保存上：{saveError}。本地改动还留着，再改一下会重试。</div>
          ) : null}
          {err ? <div className="xm-wf-alert" role="alert">{err}</div> : null}
          {note ? <div className="xm-wf-note" role="status">{note}</div> : null}
          {busy ? <div className="xm-wf-note" role="status">正在切换…</div> : null}
        </div>

        <aside className="xm-wf-insp" aria-label="节点检查器">
          {selectedDef ? (
            <>
              <div className="xm-wf-insp-k">节点检查器</div>
              <div className="xm-wf-insp-h">
                <div>
                  <div className="xm-wf-insp-name">{selectedDef.name}</div>
                  <div className="xm-wf-insp-id">{selectedDef.id} · {selectedDef.optional ? '可选步骤' : '必选步骤'}</div>
                </div>
                {selectedDef.optional ? (
                  <label className="xm-wf-sw" title={selectedOn ? '关闭这一步' : '开启这一步'}>
                    <input type="checkbox" aria-label={`启用${selectedDef.name}`} checked={selectedOn} disabled={!editing || busy || savingPend} onChange={() => toggleStep(selectedDef.id)} /><i />
                  </label>
                ) : <span className="xm-wf-tag">必选</span>}
              </div>
              <p className="xm-wf-insp-desc">{selectedDef.desc}</p>
              {!selectedOn ? (
                <div className="xm-wf-insp-off">这一步当前未启用{selectedDef.optional ? '；打开右上角开关后生效' : ''}。</div>
              ) : null}

              <div className="xm-wf-field">
                <span className="xm-wf-field-l">后端{(pendBackend !== null || pendLyrics !== null) ? <span className="xm-wf-dirty">待保存</span> : null}</span>
                {selectedDef.backends.length === 0 ? <span className="xm-wf-field-v">自动</span>
                  : selectedDef.backends.length > 1 && (selectedDef.id === 'separate' || selectedDef.id === 'karaoke' || selectedDef.id === 'dereverb') ? (
                    editing ? (
                      <select className="xm-wf-sel" aria-label={`${selectedDef.name}后端`} value={pendBackend ?? curBackend(selectedDef)} disabled={busy || saveState === 'saving' || savingPend}
                        onChange={(e) => chooseBackend(e.target.value)}>
                        <option value="msst">MSST</option>
                        <option value="uvr6">UVR6（配方会回推荐）</option>
                      </select>
                    ) : <span className="xm-wf-field-v">{BACKEND_LABEL[curBackend(selectedDef)] ?? curBackend(selectedDef)}</span>
                  ) : selectedDef.id === 'lyrics' ? (
                    editing ? (
                      <select className="xm-wf-sel" aria-label="歌词听词引擎" value={pendLyrics ?? s.lyricsEngine ?? 'auto'} disabled={busy || saveState === 'saving' || savingPend}
                        onChange={(e) => chooseLyricsEngine(e.target.value)}>
                        <option value="auto">自动（Qwen3-ASR 优先，Whisper 兜底）</option>
                        <option value="qwen">Qwen3-ASR（只用听词组件）</option>
                        <option value="whisper">Whisper（只用 Whisper 听词）</option>
                      </select>
                    ) : <span className="xm-wf-field-v">{lyricsBackendText()}</span>
                  ) : (
                    <span className="xm-wf-field-v">
                      {BACKEND_LABEL[curBackend(selectedDef)] ?? curBackend(selectedDef) ?? '—'}
                    </span>
                  )}
              </div>

              {(selectedDef.id === 'separate' || selectedDef.id === 'karaoke' || selectedDef.id === 'dereverb') ? (
                <div className="xm-wf-field">
                  <span className="xm-wf-field-l">模型{(pendModels[selectedDef.id] !== undefined || pendUvr[selectedDef.id] !== undefined) ? <span className="xm-wf-dirty">待保存</span> : null}</span>
                  {s.separatorEngine === 'uvr6' ? (() => {
                    const curName = selectedDef.id === 'separate' ? (s.uvr6Model || 'Kim Vocal 2') : selectedDef.id === 'karaoke' ? (s.uvr6KaraokeModel || 'UVR-MDX-NET Karaoke') : (s.uvr6DereverbModel || 'UVR-DeEcho-DeReverb');
                    const names = (s.uvrModels ?? []).filter((m) => m.use === selectedDef.id).map((m) => m.name);
                    // 第 5 步：货架上的 UVR6 模型也算进这个节点的下拉——能匹配到 UVR6 目录里可用名字的并入可用列表（即使 list-models 归错类），匹配不到且未下载的标「未下载」
                    const shelfUvr = s.models.filter((m) => m.step === 'uvr6-' + selectedDef.id);
                    const shelfOpts: Array<{ value: string; label: string }> = [];
                    for (const m of shelfUvr) {
                      const mf = matchUvrLive(m);
                      if (mf) { if (!names.includes(mf.name)) names.push(mf.name); }
                      else if (!m.installed) shelfOpts.push({ value: 'shelf:' + m.id, label: `${cleanName(m.name)}${m.downloading ? `（下载中 ${dlPct(m)}%）` : '（未下载）'}` });
                    }
                    if (curName && !names.includes(curName)) names.unshift(curName);
                    if (editing) {
                      return (
                        <select className="xm-wf-sel" aria-label={`${selectedDef.name} UVR6 模型`} value={pendUvr[selectedDef.id]?.name ?? curName} disabled={busy || saveState === 'saving' || savingPend}
                          onChange={(e) => { const v = e.target.value; if (v.startsWith('shelf:')) chooseUvrShelfModel(selectedDef.id, v.slice(6)); else chooseUvrModel(selectedDef.id, v); }}>
                          {names.map((n) => <option key={n} value={n}>{n}</option>)}
                          {shelfOpts.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
                        </select>
                      );
                    }
                    return <span className="xm-wf-field-v">{curName}</span>;
                  })() : (() => {
                    const cur = (localUse[selectedDef.id] ?? null) as string | null;
                    // 该步骤货架上的全部模型都列出来：已安装排前面；未安装的标「（未下载）/（下载中 xx%）」
                    const opts = s.models.filter((m) => m.step === selectedDef.id).sort((a, b) => Number(b.installed) - Number(a.installed));
                    const ml = cur ? s.models.find((x) => x.id === cur) : undefined;
                    return (
                      <>
                        {editing && opts.length ? (
                          <select className="xm-wf-sel" aria-label={`${selectedDef.name}模型`} value={typeof pendModels[selectedDef.id] === 'string' ? pendModels[selectedDef.id] as string : cur ?? ''} disabled={busy || saveState === 'saving' || savingPend}
                            onChange={(e) => chooseMsstModel(selectedDef.id, e.target.value)}>
                            {cur ? null : <option value="" disabled>选一个模型…</option>}
                            {opts.map((m) => (
                              <option key={m.id} value={m.id} style={optStyle(m)}>
                                {cleanName(m.name)}{m.installed ? '' : m.downloading ? `（下载中 ${dlPct(m)}%）` : '（未下载）'}
                              </option>
                            ))}
                          </select>
                        ) : (
                          <span className="xm-wf-field-v">{cur ? (ml ? cleanName(ml.name) : String(cur)) : '—'}</span>
                        )}
                      </>
                    );
                  })()}
                  {editing && pendingDl && pendingDl.step === selectedDef.id ? (() => {
                    const pending = s.models.find((x) => x.id === pendingDl.id);
                    if (!pending) return null;
                    return (
                      <div className="xm-wf-dl" role="status">
                        <span>
                          {pending.installed ? `「${pendingDl.name}」已下载，可以选它了`
                            : pending.downloading ? `正在下载「${pendingDl.name}」：${dlPct(pending)}%`
                            : pending.error ? `「${pendingDl.name}」上次没下成：${pending.error}` : `「${pendingDl.name}」还没下载（${gb(pending.bytes)}）`}
                        </span>
                        {pending.installed ? (
                          <button type="button" className="xm-wf-btn is-primary" onClick={usePendingModel}>用这个模型</button>
                        ) : !pending.downloading ? (
                          <button type="button" className="xm-wf-btn is-primary" disabled={dlBusy === pending.id} onClick={() => void downloadModel(pending.id)}>{dlBusy === pending.id ? '正在开始…' : '下载'}</button>
                        ) : null}
                      </div>
                    );
                  })() : null}
                </div>
              ) : null}

              {selectedDef.id === 'convert' ? (
                <div className="xm-wf-insp-sec">
                  <div className="xm-wf-insp-sec-h">
                    <span>换声全局设置</span>
                    <span className="xm-wf-tag">全局共用</span>
                  </div>
                  <div className="xm-wf-field">
                    <span className="xm-wf-field-l">我的声音{pendVoice !== null ? <span className="xm-wf-dirty">待保存</span> : null}</span>
                    {editing ? (
                      <select className="xm-wf-sel" aria-label="换声声音" value={pendVoice ?? s.voice ?? ''} disabled={busy || saveState === 'saving' || savingPend || !s.voices.length}
                        onChange={(e) => chooseVoice(e.target.value)}>
                        {!s.voice ? <option value="" disabled>还没选声音</option> : null}
                        {s.voices.map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
                      </select>
                    ) : (
                      <span className="xm-wf-field-v">{s.voices.find((v) => v.id === s.voice)?.name ?? '还没选声音'}</span>
                    )}
                  </div>
                  <div className="xm-wf-field">
                    <span className="xm-wf-field-l">音高提取{pendPitch !== null ? <span className="xm-wf-dirty">待保存</span> : null}</span>
                    {editing ? (
                      <select className="xm-wf-sel" aria-label="换声音高提取" value={pendPitch ?? s.pitchEngine ?? 'judge'} disabled={busy || saveState === 'saving' || savingPend}
                        onChange={(e) => choosePitchEngine(e.target.value)}>
                        {PITCH_ENGINES.map((x) => <option key={x.id} value={x.id}>{x.label}</option>)}
                      </select>
                    ) : (
                      <span className="xm-wf-field-v">{PITCH_ENGINES.find((x) => x.id === (s.pitchEngine ?? 'judge'))?.label ?? 'RMVPE（稳，默认）'}</span>
                    )}
                  </div>
                  <div className="xm-wf-globalhint">这两项是全局设置，所有配方共用，改完下一首新学的歌生效；不是只对这个自定义链路生效。{editing ? ' 改动会先进入上方待保存条，点「保存」才生效。' : ''}</div>
                </div>
              ) : null}

              <div className="xm-wf-insp-sec">
                <div className="xm-wf-insp-sec-h">
                  <span>参数</span>
                  {selectedDef.params.length ? <span className="xm-wf-count">{selectedDef.params.length} 项</span> : null}
                </div>
                {selectedDef.params.length === 0 ? (
                  <div className="xm-wf-noparam">这一步没有可调参数。</div>
                ) : selectedDef.params.map((pd) => {
                  const val = effectiveParamValue(localUse, selectedStep, pd, mixSettings);
                  const overridden = isParamOverridden(selectedStep, pd);
                  return (
                    <ParamRow key={pd.key} pd={pd} value={val} overridden={overridden}
                      disabled={!editing || !selectedOn || busy || saveState === 'saving' || savingPend}
                      onCommit={(v2) => commitParam(selectedDef.id, pd, v2)}
                      onReset={() => resetParam(selectedDef.id, pd)} />
                  );
                })}
              </div>

              {selectedDef.params.length > 0 ? (
                <button type="button" className="xm-wf-btn xm-wf-reset-node"
                  disabled={!editing || savingPend || !selectedStep?.params || !Object.keys(selectedStep.params).length}
                  onClick={resetSelectedParams}
                  title={editing ? '清掉这个节点的参数覆盖，回到默认' : '先点「自定义编辑」'}>
                  恢复此节点默认
                </button>
              ) : null}

              {runJob && runJob.state === 'done' && runNodes.has(selectedDef.id) ? (() => {
                const rn = runNodes.get(selectedDef.id)!;
                const song = (est.songs ?? []).find((x) => x.id === runJob.id);
                const pv = NODE_PREVIEW[selectedDef.id];
                return (
                  <div className="xm-wf-insp-sec">
                    <div className="xm-wf-insp-sec-h"><span>节点输出预览</span><span className="xm-wf-tag">《{runJob.title}》</span></div>
                    <div className="xm-wf-globalhint">上次学歌：{jobNodeStateLabel(rn.state, rn.sec)}{rn.reason ? `（${jobShortReason(rn.reason)}）` : ''}{song ? ` · 成品 ${jobShortSec(song.durationSec)}${song.hasLyrics ? ' · 有歌词' : ''}` : ''}</div>
                    {pv ? (
                      <>
                        <img key={`${runJob.id}|${selectedDef.id}`} className="xm-wf-pv-img" src={api.editSpecUrl(runJob.id, pv.layer)} alt={`${pv.label}（${runJob.title}）`} loading="lazy"
                          onError={(e) => { const img = e.currentTarget; img.style.display = 'none'; const note = img.nextElementSibling as HTMLElement | null; if (note) note.style.display = 'block'; }} />
                        <div className="xm-wf-globalhint" style={{ display: 'none' }}>这首歌没有保留分轨频谱（旧歌或清理过），看不了频谱图。</div>
                        <div className="xm-wf-globalhint" style={{ marginTop: 2 }}>{pv.label}</div>
                      </>
                    ) : null}
                    {selectedDef.id === 'pitch' ? <F0Preview songId={runJob.id} /> : null}
                    {!pv && selectedDef.id !== 'pitch' ? (
                      <div className="xm-wf-globalhint">{selectedDef.id === 'mix' ? '混音成品：输出文件 mix.mp3 / mix.flac，在歌库里听成品。' : selectedDef.id === 'lyrics' ? (song?.hasLyrics ? '歌词已对齐并写进这首歌（播放页能看歌词）。' : '歌词还没对齐（学完后台补歌词；补到后这里会显示有歌词）。') : selectedDef.id === 'convert' ? '换声输出是成品人声（已混进成品，没有单独的预览图）。' : '这一步没有图形预览（输出已写进这首歌的成品/元数据）。'}</div>
                    ) : null}
                  </div>
                );
              })() : null}
              {runJob && (runJob.state === 'done' || runJob.state === 'running') && runNodes.has(selectedDef.id) ? (
                <div className="xm-wf-insp-sec">
                  <div className="xm-wf-insp-sec-h">
                    <span>单节点重跑</span>
                    <span className="xm-wf-tag">{runJob.state === 'running' ? '正在重跑' : '上次学歌 · 已完成'}</span>
                  </div>
                  <div className="xm-wf-globalhint">对《{runJob.title}》只重算「{selectedDef.name}」和它后面的步骤（前面的用缓存，不重新分离/听音）；成品会重新生成，之前手动修音的改动不保留。旧歌没保留分步缓存的话会提示不能重跑。</div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginTop: 8, flexWrap: 'wrap' }}>
                    <button type="button" className="xm-wf-btn" disabled={rerunBusy || runJob.state !== 'done'} onClick={() => void doRerun()}>{runJob.state === 'running' ? '正在重跑中…' : rerunBusy ? '正在开始…' : `重跑「${selectedDef.name}」`}</button>
                  </div>
                  {rerunNote ? <div className="xm-wf-globalhint" role="status">{rerunNote}</div> : null}
                  {runJob.state === 'running' && runJob.rerun ? <div className="xm-wf-globalhint" role="status">正在重跑「{jobNodeName(runJob.rerun.step)}」：{runJob.label} · {Math.round(runJob.progress * 100)}%（节点徽标会跟着更新）</div> : null}
                </div>
              ) : null}
            </>
          ) : null}
        </aside>
      </div>
    </div>
  );
}
