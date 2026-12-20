export type ReSingState = {
  id: string;
  title: string;
  startedAt: number;
  phase: 'running' | 'done';
  durationSec?: number;
} | null;

let state: ReSingState = null;
let hideTimer: ReturnType<typeof setTimeout> | null = null;
const subs = new Set<() => void>();

function emit() { for (const fn of subs) fn(); }

export function subscribeReSing(fn: () => void): () => void {
  subs.add(fn);
  return () => { subs.delete(fn); };
}

export function getReSing(): ReSingState { return state; }

export function beginReSing(id: string, title: string): void {
  if (hideTimer) { clearTimeout(hideTimer); hideTimer = null; }
  state = { id, title, startedAt: Date.now(), phase: 'running' };
  emit();
}

export function finishReSing(id: string, durationSec?: number, ok = true): void {
  if (!state || state.id !== id) return;
  if (!ok) { state = null; emit(); return; }
  state = { ...state, phase: 'done', durationSec };
  emit();
  if (hideTimer) clearTimeout(hideTimer);
  hideTimer = setTimeout(() => { state = null; emit(); hideTimer = null; }, 5000);
}
