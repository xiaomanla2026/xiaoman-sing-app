/**
 * 修音页（ui2）：按歌词句列音高，句上做升降 / 对准 / 拉直 / 恢复，整首升降调，保存后重唱。
 * 数据走 /edit 接口（raw + plan + ops 合成 f0），不依赖旧 ui/ 的编辑器组件。
 */
import React, { useEffect, useMemo, useRef, useState } from 'react';
import { api, type EditData, type EditOp } from '../core/api';
import type { LyricLine } from '../library';
import { compose, midiOf, noteName, notesOf, FPS, HER_LOW, HER_HIGH } from '../pitch';

/** 一句的迷你音高图：中间那条带子是她能唱的音域，线跑出带子就是出音域 */
function PitchSpark({ f0, start, end, shift }: { f0: Float32Array; start: number; end: number; shift: number }) {
  const W = 200, H = 34, LO = 46, HI = 84;
  const a = Math.max(0, Math.floor(start * FPS));
  const b = Math.min(f0.length, Math.ceil(end * FPS));
  const y = (m: number) => H - ((m - LO) / (HI - LO)) * H;
  const ok: string[] = [];
  const bad: string[] = [];
  const step = Math.max(1, Math.floor((b - a) / 60));
  // 只标「真唱不住」的地方：擦边 2 个半音内不算（低音滑过去很正常），跑出去还要连续 0.15 秒以上才红
  // 曲线是原调，她实际唱的是 m + shift，所以判定和带子都要跟着平移
  const GRACE = 2, MIN_RUN = Math.max(2, Math.ceil(15 / step));
  const pts: { x: number; y: number; out: boolean }[] = [];
  for (let f = a; f < b; f += step) {
    const hz = f0[f];
    if (hz <= 0) { pts.push({ x: NaN, y: NaN, out: false }); continue; }
    const m = midiOf(hz);
    pts.push({ x: ((f - a) / Math.max(1, b - a)) * W, y: y(m), out: m + shift < HER_LOW - 0.5 - GRACE || m + shift > HER_HIGH + 0.5 + GRACE });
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
  const top = y(HER_HIGH - shift), bot = y(HER_LOW - shift);
  return (
    <svg className="xm-spark" viewBox={'0 0 ' + W + ' ' + H} preserveAspectRatio="none">
      <rect x={0} y={top} width={W} height={Math.max(0, bot - top)} className="xm-spark-band" />
      <line x1={0} y1={top} x2={W} y2={top} className="xm-spark-cap" />
      <line x1={0} y1={bot} x2={W} y2={bot} className="xm-spark-cap" />
      {ok.map((d, i) => <path key={'o' + i} d={d} className="xm-spark-line" />)}
      {bad.map((d, i) => <path key={'b' + i} d={d} className="xm-spark-bad" />)}
    </svg>
  );
}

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

export function EditSheet({ id, onClose, embedded }: { id: string; onClose: () => void; embedded?: boolean }) {
  const [d, setD] = useState<EditData | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [ops, setOps] = useState<EditOp[]>([]);
  const [key, setKey] = useState(0);
  const [sel, setSel] = useState<number | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  const [measuring, setMeasuring] = useState(false);
  const savedOps = useRef('[]');
  const savedKey = useRef(0);

  useEffect(() => {
    let alive = true;
    setErr(null);
    // 后端要先摸清分轨、还可能等修音进程起来，给个上限，别让用户对着「正在读音高」干等
    const timer = setTimeout(() => { if (alive) setErr('修音进程太久没回话。第一次打开要等它启动，几十秒；还不行就点重试。'); }, 45_000);
    api.edit(id).then((x) => {
      if (!alive) return;
      setMeasuring(false); setD(x); setOps(x.state.ops); setKey(x.state.key);
      savedOps.current = JSON.stringify(x.state.ops); savedKey.current = x.state.key;
    }).catch((e: any) => {
      if (!alive) return;
      // 这首以前没留音高，后端在后台补测：隔几秒自己再问一次，别当成错误
      if (e?.measuring) { setMeasuring(true); clearTimeout(timer); setTimeout(() => { if (alive) setTick((t) => t + 1); }, 4000); return; }
      setErr(e?.message ?? String(e));
    }).finally(() => clearTimeout(timer));
    return () => { alive = false; clearTimeout(timer); };
  }, [id, tick]);

  const raw = useMemo(() => (d ? decode(d.raw) : null), [d]);
  const plan = useMemo(() => (d?.plan ? decode(d.plan) : null), [d]);
  const f0 = useMemo(() => (raw ? compose(raw, plan, ops) : null), [raw, plan, ops]);
  const notes = useMemo(() => (f0 ? notesOf(f0) : []), [f0]);

  const rows = useMemo(() => {
    if (!d) return [];
    return d.lyrics.map((l) => {
      const inside = notes.filter((n) => n.b > l.start * FPS && n.a < l.end * FPS);
      const main = inside.filter((n) => n.b - n.a >= 25); // 只认 ≥250ms 的音，滑音切出来的碎段不参与
      const pool = main.length ? main : inside;
      let span = '—';
      let outRange = false;
      if (pool.length) {
        const lo = Math.min(...pool.map((n) => n.midi));
        const hi = Math.max(...pool.map((n) => n.midi));
        span = noteName(lo) === noteName(hi) ? noteName(lo) : noteName(lo) + '–' + noteName(hi);
        // 按「时长」算：超过一半的时间真在她的音域外才标，扫过去的低音不算
        // 判定要算上整首移调：她实际唱的是 midi + key（音名仍按原调显示）
        const bad = pool.filter((n) => n.midi + key < HER_LOW - 0.5 || n.midi + key > HER_HIGH + 0.5);
        outRange = bad.reduce((s, n) => s + (n.b - n.a), 0) * 2 >= pool.reduce((s, n) => s + (n.b - n.a), 0);
      }
      return { l, span, outRange };
    });
  }, [d, notes, key]);

  const dirty = JSON.stringify(ops) !== savedOps.current || key !== savedKey.current;

  const spanOf = (l: LyricLine) => ({ a: Math.max(0, Math.floor(l.start * FPS)), b: Math.max(1, Math.ceil(l.end * FPS)) });
  const apply = (op: EditOp) => { setOps((o) => [...o, op]); setNote(null); };

  const shuffle = async () => {
    if (!f0) return;
    setBusy('试听');
    try {
      const l = rows[sel ?? 0]?.l;
      if (!l) return;
      await api.editPhrase(id, l.start, l.end, encode(f0), key);
      const a = new Audio(api.editAudioUrl(id, 'phrase', key) + '&t=' + Date.now());
      void a.play();
    } catch (e: any) {
      setNote('试听失败：' + (e?.message ?? e));
    } finally { setBusy(null); }
  };

  const save = async () => {
    if (!f0) return;
    setBusy('保存');
    try {
      const r = await api.editSave(id, encode(f0), key, ops);
      savedOps.current = JSON.stringify(ops); savedKey.current = key;
      setNote('保存好了，桥在后台重唱整首（约 ' + r.sec + ' 秒），播放器会自动换成新的');
    } catch (e: any) {
      setNote('没存上：' + (e?.message ?? e));
    } finally { setBusy(null); }
  };

  return (
    <div className={'xm-overlay' + (embedded ? ' is-embedded' : '')}>
      <div className="xm-scrim" onClick={onClose} />
      <div className="xm-drawer xm-edit">
        <div className="xm-drawer-head">
          <div className="xm-drawer-title">修音{d ? ' · ' + d.title : ''}</div>
          <div className="xm-drawer-sub" style={{ margin: 0 }}>{d ? (d.artist || '本地') + ' · ' + clock(d.durationSec) : '……'}</div>
          <button className="xm-x" onClick={onClose}>✕</button>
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
              <span className="xm-sub" style={{ margin: 0 }}>整首升降调</span>
              <button className="xm-btn xm-btn-sm" onClick={() => setKey((k) => Math.max(-24, k - 1))}>−</button>
              <b className="xm-edit-key">{key > 0 ? '+' : ''}{key}</b>
              <button className="xm-btn xm-btn-sm" onClick={() => setKey((k) => Math.min(24, k + 1))}>＋</button>
              {d ? (key === d.state.autoKey
                ? <span className="xm-sub" style={{ margin: 0 }}>学的时候自动选的</span>
                : <button className="xm-btn xm-btn-sm" onClick={() => setKey(d.state.autoKey)}>回到自动（{d.state.autoKey > 0 ? '+' : ''}{d.state.autoKey}）</button>) : null}
              <button className="xm-btn xm-btn-sm" disabled={!ops.length} onClick={() => { setOps((o) => o.slice(0, -1)); setNote(null); }}>撤销</button>
              <button className="xm-btn xm-btn-sm" disabled={!rows.length} onClick={() => void shuffle()}>{busy === '试听' ? '渲染中…' : '试听这句'}</button>
              <button className={'xm-btn xm-btn-sm' + (dirty ? ' xm-btn-primary' : '')} disabled={!dirty || busy === '保存'} onClick={() => void save()}>{busy === '保存' ? '在存…' : '保存并重唱'}</button>
            </div>
            {note ? <div className="xm-warn is-soft">{note}</div> : null}

            <div className="xm-edit-list">
              {rows.length === 0 ? <div className="xm-empty">这首没有歌词，修音先按句改音高，等有词了再说。</div> : null}
              {rows.map((r, i) => (
                <div key={i} className={'xm-edit-row' + (i === sel ? ' is-on' : '')} onClick={() => setSel(i === sel ? null : i)}>
                  <span className="xm-edit-time">{clock(r.l.start)}</span>
                  <span className="xm-edit-line">{r.l.text}</span>
                  <span className={'xm-edit-notes' + (r.outRange ? ' is-out' : '')}>
                    {r.span}
                  </span>
                  {r.outRange ? <span className="xm-edit-badge">出音域</span> : null}
                  {f0 ? <PitchSpark f0={f0} start={r.l.start} end={r.l.end} shift={key} /> : null}
                  {i === sel ? (
                    <span className="xm-edit-ops" onClick={(e) => e.stopPropagation()}>
                      <button className="xm-btn xm-btn-sm" onClick={() => apply({ ...spanOf(r.l), kind: 'shift', semitones: -1 })}>−半音</button>
                      <button className="xm-btn xm-btn-sm" onClick={() => apply({ ...spanOf(r.l), kind: 'shift', semitones: 1 })}>＋半音</button>
                      <button className="xm-btn xm-btn-sm" onClick={() => apply({ ...spanOf(r.l), kind: 'snap' })}>对准半音</button>
                      <button className="xm-btn xm-btn-sm" onClick={() => apply({ ...spanOf(r.l), kind: 'tune', center: 1, flatten: 0.3 })}>拉直</button>
                      <button className="xm-btn xm-btn-sm" onClick={() => apply({ ...spanOf(r.l), kind: 'source', source: 'plan' })}>恢复自动</button>
                    </span>
                  ) : null}
                </div>
              ))}
            </div>
            <div className="xm-sub" style={{ marginTop: 10 }}>点一句展开操作；改完点「保存并重唱」，整首会重新唱一遍（约 20 秒）。</div>
          </>
        ) : (!err ? <div className="xm-empty">{measuring ? '这首以前没留音高，正在现场测一次，要一两分钟…' : '正在读音高…（第一次打开要等修音进程启动，几十秒）'}</div> : null)}
      </div>
    </div>
  );
}
