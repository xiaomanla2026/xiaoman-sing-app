/**
 * 工作流页面纯逻辑（2026-12-20）：生效链、自动布局、链路校验、节点开关/参数编辑。
 * 不依赖 React / DOM，方便 vitest 直接测。
 * 步骤依赖与参数默认值来自 /studio 返回的 stepSchema（源头 assets/steps.json）。
 */
import type { StepSchema, StepParamDef, StepParamValue } from '../../stepSchema';

export type WfStep = { id: string; params?: Record<string, StepParamValue>; backend?: string };
export type WfLayout = Record<string, { x: number; y: number }>;
export type WfUse = {
  steps?: WfStep[];
  workflowLayout?: WfLayout;
  separate?: string;
  karaoke?: string | null;
  dereverb?: string | null;
  lyrics?: string | null;
  pitch?: boolean;
  opentune?: boolean;
  svc?: { step?: number; chunkSec?: number };
  [k: string]: unknown;
};
export type WfMixSettings = { harmonyMix?: number; accompanimentMix?: number };

/** 与 assets/sing/pipeline.py 的 EXECUTION_ORDER 一致（只决定展示/保存顺序，执行端还会再排一次） */
export const EXECUTION_ORDER = ['load', 'separate', 'duet', 'karaoke', 'dereverb', 'pitch', 'convert', 'duet2', 'opentune', 'denoise', 'deess', 'enhance', 'analyze', 'mix', 'loudnorm', 'lyrics'];
export const REQUIRED_IDS = ['load', 'separate', 'pitch', 'convert', 'mix'];

export const GROUP_LABEL: Record<string, string> = { input: '输入', split: '分离', voice: '声音', postfx: '后处理', output: '成品', lyrics: '歌词' };

export interface WfIssue { level: 'ok' | 'warn' | 'error'; text: string }

/** 当前实际生效的步骤链：自定义 steps 优先；否则按配方开关推导（与 recipe.ts chainOf 的默认链一致）。 */
export function effectiveSteps(use: WfUse): WfStep[] {
  if (Array.isArray(use.steps) && use.steps.length) {
    return use.steps.map((s) => ({ ...s, ...(s.params ? { params: { ...s.params } } : {}) }));
  }
  const out: WfStep[] = [{ id: 'load' }, { id: 'separate' }];
  if (use.karaoke) out.push({ id: 'karaoke' });
  if (use.dereverb) out.push({ id: 'dereverb' });
  if (use.opentune) out.push({ id: 'opentune' });
  out.push({ id: 'pitch' }, { id: 'convert' }, { id: 'analyze' }, { id: 'mix' }, { id: 'lyrics' });
  return out;
}

export function isCustomSteps(use: WfUse): boolean {
  return Array.isArray(use.steps) && use.steps.length > 0;
}

/** 按 EXECUTION_ORDER 排序（未知 id 放最后保持原顺序）。 */
export function orderSteps(steps: WfStep[]): WfStep[] {
  const rank = (id: string) => { const i = EXECUTION_ORDER.indexOf(id); return i < 0 ? 999 : i; };
  return steps.map((s, i) => ({ s, i })).sort((a, b) => rank(a.s.id) - rank(b.s.id) || a.i - b.i).map((x) => x.s);
}

export function orderIds(ids: string[]): string[] {
  const rank = (id: string) => { const i = EXECUTION_ORDER.indexOf(id); return i < 0 ? 999 : i; };
  return ids.map((id, i) => ({ id, i })).sort((a, b) => rank(a.id) - rank(b.id) || a.i - b.i).map((x) => x.id);
}

export interface WfLayoutResult {
  positions: Record<string, { x: number; y: number }>;
  width: number;
  height: number;
  nodeW: number;
  nodeH: number;
  gapX: number;
  gapY: number;
  padX: number;
  padY: number;
}

/**
 * 按依赖最长路径自动分层：左→右（load 在最左，mix/loudnorm 在右），同层按执行顺序竖排并垂直居中。
 * 位置只是画布坐标；拖动节点不改执行顺序。
 */
