/** 修音页的数据结构（只留类型；旧的 TS EditWorker 已退役，由 Rust + edit_worker.py 负责）。 */

/** what the pitch page stores: how many semitones the whole song is shifted, which edits were made (continue editing when reopened) */
export interface EditState {
  format: 1;
  autoKey: number;
  key: number;
  keyScores?: Record<string, number>;
  ops: EditOp[];
}

/** one edit: how to treat the pitch over a time range (10 ms per frame) */
export type EditOp =
  | { a: number; b: number; kind: 'shift'; semitones: number }
  | { a: number; b: number; kind: 'source'; source: 'raw' | 'plan' }
  /** hand-drawn pitch line: pitch per frame starting from frame a (Hz, rounded to 0.1); only frames that originally had sound are changed */
  | { a: number; b: number; kind: 'draw'; hz: number[] }
  /** snap: move every note in this range to the nearest semitone as a whole (vibrato and portamento are kept) */
  | { a: number; b: number; kind: 'snap' }
  /** Melodyne-style pitch correction: move each note's center toward the nearest semitone by center (0–1), flatten the variation inside the note (vibrato, drift) by flatten (0–1) */
  | { a: number; b: number; kind: 'tune'; center: number; flatten: number }
  /** scissors: split the note at frame a into two (b = a + 1). Doesn't change pitch, only which frames count as one note */
  | { a: number; b: number; kind: 'cut' }
  /** merge: merge the notes touched in this range into one (drag and snap treat them as one note) */
  | { a: number; b: number; kind: 'join' };
