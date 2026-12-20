/**
 * 小满的歌 World：把「小满的歌」桌面软件（0.4.3）接进 Coopanion。
 *
 * 2026-12-20 同步：不再走旧独立服务的 /api/sing、/api/job、/api/file，
 * 改走桌面软件 0.4.3 的 /api/dsh-xiaoman-cover/*（studio / library / search / learn / jobs / audio），
 * 和 AstrBot / QQ 点歌插件调的是同一套接口。软件按自己当前生效的参数（配方、混音、音高、音色）执行，
 * 这里只读取并在回复里带上当前参数，不另存一份默认值。
 */
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { Language } from 'cortico/core/language.ts';
import type { Logger, ToolDef, ToolOutcome, World, WorldHost, WorldWebUiDecl } from 'cortico/core/types.ts';
import { XIAOMAN_ID, worldLabel, type XiaomanConfigSection } from './config.ts';
import { XIAOMAN_TOOL_DECLS } from './tools.ts';

export interface XiaomanWorldOptions {
  cfg: XiaomanConfigSection;
  dataDir: string;
  log?: Logger;
}

const BASE = '/api/dsh-xiaoman-cover';
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const POLL_MS = 5000;

type SongHit = { bvid?: string; page?: number; title?: string; up?: string; author?: string; durationSec?: number; duration?: number; views?: number };
type Job = { id?: string; title?: string; state?: string; label?: string; reason?: string; error?: string; durationSec?: number; progress?: number; worker?: string; nodes?: unknown[] };
type Params = {
  recipe?: { id?: string; name?: string; use?: { steps?: Array<string | { id?: string }> } };
  harmonyMix?: number; accompanimentMix?: number;
  pitchEngine?: string; separatorEngine?: string; lyricsEngine?: string;
  voice?: string | null; voiceName?: string | null;
  voices?: Array<{ id?: string; name?: string }>;
};