export function autoLayout(schemas: StepSchema[], opts: Partial<{ nodeW: number; nodeH: number; gapX: number; gapY: number; padX: number; padY: number }> = {}): WfLayoutResult {
  const nodeW = opts.nodeW ?? 156;
  const nodeH = opts.nodeH ?? 64;
  const gapX = opts.gapX ?? 30;
  const gapY = opts.gapY ?? 12;
  const padX = opts.padX ?? 14;
  const padY = opts.padY ?? 12;
  const byId = new Map(schemas.map((s) => [s.id, s]));
  const memo = new Map<string, number>();
  const depthOf = (id: string, seen: Set<string> = new Set()): number => {
    if (memo.has(id)) return memo.get(id)!;
    if (seen.has(id)) return 0;
    seen.add(id);
    const def = byId.get(id);
    let d = 0;
    for (const n of def?.needs ?? []) {
      if (byId.has(n)) d = Math.max(d, depthOf(n, new Set(seen)) + 1);
    }
    memo.set(id, d);
    return d;
  };
  const layers = new Map<number, string[]>();
  for (const s of schemas) {
    const d = depthOf(s.id);
    if (!layers.has(d)) layers.set(d, []);
    layers.get(d)!.push(s.id);
  }
  for (const [, ids] of layers) ids.sort((a, b) => orderIds([a, b])[0] === a ? -1 : 1);
  const maxRows = Math.max(1, ...[...layers.values()].map((v) => v.length));
  const maxDepth = Math.max(0, ...[...layers.keys()]);
  const positions: Record<string, { x: number; y: number }> = {};
  for (const [d, ids] of layers) {
    const offsetY = ((maxRows - ids.length) * (nodeH + gapY)) / 2;
    ids.forEach((id, i) => {
      positions[id] = {
        x: padX + d * (nodeW + gapX),
        y: padY + offsetY + i * (nodeH + gapY),
      };
    });
  }
  return {
    positions, width: padX * 2 + (maxDepth + 1) * nodeW + maxDepth * gapX,
    height: padY * 2 + maxRows * nodeH + Math.max(0, maxRows - 1) * gapY,
    nodeW, nodeH, gapX, gapY, padX, padY,
  };
}

/** 校验当前链路：必选齐全、依赖顺序、重复步骤、启用的可选步骤缺前置（只提示不阻塞，兼容快速/轻量配方）。 */
export function validateWorkflow(use: WfUse, schemas: StepSchema[]): { ok: boolean; issues: WfIssue[]; requiredOn: number; optionalOn: number } {
  const steps = effectiveSteps(use);
  const byId = new Map(schemas.map((s) => [s.id, s]));
  const on = steps.map((s) => s.id);
  const onSet = new Set(on);
  const issues: WfIssue[] = [];
  const seen = new Set<string>();
  for (const id of on) {
    if (seen.has(id)) issues.push({ level: 'error', text: `步骤「${byId.get(id)?.name ?? id}」重复了` });
    seen.add(id);
    if (!byId.has(id)) issues.push({ level: 'error', text: `链路里有不认识的步骤：${id}` });
  }
  for (const req of REQUIRED_IDS) {
    if (!onSet.has(req)) issues.push({ level: 'error', text: `缺少必选步骤「${byId.get(req)?.name ?? req}」` });
  }
  steps.forEach((s, i) => {
    const def = byId.get(s.id);
    if (!def) return;
    for (const n of def.needs) {
      if (onSet.has(n) && on.indexOf(n) > i) {
        issues.push({ level: 'error', text: `顺序不对：「${def.name}」要排在「${byId.get(n)?.name ?? n}」之后` });
      }
    }
  });
  steps.forEach((s) => {
    const def = byId.get(s.id);
    if (!def || !def.optional) return;
    const miss = def.needs.filter((n) => !onSet.has(n));
    if (miss.length) {
      issues.push({ level: 'warn', text: `「${def.name}」的前置没有启用：${miss.map((n) => byId.get(n)?.name ?? n).join('、')}——会直接从已有人声/干声继续（同快速配方）` });
    }
  });
  const ok = !issues.some((i) => i.level === 'error');
  if (ok) issues.unshift({ level: 'ok', text: '链路完整：必选步骤齐全，依赖顺序正确' });
  return {
    ok, issues,
    requiredOn: REQUIRED_IDS.filter((id) => onSet.has(id)).length,
    optionalOn: steps.filter((s) => !!byId.get(s.id)?.optional).length,
  };
}

