/** 歌库/歌曲的数据结构（只留类型；旧的 TS 歌库读取器已随薄宿主退役，由 Rust 核心负责）。 */

export interface LyricLine {
  start: number;
  end: number;
  text: string;
  tokens?: string[];
  at?: number[];
}

export interface Section { startSec: number; endSec: number; kind: string }

/** summary of each song in the list (without big fields like lyrics and beats) */
export interface SongSummary {
  id: string;
  title: string;
  artist: string;
  /** Bilibili uploader */
  who: string;
  /** B 站视频地址或本地文件路径；卡片悬停时给用户看是哪个版本 */
  source: string;
  durationSec: number;
  bvid: string | null;
  hasLyrics: boolean;
  keyShift: number;
  learnedAt: number;
  /** 'original' = a song added as-is (no learning, plays the file); 'cover' = her version */
  kind: 'cover' | 'original';
}

/** all the data the page needs to play one song */
export interface SongDetail extends SongSummary {
  bpm: number | null;
  beats: number[];
  downbeats: number[];
  sections: Section[];
  lyrics: LyricLine[];
  source: string;
  /** 2026-12-23 Batch 52：主唱分轨异常或副歌叠唱太多（拆主唱失败）提示 */
  multiSingerWarning?: { detected?: boolean; badFrac?: number | null; message?: string };
}
