/**
 * The pitches she will sing in a song: the pitch page (web) and 大肥鱼's pitch-editing tools (host side) share this algorithm, so both sides see the same notes and the same edit results.
 *
 *   measured raw / auto-corrected plan (Hz per 10 ms frame, 0 = not singing) + individual edit ops → compose() → the pitch line she will sing
 *   pitch line → notesOf() → individual notes (a run of frames sung continuously with pitch gaps under 0.8 semitones; scissors and merge then adjust further)
 *
 * 2026-12-18 实验（pitchlab）：吸收 SnapTune / model-compose 的经验，保持默认参数与旧行为兼容：
 *   - autoNotes: 迟滞式音符分割、最短音符合并、<=40ms 掉音续接、忽略 1-2 帧检测毛刺
 *   - composeDetailed: 容差 / 超范围保护 + 每音符决策报告
 *   - compose options: retuneMs（一阶平滑） / transitionMs（临界阻尼 S 曲线滑入）；默认 0 与旧结果一致
 */

import type { EditOp } from './editor';

export const FPS = 100;
const NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];

export const midiOf = (hz: number) => 69 + 12 * Math.log2(hz / 440);
export const hzOf = (m: number) => 440 * 2 ** ((m - 69) / 12);
export const noteName = (m: number) => `${NAMES[((Math.round(m) % 12) + 12) % 12]}${Math.floor(Math.round(m) / 12) - 1}`;

/**
 * How hoarse she (大肥鱼 default voice plain200) sings each note: share of hoarse frames (Praat HNR < 10 dB), one slot per semitone starting at F#2 (MIDI 42).
 * Measured on 11-18 (HOARSE table in prepare.py): A#3–E5 clean, lower notes get hoarser, from F5 up it collapses. Re-measure when changing the voice model.
 */
const HOARSE_FROM = 42;
const HOARSE = [.68, .73, .68, .74, .57, .56, .39, .34, .24, .19, .24, .14, .16, .14, .14, .17, .10, .08, .07, .08, .05, .05,
  .05, .05, .04, .04, .04, .05, .03, .03, .04, .03, .04, .07, .06, .28, .56, .83, .97, .98, 1.0, .99, 1.0, 1.0];
/** how hoarse she sings this note (MIDI already transposed): 0–1 */
export const hoarseAt = (m: number) => HOARSE[Math.min(HOARSE.length - 1, Math.max(0, Math.round(m) - HOARSE_FROM))];
/** her clean range (hoarseness under 10%): A#3–E5 */
export const HER_LOW = 58, HER_HIGH = 76;

interface Range { a: number; b: number }
export interface Note { a: number; b: number; midi: number }

/** scissors and merge: only change which frames count as one note, not the pitch */
export type Mark = { kind: 'cut'; a: number } | { kind: 'join'; a: number; b: number };

export const marksOf = (ops: EditOp[]): Mark[] => ops.flatMap((o): Mark[] => (o.kind === 'cut' ? [{ kind: 'cut', a: o.a }] : o.kind === 'join' ? [{ kind: 'join', a: o.a, b: o.b }] : []));

export const medianMidi = (f: Float32Array, a: number, b: number) => {
  const ms: number[] = [];
  for (let i = a; i < b; i++) if (f[i] > 0) ms.push(midiOf(f[i]));
  ms.sort((x, y) => x - y);
  return ms.length ? ms[ms.length >> 1] : 0;
};

/** auto-split first (autoNotes), then apply scissors and merge in order. offset: f is a segment starting at which frame of the whole song */
export function notesOf(f: Float32Array, marks: Mark[] = [], offset = 0): Note[] {
  let out = autoNotes(f);
  for (const m of marks) {
    if (m.kind === 'cut') {
      const c = m.a - offset;
      out = out.flatMap((n) => (c - n.a >= 2 && n.b - c >= 2
        ? [{ a: n.a, b: c, midi: medianMidi(f, n.a, c) }, { a: c, b: n.b, midi: medianMidi(f, c, n.b) }]
        : [n]));
    } else {
      const a = m.a - offset, b = m.b - offset;
      const hit = out.filter((n) => n.a < b && n.b > a);
      if (hit.length < 2) continue;
      const lo = Math.min(...hit.map((n) => n.a)), hi = Math.max(...hit.map((n) => n.b));
      out = [...out.filter((n) => !hit.includes(n)), { a: lo, b: hi, midi: medianMidi(f, lo, hi) }].sort((x, y) => x.a - y.a);
    }
  }
  return out;
}

