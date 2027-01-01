import type { SongDetail, SongSummary } from '../library';
import type { Job } from './jobTypes';

export type { Job } from './jobTypes';

export interface Hit { bvid: string; ytId?: string; page: number; title: string; up: string; durationSec: number; views: number; cover: string; guess: string }

/** One directory listing for the in-plugin file picker */
export interface BrowseList { dir: string; parent: string; dirs: string[]; files: { name: string; path: string; size: number }[]; places?: { name: string; path: string; audios: number; dirs: number }[] }

export type { SongDetail, SongSummary } from '../library';
export type { EditOp } from '../editor';

/** Stems produced at each learning step: original → instrumental / vocals (with harmony) → lead / harmony → dry vocals (de-reverbed) */
export type Stem = 'orig' | 'inst' | 'vocals' | 'lead' | 'back' | 'dry';

/** What the pitch editor needs: pitch (base64 float32, one frame per 10 ms), key, edits made, lyrics, available tracks */
export interface EditData {
  id: string; title: string; artist: string; durationSec: number; frames: number;
  raw: string; plan: string | null;
  state: { autoKey: number; key: number; ops: import('../editor').EditOp[] };
  lyrics: import('../library').LyricLine[];
  layers: Stem[];
  /** 2026-01-01 对唱「两边都换」：当前声部轨 + 可选轨列表（主轨 + 第二声部/男声轨）；单轨时只有 main */
  track?: string;
  tracks?: { id: string; label: string }[];
  /** Saved after this open: the library version changed, so previews must bypass the cache */
  savedAt?: number;
}

const BASE = '/api/dsh-xiaoman-cover';

/** 2026-12-24 接入审核：页面用「桌面界面」这个接入的凭据（/access/ui 只给同源页面）；旧版后端没有这个接口时不带头，照旧工作 */
let uiCred: { clientId: string; token: string } | null = null;
let uiCredAt = 0;
async function credHeaders(force = false): Promise<Record<string, string>> {
  if (force || !uiCred || Date.now() - uiCredAt > 60_000) {
    uiCredAt = Date.now();
    try {
      const r = await fetch(`${BASE}/access/ui`, { credentials: 'same-origin' });
      const j = await r.json();
      if (j && j.ok && j.token) uiCred = { clientId: String(j.clientId || 'desktop'), token: String(j.token) };
    } catch { /* 旧后端/离线：不带 */ }
  }
  return uiCred ? { 'x-xiaoman-client': uiCred.clientId, 'x-xiaoman-token': uiCred.token } : {};
}

export interface AccessClient { id: string; name: string; via: string; status: 'approved' | 'pending' | 'blocked'; note?: string; createdAt?: number; approvedAt?: number; lastSeenAt?: number }
export interface AccessRecord {
  ts: number; outcome: 'allowed' | 'denied'; reason?: string; clientId?: string; name?: string; via?: string;
  title?: string; source?: string; origin?: Record<string, string> | null; jobId?: string;
  state?: string; label?: string; progress?: number; songTitle?: string; action?: string;
}

async function post<T>(path: string, body: unknown): Promise<T> {
  const auth = await credHeaders();
  const res = await fetch(`${BASE}/${path}`, { method: 'POST', credentials: 'same-origin', headers: { 'content-type': 'application/json', ...auth }, body: JSON.stringify(body) });
  const out = await res.json();
  if (!out.ok) throw new Error(out.error ?? `HTTP ${res.status}`);
  return out as T;
}

async function get<T>(path: string): Promise<T> {
  const res = await fetch(`${BASE}/${path}`, { credentials: 'same-origin' });
  const body = await res.json();
  if (!body.ok) throw new Error(body.error ?? `HTTP ${res.status}`);
  return body as T;
}

