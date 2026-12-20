/** 学歌设置/训练子组件共享的接口与工具；不依赖 React。 */
import type { StepSchema } from '../../stepSchema';

export const BASE = '/api/dsh-xiaoman-cover';
export const post = (p: string, body: unknown) => fetch(BASE + '/' + p, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })
  .then(async (r) => { try { return await r.json(); } catch { return { ok: false, error: '接口返回异常（HTTP ' + r.status + '）' }; } })
  .catch((e) => ({ ok: false, error: String((e && e.message) || e || '连不上插件接口') }));

/** 模型名里带的「，204MB / （163MB）」只在没下载时才有意义；已安装时去掉，免得看着像还没下 */
export const cleanName = (n: string) => n
  .replace(/[（(]([^（）()]*?)[，,][0-9.]+\s*(?:MB|GB)\s*[）)]/gi, '（$1）')
  .replace(/[（(]\s*[0-9.]+\s*(?:MB|GB)\s*[）)]/gi, '')
  .replace(/\s+/g, ' ')
  .trim() || n;

export type PitchEngine = 'fcpe' | 'rmvpe' | 'swiftf0' | 'pesto' | 'pitchy-sing' | 'judge';
export const PITCH_ENGINES: Array<{ id: PitchEngine; label: string; note: string }> = [
  { id: 'rmvpe', label: 'RMVPE（稳，默认）', note: '整体最稳、八度错少；一键准备会下 368MB 模型。' },
  { id: 'judge', label: '三裁判 F0（实验，3 位裁判投票）', note: '默认 RMVPE；RMVPE 与 FCPE 差 >300 音分时，由 SwiftF0、Pitchy-Sing、PESTO 多数投票选一条；裁判不出音高。首次选用会自动装依赖并下 19.6MB Pitchy 模型。' },
  { id: 'fcpe', label: 'FCPE（快）', note: '速度快、模型随依赖包自带；部分歌高音转音会破音或有小瑕疵。' },
  { id: 'swiftf0', label: 'SwiftF0（又快又稳，实验）', note: '很小很快、抗噪好；多数歌干净，个别字后可能跟一点很短的尾音。' },
  { id: 'pesto', label: 'PESTO（低延迟，实验）', note: '为实时低延迟设计；离线精度一般，部分歌音色略暗。' },
  { id: 'pitchy-sing', label: 'Pitchy-Sing（歌声专用，实验）', note: '歌声模型（阈值 0.5）；部分歌好，另一些歌可能出怪音或跑调。' },
];

export interface StudioState {
  mode: 'recipe' | 'manual';
  ready: boolean;
  needs: Array<{ kind: string; id?: string; name: string; bytes?: number }>;
  preparing: boolean;
  prepareError: string | null;
  env: { ready: boolean; steps: Array<{ id: string; name: string; state: string; detail?: string; sec?: number }>; gpu: { name: string; memoryMB: number; vendor?: string } | null };
  recipe: { id: string; name: string; use: Record<string, unknown> };
  recipes: Array<{ id: string; name: string; note: string; use?: { separate: string; karaoke: string | null; dereverb: string | null; lyrics: string | null; pitch: boolean; key?: 'auto' | 'none' | number; opentune?: boolean; steps?: Array<{ id: string; params?: Record<string, string | number | boolean>; backend?: string }>; workflowLayout?: Record<string, { x: number; y: number }> } }>;
  models: Array<{ id: string; step: string; name: string; note: string; license: string; desc?: string; installed: boolean; bytes: number; downloading?: { done: number; total: number }; error?: string; uvr6Model?: string; uvr6Method?: string }>;
  voices: Array<{ id: string; name: string; index?: string }>;
  voice: string | null;
  /** 换声桥实际在用的 ckpt（可能和上面选的不一致） */
  bridgeCkpt?: string;
  /** 桥 ckpt 对应哪个声音（按文件大小认） */
  bridgeVoice?: string | null;
  mirror: boolean;
  paths: Record<string, string>;
  /** 留空时实际会用的默认路径（路径页直接填进输入框） */
  pathDefaults?: Record<string, string>;
  /** 换声用的音高提取器 */
  pitchEngine?: PitchEngine;
  /** 歌词听词线路：auto（默认，Qwen3-ASR 优先 Whisper 兜底）/ qwen / whisper */
  lyricsEngine?: 'auto' | 'qwen' | 'whisper';
  /** 第一遍分离的后端：msst 默认 / uvr6 实验 */
  separatorEngine?: 'msst' | 'uvr6';
  uvr6Model?: string;
  uvr6Method?: 'mdx' | 'vr' | 'demucs';
  uvr6KaraokeModel?: string;
  uvr6KaraokeMethod?: 'mdx' | 'vr' | 'demucs';
  uvr6DereverbModel?: string;
  uvr6DereverbMethod?: 'mdx' | 'vr' | 'demucs';
  uvr6EnsembleModels?: string[];
  uvr6EnsembleAlgorithm?: string;
  /** 当前 UVR6 模型目录里能用的模型（插件跑一次 list-models 得到） */
  uvrModels?: Array<{ name: string; method: string; use: 'separate' | 'karaoke' | 'dereverb' | 'other' }>;
  /** 伴唱（原曲和声）保留比例 */
  harmonyMix?: number;
  /** 伴奏相对人声的音量 */
  accompanimentMix?: number;
  /** 歌词实际走哪条线：Qwen3-ASR + 对齐器（首选）/ whisper.cpp / faster-whisper 兜底 */
  asr?: { route: 'qwen' | 'whisper-cpp' | 'faster-whisper'; missing?: string[] };
  /** 工作流步骤 schema（2026-12-20：随 /studio 返回，源头 assets/steps.json） */
  stepSchema?: StepSchema[];
}

export const gb = (b: number) => (b >= 1e9 ? (b / 1e9).toFixed(1) + ' GB' : Math.max(1, Math.round(b / 1e6)) + ' MB');
export const fmtSec = (n: number) => (n < 60 ? n + ' 秒' : Math.floor(n / 60) + ' 分 ' + (n % 60) + ' 秒');
