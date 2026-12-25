/**
 * 2026-12-20 M4-1：学歌任务节点运行态的展示辅助（任务页「学歌进度」与工作流页共用；纯函数、不依赖 core/engine）。
 * 节点 id 与 assets/steps.json / pipeline.STAGES 一致。
 */
export const JOB_NODE_NAME: Record<string, string> = {
  load: '取音频', separate: '分离人声', duet: '拆男女声', duet2: '第二声部换声', karaoke: '拆主唱', dereverb: '去混响', pitch: '修音高', convert: '换声',
  opentune: 'OpenTune 修准', denoise: '降噪', deess: '去齿音', enhance: '人声增强', analyze: '节拍/段落/口型',
  mix: '混音', loudnorm: '响度统一', lyrics: '对歌词',
};

export function jobNodeName(id: string): string {
  return JOB_NODE_NAME[id] ?? id;
}

/** 秒 → 短文字：123ms / 4.5s / 12s / 1分05秒 */
export function jobShortSec(sec: number | undefined | null): string {
  if (typeof sec !== 'number' || !Number.isFinite(sec) || sec < 0) return '';
  if (sec < 1) return `${Math.max(1, Math.round(sec * 1000))}ms`;
  if (sec < 10) return `${Math.round(sec * 10) / 10}s`;
  // 2026-12-20：先对总秒数四舍五入再拆分，避免 59.6→「60s」、119.6→「1分60秒」这种进位 bug
  const total = Math.round(sec);
  if (total < 60) return `${sec < 10 ? Math.round(sec * 10) / 10 : total}s`;
  const m = Math.floor(total / 60); const s = total % 60;
  return `${m}分${s < 10 ? '0' : ''}${s}秒`;
}

/** 节点状态的短文字（带耗时的完成/用缓存会附上耗时） */
export function jobNodeStateLabel(state: string, sec?: number | null): string {
  const t = typeof sec === 'number' ? jobShortSec(sec) : '';
  if (state === 'running') return '进行中';
  if (state === 'done') return t ? `完成 ${t}` : '完成';
  if (state === 'cached') return t ? `用缓存 ${t}` : '用缓存';
  if (state === 'skipped') return '跳过';
  if (state === 'failed') return '失败';
  if (state === 'waiting') return '等待';
  return state;
}

/** 失败原因压成一行短句（任务页/工作流页 tooltip 用） */
export function jobShortReason(reason: string | undefined | null, max = 120): string {
  const s = String(reason ?? '').replace(/\s+/g, ' ').trim();
  return s.length > max ? s.slice(0, max) + '…' : s;
}