export const api = {
  telemetry: () => get<{ telemetry: { asked: boolean; enabled: boolean; sentAt?: string } }>('telemetry').then((r) => r.telemetry),
  setTelemetry: (enabled: boolean) => post<{ telemetry: { asked: boolean; enabled: boolean; sentAt?: string }; reported: boolean }>('telemetry', { enabled, asked: true }),
  library: () => get<{ songs: SongSummary[] }>('library').then((r) => r.songs),
  song: (id: string) => get<{ song: SongDetail }>(`song?id=${encodeURIComponent(id)}`).then((r) => r.song),
  /** 打开一首没有歌词的歌：让后台补一次（已有歌词就什么也不做） */
  lyricsFill: (id: string) => post<{ filling?: boolean; lines?: number }>('lyrics-fill', { id }),
  audioUrl: (id: string) => `${BASE}/audio?id=${encodeURIComponent(id)}`,
  coverUrl: (id: string) => `${BASE}/cover?id=${encodeURIComponent(id)}&v=3`,
  search: (q: string, source?: 'bili' | 'youtube') => post<{ hits: Hit[] }>('search', { q, ...(source ? { source } : {}) }).then((r) => r.hits),
  learn: (req: { bvid?: string; ytId?: string; file?: string; page?: number; title: string; artist?: string; autoplay?: boolean; relearn?: boolean }) => post<{ job: Job }>('learn', req).then((r) => r.job),
  edit: async (id: string, track?: string): Promise<EditData> => {
    const res = await fetch(`${BASE}/edit?id=${encodeURIComponent(id)}${track ? '&track=' + encodeURIComponent(track) : ''}`, { credentials: 'same-origin' });
    const body = await res.json();
    if (!body.ok) throw Object.assign(new Error(body.error ?? `HTTP ${res.status}`), { relearn: !!body.relearn, measuring: !!body.measuring });
    return body as EditData;
  },
  editSpecUrl: (id: string, layer: string, track?: string) => `${BASE}/edit-spec?id=${encodeURIComponent(id)}&layer=${layer}${track ? '&track=' + encodeURIComponent(track) : ''}`,
  editAudioUrl: (id: string, name: Stem | 'accomp' | 'phrase', key: number, track?: string) => `${BASE}/edit-audio?id=${encodeURIComponent(id)}&name=${name}&key=${key}${track ? '&track=' + encodeURIComponent(track) : ''}`,
  editPhrase: (id: string, start: number, end: number, f0: string, key: number, ops?: import('../editor').EditOp[], track?: string) => post<{ start: number; end: number; renderSec: number }>('edit-phrase', { id, start, end, f0, key, ...(ops ? { ops } : {}), ...(track ? { track } : {}) }),
  // 2026-12-22：edit-save 改为后台任务，立刻返回 { ok:true, started:true, jobId }；完成/失败在 /jobs 里看（kind="resing"）
  editSave: (id: string, f0: string, key: number, ops: import('../editor').EditOp[], second?: { f0: string; ops: import('../editor').EditOp[] }) => post<{ ok?: boolean; started?: boolean; jobId?: string; title?: string; sec?: number; editedAt?: number }>('edit-save', { id, f0, key, ops, ...(second ? { second } : {}) }),
  editAuto: (id: string, params?: Record<string, unknown>, track?: string) => post<{ ok: boolean; plan: string; report: any }>('edit-auto', { id, ...(params ? { params } : {}), ...(track ? { track } : {}) }),
  jobs: (after = 0, opts?: { claim?: boolean; origin?: string }) => get<{ jobs: Job[]; missing: string | null; boot?: number; commands: Array<{ id: number; type: 'play' | 'edited' | 'pause' | 'resume' | 'stop' | 'next' | 'prev' | 'seek' | 'volume'; songId?: string; value?: number; origin?: string }> }>(`jobs?after=${after}${opts?.claim ? '&claim=1' : ''}${opts?.origin ? '&origin=' + encodeURIComponent(opts.origin) : ''}`),
  cancel: (id: string) => post<{ ok: boolean }>('cancel', { id }),
  removeJob: (id: string) => post<{ ok: boolean }>('job-remove', { id }),
  /** M4-2：单节点重跑（对已学完且保留分步缓存的歌） */
  rerun: (id: string, step: string) => post<{ job: Job }>('rerun', { id, step }).then((r) => r.job),
  /** 2026-12-20：学歌分步缓存（work/）占用 + 一键清理 */
  cacheStats: () => get<{ bytes: number; count: number; limitBytes: number; keep: number; songs: Array<{ id: string; bytes: number }> }>('cache'),
  cacheClear: () => post<{ freedBytes: number; removed: string[]; bytes: number; count: number }>('cache-clear', {}),
  /** 2026-12-22：整理旧歌中间产物（最新 1 首保留完整；旧歌只留成品/歌词/封面/伴奏/干声） */
  cacheTidy: () => post<{ ok: boolean; freedBytes: number; removedWork: string[]; slimmed: Array<{ id: string; freedBytes: number; removed: string[] }>; bytes: number; count: number }>('cache-tidy', {}),
  openSongDir: (id: string) => post<{ ok: boolean; dir?: string }>('open-song-dir', { id }),
  /** 2027-01-01：作品卡导出——后端直接写到软件导出文件夹（<dataDir>/exports/），返回真实保存路径；不再走浏览器下载 */
  exportSong: (id: string, kind: 'audio' | 'cover') => post<{ ok: boolean; kind: string; name: string; path: string; dir: string; size: number }>('export', { id, kind }),
  /** 打开插件数据目录下的某个文件夹（如导出文件夹） */
  revealPath: (path: string) => post<{ ok: boolean; path?: string }>('reveal', { path }),
  songDelete: (id: string) => post<{ ok: boolean }>('song-delete', { id }),
  songSlim: (id: string) => post<{ ok: boolean; removed?: number }>('song-slim', { id }),
  /** add a local audio file to the library as an original track (no processing) */
  songImport: (file: string, title?: string) => post<{ ok: boolean; id: string }>('song-import', { file, title }),
  /** two-track cover: a vocal track + an accompaniment, only conversion and mixing (no separation) */
  twoTrack: (b: { vocals: string; inst: string; title: string; key?: number }) => post<{ ok: boolean; id: string }>('two-track', b),
  twoTrackStatus: (id: string) => get<{ state: string; label?: string; error?: string }>(`two-track-status?id=${encodeURIComponent(id)}`),
  browse: (path?: string) => get<BrowseList>(`browse?path=${encodeURIComponent(path ?? '')}`),
  imgUrl: (u: string) => `${BASE}/img?u=${encodeURIComponent(u)}`,
  assetUrl: (name: string) => `${BASE}/asset?name=${encodeURIComponent(name)}`,
  /** 2026-12-24：接入审核与调用记录 */
  access: () => get<{ clients: AccessClient[] }>('access').then((r) => r.clients),
  accessLog: () => get<{ records: AccessRecord[] }>('access/log').then((r) => r.records),
  accessSet: (id: string, status: 'approved' | 'blocked') => post<{ ok: boolean }>('access/set', { id, status }),
};
