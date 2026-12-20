/**
 * 迷你工作流（只读，2026-12-20）：给「学歌进度」的任务卡用。
 * 学歌/重跑进行中时实时看到每一步（等待/进行中/完成+耗时/用缓存/失败）的缩小版节点图；
 * 纯展示：没有按钮、没有参数、不能拖不能点，也不会写任何配置。
 */
import React from 'react';
import type { JobNode } from '../learner';
import { buildMiniFlow } from './miniFlow';

export function MiniWorkflow({ nodes, title }: { nodes: JobNode[]; title?: string }) {
  const m = buildMiniFlow(nodes);
  if (!m.nodes.length) return null;
  return (
    <div className="xm-mini-flow" data-readonly="true" aria-readonly="true" aria-label={`工作流（只读）：${title ?? ''}`}>
      <div className="xm-mini-flow-tag"><i aria-hidden="true" />工作流 · 只读</div>
      <svg viewBox={`0 0 ${m.width} ${m.height}`} role="img" aria-label={`学歌工作流节点图（只读）：${title ?? ''}`} style={{ aspectRatio: `${m.width} / ${m.height}` }}>
        {m.edges.map((e, i) => (
          <path key={i} d={e.d} className={'xm-mf-edge' + (e.on ? ' is-on' : '') + (e.bad ? ' is-bad' : '')} data-mf-edge={`${e.from}>${e.to}`} />
        ))}
        {m.nodes.map((n) => (
          <g key={n.id} className={'xm-mf-node is-' + n.state} transform={`translate(${n.x}, ${n.y})`} data-mf-node={n.id}>
            <title>{n.tip}</title>
            <rect width={m.nodeW} height={m.nodeH} rx="9" />
            <circle cx="11" cy="15" r="3.2" className="xm-mf-dot" />
            <text x="19" y="18.5" className={'xm-mf-name' + (n.name.length > 5 ? ' is-long' : '')}>{n.name}</text>
            <text x="11" y="35.5" className="xm-mf-status">{n.status}</text>
          </g>
        ))}
      </svg>
    </div>
  );
}