export interface AutoNoteOptions {
  /** pitch gap that starts a new note (semitones) */
  splitSemitones?: number;
  /** notes shorter than this merge into their neighbour (frames; 10ms each; default 8 = 80ms) */
  minFrames?: number;
  /** a jump must persist this many frames before it is accepted (ignores 1-frame detector spikes; default 2 = 20ms) */
  minJumpFrames?: number;
  /** unvoiced gap up to this merges two runs on the same pitch (default 4 = 40ms) */
  maxGapFrames?: number;
}

/**
 * a run of frames sung continuously with pitch gaps under 0.8 semitones counts as one note.
 * 2026-12-18 lab: + sustained-jump check (ignore 1-frame octave spikes), min-duration merge, short dropout resume.
 */
export function autoNotes(f: Float32Array, opts: AutoNoteOptions = {}): Note[] {
  const split = Math.max(0.05, opts.splitSemitones ?? 0.8);
  const minFrames = Math.max(1, opts.minFrames ?? 8);
  const minJump = Math.max(1, opts.minJumpFrames ?? 2);
  const maxGap = Math.max(0, opts.maxGapFrames ?? 4);

  // 1) voiced runs -> notes; a pitch change only wins if it lasts minJump frames (else it's a spike/passing frame)
  const rawNotes: Note[] = [];
  let i = 0;
  while (i < f.length) {
    if (!(f[i] > 0)) { i++; continue; }
    const runStart = i;
    while (i < f.length && f[i] > 0) i++;
    const runEnd = i;
    let a = runStart;
    while (a < runEnd) {
      let ref = midiOf(f[a]);
      // first few frames can be a consonant / scoop: average a tiny prefix for a steadier reference
      if (runEnd - a >= 3) {
        const s = [midiOf(f[a]), midiOf(f[a + 1]), midiOf(f[a + 2])].sort((x, y) => x - y);
        ref = s[1];
      }
      let b = a + 1;
      while (b < runEnd) {
        const m = midiOf(f[b]);
        if (Math.abs(m - ref) > split) {
          let sustained = b + minJump <= runEnd;
          if (sustained) {
            // every probe frame must really be away from the old note (a 1-frame octave spike fails this)
            for (let k = b; k < b + minJump; k++) {
              if (Math.abs(midiOf(f[k]) - ref) <= split) { sustained = false; break; }
            }
          }
          if (sustained) break;
        }
        b++;
      }
      rawNotes.push({ a, b, midi: medianMidi(f, a, b) });
      a = b;
    }
  }

  // 2) absorb notes shorter than minFrames into a neighbour (merge and recompute median)
  const merged: Note[] = rawNotes.map((n) => ({ ...n }));
  for (let idx = 0; idx < merged.length;) {
    const n = merged[idx];
    if (n.b - n.a >= minFrames || merged.length === 1) { idx++; continue; }
    if (idx > 0) {
      const p = merged[idx - 1];
      p.b = n.b;
      p.midi = medianMidi(f, p.a, p.b);
      merged.splice(idx, 1);
      if (idx > 1) idx--;
    } else {
      const q = merged[1];
      q.a = n.a;
      q.midi = medianMidi(f, q.a, q.b);
      merged.splice(0, 1);
    }
  }

  // 3) short unvoiced gaps (<= maxGapFrames) on the same pitch resume the note; adjacent same-pitch notes also join
  const out: Note[] = [];
  for (const n of merged) {
    const prev = out[out.length - 1];
    if (prev) {
      const gap = n.a - prev.b;
      if (gap >= 0 && gap <= maxGap && Math.abs(n.midi - prev.midi) < split) {
        prev.b = n.b;
        prev.midi = medianMidi(f, prev.a, prev.b);
        continue;
      }
    }
    out.push({ ...n });
  }
  return out;
}

