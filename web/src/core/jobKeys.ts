/**
 * 2026-12-20：学歌任务「完成/失败」事件的唯一键。
 * 重跑/重学沿用歌曲 id（jobs 里同 id 的新任务），engine 的 seenDone 只按 id 去重的话，
 * 第二次完成会被当成「早就见过」→ 不刷新歌库、不提示、不自动播放。带上 endedAt 才能区分每一次完成。
 */
export function jobDoneKey(j: { id: string; endedAt?: number }): string {
  return `${j.id}|${Number(j.endedAt ?? 0)}`;
}
