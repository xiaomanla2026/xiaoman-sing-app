/**
 * 修音页（ui2）：钢琴卷帘 + 歌词句列表。
 * 交互参考 Vovious（按音准偏差着色/双击校准）、Melodyne（音符块 + 音高曲线）、
 * singinglab（选一段上下拖动移调 / 画线 / 擦除），颜色全部走主题变量。
 * 数据仍走 /edit 接口（raw + plan + ops 合成 f0），手动操作记成 ops，保存后整首重唱。
 */
import React, { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { api, type EditData, type EditOp } from '../core/api';
import type { LyricLine } from '../library';
import { compose, midiOf, hzOf, noteName, notesOf, FPS, HER_LOW, HER_HIGH } from '../pitch';
import { getEngine } from '../core/engine';
import { beginReSing, finishReSing } from './resing';

/** 一句的迷你音高图（歌词列表里用）：带子是这条轨能唱的音域，跑出去就是出音域；range 为 null（男声轨）时不按女声音域判 */
const PitchSpark = React.memo(function PitchSpark({ f0, start, end, shift, range }: { f0: Float32Array; start: number; end: number; shift: number; range: [number, number] | null }) {
  const W = 168, H = 30, LO = 46, HI = 84;
  const a = Math.max(0, Math.floor(start * FPS));
  const b = Math.min(f0.length, Math.ceil(end * FPS));
  const y = (m: number) => H - ((m - LO) / (HI - LO)) * H;
  const ok: string[] = [];
  const bad: string[] = [];
  const step = Math.max(1, Math.floor((b - a) / 60));
  const GRACE = 2, MIN_RUN = Math.max(2, Math.ceil(15 / step));
  const pts: { x: number; y: number; out: boolean }[] = [];
  for (let f = a; f < b; f += step) {
    const hz = f0[f];
    if (hz <= 0) { pts.push({ x: NaN, y: NaN, out: false }); continue; }
    const m = midiOf(hz);
    pts.push({ x: ((f - a) / Math.max(1, b - a)) * W, y: y(m), out: !!range && (m + shift < range[0] - 0.5 - GRACE || m + shift > range[1] + 0.5 + GRACE) });
  }
  const red = new Array(pts.length).fill(false);
  for (let i = 0; i < pts.length;) {
    if (Number.isNaN(pts[i].x) || !pts[i].out) { i++; continue; }
    let j = i;
    while (j < pts.length && !Number.isNaN(pts[j].x) && pts[j].out) j++;
    if (j - i >= MIN_RUN) for (let k = i; k < j; k++) red[k] = true;
    i = j;
  }
  for (let k = 1; k < pts.length; k++) {
    const p = pts[k - 1], c = pts[k];
    if (Number.isNaN(p.x) || Number.isNaN(c.x)) continue;
    const d = 'M' + p.x.toFixed(1) + ' ' + p.y.toFixed(1) + 'L' + c.x.toFixed(1) + ' ' + c.y.toFixed(1);
    (red[k] || red[k - 1] ? bad : ok).push(d);
  }
  const top = range ? y(range[1] - shift) : 0, bot = range ? y(range[0] - shift) : 0;
  return (
    <svg className="xm-spark" viewBox={'0 0 ' + W + ' ' + H} preserveAspectRatio="none" aria-hidden="true">
      {range ? <rect x={0} y={top} width={W} height={Math.max(0, bot - top)} className="xm-spark-band" /> : null}
      {range ? <line x1={0} y1={top} x2={W} y2={top} className="xm-spark-cap" /> : null}
      {range ? <line x1={0} y1={bot} x2={W} y2={bot} className="xm-spark-cap" /> : null}
      {ok.map((d, i) => <path key={'o' + i} d={d} className="xm-spark-line" />)}
      {bad.map((d, i) => <path key={'b' + i} d={d} className="xm-spark-bad" />)}
    </svg>
  );
});

const decode = (b64: string): Float32Array => {
  const bin = atob(b64);
  const u8 = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
  return new Float32Array(u8.buffer);
};
const encode = (a: Float32Array): string => {
  const u8 = new Uint8Array(a.buffer, a.byteOffset, a.byteLength);
  let s = '';
  const CH = 0x8000;
  for (let i = 0; i < u8.length; i += CH) s += String.fromCharCode.apply(null, Array.from(u8.subarray(i, i + CH)));
  return btoa(s);
};
const clock = (sec: number) => {
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return m + ':' + String(s).padStart(2, '0');
};
const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));

/** 线条图标（统一线性风格，不用 emoji） */
const Ico = ({ d, size = 15 }: { d: string; size?: number }) => (
  <svg viewBox="0 0 24 24" width={size} height={size} fill="none" stroke="currentColor" strokeWidth={1.8}
    strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false"><path d={d} /></svg>
);
const ICONS = {
  select: 'M5 3l14 8-6.2 1.6L10 20 5 3z',
  pencil: 'M4 20l4.2-1 10.6-10.6-3.2-3.2L5 15.8 4 20z M13.5 6.5l4 4',
  eraser: 'M8 20h11 M4.5 16.5l8-8a2 2 0 013 0l4 4a2 2 0 010 3L13 20H8.5l-4-4a1.4 1.4 0 010-2z',
  undo: 'M9 7L4 12l5 5 M4 12h9a6 6 0 010 12h-1',
  redo: 'M15 7l5 5-5 5 M20 12h-9a6 6 0 000 12h1',
  play: 'M7 4.5v15l12-7.5-12-7.5z',
  save: 'M5 4h11l3 3v13H5V4z M8 4v6h7V4 M8 20v-6h8v6',
  wand: 'M4 20l11-11 M14.5 4.5l1 2 2 1-2 1-1 2-1-2-2-1 2-1 1-2z M19 12l.7 1.4 1.4.7-1.4.7-.7 1.4-.7-1.4-1.4-.7 1.4-.7.7-1.4z',
};

type RollView = { a: number; b: number; lo: number; hi: number };
type RollDrag =
  | { kind: 'shift'; a: number; b: number; y0: number; delta: number }
  | { kind: 'select'; a0: number; a: number; b: number }
  | { kind: 'draw'; a: number; b: number; pts: { f: number; m: number }[] }
  | { kind: 'erase'; a0: number; a: number; b: number };

