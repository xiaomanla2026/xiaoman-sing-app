/**
 * Library: one or more directories, one subdirectory per song, containing song.json and mix.mp3 (output of the learning program prepare.py).
 * Read-only. The directory name is the song id (e.g. BV1P94y147eV-p1); when the same name exists in several directories, the first listed wins.
 */

import { readdir, readFile, stat } from 'node:fs/promises';
import { join } from 'node:path';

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

const ID = /^[\w\u4e00-\u9fa5-][\w.\u4e00-\u9fa5-]{0,79}$/; // doesn't start with a dot: .relearn-<id> is the temp directory of a song being relearned; Chinese ids are allowed (old song directories are final-晴天 / local-张靓颖-光芒)
export const validId = (id: string | null): id is string => !!id && ID.test(id) && id !== '.' && id !== '..';

const bvidOf = (id: string, source: string): string | null => (id.match(/^(BV[0-9A-Za-z]{10})/) ?? source.match(/(BV[0-9A-Za-z]{10})/))?.[1] ?? null;

function summarize(id: string, d: any, learnedAt: number): SongDetail {
  const source = typeof d.source === 'string' ? d.source : '';
  const lyrics: LyricLine[] = Array.isArray(d.lyrics) ? d.lyrics.filter((l: any) => typeof l?.start === 'number' && typeof l?.text === 'string') : [];
  return {
    id,
    title: String(d.title ?? id),
    artist: String(d.artist ?? ''),
    who: String(d.who ?? ''),
    durationSec: Number(d.durationSec) || 0,
    bvid: bvidOf(id, source),
    hasLyrics: lyrics.length > 0,
    keyShift: Number(d.keyShift) || 0,
    kind: d.kind === 'original' ? 'original' : 'cover',
    learnedAt,
    bpm: typeof d.bpm === 'number' ? d.bpm : null,
    beats: Array.isArray(d.beats) ? d.beats : [],
    downbeats: Array.isArray(d.downbeats) ? d.downbeats : [],
    sections: Array.isArray(d.sections) ? d.sections : [],
    lyrics,
    ...(d.multiSingerWarning && typeof d.multiSingerWarning === 'object' && d.multiSingerWarning.detected ? { multiSingerWarning: { detected: true, badFrac: typeof d.multiSingerWarning.badFrac === 'number' ? d.multiSingerWarning.badFrac : null, message: String(d.multiSingerWarning.message ?? '') } } : {}),
    source,
  };
}

const brief = (s: SongDetail): SongSummary => ({
  id: s.id, title: s.title, artist: s.artist, who: s.who, source: s.source, durationSec: s.durationSec,
  bvid: s.bvid, hasLyrics: s.hasLyrics, keyShift: s.keyShift, learnedAt: s.learnedAt,
  kind: s.kind,
});

export class Library {
  private dirs: string[];
  private cache = new Map<string, { mtime: number; song: SongDetail; dir: string }>();

  constructor(dirs: string[]) {
    this.dirs = dirs;
  }

  setDirs(dirs: string[]): void {
    this.dirs = dirs;
    this.cache.clear();
  }

  /** the directory the song lives in (null if not found) */
  private async locate(id: string): Promise<string | null> {
    const hit = this.cache.get(id);
    if (hit) return hit.dir;
    for (const root of this.dirs) {
      const dir = join(root, id);
      if (await stat(join(dir, 'song.json')).then((s) => s.isFile(), () => false)) return dir;
    }
    return null;
  }

  private async load(id: string, dir: string): Promise<SongDetail | null> {
    const file = join(dir, 'song.json');
    const st = await stat(file).catch(() => null);
    if (!st) return null;
    const hit = this.cache.get(id);
    if (hit && hit.mtime === st.mtimeMs) return hit.song;
    try {
      const song = summarize(id, JSON.parse(await readFile(file, 'utf8')), st.mtimeMs);
      this.cache.set(id, { mtime: st.mtimeMs, song, dir });
      return song;
    } catch {
      return null;
    }
  }

  async list(): Promise<SongSummary[]> {
    const seen = new Set<string>();
    const out: SongSummary[] = [];
    for (const root of this.dirs) {
      const names = await readdir(root).catch(() => [] as string[]);
      await Promise.all(names.map(async (name) => {
        if (!validId(name) || seen.has(name)) return;
        seen.add(name);
        const song = await this.load(name, join(root, name));
        if (song) out.push(brief(song));
      }));
    }
    return out.sort((a, b) => b.learnedAt - a.learnedAt);
  }

  async detail(id: string): Promise<SongDetail | null> {
    const dir = await this.locate(id);
    return dir ? this.load(id, dir) : null;
  }

  /** the directory the song lives in (the pitch page needs to read/write edit/ inside it) */
  async dirOf(id: string): Promise<string | null> {
    return this.locate(id);
  }

  async audioPath(id: string): Promise<string | null> {
    const dir = await this.locate(id);
    if (!dir) return null;
    // 成品可能是 mp3（默认）或 flac（本地无损源）
    for (const name of ['mix.flac', 'mix.mp3', 'mix.wav']) {
      const file = join(dir, name);
      if (await stat(file).then((s) => s.isFile(), () => false)) return file;
    }
    // an original track: play the file it was imported from
    const names = await readdir(dir).catch(() => [] as string[]);
    const orig = names.find((n) => /^original\.(wav|mp3|flac|m4a|aac|ogg)$/i.test(n));
    return orig ? join(dir, orig) : null;
  }
}

/** 歌名开头的序号去掉：「02 逆光」→「逆光」、「1. 晴天」→「晴天」；纯数字歌名（如「7」）和「2002年的第一场雪」不动 */
export function cleanTitle(raw: string): string {
  const t = raw.trim();
  const m = /^(\d{1,3})(?:[.\-_、:：]\s*|\s+)(\S.*)$/.exec(t);
  return m ? m[2].trim() : t;
}
