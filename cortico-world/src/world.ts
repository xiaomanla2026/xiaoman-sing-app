/**
 * 小满的歌 World：把「小满的歌」桌面软件接进 Coopanion。
 *
 * 工具 `xiaoman_sing`：模型说「唱 歌名」时调它 → 软件学歌（3-10 分钟）→
 * 学完把成品音频作为附件回给模型，或者只回一句「学好了，在歌库」。
 *
 * 软件本身（http://127.0.0.1:17890）负责分离、换声、混音；这个 world 只是 HTTP 客户端。
 */
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawn } from 'node:child_process';
import type { Language } from 'cortico/core/language.ts';
import type { Logger, ToolDef, ToolOutcome, World, WorldHost, WorldWebUiDecl } from 'cortico/core/types.ts';
import { XIAOMAN_ID, worldLabel, type XiaomanConfigSection } from './config.ts';
import { XIAOMAN_TOOL_DECLS } from './tools.ts';

export interface XiaomanWorldOptions {
  cfg: XiaomanConfigSection;
  dataDir: string;
  log?: Logger;
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** 把 mp3 写临时文件并在独立进程里用系统播放器放出来（不等播完，避免模型干等几分钟）。 */
function playMp3(bytes: Uint8Array, title: string): void {
  try {
    const dir = mkdtempSync(join(tmpdir(), 'xiaoman-play-'));
    const mp3 = join(dir, 'song.mp3');
    writeFileSync(mp3, Buffer.from(bytes));
    // 用系统默认播放器打开成品：用户看得到播放器（可暂停/停止），也不会像隐藏 PowerShell 那样被安全软件拦
    const child = spawn('cmd.exe', ['/c', 'start', '', mp3], { detached: true, stdio: 'ignore', windowsHide: true });
    child.unref();
  } catch {
    /* 播放失败不影响返回文本 */
  }
}
const POLL_MS = 5000;

export class XiaomanSingWorld implements World {
  readonly id = XIAOMAN_ID;
  private readonly opts: XiaomanWorldOptions;
  private host?: WorldHost;
  private stopped = false;

  constructor(opts: XiaomanWorldOptions) {
    this.opts = opts;
  }

  envPromptVars(): Record<string, string> {
    return { 'xiaoman.url': this.opts.cfg.serverUrl };
  }

  tools(): ToolDef[] {
    const decl = XIAOMAN_TOOL_DECLS[0];
    return [{ ...decl, handler: (args) => this.sing(args) }];
  }

  webUi(language: Language = 'zh'): WorldWebUiDecl {
    return {
      label: worldLabel(language),
      lamps: [{ label: 'SING', state: 'online', hint: this.opts.cfg.serverUrl }],
      panels: [],
      invoke: async () => ({ ok: true }),
      promptDocs: [],
      config: [],
    };
  }

  async start(host: WorldHost): Promise<void> {
    this.host = host;
  }

  async stop(): Promise<void> {
    this.stopped = true;
  }

  async ensureReady(): Promise<void> {
    /* 没有本地引擎要拉，只有外部软件 */
  }

  health(): { ready: boolean; detail?: string } {
    return { ready: !this.stopped, detail: this.opts.cfg.serverUrl };
  }

  /** 点歌：POST /api/sing，轮询 job，done 后取成品。 */
  private async sing(args: Record<string, unknown>): Promise<ToolOutcome> {
    const query = typeof args.query === 'string' ? args.query.trim() : '';
    if (!query) return { text: '没给歌名：要唱什么？', failed: true };
    const base = this.opts.cfg.serverUrl.replace(/\/+$/, '');
    try {
      const r = await fetch(`${base}/api/sing`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ query }),
      });
      const d = (await r.json()) as { jobId?: string; error?: string; state?: string; file?: string; title?: string };
      // 歌库已有：直接出成品，不用再学
      if (d.state === 'done' && d.file) {
        const title = d.title || query;
        const files = await fetch(`${base}/api/file/${d.file}`);
        const buf = new Uint8Array(await files.arrayBuffer());
        return {
          text: `唱好了：《${title}》（歌库已有），本机正在放。若现在在 QQ 群/私聊聊天，请用 qq_send（voice=true）把这段音频发到当前会话。`,
          blobs: [{ bytes: buf, mime: 'audio/mpeg', name: `${title}.mp3`, fallbackText: '（小满唱的成品，mp3）' }],
        };
      }
      if (!d.jobId) {
        return { text: `点歌失败：${d.error || '软件没有响应'}。先确认「小满的歌」开着。`, failed: true };
      }
      const deadline = Date.now() + Math.min(10, Math.max(1, this.opts.cfg.maxWaitMinutes)) * 60_000;
      let last = '';
      while (Date.now() < deadline && !this.stopped) {
        await sleep(POLL_MS);
        const jr = await fetch(`${base}/api/job/${d.jobId}`);
        if (!jr.ok) {
          return { text: `任务丢了（软件可能重启过），重新点一次「唱 ${query}」。`, failed: true };
        }
        const jd = (await jr.json()) as { job?: { state?: string; label?: string; title?: string; error?: string; id?: string } };
        const job = jd.job || {};
        if (!job.state) {
          return { text: `任务丢了（软件可能重启过），重新点一次「唱 ${query}」。`, failed: true };
        }
        last = job.label || last;
        if (job.state === 'done') {
          const title = job.title || query;
          const files = await fetch(`${base}/api/file/${job.id || d.jobId}`);
          const buf = new Uint8Array(await files.arrayBuffer());
            return {
            text: `唱好了：《${title}》，本机正在放。若现在在 QQ 群/私聊聊天，请用 qq_send（voice=true）把这段音频发到当前会话。`,
            blobs: [{
              bytes: buf,
              mime: 'audio/mpeg',
              name: `${title}.mp3`,
              fallbackText: '（小满唱的成品，mp3）',
            }],
          };
        }
        if (job.state === 'failed') {
          return { text: `学歌失败：${job.error || '未知错误'}`, failed: true };
        }
      }
      return { text: `还在学（${last || '队列中'}），学完会放进歌库。` };
    } catch (e) {
      return {
        text: `连不上小满的歌（${this.opts.cfg.serverUrl}）：${e instanceof Error ? e.message : String(e)}。先打开软件再试。`,
        failed: true,
      };
    }
  }
}