export function EditSheet({ id, onClose, embedded }: { id: string; onClose: () => void; embedded?: boolean }) {
  // 2026-12-23 Batch 45：大肥鱼/工具在对话里改了这首歌的音高时，已打开的修音页要重新拉服务端数据（否则再用页面上的旧 f0+ops 保存会把改动覆盖掉）。
  const engStore = getEngine();
  const engState = useSyncExternalStore(engStore.subscribe, engStore.getState);
  const editedAt = engState.edited && engState.edited.songId === id ? engState.edited.at : 0;
  useEffect(() => { if (editedAt) { setNote('在对话里改过这首歌的音高，已重新载入'); setTick((t) => t + 1); } }, [editedAt, id]);
  const [d, setD] = useState<EditData | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [ops, setOps] = useState<EditOp[]>([]);
  const [redo, setRedo] = useState<EditOp[]>([]);
  const [key, setKey] = useState(0);
  const [sel, setSel] = useState<number | null>(null);
  const [selRange, setSelRange] = useState<{ a: number; b: number } | null>(null);
  const [tool, setTool] = useState<'select' | 'draw' | 'erase'>('select');
  const [specLayer, setSpecLayer] = useState<'vocals' | 'inst' | 'dry' | 'orig' | 'off'>('vocals');
  const [busy, setBusy] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  const [track, setTrack] = useState<'main' | 'second'>('main');
  const [measuring, setMeasuring] = useState(false);
  const [planDirty, setPlanDirty] = useState(false);
  const [saveSec, setSaveSec] = useState(0);
  const [tuneOpen, setTuneOpen] = useState(false);
  const [tolerance, setToleranceValue] = useState(10); // 2026-12-23 Batch 51：默认容差按哥哥定版 20→10 音分（其余默认：最大修正 100 / 强度 0.6 / 自动升 3 / 最多降 3）
  const [maxCorr, setMaxCorr] = useState(30);
  const [strength, setStrength] = useState(0.2);
  // 2026-12-22：自动定调（引擎按她的舒适音域 A#3–E5 整首移调）的上下限，单位半音
  const [autoUp, setAutoUp] = useState(0);
  const [autoDown, setAutoDown] = useState(0);
  const [drag, setDrag] = useState<RollDrag | null>(null);
  const [playFrame, setPlayFrame] = useState<number | null>(null);
  const savedOps = useRef('[]');
  const savedKey = useRef(0);
  const trackRef = useRef<'main' | 'second'>('main');
  const specLayerRef = useRef(specLayer);
  const stash = useRef<Record<string, { d: EditData; ops: EditOp[]; redo: EditOp[]; planDirty: boolean; savedOps: string }>>({});
  trackRef.current = track;
  specLayerRef.current = specLayer;
  const svgRef = useRef<SVGSVGElement | null>(null);
  const dragRef = useRef<RollDrag | null>(null);
  const moveRaf = useRef<number | null>(null);
  const pendingPt = useRef<{ x: number; y: number } | null>(null);
  const previewRef = useRef<HTMLAudioElement | null>(null);
  const rafRef = useRef<number | null>(null);
  const previewFrom = useRef(0);

  useEffect(() => {
    const eng = getEngine();
    eng.openEditor(id);
    return () => { eng.openEditor(null); };
  }, [id]);

  useEffect(() => {
    let alive = true;
    setErr(null);
    const timer = setTimeout(() => { if (alive) setErr('修音进程太久没回话。第一次打开要等它启动，几十秒；还不行就点重试。'); }, 45_000);
    api.edit(id).then((x) => {
      if (!alive) return;
      setMeasuring(false); setD(x); setOps(x.state.ops); setKey(x.state.key); setPlanDirty(false);
      savedOps.current = JSON.stringify(x.state.ops); savedKey.current = x.state.key;
      stash.current['main'] = { d: x, ops: x.state.ops, redo: [], planDirty: false, savedOps: JSON.stringify(x.state.ops) };
      const lays0: string[] = x.layers || [];
      if (specLayerRef.current !== 'off' && !lays0.includes(specLayerRef.current)) {
        setSpecLayer((lays0.includes('dry') ? 'dry' : lays0.includes('inst') ? 'inst' : 'off') as typeof specLayer);
      }
      // 对唱「两边都换」：顺手把第二声部（男声轨）也载入缓存，保存时两轨一起重唱
      if ((x.tracks || []).some((t) => t.id === 'second') && !stash.current['second']) loadTrack('second', false);
    }).catch((e: any) => {
      if (!alive) return;
      if (e?.measuring) { setMeasuring(true); clearTimeout(timer); setTimeout(() => { if (alive) setTick((t) => t + 1); }, 4000); return; }
      setErr(e?.message ?? String(e));
    }).finally(() => clearTimeout(timer));
    return () => { alive = false; clearTimeout(timer); };
  }, [id, tick]);

  const applyTrackLoaded = (tr: 'main' | 'second', x: EditData) => {
    stash.current[tr] = { d: x, ops: x.state.ops, redo: [], planDirty: false, savedOps: JSON.stringify(x.state.ops) };
    if (tr === 'main') savedKey.current = x.state.key;
    if (tr !== trackRef.current) return;
    setD(x); setOps(x.state.ops); setRedo([]); setPlanDirty(false); setSel(null); setSelRange(null);
    savedOps.current = JSON.stringify(x.state.ops);
    const lays: string[] = x.layers || [];
    if (specLayerRef.current !== 'off' && !lays.includes(specLayerRef.current)) {
      setSpecLayer((lays.includes('dry') ? 'dry' : 'off') as typeof specLayer);
    }
  };

  const loadTrack = (tr: 'main' | 'second', showErr = true) => {
    api.edit(id, tr === 'second' ? 'second' : undefined).then((x) => {
      applyTrackLoaded(tr, x);
    }).catch((e: any) => {
      if (e?.measuring) {
        if (tr === trackRef.current) setMeasuring(true);
        setTimeout(() => { if (tr === trackRef.current) loadTrack(tr, false); }, 4000);
        return;
      }
      if (showErr && tr === trackRef.current) setErr(e?.message ?? String(e));
    });
  };

  const putCurrent = () => {
    if (!d) return;
    stash.current[trackRef.current] = { d, ops, redo, planDirty, savedOps: savedOps.current };
  };

  const switchTrack = (next: 'main' | 'second') => {
    if (next === trackRef.current || busy) return;
    putCurrent();
    trackRef.current = next;
    setTrack(next);
    setErr(null); setNote(null); setMeasuring(false);
    stopPreview();
    const s = stash.current[next];
    if (s) {
      setD(s.d); setOps(s.ops); setRedo(s.redo); setPlanDirty(s.planDirty); savedOps.current = s.savedOps;
      setSel(null); setSelRange(null);
      const lays: string[] = s.d.layers || [];
      if (specLayerRef.current !== 'off' && !lays.includes(specLayerRef.current)) {
        setSpecLayer((lays.includes('dry') ? 'dry' : 'off') as typeof specLayer);
      }
    } else {
      setD(null); setOps([]); setRedo([]); setPlanDirty(false);
      loadTrack(next);
    }
  };

  const raw = useMemo(() => (d ? decode(d.raw) : null), [d]);
  const plan = useMemo(() => (d?.plan ? decode(d.plan) : null), [d]);
  const f0 = useMemo(() => (raw ? compose(raw, plan, ops) : null), [raw, plan, ops]);
  // 2027-01-01：出音域/能唱音域只按小满女声（主轨）判；男声轨用男声音色，音区本来就低，不再拿 A#3–E5 去卡它
  const voiceRange = useMemo<[number, number] | null>(() => (track === 'main' ? [HER_LOW, HER_HIGH] : null), [track]);
  // 2026-12-23 Batch 50：拖动移调的实时预览——按住上下拖时，音符块与目标曲线一起按 delta 实时移动；
  // 之前只移动了音符块且符号写反（向上拖显示向下），蓝线原地不动，松开鼠标才跳回正确方向/位置。
  const f0Shown = useMemo(() => {
    if (!f0) return null;
    if (!drag || drag.kind !== 'shift' || !drag.delta) return f0;
    const out = new Float32Array(f0);
    const g = Math.pow(2, drag.delta / 12);
    const a = Math.max(0, drag.a), b = Math.min(out.length, drag.b);
    for (let f = a; f < b; f++) if (out[f] > 0) out[f] *= g;
    return out;
  }, [f0, drag]);
  const notes = useMemo(() => (f0 ? notesOf(f0) : []), [f0]);

  const rows = useMemo(() => {
    if (!d) return [];
    return d.lyrics.map((l) => {
      const inside = notes.filter((n) => n.b > l.start * FPS && n.a < l.end * FPS);
      const main = inside.filter((n) => n.b - n.a >= 25);
      const pool = main.length ? main : inside;
      let span = '—';
      let outRange = false;
      if (pool.length) {
        const lo = Math.min(...pool.map((n) => n.midi));
        const hi = Math.max(...pool.map((n) => n.midi));
        span = noteName(lo) === noteName(hi) ? noteName(lo) : noteName(lo) + '–' + noteName(hi);
        const bad = voiceRange ? pool.filter((n) => n.midi + key < voiceRange[0] - 0.5 || n.midi + key > voiceRange[1] + 0.5) : [];
        outRange = bad.reduce((s, n) => s + (n.b - n.a), 0) * 2 >= pool.reduce((s, n) => s + (n.b - n.a), 0);
      }
      return { l, span, outRange };
    });
  }, [d, notes, key, voiceRange]);

  useEffect(() => {
    if (sel === null && rows.length) setSel(0);
  }, [rows, sel]);

  // 拖动/选段时只重绘画布；歌词列表单独 memo，避免整页跟着重渲染卡顿
  const lyricList = useMemo(() => rows.map((r, i) => (
    <div key={i} className={'xm-edit-row' + (i === sel ? ' is-on' : '')} role="button" tabIndex={0} aria-current={i === sel}
      onClick={() => { setSel(i); setSelRange(null); }}
      onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); setSel(i); setSelRange(null); } }}>
      <span className="xm-edit-kind">{i + 1}</span>
      <span className="xm-edit-time">{clock(r.l.start)}</span>
      <span className="xm-edit-line">{r.l.text}</span>
      <span className={'xm-edit-notes' + (r.outRange ? ' is-out' : '')}>{r.span}</span>
      {r.outRange ? <span className="xm-edit-badge">出音域</span> : null}
      {f0 ? <PitchSpark f0={f0} start={r.l.start} end={r.l.end} shift={key} range={voiceRange} /> : null}
    </div>
  )), [rows, sel, f0, key]);

  const otherDirty = Object.entries(stash.current).some(([k, s]) => k !== track && (JSON.stringify(s.ops) !== s.savedOps || s.planDirty));
  const dirty = JSON.stringify(ops) !== savedOps.current || key !== savedKey.current || planDirty || otherDirty;
  // 2026-12-23：有没保存的改动时，关闭/返回/Esc 先确认，别直接丢改动
  const requestClose = () => {
    if (dirty && !window.confirm('还有没保存的改动，关了就会丢。确定关闭吗？')) return;
    onClose();
  };
  const noteIsErr = !!note && /^(没存上|自动修音失败|试听失败)/.test(note);
  useEffect(() => {
    if (busy !== '保存') { setSaveSec(0); return; }
    const timer = setInterval(() => setSaveSec((s) => s + 1), 1000);
    return () => clearInterval(timer);
  }, [busy]);

  const stopPreview = () => {
    try { previewRef.current?.pause(); } catch { /* ignore */ }
    previewRef.current = null;
    if (rafRef.current !== null) { cancelAnimationFrame(rafRef.current); rafRef.current = null; }
    setPlayFrame(null);
  };
  useEffect(() => () => { stopPreview(); if (moveRaf.current !== null) cancelAnimationFrame(moveRaf.current); }, []);

  const spanOf = (l: LyricLine) => ({ a: Math.max(0, Math.floor(l.start * FPS)), b: Math.max(1, Math.ceil(l.end * FPS)) });
  const apply = (op: EditOp) => { setOps((o) => [...o, op]); setRedo([]); setNote(null); };
  const undo = () => {
    if (!ops.length || busy) return;
    const last = ops[ops.length - 1];
    setOps((o) => o.slice(0, -1));
    setRedo((r) => [...r, last]);
    setNote(null);
  };
  const redoOp = () => {
    if (!redo.length || busy) return;
    const last = redo[redo.length - 1];
    setRedo((r) => r.slice(0, -1));
    setOps((o) => [...o, last]);
    setNote(null);
  };

  // 当前作用范围：优先画布选区，否则整句
  const line = sel !== null ? rows[sel] : rows[0];
  const actRange = selRange ?? (line ? spanOf(line.l) : null);

  const previewRange = async (a: number, b: number) => {
    if (!f0 || busy) return;
    const sa = Math.max(0, a / FPS);
    const sb = Math.min(d?.durationSec ?? b / FPS, b / FPS, sa + 60);
    if (!(sb > sa)) return;
    setBusy('试听');
    try {
      stopPreview();
      const trq = track === 'second' ? 'second' : undefined;
      await api.editPhrase(id, sa, sb, encode(f0), key, ops, trq);
      const audio = new Audio(api.editAudioUrl(id, 'phrase', key, trq) + '&t=' + Date.now());
      previewRef.current = audio;
      previewFrom.current = sa;
      audio.onended = () => { stopPreview(); };
      audio.onpause = () => setPlayFrame(null);
      await audio.play().catch((e) => setNote('试听失败：' + (e?.message ?? e)));
      const tick = () => {
        if (previewRef.current !== audio) return;
        setPlayFrame(Math.round((previewFrom.current + audio.currentTime) * FPS));
        rafRef.current = requestAnimationFrame(tick);
      };
      rafRef.current = requestAnimationFrame(tick);
    } catch (e: any) {
      setNote('试听失败：' + (e?.message ?? e));
    } finally { setBusy(null); }
  };
  const shuffle = async () => {
    if (!f0) return;
    const r = selRange ?? (line ? spanOf(line.l) : null);
    if (!r) return;
    await previewRange(r.a, r.b);
  };

  const save = async () => {
    if (!f0) return;
    setBusy('保存');
    beginReSing(id, d?.title ?? id);
    try {
      putCurrent();
      const f0OfData = (x: EditData, o: EditOp[]) => encode(compose(decode(x.raw), x.plan ? decode(x.plan) : null, o));
      let mainS = stash.current['main'];
      let secS = stash.current['second'];
      const hasSecond = (d?.tracks || []).some((t) => t.id === 'second');
      if (hasSecond && !secS) {
        // 男声轨还没载入（首次打开后立刻点保存）：现场取一次
        const sx = await api.edit(id, 'second');
        stash.current['second'] = { d: sx, ops: sx.state.ops, redo: [], planDirty: false, savedOps: JSON.stringify(sx.state.ops) };
        secS = stash.current['second'];
      }
      let mainF0: string; let mainOps: EditOp[]; let secondArg: { f0: string; ops: EditOp[] } | undefined;
      if (track === 'second') {
        if (!mainS) { const mx = await api.edit(id); stash.current['main'] = { d: mx, ops: mx.state.ops, redo: [], planDirty: false, savedOps: JSON.stringify(mx.state.ops) }; mainS = stash.current['main']; }
        mainOps = mainS.ops; mainF0 = f0OfData(mainS.d, mainS.ops);
        secondArg = { f0: encode(f0), ops };
      } else {
        mainOps = ops; mainF0 = encode(f0);
        if (secS) secondArg = { f0: f0OfData(secS.d, secS.ops), ops: secS.ops };
      }
      const r = await api.editSave(id, mainF0, key, mainOps, secondArg);
      for (const k of Object.keys(stash.current)) {
        const s = stash.current[k];
        if (k === track) s.ops = ops;
        s.savedOps = JSON.stringify(s.ops);
        s.planDirty = false;
      }
      savedOps.current = JSON.stringify(ops); savedKey.current = key;
      setPlanDirty(false);
      if (r.started) {
        // 2026-12-22：整首重唱改成后台任务；这里立刻返回，跳到首页看只读工作流（和学歌进度同一套节点图，完成自动消失）
        finishReSing(id, undefined, false); // 清掉编辑页的全局徽标，进度由首页的只读工作流显示
        setNote(secondArg
          ? '已开始整首重唱（两个声部一起重新修音换声 + 伴奏移调/混音，约 2–3 分钟），回到首页能看到只读工作流（完成自动消失）；完成后点「听听」就是新成品。'
          : '已开始整首重唱（换声 + 伴奏移调/混音，约 2–3 分钟），回到首页能看到只读工作流（完成自动消失）；完成后点「听听」就是新成品。');
        window.dispatchEvent(new CustomEvent('xm:open-home'));
        return;
      }
      finishReSing(id, r.sec, true);
      setNote('保存好了，整首已重唱完（用时 ' + r.sec + ' 秒），播放器会自动换成新的');
    } catch (e: any) {
      finishReSing(id, undefined, false);
      setNote('没存上：' + (e?.message ?? e));
    } finally { setBusy(null); }
  };

  const autoTune = async () => {
    if (!d) return;
    setBusy('自动修音');
    try {
      const r = await api.editAuto(id, {
        tuning: { toleranceCents: tolerance, maxCorrectionCents: maxCorr, strength },
        // 2026-12-22 Batch 21（哥哥）：原调好听、+3 偏尖——自动定调「尽量不要移调，除非实在唱不了才移」；别的/用户声音模型不自动移调。
        // 引擎按当前声音档案（settings.voice → voices/<id>/voice.json range，带实测沙哑率表的小满才参与）判断；Rust 的 edit-auto 以当前 plan 为底做 50 cents 保护。
        range: { autoShift: { enabled: true, maxUp: autoUp, maxDown: autoDown } }, // 2026-12-23 Batch 52：默认 maxUp/maxDown=0 → 不移调
      }, track === 'second' ? 'second' : undefined);
      const shift = Number(r.report?.autoKeyShift || 0);
      // 2026-12-22 Batch 15：Rust 的 auto_tune_with_engine 已把引擎移调后的 plan 还原为「未移调基准」再写盘/返回（pitch-report.json 仍记 autoKeyShift），
      // 这里直接用 r.plan；只把整首 key 设成自动定调值（保存/试听时引擎 f0_t = f0 × 2^(key/12) 只移一次、伴奏同步移）。
      const plan = r.plan;
      setD((prev) => (prev ? { ...prev, plan, state: { ...prev.state, autoKey: shift } } : prev));
      if (shift) setKey(shift);
      setPlanDirty(true);
      const s = r.report?.summary;
      const fx = r.report?.fixes || {};
      const fixText = [['octaveDip', '八度掉落'], ['quietLow', '静音低音'], ['extremeGlide', '极端滑落'], ['fastRebound', '快速回弹'], ['glitch', '硬跳刺']]
        .map(([k, name]) => (Array.isArray(fx[k]) && fx[k].length ? `${name}${fx[k].length}` : ''))
        .filter(Boolean).join(' / ');
      const shiftText = shift ? `；自动定调 ${shift > 0 ? '+' : ''}${shift} 半音（实在唱不了才移调，伴奏跟着移）` : '；保持原调（能唱就不自动移调）';
      setNote(s
        ? `自动修音好了：修正 ${s.notesCorrected} 个音，容差内 ${s.notesWithinTolerance} 个，保留 ${s.notesOutOfRange} 个${fixText ? `；修复 ${fixText}` : ''}${shiftText}；点「保存并重唱」生效`
        : `自动修音好了${shiftText}；点「保存并重唱」生效`);
    } catch (e: any) {
      setNote('自动修音失败：' + (e?.message ?? e));
    } finally { setBusy(null); }
  };

  // ---------- 钢琴卷帘几何 ----------
  const W = 760, H = 318;
  const GEO = { left: 50, top: 12, right: 10, bottom: 32 };
  const plotW = W - GEO.left - GEO.right;
  const plotH = H - GEO.top - GEO.bottom;
  const view = useMemo<RollView | null>(() => {
    if (!line) return null;
    const a = Math.max(0, Math.floor((line.l.start - 0.25) * FPS));
    const b = Math.min(f0?.length ?? 0, Math.ceil((line.l.end + 0.25) * FPS));
    if (!(b > a)) return null;
    const ns = notes.filter((n) => n.b > a && n.a < b);
    let lo = ns.length ? Math.min(...ns.map((n) => n.midi)) - 2 : HER_LOW - 2;
    let hi = ns.length ? Math.max(...ns.map((n) => n.midi)) + 2 : HER_HIGH + 2;
    if (hi - lo < 12) { const mid = (hi + lo) / 2; lo = mid - 6; hi = mid + 6; }
    lo = Math.floor(lo); hi = Math.ceil(hi);
    return { a, b, lo, hi };
  }, [line, notes, f0]);

  const xOf = (f: number, v: RollView) => GEO.left + ((f - v.a) / Math.max(1, v.b - v.a)) * plotW;
  const yOf = (m: number, v: RollView) => GEO.top + ((v.hi - m) / Math.max(1, v.hi - v.lo)) * plotH;
  const pps = view ? plotH / Math.max(1, view.hi - view.lo) : 16;
  const frameOfPx = (x: number, v: RollView) => v.a + ((x - GEO.left) / plotW) * (v.b - v.a);
  const midiOfY = (y: number, v: RollView) => v.hi - ((y - GEO.top) / plotH) * (v.hi - v.lo);

  const pathOf = (arr: Float32Array | null, v: RollView) => {
    if (!arr) return '';
    const step = Math.max(1, Math.floor((v.b - v.a) / 380));
    let d = '';
    let pen = false;
    for (let f = Math.max(0, v.a); f < Math.min(arr.length, v.b); f += step) {
      const hz = arr[f];
      if (hz > 0) {
        d += (pen ? 'L' : 'M') + xOf(f, v).toFixed(1) + ' ' + yOf(midiOf(hz), v).toFixed(1) + ' ';
        pen = true;
      } else pen = false;
    }
    return d;
  };

  const localPt = (e: React.PointerEvent, v: RollView) => {
    const r = svgRef.current!.getBoundingClientRect();
    const x = ((e.clientX - r.left) / r.width) * W;
    const y = ((e.clientY - r.top) / r.height) * H;
    return { x, y, frame: clamp(Math.round(frameOfPx(x, v)), v.a, v.b - 1), midi: midiOfY(y, v), inPlot: x >= GEO.left && x <= W - GEO.right && y >= GEO.top && y <= GEO.top + plotH };
  };

  const hitNote = (frame: number, midi: number, v: RollView) => {
    const ns = notes.filter((n) => n.b > v.a && n.a < v.b);
    for (let i = ns.length - 1; i >= 0; i--) {
      const n = ns[i];
      if (frame >= n.a && frame < n.b && Math.abs(midi - n.midi) <= Math.max(1.1, 8 / pps)) return n;
    }
    return null;
  };

  const setDragBoth = (x: RollDrag | null) => { dragRef.current = x; setDrag(x); };
  const commitShift = (a: number, b: number, semis: number) => {
    if (!semis) return;
    // 2026-12-23 Batch 50b：同一选区连续上下拖时合并进上一条同范围 shift（只保留最终偏移量），不再每松一次手就多一条 op；
    // 只是改页面内存里的待保存 ops（不写盘、不重唱，仍要等点「保存并重唱」）。
    setOps((o) => {
      const last = o[o.length - 1];
      if (last && last.kind === 'shift' && last.a === a && last.b === b) {
        const sum = Number(last.semitones || 0) + semis;
        if (!sum) return o.slice(0, -1);
        return [...o.slice(0, -1), { ...last, semitones: sum }];
      }
      return [...o, { a, b, kind: 'shift', semitones: semis }];
    });
    setRedo([]);
    setNote(null);
    setSelRange({ a, b });
  };

  const onPointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!view || !f0 || busy) return;
    const p = localPt(e, view);
    if (!p.inPlot) return;
    e.preventDefault();
    try { e.currentTarget.setPointerCapture(e.pointerId); } catch { /* ignore */ }
    if (tool === 'draw') {
      const dr: RollDrag = { kind: 'draw', a: p.frame, b: p.frame + 1, pts: [{ f: p.frame, m: p.midi }] };
      setDragBoth(dr);
      return;
    }
    if (tool === 'erase') {
      const dr: RollDrag = { kind: 'erase', a0: p.frame, a: p.frame, b: p.frame + 1 };
      setDragBoth(dr);
      return;
    }
    // select / drag
    const n = hitNote(p.frame, p.midi, view);
    if (n) {
      const range = selRange && p.frame >= selRange.a && p.frame < selRange.b ? selRange : { a: n.a, b: n.b };
      setSelRange(range);
      setDragBoth({ kind: 'shift', a: range.a, b: range.b, y0: p.y, delta: 0 });
    } else if (selRange && p.frame >= selRange.a && p.frame < selRange.b) {
      setDragBoth({ kind: 'shift', a: selRange.a, b: selRange.b, y0: p.y, delta: 0 });
    } else {
      setSelRange({ a: p.frame, b: p.frame + 1 });
      setDragBoth({ kind: 'select', a0: p.frame, a: p.frame, b: p.frame + 1 });
    }
  };

  const applyDragAt = (x: number, y: number) => {
    const dr = dragRef.current;
    if (!dr || !view || !f0) return;
    const frame = clamp(Math.round(frameOfPx(x, view)), view.a, view.b - 1);
    const midi = midiOfY(y, view);
    if (dr.kind === 'shift') {
      const delta = clamp(Math.round((dr.y0 - y) / Math.max(1, pps)), -24, 24);
      if (delta !== dr.delta) setDragBoth({ ...dr, delta });
    } else if (dr.kind === 'draw') {
      const last = dr.pts[dr.pts.length - 1];
      if (frame !== last.f || Math.abs(midi - last.m) > 0.05) {
        const pts = [...dr.pts, { f: frame, m: midi }];
        setDragBoth({ ...dr, pts, a: Math.min(dr.a, frame), b: Math.max(dr.b, frame + 1) });
      }
    } else {
      const a = Math.min(dr.a0, frame), b = Math.max(dr.a0, frame) + 1;
      if (a !== dr.a || b !== dr.b) setDragBoth({ ...dr, a, b });
    }
  };

  const onPointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!dragRef.current || !view) return;
    const p = localPt(e, view);
    pendingPt.current = { x: p.x, y: p.y };
    if (moveRaf.current === null) {
      moveRaf.current = requestAnimationFrame(() => {
        moveRaf.current = null;
        const pt = pendingPt.current;
        if (pt) applyDragAt(pt.x, pt.y);
      });
    }
  };

  const finishDrag = (e?: React.PointerEvent<SVGSVGElement>) => {
    if (moveRaf.current !== null) { cancelAnimationFrame(moveRaf.current); moveRaf.current = null; }
    if (pendingPt.current) { const pt = pendingPt.current; pendingPt.current = null; applyDragAt(pt.x, pt.y); }
    const dr = dragRef.current;
    if (!dr) return;
    try { e?.currentTarget.releasePointerCapture(e.pointerId); } catch { /* ignore */ }
    setDragBoth(null);
    if (!f0) return;
    if (dr.kind === 'shift') {
      if (dr.delta) commitShift(dr.a, dr.b, dr.delta);
    } else if (dr.kind === 'select') {
      setSelRange(dr.b - dr.a >= 2 ? { a: dr.a, b: dr.b } : null);
    } else if (dr.kind === 'erase') {
      const a = dr.a, b = Math.max(dr.a + 1, dr.b);
      apply({ a, b, kind: 'source', source: 'plan' });
      setSelRange({ a, b });
    } else if (dr.kind === 'draw') {
      const a = dr.a, b = dr.b;
      const pts = [...dr.pts].sort((x, y) => x.f - y.f);
      const hz: number[] = [];
      for (let f = a; f < b; f++) {
        if (!(f0[f] > 0)) { hz.push(0); continue; }
        let k = 0;
        while (k + 1 < pts.length && pts[k + 1].f <= f) k++;
        const p0 = pts[k], p1 = pts[Math.min(pts.length - 1, k + 1)];
        const t = p1.f === p0.f ? 0 : clamp((f - p0.f) / Math.max(1, p1.f - p0.f), 0, 1);
        hz.push(Math.round(hzOf(p0.m + (p1.m - p0.m) * t) * 10) / 10);
      }
      apply({ a, b, kind: 'draw', hz });
      setSelRange({ a, b });
    }
  };

  const onDoubleClick = (e: React.MouseEvent<SVGSVGElement>) => {
    if (!view || !f0 || busy) return;
    const r = svgRef.current!.getBoundingClientRect();
    const x = ((e.clientX - r.left) / r.width) * W;
    const y = ((e.clientY - r.top) / r.height) * H;
    if (x < GEO.left || x > W - GEO.right || y < GEO.top || y > GEO.top + plotH) return;
    const n = hitNote(Math.round(frameOfPx(x, view)), midiOfY(y, view), view);
    if (!n) return;
    apply({ a: n.a, b: n.b, kind: 'snap' });
    setSelRange({ a: n.a, b: n.b });
    setNote('已对准半音：' + noteName(n.midi) + ' → ' + noteName(Math.round(n.midi)));
  };

  const onKeyDown = (e: React.KeyboardEvent<SVGSVGElement>) => {
    if (!actRange || busy) return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key;
    if (mod && k.toLowerCase() === 'z') {
      e.preventDefault();
      if (e.shiftKey) redoOp(); else undo();
      return;
    }
    if (mod && k.toLowerCase() === 'y') { e.preventDefault(); redoOp(); return; }
    if (k === 'ArrowUp' || k === 'ArrowDown') {
      e.preventDefault();
      const dir = k === 'ArrowUp' ? 1 : -1;
      const semis = dir * (e.shiftKey ? 12 : 1);
      commitShift(actRange.a, actRange.b, semis);
      setNote(`已把选中范围${semis > 0 ? '升' : '降'} ${Math.abs(semis)} 个半音`);
      return;
    }
    if (k === 'Delete' || k === 'Backspace') {
      e.preventDefault();
      apply({ a: actRange.a, b: actRange.b, kind: 'source', source: 'plan' });
      setNote('已把选中范围恢复到自动修音结果');
      return;
    }
    if (k === ' ') { e.preventDefault(); e.stopPropagation(); void shuffle(); }
  };

  const selInView = selRange && view ? {
    x1: xOf(Math.max(selRange.a, view.a), view),
    x2: xOf(Math.min(selRange.b, view.b), view),
  } : null;
  const selTime = actRange ? `${clock(actRange.a / FPS)} – ${clock(actRange.b / FPS)}` : '';

  return (
    <div className={'xm-overlay' + (embedded ? ' is-embedded' : '')}>
      <div className="xm-scrim" onClick={requestClose} />
      <div className="xm-drawer xm-edit">
        {embedded ? <button className="xm-btn xm-btn-sm" style={{ marginBottom: 8 }} onClick={requestClose} aria-label="返回上一页">← 返回</button> : null}
        <div className="xm-drawer-head">
          <div>
            <div className="xm-drawer-title">修音{d ? ' · ' + d.title : ''}</div>
            <div className="xm-drawer-sub" style={{ margin: '2px 0 0' }}>{d ? `${d.artist || '本地'} · ${clock(d.durationSec)} · 拖动音符或选区上下移调${d.tracks && d.tracks.length > 1 ? ' · 对唱（' + (d.tracks.find((t) => t.id === track)?.label || '') + '）' : ''}` : '……'}</div>
            {d?.tracks && d.tracks.length > 1 ? (
              <div role="group" aria-label="选择声部轨" style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center', marginTop: 6 }}>
                {d.tracks.map((t) => (
                  <button key={t.id} type="button" className={'xm-btn xm-btn-sm' + (track === t.id ? ' xm-btn-primary' : '')}
                    aria-pressed={track === t.id} disabled={!!busy} onClick={() => switchTrack(t.id as 'main' | 'second')}>
                    {t.label}
                  </button>
                ))}
                <span className="xm-sub" style={{ margin: 0 }}>对唱：两轨分开修，保存时两轨一起重新修音换声{track === 'second' ? '（男声轨不按女声音域判「出音域」）' : ''}</span>
              </div>
            ) : null}
          </div>
          <button className="xm-x" data-xm-close onClick={requestClose} title="关闭" aria-label="关闭修音">✕</button>
        </div>

        {err ? (
          <div className="xm-warn is-bad">
            {err}
            {err.includes('重学') ? <div className="xm-sub" style={{ marginTop: 6 }}>这首是以前学的，没留下修音要用的分轨；回歌库用「学一首」重学一遍就能修。</div> : null}
            {err.includes('重学') ? null : <button className="xm-btn xm-btn-sm" style={{ marginTop: 8 }} onClick={() => setTick((t) => t + 1)}>重试</button>}
          </div>
        ) : null}

        {d ? (
          <>
            <div className="xm-edit-bar">
              <span className="xm-sub" style={{ margin: 0 }}>整首</span>
              <button className="xm-btn xm-btn-sm" aria-label="整首降一个半音" onClick={() => setKey((k) => Math.max(-24, k - 1))}>−</button>
              <b className="xm-edit-key" aria-label={`整首升降调 ${key} 半音`}>{key > 0 ? '+' : ''}{key}</b>
              <button className="xm-btn xm-btn-sm" aria-label="整首升一个半音" onClick={() => setKey((k) => Math.min(24, k + 1))}>＋</button>
              {key !== d.state.autoKey ? (
                <button className="xm-btn xm-btn-sm" onClick={() => setKey(d.state.autoKey)}>原调（{d.state.autoKey > 0 ? '+' : ''}{d.state.autoKey}）</button>
              ) : <span className="xm-sub" style={{ margin: 0 }}>原调</span>}
              <button className="xm-btn xm-btn-sm" disabled={!!busy} onClick={() => void autoTune()}>
                <Ico d={ICONS.wand} />{busy === '自动修音' ? '修音中…' : '一键自动修音'}
              </button>
              <button className="xm-btn xm-btn-sm" aria-expanded={tuneOpen} onClick={() => setTuneOpen((v) => !v)}>参数{tuneOpen ? '▴' : '▾'}</button>
              <span className="xm-edit-spacer" />
              <button className="xm-btn xm-btn-sm" disabled={!ops.length || !!busy} onClick={undo} aria-label="撤销" title="撤销 Ctrl+Z"><Ico d={ICONS.undo} />撤销</button>
              <button className="xm-btn xm-btn-sm" disabled={!redo.length || !!busy} onClick={redoOp} aria-label="重做" title="重做 Ctrl+Shift+Z"><Ico d={ICONS.redo} />重做</button>
              <button className="xm-btn xm-btn-sm" disabled={!!busy || !actRange} onClick={() => void shuffle()}>
                <Ico d={ICONS.play} />{busy === '试听' ? '渲染中…' : '试听'}
              </button>
              <button className={'xm-btn xm-btn-sm' + (dirty ? ' xm-btn-primary' : '')} disabled={!dirty || !!busy} onClick={() => void save()}>
                <Ico d={ICONS.save} />{busy === '保存' ? '在存…' : '保存并重唱'}
              </button>
            </div>
            {tuneOpen ? (
              <div className="xm-warn is-tip" style={{ display: 'flex', gap: 12, flexWrap: 'wrap', alignItems: 'center' }}>
                <label style={{ display: 'flex', gap: 6, alignItems: 'center' }} title="默认轻修、不移调；调大强度/上限会修得更多">容差(cents)
                  <input className="xm-input xm-num" type="number" min={0} max={50} step={1} value={tolerance}
                    aria-label="修音容差 cents" onChange={(e) => setToleranceValue(Math.max(0, Math.min(50, Number(e.target.value) || 0)))} />
                </label>
                <label style={{ display: 'flex', gap: 6, alignItems: 'center' }}>最大修正(cents)
                  <input className="xm-input xm-num" type="number" min={10} max={200} step={5} value={maxCorr}
                    aria-label="最大修正 cents" onChange={(e) => setMaxCorr(Math.max(10, Math.min(200, Number(e.target.value) || 10)))} />
                </label>
                <label style={{ display: 'flex', gap: 6, alignItems: 'center' }}>强度
                  <input className="xm-input xm-num" type="number" min={0} max={1} step={0.05} value={strength}
                    aria-label="修音强度 0 到 1" onChange={(e) => setStrength(Math.max(0, Math.min(1, Number(e.target.value) || 0)))} />
                </label>
                <label style={{ display: 'flex', gap: 6, alignItems: 'center' }}>自动移调最多升
                  <input className="xm-input xm-num" type="number" min={0} max={6} step={1} value={autoUp}
                    aria-label="自动移调最多升几个半音" onChange={(e) => setAutoUp(Math.max(0, Math.min(6, Math.round(Number(e.target.value) || 0))))} />
                </label>
                <label style={{ display: 'flex', gap: 6, alignItems: 'center' }}>最多降
                  <input className="xm-input xm-num" type="number" min={0} max={6} step={1} value={autoDown}
                    aria-label="自动移调最多降几个半音" onChange={(e) => setAutoDown(Math.max(0, Math.min(6, Math.round(Number(e.target.value) || 0))))} />
                </label>
                <button className="xm-btn xm-btn-sm" onClick={() => { setToleranceValue(10); setMaxCorr(30); setStrength(0.2); setAutoUp(0); setAutoDown(0); }}>重置默认</button>
              </div>
            ) : null}
            {busy === '试听' ? (
              <div className="xm-warn is-tip" role="status" aria-live="polite">正在渲染试听…（第一次要等换声模型加载，约 20–30 秒；之后通常 1 秒内）</div>
            ) : null}
            {busy === '保存' ? (
              <div className="xm-warn is-tip" role="status" aria-live="polite">
                <div style={{ display: 'flex', justifyContent: 'space-between', gap: 8 }}>
                  <span>正在重唱整首… 已用 {saveSec} 秒</span>
                  <span>通常 2–3 分钟</span>
                </div>
                <div className="xm-progress" style={{ marginTop: 6 }} aria-hidden="true">
                  <div className="xm-progress-in" style={{ width: Math.min(92, Math.max(4, saveSec * 100 / 180)) + '%' }} />
                </div>
              </div>
            ) : null}
            {note ? <div className={'xm-warn ' + (noteIsErr ? 'is-bad' : 'is-soft')} role={noteIsErr ? 'alert' : 'status'}>{note}</div> : null}

            {/* 钢琴卷帘 */}
            {view && f0 && raw ? (
              <section className="xm-roll-card" aria-label="音高编辑画布">
                <div className="xm-roll-head">
                  <div className="xm-roll-tools" role="group" aria-label="修音工具">
                    <button type="button" className="xm-tool" aria-pressed={tool === 'select'} onClick={() => setTool('select')} title="选择 / 拖动（上下拖动移调）">
                      <Ico d={ICONS.select} />选择
                    </button>
                    <button type="button" className="xm-tool" aria-pressed={tool === 'draw'} onClick={() => setTool('draw')} title="按住画线，按原音高位置画">
                      <Ico d={ICONS.pencil} />画线
                    </button>
                    <button type="button" className="xm-tool" aria-pressed={tool === 'erase'} onClick={() => setTool('erase')} title="拖过一段，恢复成自动修音结果">
                      <Ico d={ICONS.eraser} />擦除
                    </button>
                  </div>
                  <div className="xm-roll-head-r">
                    <label className="xm-roll-spec" title="背景显示声音频谱图">
                      <span>频谱</span>
                      <select aria-label="背景频谱图层" value={specLayer} onChange={(e) => setSpecLayer(e.target.value as typeof specLayer)}>
                        {(['vocals', 'inst', 'dry', 'orig'] as const).filter((l) => (d.layers || []).includes(l)).map((l) => (
                          <option key={l} value={l}>{l === 'vocals' ? '人声' : l === 'inst' ? '伴奏' : l === 'dry' ? '干声' : '原唱'}</option>
                        ))}
                        <option value="off">关闭</option>
                      </select>
                    </label>
                    <div className="xm-roll-legend" aria-hidden="true">
                      <span><i className="lg lg-good" />在音准</span>
                      <span><i className="lg lg-warn" />偏差</span>
                      <span><i className="lg lg-bad" />跑调/出音域</span>
                      <span><i className="lg lg-raw" />原唱实测</span>
                    </div>
                  </div>
                </div>

                <div className="xm-roll-wrap">
                  <svg ref={svgRef} className={'xm-roll tool-' + tool} viewBox={`0 0 ${W} ${H}`} role="img" tabIndex={0}
                    aria-label={`音高画布：${line?.l.text ?? ''}，${selTime}。按上下方向键移调，Shift 加方向键移八度，Delete 恢复自动，空格试听。`}
                    onPointerDown={onPointerDown} onPointerMove={onPointerMove} onPointerUp={finishDrag} onPointerCancel={finishDrag}
                    onDoubleClick={onDoubleClick} onKeyDown={onKeyDown}>
                    <defs>
                      <clipPath id={'rollclip-' + id}><rect x={GEO.left} y={GEO.top} width={plotW} height={plotH} rx={12} /></clipPath>
                    </defs>
                    <rect x={0} y={0} width={W} height={H} className="xm-roll-bg" rx={14} />
                    {/* 声音频谱图背景（worker 生成的 CQT，MIDI 36–96 映射到音高坐标） */}
                    {specLayer !== 'off' && view && f0 ? (
                      <g clipPath={'url(#rollclip-' + id + ')'}>
                        <image
                          href={api.editSpecUrl(id, specLayer, track === 'second' ? 'second' : undefined)}
                          x={xOf(0, view)}
                          y={yOf(36 + 179 / 3, view)}
                          width={(f0.length / Math.max(1, view.b - view.a)) * plotW}
                          height={(36 + 179 / 3 - 36) * pps}
                          preserveAspectRatio="none"
                          className="xm-roll-specimg"
                        />
                        <rect x={0} y={0} width={W} height={H} className="xm-roll-tint" />
                      </g>
                    ) : null}
                    {/* 左侧音高键盘 + 横向半音网格 */}
                    <g>
                      {Array.from({ length: view.hi - view.lo + 1 }, (_, j) => {
                        const m = view.lo + j;
                        const pc = ((m % 12) + 12) % 12;
                        const black = [1, 3, 6, 8, 10].includes(pc);
                        const yTop = yOf(m + 0.5, view);
                        const h = Math.max(1, yOf(m - 0.5, view) - yTop);
                        return (
                          <g key={m}>
                            {!black ? <rect x={1} y={yTop} width={GEO.left - 6} height={Math.max(1, h)} className="xm-roll-key is-white" /> : null}
                            {black ? <rect x={GEO.left - 25} y={yTop} width={20} height={Math.max(1, h)} className="xm-roll-key is-black" /> : null}
                            {!black && h >= 8 ? <text x={GEO.left - 9} y={yTop + h / 2 + 2.5} textAnchor="end" className={'xm-roll-keylabel' + (pc === 0 ? ' is-c' : '')}>{noteName(m)}</text> : null}
                            <line x1={GEO.left} y1={yTop + h / 2} x2={W - GEO.right} y2={yTop + h / 2} className={'xm-roll-grid' + (pc === 0 ? ' is-c' : '')} />
                          </g>
                        );
                      })}
                    </g>
                    <g clipPath={'url(#rollclip-' + id + ')'}>
                      {/* 竖向时间网格：让画布更像专业时间轴，而不是一片纯色 */}
                      {(() => {
                        const step = view.b - view.a > 900 ? 200 : 100;
                        const lines = [];
                        for (let f = Math.ceil(view.a / step) * step; f < view.b; f += step) {
                          const major = f % 500 === 0;
                          lines.push(<line key={'vg' + f} x1={xOf(f, view)} x2={xOf(f, view)} y1={0} y2={H} className={'xm-roll-vgrid' + (major ? ' is-major' : '')} />);
                        }
                        return lines;
                      })()}
                      {/* 她唱得舒服的音域（只主轨/女声轨；男声轨不按这个判） */}
                      {voiceRange && view.hi > voiceRange[0] + 0.5 && view.lo < voiceRange[1] - 0.5 ? (
                        <rect x={GEO.left} y={yOf(Math.min(view.hi, voiceRange[1] + 0.5), view)} width={plotW}
                          height={Math.max(0, yOf(Math.max(view.lo, voiceRange[0] - 0.5), view) - yOf(Math.min(view.hi, voiceRange[1] + 0.5), view))}
                          className="xm-roll-band" />
                      ) : null}
                      {/* 原唱实测曲线 */}
                      <path d={pathOf(raw, view)} className="xm-roll-raw" />
                      {/* 当前目标曲线 */}
                      <path d={pathOf(f0Shown, view)} className="xm-roll-curve" />
                      {/* 音符块 */}
                      {notes.filter((n) => n.b > view.a && n.a < view.b).map((n, i) => {
                        const moved = drag?.kind === 'shift' && n.a >= drag.a && n.b <= drag.b ? drag.delta : 0;
                        const x1 = xOf(Math.max(view.a, n.a), view);
                        const x2 = xOf(Math.min(view.b, n.b), view);
                        const w = Math.max(3, x2 - x1);
                        const midi = n.midi + moved;
                        const y = yOf(midi, view);
                        const bh = clamp(pps * 0.66, 7, 22);
                        const cents = Math.abs(n.midi - Math.round(n.midi)) * 100;
                        const out = !!voiceRange && (n.midi + key < voiceRange[0] - 0.5 || n.midi + key > voiceRange[1] + 0.5);
                        const cls = 'xm-roll-note ' + (out ? 'is-out ' : cents <= 15 ? 'is-good ' : cents <= 35 ? 'is-warn ' : 'is-bad ')
                          + (selRange && n.a < selRange.b && n.b > selRange.a ? 'is-sel' : '');
                        return (
                          <g key={i}>
                            <rect x={x1} y={y - bh / 2} width={w} height={bh} rx={Math.min(3.5, bh / 2)} className={cls} />
                            {w > 34 ? <text x={x1 + 6} y={y + 3.5} className="xm-roll-notetext">{noteName(midi)}</text> : null}
                            <title>{`${noteName(n.midi)} · ${clock(n.a / FPS)} · 偏差 ${Math.round((n.midi - Math.round(n.midi)) * 100)} 音分`}</title>
                          </g>
                        );
                      })}
                      {/* 拖动画线预览 */}
                      {drag?.kind === 'draw' && drag.pts.length ? (
                        <path d={drag.pts.map((p, i) => (i ? 'L' : 'M') + xOf(p.f, view).toFixed(1) + ' ' + yOf(p.m, view).toFixed(1)).join(' ')} className="xm-roll-drawline" />
                      ) : null}
                      {/* 选区 */}
                      {selInView ? (
                        <rect x={selInView.x1} y={GEO.top} width={Math.max(2, selInView.x2 - selInView.x1)} height={plotH}
                          className={'xm-roll-sel' + (drag?.kind === 'shift' ? ' is-dragging' : '')} rx={4} />
                      ) : null}
                      {/* 播放头 */}
                      {playFrame !== null && playFrame >= view.a && playFrame <= view.b ? (
                        <line x1={xOf(playFrame, view)} y1={GEO.top} x2={xOf(playFrame, view)} y2={GEO.top + plotH} className="xm-roll-playhead" />
                      ) : null}
                    </g>
                    {/* 时间刻度 + 歌词文字 */}
                    {[0, 0.25, 0.5, 0.75, 1].map((t) => {
                      const f = view.a + (view.b - view.a) * t;
                      const x = xOf(f, view);
                      return (
                        <g key={t}>
                          <line x1={x} y1={GEO.top + plotH} x2={x} y2={GEO.top + plotH + 4} className="xm-roll-tick" />
                          <text x={x} y={H - 8} textAnchor={t === 0 ? 'start' : t === 1 ? 'end' : 'middle'} className="xm-roll-time">{clock(f / FPS)}</text>
                        </g>
                      );
                    })}
                    {drag?.kind === 'shift' && drag.delta ? (
                      <g>
                        <rect x={W / 2 - 46} y={GEO.top + 6} width={92} height={24} rx={12} className="xm-roll-bubble" />
                        <text x={W / 2} y={GEO.top + 22} textAnchor="middle" className="xm-roll-bubbletext">
                          {(drag.delta > 0 ? '+' : '') + drag.delta} 半音
                        </text>
                      </g>
                    ) : null}
                  </svg>
                  <div className="xm-roll-caption">
                    <span className="xm-roll-line">{line?.l.text}</span>
                    <span className="xm-roll-hint">{tool === 'select' ? '拖音符/选区上下移调 · 空白处拖出选区 · 双击音符对准' : tool === 'draw' ? '按住画出新的音高线' : '拖过一段恢复自动修音'}</span>
                  </div>
                </div>

                <div className="xm-roll-selbar" role="group" aria-label="选区操作">
                  <span className="xm-roll-seltime">{selRange ? `选区 ${selTime}` : `整句 ${selTime}`}</span>
                  <button className="xm-btn xm-btn-sm" disabled={!actRange || !!busy} onClick={() => actRange && commitShift(actRange.a, actRange.b, -1)}>−半音</button>
                  <button className="xm-btn xm-btn-sm" disabled={!actRange || !!busy} onClick={() => actRange && commitShift(actRange.a, actRange.b, 1)}>＋半音</button>
                  <button className="xm-btn xm-btn-sm" disabled={!actRange || !!busy} onClick={() => actRange && commitShift(actRange.a, actRange.b, -12)}>−八度</button>
                  <button className="xm-btn xm-btn-sm" disabled={!actRange || !!busy} onClick={() => actRange && commitShift(actRange.a, actRange.b, 12)}>＋八度</button>
                  <button className="xm-btn xm-btn-sm" disabled={!actRange || !!busy} onClick={() => { if (actRange) { apply({ ...actRange, kind: 'snap' }); } }}>对准半音</button>
                  <button className="xm-btn xm-btn-sm" disabled={!actRange || !!busy} onClick={() => { if (actRange) { apply({ ...actRange, kind: 'tune', center: 1, flatten: 0.3 }); } }}>拉直</button>
                  <button className="xm-btn xm-btn-sm" disabled={!actRange || !!busy} onClick={() => { if (actRange) { apply({ ...actRange, kind: 'source', source: 'plan' }); setSelRange(null); } }}>恢复自动</button>
                  {selRange ? <button className="xm-btn xm-btn-sm" onClick={() => setSelRange(null)}>清除选区</button> : null}
                </div>
              </section>
            ) : null}

            <div className="xm-edit-list" role="list" aria-label="歌词句列表（备选逐句选择）">
              {rows.length === 0 ? <div className="xm-empty">这首没有歌词，修音先按句改音高，等有词了再说。</div> : null}
              {lyricList}
            </div>
            <div className="xm-sub" style={{ marginTop: 8 }}>改完点「保存并重唱」，整首会重新唱一遍（通常 2–3 分钟{d?.tracks && d.tracks.length > 1 ? '；对唱两个声部都会重新修音换声' : ''}）；不保存离开不会动原曲。</div>
          </>
        ) : (!err ? <div className="xm-empty">{measuring ? '这首以前没留音高，正在现场测一次，要一两分钟…' : '正在读音高…（第一次打开要等修音进程启动，几十秒）'}</div> : null)}
      </div>
    </div>
  );
}