/**
 * 开关可选步骤的依赖校验：
 * - 开启：它的 needs 必须全部已启用（例如要去混响得先有拆主唱；快速链本来没有的可选步骤要先补前置）。
 * - 关闭：必选不能关；仍被其他「已启用的可选步骤」需要的不能关（先关下游）。
 *   pitch/convert 等必选步骤对 dereverb 的 needs 不算阻塞——快速/轻量配方本来就可以跳过可选前置。
 */
export function canToggle(steps: WfStep[], schemas: StepSchema[], id: string, nextOn: boolean): { ok: boolean; reason?: string; steps?: WfStep[] } {
  const byId = new Map(schemas.map((s) => [s.id, s]));
  const def = byId.get(id);
  if (!def) return { ok: false, reason: `没有这个步骤：${id}` };
  const on = new Set(steps.map((s) => s.id));
  if (nextOn) {
    if (on.has(id)) return { ok: true, steps };
    const miss = def.needs.filter((n) => !on.has(n));
    if (miss.length) {
      return { ok: false, reason: `要开启「${def.name}」，得先开启「${miss.map((n) => byId.get(n)?.name ?? n).join('、')}」` };
    }
    return { ok: true, steps: orderSteps([...steps, { id }]) };
  }
  if (!def.optional) return { ok: false, reason: `「${def.name}」是必选步骤，不能关闭` };
  if (!on.has(id)) return { ok: true, steps };
  const dependents = steps
    .filter((s) => s.id !== id && byId.get(s.id)?.optional && byId.get(s.id)!.needs.includes(id))
    .map((s) => byId.get(s.id)!.name);
  if (dependents.length) {
    return { ok: false, reason: `「${def.name}」还被「${dependents.join('、')}」需要，先把它们关掉` };
  }
  return { ok: true, steps: steps.filter((s) => s.id !== id) };
}

/** 只留必选：保留必选步骤已有的参数/后端设置。 */
export function onlyRequired(steps: WfStep[]): WfStep[] {
  const byId = new Map(steps.map((s) => [s.id, s]));
  return REQUIRED_IDS.map((id) => byId.get(id) ?? { id });
}

/** 全部启用：14 个步骤都进链，保留已有步骤的参数/后端，顺序按执行顺序。 */
export function enableAll(steps: WfStep[], schemas: StepSchema[]): WfStep[] {
  const byId = new Map(steps.map((s) => [s.id, s]));
  const all = orderIds(schemas.map((s) => s.id));
  return all.map((id) => byId.get(id) ?? { id });
}

/** 修改一个步骤参数：非 inherit 参数改回默认值时自动去掉覆盖（保持配方干净）；inherit 参数始终显式保存。 */
export function setStepParam(steps: WfStep[], id: string, key: string, value: StepParamValue, def: StepParamDef, defaultValue?: StepParamValue): WfStep[] {
  const fallback = defaultValue ?? def.default;
  return steps.map((s) => {
    if (s.id !== id) return s;
    const params = { ...(s.params ?? {}) };
    if (!def.inherit && value === fallback) delete params[key];
    else params[key] = value;
    const next: WfStep = { ...s };
    if (Object.keys(params).length) next.params = params;
    else delete next.params;
    return next;
  });
}

/** 去掉某个参数的显式覆盖（单项「恢复默认」）。 */
export function clearStepParam(steps: WfStep[], id: string, key: string): WfStep[] {
  return steps.map((s) => {
    if (s.id !== id || !s.params || !(key in s.params)) return s;
    const params = { ...s.params };
    delete params[key];
    const next: WfStep = { ...s };
    if (Object.keys(params).length) next.params = params;
    else delete next.params;
    return next;
  });
}

/** 恢复此节点默认：清掉该节点的所有参数覆盖（开关/模型不动）。 */
export function resetNodeParams(steps: WfStep[], id: string): WfStep[] {
  return steps.map((s) => {
    if (s.id !== id) return s;
    const next: WfStep = { ...s };
    delete next.params;
    return next;
  });
}

