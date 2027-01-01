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

/** 2026-12-25：「慎用」模型（catalog 标了 caution，或说明里带「慎用」）。只标灰/提示，不禁用、不下架——训练/研究时可能还要用 */
export const isCaution = (m: { desc?: string; caution?: unknown } | undefined | null): boolean =>
  !!m && (m.caution === true || /慎用/.test(String(m.desc ?? '')));
/** 下拉选项标灰用的 style（仍可选） */
export const optStyle = (m: { desc?: string; caution?: unknown }): { color: string } | undefined =>
  isCaution(m) ? { color: '#8a93a6' } : undefined;

export type PitchEngine = 'fcpe' | 'rmvpe' | 'swiftf0' | 'pesto' | 'pitchy-sing' | 'judge';
export const PITCH_ENGINES: Array<{ id: PitchEngine; label: string; note: string }> = [
  { id: 'judge', label: '三裁判 F0（默认）', note: '默认提取器：RMVPE + FCPE 先粗测，差 >300 音分时才由 SwiftF0、Pitchy-Sing、PESTO 三位裁判多数投票（裁判自己的音高不进结果）；首次用自动装依赖并下约 20MB Pitchy 模型。' },
  { id: 'rmvpe', label: 'RMVPE（稳）', note: '整体最稳、八度错少；一键准备会下 368MB 模型。可手动选。' },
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
  models: Array<{ id: string; step: string; name: string; note: string; license: string; desc?: string; caution?: boolean; installed: boolean; bytes: number; downloading?: { done: number; total: number }; error?: string; uvr6Model?: string; uvr6Method?: string }>;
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
  /** 对唱歌曲拆男女声：auto 自动判断 / on 开 / off 关 */
  duetMode?: 'auto' | 'on' | 'off';
  /** 对唱换声谁：female 女声 / male 男声 / both 两边都换（双小满） */
  duetTarget?: 'female' | 'male' | 'both';
  /** 对唱双音色：女声轨用哪个音色（voice id；空 = 跟随当前换声音色 voice） */
  duetVoiceFemale?: string;
  /** 对唱双音色：男声轨用哪个音色（voice id；空/缺省 = 官方男声 nansheng-tenor2，按需下载） */
  duetVoiceMale?: string;
  /** 2026-12-31：官方音色（默认女声 opencpop-专业女声 1500 步 / 男声 nansheng-tenor2）的安装与下载状态 */
  officialVoices?: {
    default: { id: string; name: string; installed: boolean; downloading?: { done: number; total: number; file?: string }; error?: string };
    male: { id: string; name: string; installed: boolean; downloading?: { done: number; total: number; file?: string }; error?: string };
    /** 2027-01-01：opencpop-专业女声（1500步） */
    female?: { id: string; name: string; installed: boolean; downloading?: { done: number; total: number; file?: string }; error?: string };
    /** 2027-01-01：货架「人声模型」清单（默认小满 / 专业女声 / 男声 / 社区 DDSP-SVC 6.3 音色）+ 下载状态 */
    voices?: Array<{
      id: string; name: string; desc?: string; license?: string; source?: string; official?: boolean; installed: boolean;
      bytes?: number; default?: boolean; male?: boolean; downloading?: { done: number; total: number; file?: string }; error?: string;
    }>;
  };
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
  /** 2026-12-30 0.4.8：设置页「AI 访问（MCP）」开关（默认关） */
  aiAccess?: boolean;
  /** 当前这份程序（xiaoman-rust-shell.exe）的完整路径，MCP 配置里的 command */
  mcpExe?: string;
}

export const gb = (b: number) => (b >= 1e9 ? (b / 1e9).toFixed(1) + ' GB' : Math.max(1, Math.round(b / 1e6)) + ' MB');
export const fmtSec = (n: number) => (n < 60 ? n + ' 秒' : Math.floor(n / 60) + ' 分 ' + (n % 60) + ' 秒');