export interface ComposeOptions {
  /** one-pole correction smoothing time constant ≈ retuneMs/3 (ms; 0 = instant hard tune) */
  retuneMs?: number;
  /** critically damped S-curve glide when correction changes (ms; 0 = off) */
  transitionMs?: number;
  /** leave note centres within this many cents untouched (default 0) */
  toleranceCents?: number;
  /** notes farther than this from the nearest semitone are left as-is (or snapped if outOfRange='snap') */
  maxCorrectionCents?: number;
  outOfRange?: 'keep' | 'snap';
}

export interface NoteDecision {
  opIndex: number;
  kind: 'snap' | 'tune';
  a: number;
  b: number;
  sungMidi: number;
  targetMidi: number | null;
  correctionCents: number;
  status: 'corrected' | 'within_tolerance' | 'out_of_range';
}

export interface ComposeReport {
  decisions: NoteDecision[];
  summary: {
    notesTotal: number;
    notesCorrected: number;
    notesWithinTolerance: number;
    notesOutOfRange: number;
    meanAbsCorrectionCents: number;
    maxAbsCorrectionCents: number;
  };
}

export interface ComposeResult { f0: Float32Array; report: ComposeReport }

/** Starting points for a concise Natural / Tight / Hard preset row (model-compose / SnapTune vocabulary). */
export const TUNE_PRESETS = {
  natural: { retuneMs: 40, transitionMs: 60, toleranceCents: 10, maxCorrectionCents: 250, outOfRange: 'keep' as const },
  tight: { retuneMs: 20, transitionMs: 30, toleranceCents: 5, maxCorrectionCents: 250, outOfRange: 'keep' as const },
  hard: { retuneMs: 0, transitionMs: 0, toleranceCents: 0, maxCorrectionCents: 250, outOfRange: 'snap' as const },
};

/** smooth only the correction delta (cents vs base), so vibrato already present in base/target is not flattened. */
function smoothCorrection(base: Float32Array, target: Float32Array, retuneMs: number, transitionMs: number): Float32Array {
  const out = Float32Array.from(target);
  const dt = 1 / FPS; // 10 ms
  const useOnePole = retuneMs > 0;
  const alpha = useOnePole ? 1 - Math.exp(-dt / Math.max(0.001, retuneMs / 3 / 1000)) : 1;
  const useSpring = transitionMs > 0;
  const omega = useSpring ? 4.5 / Math.max(0.001, transitionMs / 1000) : 0;
  let active = false;
  let opState = 0; // one-pole state (cents)
  let x = 0; // spring position (cents)
  let v = 0; // spring velocity
  for (let i = 0; i < target.length; i++) {
    const b = base[i], t = target[i];
    if (!(b > 0) || !(t > 0)) {
      out[i] = t;
      active = false;
      opState = 0; x = 0; v = 0;
      continue;
    }
    const desired = 1200 * Math.log2(t / b);
    if (!active) { active = true; opState = 0; x = 0; v = 0; }
    if (useOnePole) opState += alpha * (desired - opState); else opState = desired;
    let cents: number;
    if (useSpring) {
      // critically damped: x'' + 2ωx' + ω²(x - desired) = 0 (semi-implicit Euler, stable at dt=10ms for our ω)
      const steps = 4;
      const h = dt / steps;
      for (let s = 0; s < steps; s++) {
        const acc = omega * omega * (opState - x) - 2 * omega * v;
        v += acc * h;
        x += v * h;
      }
      cents = x;
    } else cents = opState;
    out[i] = b * 2 ** (cents / 1200);
  }
  return out;
}

