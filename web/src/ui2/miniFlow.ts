/**
 * 学歌进度里的只读迷你工作流（2026-12-20）：把一次学歌任务里每个节点的状态，按步骤依赖画成缩小的节点图。
 * 纯展示逻辑：只读 job.nodes，不读参数、不写配置、不可编辑；纯函数方便 vitest。
 */
import type { JobNode } from '../core/jobTypes';
import { jobNodeName, jobNodeStateLabel, jobShortReason } from './jobNodes';

/** 步骤依赖（与 assets/steps.json 的 needs 一致；不引 schema，旧后端没返回步骤库时也能画） */
export const MINI_NEEDS: Record<string, string[]> = {
  load: [],
  separate: ['load'],
  duet: ['separate'],
  duet2: ['convert'],
  karaoke: ['separate'],
  dereverb: ['karaoke'],
  pitch: ['dereverb'],
  convert: ['dereverb'],
  opentune: ['convert'],
  denoise: ['convert'],
  deess: ['convert'],
  enhance: ['convert'],
  analyze: ['convert'],
  mix: ['convert', 'separate'],
  loudnorm: ['mix'],
  lyrics: ['dereverb'],
};
const ORDER = ['load', 'separate', 'duet', 'karaoke', 'dereverb', 'pitch', 'convert', 'duet2', 'opentune', 'denoise', 'deess', 'enhance', 'analyze', 'mix', 'loudnorm', 'lyrics'];
const rank = (id: string) => { const i = ORDER.indexOf(id); return i < 0 ? 999 : i; };

export interface MiniFlowNode { id: string; name: string; state: string; status: string; x: number; y: number; tip: string }
export interface MiniFlowEdge { from: string; to: string; d: string; on: boolean; bad: boolean }
export interface MiniFlowModel { width: number; height: number; nodeW: number; nodeH: number; nodes: MiniFlowNode[]; edges: MiniFlowEdge[] }

/** 节点尺寸（viewBox 坐标）：整张图约 720×200，放进卡片按宽度等比缩到只读小图 */
const NODE_W = 100, NODE_H = 44, GAP_X = 14, GAP_Y = 8, PAD_X = 8, PAD_Y = 6;

export function buildMiniFlow(jobNodes: JobNode[]): MiniFlowModel {
  const seen = new Set<string>();
  const list = (jobNodes || []).filter((n) => {
    if (!n || !n.id || seen.has(n.id)) return false;
    seen.add(n.id);
    return true;
  }).sort((a, b) => rank(a.id) - rank(b.id));

  const byId = new Map(list.map((n) => [n.id, n]));
  // 有效依赖：声明的前置在链里就用它；没有（或前置不在这次链路里，如没开拆主唱）就接在上一个步骤后面，避免节点掉到最左层
  const needs = new Map<string, string[]>();
  list.forEach((n, i) => {
    const declared = (MINI_NEEDS[n.id] ?? []).filter((p) => p !== n.id && byId.has(p));
    needs.set(n.id, declared.length ? declared : i > 0 ? [list[i - 1].id] : []);
  });

  const memo = new Map<string, number>();
  const depthOf = (id: string, stack: Set<string> = new Set()): number => {
    if (memo.has(id)) return memo.get(id)!;
    if (stack.has(id)) return 0;
    stack.add(id);
    let d = 0;
    for (const p of needs.get(id) ?? []) d = Math.max(d, depthOf(p, new Set(stack)) + 1);
    memo.set(id, d);
    return d;
  };
  const layers = new Map<number, string[]>();
  for (const n of list) {
    const d = depthOf(n.id);
    if (!layers.has(d)) layers.set(d, []);
    layers.get(d)!.push(n.id);
  }
  const maxRows = Math.max(1, ...[...layers.values()].map((v) => v.length));
  const maxDepth = Math.max(0, ...[...layers.keys()]);
  const width = PAD_X * 2 + (maxDepth + 1) * NODE_W + maxDepth * GAP_X;
  const height = PAD_Y * 2 + maxRows * NODE_H + Math.max(0, maxRows - 1) * GAP_Y;

  const pos = new Map<string, { x: number; y: number }>();
  for (const [d, ids] of layers) {
    const offsetY = ((maxRows - ids.length) * (NODE_H + GAP_Y)) / 2;
    ids.forEach((id, i) => pos.set(id, { x: PAD_X + d * (NODE_W + GAP_X), y: PAD_Y + offsetY + i * (NODE_H + GAP_Y) }));
  }

  const nodes: MiniFlowNode[] = [];
  for (const id of pos.keys()) {
    const n = byId.get(id)!;
    const p = pos.get(id)!;
    const name = jobNodeName(id);
    const status = jobNodeStateLabel(n.state, n.sec);
    const tip = `${name}：${status}${n.reason ? ' · ' + jobShortReason(n.reason) : ''}`;
    nodes.push({ id, name, state: n.state, status, x: Math.round(p.x * 10) / 10, y: Math.round(p.y * 10) / 10, tip });
  }
  nodes.sort((a, b) => rank(a.id) - rank(b.id));

  const edges: MiniFlowEdge[] = [];
  for (const n of list) {
    for (const p of needs.get(n.id) ?? []) {
      const s = pos.get(p)!;
      const t = pos.get(n.id)!;
      const x1 = s.x + NODE_W, y1 = s.y + NODE_H / 2, x2 = t.x - 2, y2 = t.y + NODE_H / 2;
      const dx = Math.max(10, (x2 - x1) * 0.45);
      edges.push({
        from: p, to: n.id,
        d: `M${x1} ${y1} C${(x1 + dx).toFixed(1)} ${y1}, ${(x2 - dx).toFixed(1)} ${y2}, ${x2} ${y2}`,
        on: n.state === 'running' || n.state === 'done' || n.state === 'failed' || n.state === 'cached',
        bad: n.state === 'failed',
      });
    }
  }
  return { width, height, nodeW: NODE_W, nodeH: NODE_H, nodes, edges };
}