/** 参数当前生效值：显式覆盖 > 继承配方值（convert 的 svc.step/chunkSec）> schema 默认值。 */
export function effectiveParamValue(use: WfUse, step: WfStep | undefined, def: StepParamDef, settings?: WfMixSettings): StepParamValue {
  const v = step?.params?.[def.key];
  if (v !== undefined) return v;
  // mix 节点没显式覆盖时跟设置页的混音比例一致（后端 studio.plan 也是这个优先级）
  if (settings) {
    if (def.key === 'harmonyMix' && typeof settings.harmonyMix === 'number') return settings.harmonyMix;
    if (def.key === 'accompanimentMix' && typeof settings.accompanimentMix === 'number') return settings.accompanimentMix;
  }
  if (def.inherit) {
    const fast = use.separate !== 'logic-roformer';
    if (def.key === 'step') return typeof use.svc?.step === 'number' ? use.svc.step : fast ? 25 : 50;
    if (def.key === 'chunkSec') return typeof use.svc?.chunkSec === 'number' ? use.svc.chunkSec : 0;
  }
  return def.default;
}

export function isParamOverridden(step: WfStep | undefined, def: StepParamDef): boolean {
  return step?.params?.[def.key] !== undefined;
}

export function formatParamValue(v: StepParamValue): string {
  if (typeof v === 'number') return Number.isInteger(v) ? String(v) : String(Math.round(v * 1000) / 1000);
  if (typeof v === 'boolean') return v ? '开' : '关';
  return String(v);
}

/** 节点卡片底部的一行参数摘要（最多两项，超出用 …）。 */
export function paramsSummary(use: WfUse, step: WfStep | undefined, schema: StepSchema, settings?: WfMixSettings): string {
  if (!step) return '未启用';
  if (!schema.params.length) return '无参数';
  const parts = schema.params.slice(0, 2).map((def) => `${def.label} ${formatParamValue(effectiveParamValue(use, step, def, settings))}${def.unit ?? ''}`);
  return parts.join(' · ') + (schema.params.length > 2 ? ' …' : '');
}

/**
 * 第 7 步（03:25 哥哥要求）：草稿 vs 已保存的步骤差异——返回一条条中文变更描述，
 * 用于待保存条的摘要与计数（启用/关闭、后端、每个有变化的参数）。布局与全局项由调用方另外计数。
 */
export function diffSteps(saved: WfStep[], draft: WfStep[], schemas: StepSchema[], use: WfUse, settings?: WfMixSettings): string[] {
  const out: string[] = [];
  const byId = new Map(schemas.map((s) => [s.id, s]));
  const savedById = new Map(saved.map((s) => [s.id, s]));
  const draftById = new Map(draft.map((s) => [s.id, s]));
  const allIds = orderIds([...new Set([...saved.map((s) => s.id), ...draft.map((s) => s.id)])]);
  for (const id of allIds) {
    const def = byId.get(id);
    const nm = def?.name ?? id;
    const a = savedById.get(id);
    const b = draftById.get(id);
    if (!a && b) { out.push(`开启「${nm}」`); continue; }
    if (a && !b) { out.push(`关闭「${nm}」`); continue; }
    if (!a || !b) continue;
    if ((a.backend ?? '') !== (b.backend ?? '')) out.push(`${nm} · 后端 → ${b.backend ?? '默认'}`);
    const pa = (a.params ?? {}) as Record<string, StepParamValue>;
    const pb = (b.params ?? {}) as Record<string, StepParamValue>;
    const keys = [...new Set([...Object.keys(pa), ...Object.keys(pb)])];
    for (const key of keys) {
      if (pa[key] === pb[key]) continue;
      const pd = def?.params.find((p) => p.key === key);
      if (!pd) continue;
      const now = effectiveParamValue(use, b, pd, settings);
      const shown = `${formatParamValue(now)}${pd.unit ?? ''}`;
      out.push(`${nm} · ${pd.label} → ${pb[key] === undefined ? `默认（${shown}）` : shown}`);
    }
  }
  return out;
}