/** measured / auto-corrected + individual edits → the pitch she will sing (default options = old exact behavior) */
export function compose(raw: Float32Array, plan: Float32Array | null, ops: EditOp[], options: ComposeOptions = {}): Float32Array {
  return composeDetailed(raw, plan, ops, options).f0;
}

/** same as compose(), plus per-note decisions/report (tolerance, out-of-range, smoothing). */
export function composeDetailed(raw: Float32Array, plan: Float32Array | null, ops: EditOp[], options: ComposeOptions = {}): ComposeResult {
  const retuneMs = Math.max(0, options.retuneMs ?? 0);
  const transitionMs = Math.max(0, options.transitionMs ?? 0);
  const toleranceCents = Math.max(0, options.toleranceCents ?? 0);
  const maxCorrectionCents = Math.max(0, options.maxCorrectionCents ?? 250);
  const outOfRange = options.outOfRange ?? 'keep';
  const base = plan ?? raw;
  const f = Float32Array.from(base);
  const decisions: NoteDecision[] = [];
  for (let k = 0; k < ops.length; k++) {
    const op = ops[k];
    if (op.kind === 'cut' || op.kind === 'join' || op.kind === 'key') continue;
    const a = Math.max(0, op.a), b = Math.min(f.length, op.b);
    if (op.kind === 'snap' || op.kind === 'tune') {
      const center = op.kind === 'snap' ? 1 : op.center, flatten = op.kind === 'snap' ? 0 : op.flatten;
      for (const n of notesOf(f.subarray(a, b), marksOf(ops.slice(0, k)), a)) { // snap to the cut and merged notes
        const centerShift = (Math.round(n.midi) - n.midi) * center;
        const cents = Math.abs(centerShift) * 100;
        let appliedCenter = centerShift;
        let status: NoteDecision['status'] = 'corrected';
        if (cents <= toleranceCents) {
          status = 'within_tolerance';
          appliedCenter = 0;
        } else if (cents > maxCorrectionCents && outOfRange === 'keep') {
          status = 'out_of_range';
          appliedCenter = 0;
        }
        const targetMidi = n.midi + appliedCenter;
        for (let i = a + n.a; i < a + n.b; i++) {
          if (f[i] > 0) {
            if (status === 'out_of_range') continue; // leave the note completely untouched
            f[i] = hzOf(targetMidi + (midiOf(f[i]) - n.midi) * (1 - flatten));
          }
        }
        decisions.push({
          opIndex: k, kind: op.kind,
          a: a + n.a, b: a + n.b,
          sungMidi: n.midi,
          targetMidi: status === 'out_of_range' ? null : targetMidi,
          correctionCents: appliedCenter * 100,
          status,
        });
      }
      continue;
    }
    for (let i = a; i < b; i++) {
      if (op.kind === 'source') f[i] = op.source === 'raw' ? raw[i] : (plan ?? raw)[i];
      else if (op.kind === 'draw') { const hz = op.hz[i - op.a]; if (f[i] > 0 && hz > 0) f[i] = hz; }
      else if (f[i] > 0) f[i] *= 2 ** (op.semitones / 12);
    }
  }
  const f0 = (retuneMs > 0 || transitionMs > 0) ? smoothCorrection(base, f, retuneMs, transitionMs) : f;
  const corrected = decisions.filter((d) => d.status === 'corrected');
  const absCents = corrected.map((d) => Math.abs(d.correctionCents)).filter((x) => x > 0);
  const report: ComposeReport = {
    decisions,
    summary: {
      notesTotal: decisions.length,
      notesCorrected: corrected.length,
      notesWithinTolerance: decisions.filter((d) => d.status === 'within_tolerance').length,
      notesOutOfRange: decisions.filter((d) => d.status === 'out_of_range').length,
      meanAbsCorrectionCents: absCents.length ? absCents.reduce((s, x) => s + x, 0) / absCents.length : 0,
      maxAbsCorrectionCents: absCents.length ? Math.max(...absCents) : 0,
    },
  };
  return { f0, report };
}