const norm = (v: unknown) => String(v ?? '').replace(/[《》【】\[\]()（）\-_·!！?？,，.。:：'"“”‘’\s]/g, '').toLowerCase();

/** 把软件 /studio 的当前参数压成一句话（与 QQ/AstrBot 插件及软件 UI 同源）。 */
function paramsLine(p: Params): string {
  const steps = p.recipe?.use?.steps ?? [];
  const ids = steps.map((x) => (typeof x === 'string' ? x : x?.id ?? '')).filter(Boolean);
  const fmt = (n: unknown) => (typeof n === 'number' && Number.isFinite(n) ? String(Math.round(n * 100) / 100) : '—');
  const voiceName = p.voiceName || (p.voices ?? []).find((v) => v.id === p.voice)?.name || p.voice || '默认音色';
  return `软件当前参数：${p.recipe?.name || '默认配方'}（${ids.length} 步）· 音色 ${voiceName}`
    + ` · 和声 ${fmt(p.harmonyMix)} / 伴奏 ${fmt(p.accompanimentMix)}`
    + ` · 音高 ${String(p.pitchEngine || '—').toUpperCase()} · 分离 ${String(p.separatorEngine || '—').toUpperCase()}`;
}

function runConvert(ffmpeg: string, args: string[]): Promise<boolean> {
  return new Promise((resolve) => {
    let done = false;
    const finish = (ok: boolean) => { if (!done) { done = true; resolve(ok); } };
    try {
      const p = spawn(ffmpeg, args, { windowsHide: true, stdio: 'ignore' });
      const timer = setTimeout(() => { try { p.kill(); } catch { /* ignore */ } finish(false); }, 120_000);
      p.on('error', () => { clearTimeout(timer); finish(false); });
      p.on('exit', (code) => { clearTimeout(timer); finish(code === 0); });
    } catch { finish(false); }
  });
}

/** 把软件 /audio 返回的成品字节整理成 QQ/模型好用的格式：0.4.3 默认无损 flac；有 ffmpeg 就转 320k mp3，没有就保留 flac 并如实标 mime/文件名。 */
async function audioBlob(bytes: Uint8Array, contentType: string, title: string): Promise<{ bytes: Uint8Array; mime: string; ext: string }> {
  const magic = bytes.length >= 4 ? String.fromCharCode(...Array.from(bytes.subarray(0, 4))) : '';
  const ct = (contentType || '').toLowerCase();
  const isFlac = magic === 'fLaC' || ct.includes('flac');
  if (!isFlac) {
    const isWav = magic === 'RIFF' || ct.includes('wav');
    return { bytes, mime: isWav ? 'audio/wav' : 'audio/mpeg', ext: isWav ? 'wav' : 'mp3' };
  }
  // 无损 → mp3（临时文件，转完即删）
  let dir = '';
  try {
    dir = mkdtempSync(join(tmpdir(), 'xiaoman-send-'));
    const src = join(dir, 'song.flac');
    const dst = join(dir, 'song.mp3');
    writeFileSync(src, Buffer.from(bytes));
    for (const ff of ['ffmpeg', 'ffmpeg.exe']) {
      const ok = await runConvert(ff, ['-y', '-hide_banner', '-loglevel', 'error', '-i', src, '-c:a', 'libmp3lame', '-b:a', '320k', dst]);
      if (ok && existsSync(dst)) {
        const mp3 = new Uint8Array(readFileSync(dst));
        if (mp3.length > 1024) return { bytes: mp3, mime: 'audio/mpeg', ext: 'mp3' };
      }
    }
  } catch { /* 转换失败就按 flac 发 */ }
  finally { if (dir) { try { rmSync(dir, { recursive: true, force: true }); } catch { /* ignore */ } } }
  return { bytes, mime: 'audio/flac', ext: 'flac' };
}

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

  /** 点歌：0.4.3 桌面软件 API：studio 检查就绪/读参数 → 歌库已有直接用 → search → learn → jobs 轮询 → audio。 */
  private async sing(args: Record<string, unknown>): Promise<ToolOutcome> {
    const query = typeof args.query === 'string' ? args.query.trim() : '';
    if (!query) return { text: '没给歌名：要唱什么？', failed: true };
    const base = this.opts.cfg.serverUrl.replace(/\/+$/, '') + BASE;
    const getJson = async (path: string, timeoutMs = 15000): Promise<any> => {
      const r = await fetch(`${base}/${path}`, { signal: AbortSignal.timeout(timeoutMs) });
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      return r.json();
    };
    const sendAudio = async (id: string, title: string, extra: string): Promise<ToolOutcome> => {
      const ar = await fetch(`${base}/audio?id=${encodeURIComponent(id)}`);
      if (!ar.ok) return { text: `《${title}》音频下载失败（HTTP ${ar.status}）。`, failed: true };
      const raw = new Uint8Array(await ar.arrayBuffer());
      const b = await audioBlob(raw, ar.headers.get('content-type') || '', title);
      return {
        text: `唱好了：《${title}》。${extra}若现在在 QQ 群/私聊聊天，请用 qq_send（voice=true）把这段音频发到当前会话。`,
        blobs: [{ bytes: b.bytes, mime: b.mime, name: `${title}.${b.ext}`, fallbackText: `（小满唱的成品，${b.ext}）` }],
      };
    };
    try {
      // 1) 软件状态 + 当前参数
      let st: any;
      try { st = await getJson('studio', 8000); } catch (e) {
        return { text: `连不上小满的歌（${this.opts.cfg.serverUrl}）：${e instanceof Error ? e.message : String(e)}。先打开「小满的歌」软件再试。`, failed: true };
      }
      if (!st || !st.ok) return { text: `点歌失败：${st?.error || '软件没有响应'}。先确认「小满的歌」开着。`, failed: true };
      if (!st.ready) {
        const needs = (st.needs || []).map((x: any) => `· ${x.name}（${Math.round((x.bytes || 0) / 1e8) / 10} GB）`).join('\n');
        return { text: `软件开着一键准备还没完成：\n${needs}\n让主人打开「小满的歌 → 更多 → 设置（学歌配置）」点「一键准备」后再点。`, failed: true };
      }
      const pLine = paramsLine(st as Params);

      // 2) 歌库已有：直接出成品
      const target = norm(query);
      try {
        const lb = await getJson('library');
        const hit = (lb.songs || []).find((s: any) => {
          if (s.kind === 'original') return false;
          const t = norm(s.title);
          return !!t && !!target && (t === target || (t.length >= 3 && target.includes(t)) || (target.length >= 3 && t.includes(target)));
        });
        if (hit) return await sendAudio(String(hit.id), String(hit.title || query), `（歌库已有）${pLine}。`);
      } catch { /* 查库失败就照常去搜 */ }

      // 3) 搜歌：挑最像的一首（标题命中查询词 + 时长合理）
      let hits: SongHit[] = [];
      try {
        const sr = await (await fetch(`${base}/search`, {
          method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ q: query }), signal: AbortSignal.timeout(45000),
        })).json() as { ok?: boolean; hits?: SongHit[]; error?: string };
        hits = (sr.hits || []).filter((h) => !!h.bvid);
      } catch (e) {
        return { text: `搜歌失败：${e instanceof Error ? e.message : String(e)}`, failed: true };
      }
      const tokens = query.split(/\s+/).filter(Boolean);
      const score = (h: SongHit): number => {
        const t = norm(h.title);
        let sc = 0;
        for (const tk of tokens) if (tk && t.includes(norm(tk))) sc += 2;
        if (norm(h.title).includes(target)) sc += 3;
        if (/伴奏|纯音乐|instrumental|karaoke|教学|翻唱/.test(String(h.title || ''))) sc -= 3;
        const d = Number(h.durationSec ?? h.duration ?? 0);
        if (d >= 120 && d <= 420) sc += 1;
        return sc;
      };
      const good = hits.map((h) => ({ h, s: score(h) })).sort((a, b) => b.s - a.s);
      if (!good.length || good[0].s <= 0) {
        return { text: `没搜到像「${query}」的歌${hits[0]?.title ? `（最接近的是《${hits[0].title}》）` : ''}。说「唱 歌名 歌手」更准。`, failed: true };
      }
      const hit = good[0].h;
      const title = String(hit.title || query);

      // 4) 开始学（参数全部用软件当前设置）
      let lr: any;
      try {
        lr = await (await fetch(`${base}/learn`, {
          method: 'POST', headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ bvid: hit.bvid, page: hit.page || 1, title, artist: hit.up || hit.author || '', autoplay: false }),
          signal: AbortSignal.timeout(60000),
        })).json();
      } catch (e) {
        return { text: `学歌请求失败：${e instanceof Error ? e.message : String(e)}`, failed: true };
      }
      if (!lr || !lr.ok) return { text: `学不了：${lr?.error || '软件没接单'}`, failed: true };
      const job0: Job = lr.job || {};
      const jid = String(job0.id || '');
      let job: Job = job0;
      if (job0.state !== 'done') {
        const deadline = Date.now() + Math.min(60, Math.max(1, this.opts.cfg.maxWaitMinutes)) * 60_000;
        let last = job0.label || '';
        let seen = false;
        while (Date.now() < deadline && !this.stopped) {
          await sleep(POLL_MS);
          try {
            const jr = await getJson('jobs');
            const found = (jr.jobs || []).find((j: Job) => String(j.id) === jid);
            if (!found) {
              if (seen) return { text: '任务丢了（软件可能重启过），重新点一次「唱 ' + query + '」。', failed: true };
              continue;
            }
            seen = true;
            job = found;
            last = found.label || last;
            if (found.state === 'failed') return { text: `学歌失败：${found.reason || found.error || '未知错误'}`, failed: true };
            if (found.state === 'done') break;
          } catch { /* 软件忙/短暂断开就再等一轮 */ }
        }
        if (job.state !== 'done') return { text: `还在学（${last || '队列中'}），学完会放进歌库。` };
      }

      // 5) 取成品（done；若换声失败标签会提示原唱）
      const doneTitle = job.title || title;
      const warn = job.label && /原唱|失败/.test(job.label) && !/重唱/.test(job.label) ? `（${job.label}）` : '';
      return await sendAudio(jid || doneTitle, doneTitle, `${warn}${pLine}。`);
    } catch (e) {
      return {
        text: `连不上小满的歌（${this.opts.cfg.serverUrl}）：${e instanceof Error ? e.message : String(e)}。先打开软件再试。`,
        failed: true,
      };
    }
  }
}
