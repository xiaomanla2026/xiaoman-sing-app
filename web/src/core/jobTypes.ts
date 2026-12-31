/** 2026-12-31 清理：任务相关类型从已退役的 TS 学歌器 learner.ts 里搬出来（Rust 核心返回同结构；只留类型，不再带运行逻辑）。 */
export type JobState = 'queued' | 'running' | 'done' | 'failed';

export type JobNodeState = 'waiting' | 'running' | 'done' | 'cached' | 'skipped' | 'failed';
export interface JobNode { id: string; state: JobNodeState; sec?: number; reason?: string; }

export interface Job {
  /** 2026-12-24：任务来源（QQ 群/私聊点歌时由点歌插件写入 job.origin）；普通学歌没有。桌面主页据此提示「哪个群递交的、要翻唱哪首歌」 */
  origin?: { via?: string; groupId?: string; groupName?: string; userId?: string; nick?: string };
  /** 2026-12-22：任务类型；缺省=学歌，'resing'=修音页的整首重唱（后台任务） */
  kind?: string;
  /** resing 任务（kind='resing'）：真正对应的歌曲 id（任务 id 是 resing::<歌曲id>） */
  songId?: string;
  id: string;
  bvid: string;
  page: number;
  /** learn from a local file (absolute path); absent = learn from Bilibili */
  file?: string;
  /** learn from YouTube: video id (youtube.com/watch?v=<id>) */
  ytId?: string;
  title: string;
  artist: string;
  who: string;
  cover: string;
  state: JobState;
  /** the step being done (display name) */
  label: string;
  /** 0..1 */
  progress: number;
  reason?: string;
  /** 2026-12-23 Batch 52：主唱分轨异常提示（拆主唱没分干净）→ 任务卡显示完整建议 */
  warning?: string;
  /** play it right away once learned */
  autoplay: boolean;
  /** which DSH session asked for it: when done (or failed), tell her in that session */
  session?: string;
  /** relearn even if already learned (older songs didn't keep the stems the pitch page needs) */
  relearn?: boolean;
  queuedAt: number;
  startedAt?: number;
  endedAt?: number;
  /** M4-1：每个节点的运行态 */
  nodes?: JobNode[];
  /** 2026-12-31：拆男女声检测结果（duet stage 的 report 事件；主页灵动岛气泡据此提示「识别到双人合唱」） */
  duet?: {
    enabled?: boolean;
    mode?: string;
    target?: string;
    shareMale?: number;
    shareFemale?: number;
    bothShare?: number;
    segMale?: number;
    segFemale?: number;
    choirLike?: boolean;
    femaleMedHz?: number;
    reason?: string;
    [k: string]: unknown;
  };
  /** M4-2：单节点重跑任务——对哪首歌、从哪个节点起重算 */
  rerun?: { songId: string; step: string };
}
