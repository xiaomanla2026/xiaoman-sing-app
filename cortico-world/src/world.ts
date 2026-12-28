/**
 * 小满的歌 World：把「小满的歌」桌面软件（0.4.3）接进 Coopanion。
 *
 * 2026-12-20 同步：不再走旧独立服务的 /api/sing、/api/job、/api/file，
 * 改走桌面软件 0.4.3 的 /api/dsh-xiaoman-cover/*（studio / library / search / learn / jobs / audio），
 * 和 AstrBot / QQ 点歌插件调的是同一套接口。软件按自己当前生效的参数（配方、混音、音高、音色）执行，
 * 这里只读取并在回复里带上当前参数，不另存一份默认值。
 */
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import type { Language } from 'cortico/core/language.ts';
import type { Logger, ToolDef, ToolOutcome, World, WorldHost, WorldWebUiDecl } from 'cortico/core/types.ts';
import { XIAOMAN_DEFAULTS, XIAOMAN_ID, worldConfigGroup, worldLabel, type XiaomanConfigSection } from './config.ts';
import { XIAOMAN_TOOL_DECLS } from './tools.ts';

/** 2026-12-24 接入审核：读小满的歌 access.json 里「coopanion」这个接入的凭据（同机 dataDir）；旧版软件/没有文件就不带。 */
function accessHeaders(): Record<string, string> {
  try {
    const root = process.env.XIAOMAN_HOME || process.env.DSH_HOME || join(homedir(), '.dsh');
    const dd = process.env.XIAOMAN_DATA_DIR || process.env.XIAOMAN_SING_HOME || process.env.DSH_SING_HOME || join(root, 'dsh-xiaoman-cover');
    const j = JSON.parse(readFileSync(join(dd, 'access.json'), 'utf8'));
    const c = (j.clients || []).find((x: any) => x && x.id === 'coopanion' && x.token);
    if (c) return { 'x-xiaoman-client': 'coopanion', 'x-xiaoman-token': String(c.token) };
  } catch { /* 还没生成 access.json：不带 */ }
  return {};
}

export interface XiaomanWorldOptions {
  cfg: XiaomanConfigSection;
  dataDir: string;
  log?: Logger;
}

/**
 * 2026-12-24：本地无损优先（与 QQ 点歌 localAudio / AstrBot _local_audio 同一套规则）。
 * 曲库目录沿用同机 QQ 点歌插件 settings.json 的 localDirs（一份曲库配置多处共用）；按文件名像歌名匹配，最多翻 4 层，取名字最短的。
 */
const AUDIO_EXT = /\.(flac|wav|mp3|m4a|ogg|aac|ape)$/i;
function flatName(s: string): string {
  // 2026-12-24：去掉空白和连字符等分隔符 → 「张靓颖 光芒」也能对上「张靓颖-光芒.flac」
  return String(s || '').replace(/\s+/g, '').replace(/[-_·'’]/g, '').toLowerCase();
}
function localAudioDirs(cfg?: { localDirs?: string }): string[] {
  // 2026-12-28：本地无损曲库目录只读 Cortico 自己的设置（worlds.xiaoman-sing.localDirs，逗号分隔）；
  // 留空 = 不找本地无损库（新歌直接搜 B 站）。不再读别的插件/软件目录里的设置文件。
  return String((cfg && cfg.localDirs) || '').split(/[\s,，;；]+/).map((x) => x.trim()).filter(Boolean)
}
function localAudioList(dirs: string[], want: string, depth = 0): string[] {
  const q = flatName(want);
  if (!q || !dirs.length) return [];
  const found: string[] = [];
  for (const d of dirs) {
    let names: string[] = [];
    try { names = readdirSync(d); } catch { continue; }
    for (const name of names) {
      const p = join(d, name);
      let isDir = false;
      try { isDir = statSync(p).isDirectory(); } catch { continue; }
      if (isDir) {
        if (depth < 4) for (const sub of localAudioList([p], want, depth + 1)) found.push(sub);
        continue;
      }
      if (!AUDIO_EXT.test(name)) continue;
      const stem = flatName(name.replace(/\.[^.]+$/, ''));
      if (stem === q || stem.includes(q) || q.includes(stem)) found.push(p);
    }
  }
  // 去重 + 排序（文件名最短优先；同长按路径）
  const uniq = Array.from(new Set(found));
  uniq.sort((a, b) => basename(a).length - basename(b).length || a.localeCompare(b));
  return uniq;
}

/** 2026-12-24：给「多首同名歌」的候选列表猜个歌手名用于展示（文件名「歌手-歌名.flac」或所在目录名「137 F.I.R. - F.I.R. 2004」）。 */
function guessArtist(p: string): string {
  const stem = basename(p).replace(/\.[^.]+$/, '');
  for (const sep of ['-', '–', '—', '_']) {
    const i = stem.indexOf(sep);
    if (i > 0) {
      const a = stem.slice(0, i).replace(/^\d+[\s.]*/, '').trim();
      if (a && a.length <= 20) return a;
      break;
    }
  }
  const parts = p.split(/[\\/]/);
  const dir = parts.length >= 2 ? parts[parts.length - 2] : '';
  const d = dir.replace(/^\d+[\s._]*/, '');
  const head = d.split(' - ')[0].trim();
  if (head && head.length <= 20 && !/[\[\]()（）]/.test(head) && !/群|公众号|合集|合辑/.test(head)) return head;
  return '';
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

/** 2026-12-24：Coopanion 自己不会播放 world 返回的音频附件（界面只把 image/* 画缩略图，音频只当附件/文字），
 *  所以成品由 world 在这台电脑上真的放出来：写临时 mp3 → 新开一个隐藏 PowerShell，走 Windows 自带的 MCI（winmm mciSendString）。
 *  新歌先停上一首；播完自动关设备、退出、删临时文件。只支持 Windows（Coopanion 扩展本身也只声明 win32）。 */
let currentPlayer: { pid?: number; file: string } | null = null;
const MCI_PLAY_PS = [
  "$ErrorActionPreference='SilentlyContinue'",
  "Add-Type -Namespace Win32 -Name Mci -MemberDefinition @'",
  '[DllImport("winmm.dll", CharSet=CharSet.Unicode)] public static extern int mciSendString(string command, System.Text.StringBuilder returnValue, int returnLength, System.IntPtr hwndCallback);',
  "'@",
  "$f=$env:XM_PLAY_FILE",
  "$rc=[Win32.Mci]::mciSendString(('open \"'+$f+'\" alias xm'),$null,0,[IntPtr]::Zero)",
  "if($rc -ne 0){ exit 1 }",
  "[Win32.Mci]::mciSendString('play xm',$null,0,[IntPtr]::Zero) | Out-Null",
  "$sb=New-Object System.Text.StringBuilder 64",
  "while($true){ Start-Sleep -Milliseconds 400; [Win32.Mci]::mciSendString('status xm mode',$sb,64,[IntPtr]::Zero) | Out-Null; if($sb.ToString() -ne 'playing'){ break } }",
  "[Win32.Mci]::mciSendString('close xm',$null,0,[IntPtr]::Zero) | Out-Null",
].join('\n');

function playAudioOnPc(mp3: Uint8Array): boolean {
  if (process.platform !== 'win32' || !mp3 || mp3.length < 1024) return false;
  try {
    if (currentPlayer) {
      try { if (currentPlayer.pid) process.kill(currentPlayer.pid); } catch { /* 已经放完了 */ }
      try { rmSync(currentPlayer.file, { force: true }); } catch { /* ignore */ }
      currentPlayer = null;
    }
    const file = join(tmpdir(), `xm-coopanion-${Date.now()}.mp3`);
    writeFileSync(file, Buffer.from(mp3));
    const enc = Buffer.from(MCI_PLAY_PS, 'utf16le').toString('base64');
    const p = spawn('powershell.exe', ['-NoProfile', '-WindowStyle', 'Hidden', '-ExecutionPolicy', 'Bypass', '-EncodedCommand', enc], {
      windowsHide: true, stdio: 'ignore', env: { ...process.env, XM_PLAY_FILE: file },
    });
    currentPlayer = { pid: p.pid, file };
    p.on('exit', () => {
      if (currentPlayer && currentPlayer.pid === p.pid) currentPlayer = null;
      try { rmSync(file, { force: true }); } catch { /* ignore */ }
    });
    p.on('error', () => { try { rmSync(file, { force: true }); } catch { /* ignore */ } });
    p.unref?.();
    return true;
  } catch {
    return false;
  }
}

/** 找软件自带的 ffmpeg（Coopanion 进程的 PATH 里通常没有 ffmpeg；找不到再退回 PATH）。
 *  2026-12-28：Linux 一键准备装的是 engine/bin/ffmpeg（无 .exe）、Windows 是 ffmpeg.exe —— 两个都找，平台对应的排前面。 */
function ffmpegCandidates(): string[] {
  const out: string[] = [];
  const names = process.platform === 'win32' ? ['ffmpeg.exe', 'ffmpeg'] : ['ffmpeg', 'ffmpeg.exe'];
  try {
    const root = process.env.XIAOMAN_HOME || process.env.DSH_HOME || join(homedir(), '.dsh');
    const dd = process.env.XIAOMAN_DATA_DIR || process.env.XIAOMAN_SING_HOME || process.env.DSH_SING_HOME || join(root, 'dsh-xiaoman-cover');
    const dirs = [join(dd, 'engine', 'bin'), join(homedir(), '.dsh', 'dsh-xiaoman-cover', 'engine', 'bin')];
    for (const dir of dirs) {
      for (const n of names) {
        const c = join(dir, n);
        if (existsSync(c) && !out.includes(c)) out.push(c);
      }
    }
  } catch { /* ignore */ }
  out.push('ffmpeg', 'ffmpeg.exe');
  return out;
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
    for (const ff of ffmpegCandidates()) {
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
  /** 2026-12-28：每首歌最近一次成功点歌（开始学/已学直发）的时间，用于同歌冷却（和 DSH「小满的 QQ」一致） */
  private lastAt = new Map<string, number>();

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

  /** 2026-12-24：Coopanion 的「小满的歌」页加上「点歌设置」面板——和 DSH 的 QQ 点歌设置、AstrBot 的点歌设置
   *  是同一个意思（三个点歌插件各自的设置页）。面板实现见 src/webui-client.ts（打包成 dist/webui.js），
   *  这里声明面板 id + 数据面 invoke（load 返回当前软件地址/最长等待）+ 配置组（保存走 ctx.setConfig）。
   *  之前那条「打开小满的歌界面」的 links 去掉了：这个页面只是点歌插件的设置页，不是软件本体界面。 */
  webUi(language: Language = 'zh'): WorldWebUiDecl {
    const zh = String(language || 'zh').toLowerCase().startsWith('zh');
    const base = String(this.opts.cfg.serverUrl || XIAOMAN_DEFAULTS().serverUrl).replace(/\/+$/, '');
    return {
      label: worldLabel(language),
      lamps: [{ label: 'SING', state: this.stopped ? 'offline' : 'online', hint: base }],
      // 2026-12-28：去掉自定义「点歌设置」面板——它和框架根据 config.ts schema 自动生成的「配置」页完全重复；现在只保留「配置」页
      promptDocs: [],
      config: [worldConfigGroup(language)],
    };
  }

  /** 「点歌设置」面板的数据面：load 返回当前生效的软件地址、学一首最多等多久（保存由面板走框架的 ctx.setConfig）。 */
  private webuiInvoke(panel: string, method: string, _args: unknown[]): Promise<unknown> {
    if (panel === 'settings' && method === 'load') {
      const d = XIAOMAN_DEFAULTS();
      const cfg: any = this.opts.cfg || {};
      const wait = Number(cfg.maxWaitMinutes);
      return Promise.resolve({
        serverUrl: String(cfg.serverUrl || d.serverUrl),
        maxWaitMinutes: Number.isFinite(wait) && wait >= 1 && wait <= 60 ? Math.round(wait) : d.maxWaitMinutes,
        localDirs: String(cfg.localDirs || ''),
      });
    }
    return Promise.resolve({ ok: true });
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
    const wantOriginal = args.original === true || args.original === 'true' || args.original === 1;
    const choiceRaw = typeof args.choice === 'string' || typeof args.choice === 'number' ? String(args.choice).trim() : '';
    const base = this.opts.cfg.serverUrl.replace(/\/+$/, '') + BASE;
    const getJson = async (path: string, timeoutMs = 15000): Promise<any> => {
      const r = await fetch(`${base}/${path}`, { signal: AbortSignal.timeout(timeoutMs) });
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      return r.json();
    };
    const sendAudio = async (id: string, title: string, extra: string): Promise<ToolOutcome> => {
      // 2026-12-24：直接播放已有成品也过接入审核并留痕（/access/serve；旧版软件没有这个接口 404 就照常放）
      try {
        const sr0 = await fetch(`${base}/access/serve`, {
          method: 'POST', headers: { 'Content-Type': 'application/json', ...accessHeaders() },
          body: JSON.stringify({ songId: id, title }), signal: AbortSignal.timeout(15000),
        });
        if (sr0.status === 403) {
          const j0: any = await sr0.json().catch(() => null);
          return { text: `放不了《${title}》：${j0?.error || '接入没有获批准'}`, failed: true };
        }
      } catch { /* 网络/旧版异常：不影响放歌 */ }
      const ar = await fetch(`${base}/audio?id=${encodeURIComponent(id)}`);
      if (!ar.ok) return { text: `《${title}》音频下载失败（HTTP ${ar.status}）。`, failed: true };
      const raw = new Uint8Array(await ar.arrayBuffer());
      const b = await audioBlob(raw, ar.headers.get('content-type') || '', title);
      // 2026-12-24：真的在这台电脑上放出来（只播 mp3；没转成 mp3 就如实说没放）
      const played = b.ext === 'mp3' ? playAudioOnPc(b.bytes) : false;
      return {
        text: `唱好了：《${title}》。${extra}${played ? '成品已经在这台电脑上放出来了，直接听就好。' : '（这台电脑上没能自动播放，成品在下面的音频附件里。）'}若现在在 QQ 群/私聊聊天，请用 qq_send（voice=true）把这段音频发到当前会话。`,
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
      // 2026-12-28 同步 DSH：放原曲（放歌/放原曲 X）走 original=true，不学、不搜、不进冷却
      if (wantOriginal) return await this.playOriginal(query, choiceRaw, base, pLine);
      // 同歌冷却：同一首 cooldownMin 分钟内不能重复点（默认 30，0 = 不限）；通过后立刻记时间，防连点
      const cdMin = Number(this.opts.cfg.cooldownMin ?? 30) || 0;
      const cdKey = norm(query) || query;
      if (cdMin > 0) {
        const last = this.lastAt.get(cdKey) || 0;
        if (Date.now() - last < cdMin * 60_000) return { text: `《${query}》刚唱过，等会儿再点` };
      }
      // 注意：冷却时间不能在这里记——候选列表（还没学）不算点过歌；在「已学直发成功 / 学歌接单」时才记

      // 2) 歌库已有：直接出成品
      const target = norm(query);
      try {
        const lb = await getJson('library');
        const hit = (lb.songs || []).find((s: any) => {
          if (s.kind === 'original') return false;
          const t = norm(s.title);
          return !!t && !!target && (t === target || (t.length >= 3 && target.includes(t)) || (target.length >= 3 && t.includes(target)));
        });
        if (hit) { this.lastAt.set(cdKey, Date.now()); return await sendAudio(String(hit.id), String(hit.title || query), `（歌库已有）${pLine}。`); }
      } catch { /* 查库失败就照常去搜 */ }

      // 3) 2026-12-24：本地无损优先（与 QQ / AstrBot 同一套规则）；本地有就用本地音源学，没有才去 B 站搜
      let learnBody: Record<string, unknown> | null = null;
      let title = query;
      let localCands: string[] = [];
      try { localCands = localAudioList(localAudioDirs(this.opts.cfg), query); } catch { localCands = []; }
      let localFile: string | null = localCands.length === 1 ? localCands[0] : null;
      if (localCands.length > 1) {
        // 2026-12-24：本地有多首同名歌（如《光芒》有 F.I.R. 和张靓颖两个版本）→ 不替用户挑，列出来让 Coo 问；
        // 用户选定后再带 choice（编号或歌手名）调一次 xiaoman_sing，再学那一首。
        if (choiceRaw) {
          const c = choiceRaw.replace(/^#/, '');
          if (/^\d+$/.test(c)) {
            const idx = Number(c) - 1;
            if (idx >= 0 && idx < localCands.length) localFile = localCands[idx];
          }
          if (!localFile) {
            const cq = flatName(c);
            const hitsC = localCands.filter((p) => flatName(basename(p)).includes(cq) || flatName(guessArtist(p)).includes(cq));
            if (hitsC.length === 1) localFile = hitsC[0];
          }
        }
        if (!localFile) {
          const lines = localCands.map((p, i) => `  ${i + 1}. ${guessArtist(p) || '未知歌手'} —— ${basename(p)}`);
          return { text: `本地曲库里有 ${localCands.length} 首「${query}」：\n${lines.join('\n')}\n先别学——把这几首告诉用户，问清楚要哪一个；用户选定后再调用一次 xiaoman_sing（query 不变，choice 填编号或歌手名/文件名关键字）。` };
        }
      }
      if (localFile) {
        learnBody = { file: localFile, title: query, artist: '', autoplay: false, origin: { via: 'coopanion' } };
      } else {
        // 3b) 搜歌：挑最像的一首（标题命中查询词 + 时长合理）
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
        // 2026-12-28 同步 DSH：搜到多个版本先列出来让用户选（candidateCount，默认 4），选定后带 choice 再调
        let hit = good[0].h;
        {
          const candN = Math.min(10, Math.max(1, Number(this.opts.cfg.candidateCount ?? 4) || 4));
          const pool = good.filter((g) => g.s > 0).slice(0, Math.max(2, candN));
          if (pool.length >= 2) {
            if (choiceRaw) {
              const c = choiceRaw.replace(/^#/, '');
              let pick: typeof pool[number] | null = null;
              if (/^\d+$/.test(c)) {
                const idx = Number(c) - 1;
                if (idx >= 0 && idx < pool.length) pick = pool[idx];
              }
              if (!pick) {
                const cq = norm(c);
                const m = pool.filter((g) => norm(g.h.title).includes(cq) || norm(g.h.up || g.h.author || '').includes(cq));
                if (m.length === 1) pick = m[0];
              }
              if (!pick) {
                return { text: `这 ${pool.length} 个里没有你说「${choiceRaw}」的那个。回数字选，或者说「唱 新歌名」重新点。\n` + pool.map((g, i) => `${i + 1}. ${g.h.title || '（无标题）'}（${g.h.up || g.h.author || '未知'}）`).join('\n') };
              }
              hit = pick.h;
            } else {
              const lines = pool.map((g, i) => `  ${i + 1}. ${g.h.title || '（无标题）'}（${g.h.up || g.h.author || '未知'} · ${Math.floor(Number(g.h.durationSec ?? g.h.duration ?? 0) / 60)}:${String(Math.floor(Number(g.h.durationSec ?? g.h.duration ?? 0) % 60)).padStart(2, '0')}）`);
              return { text: `《${query}》找到 ${pool.length} 个版本，回数字选一个：\n${lines.join('\n')}
先别学——把列表告诉用户，问清楚要哪一个（编号或歌手/版本关键字），用户选定后再调用 xiaoman_sing（query 不变，choice 填编号或关键字）。如果用户说「都不学/算了」，就回复好、不学。` };
            }
          }
        }
        title = String(hit.title || query);
        learnBody = { bvid: hit.bvid, page: hit.page || 1, title, artist: hit.up || hit.author || '', autoplay: false, origin: { via: 'coopanion' } };
      }

      // 4) 开始学（参数全部用软件当前设置）
      let lr: any;
      try {
        lr = await (await fetch(`${base}/learn`, {
          method: 'POST', headers: { 'Content-Type': 'application/json', ...accessHeaders() },
          body: JSON.stringify(learnBody),
          signal: AbortSignal.timeout(60000),
        })).json();
      } catch (e) {
        return { text: `学歌请求失败：${e instanceof Error ? e.message : String(e)}`, failed: true };
      }
      if (!lr || !lr.ok) return { text: `学不了：${lr?.error || '软件没接单'}`, failed: true };
      this.lastAt.set(cdKey, Date.now());   // 开始学了才记冷却（和 DSH 一致：候选期间不拦选版本）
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

  /** 2026-12-28 同步 DSH「放歌/放原曲」：只放原曲，不学、不搜。本地无损库（localDirs）优先 → 软件歌库里的原曲 → 没有就提示。 */
  private async playOriginal(query: string, choiceRaw: string, base: string, pLine: string): Promise<ToolOutcome> {
    const dirs = localAudioDirs(this.opts.cfg);
    let cands: string[] = [];
    try { cands = localAudioList(dirs, query); } catch { cands = []; }
    let localFile: string | null = cands.length === 1 ? cands[0] : null;
    if (cands.length > 1) {
      if (choiceRaw) {
        const c = choiceRaw.replace(/^#/, '');
        if (/^\d+$/.test(c)) {
          const idx = Number(c) - 1;
          if (idx >= 0 && idx < cands.length) localFile = cands[idx];
        }
        if (!localFile) {
          const cq = flatName(c);
          const hitsC = cands.filter((p) => flatName(basename(p)).includes(cq) || flatName(guessArtist(p)).includes(cq));
          if (hitsC.length === 1) localFile = hitsC[0];
        }
      }
      if (!localFile) {
        const lines = cands.map((p, i) => `  ${i + 1}. ${guessArtist(p) || '未知歌手'} —— ${basename(p)}`);
        return { text: `本地曲库里有 ${cands.length} 首「${query}」：\n${lines.join('\n')}\n先问用户要放哪一首；用户选定后再调用 xiaoman_sing（query 不变，choice 填编号或歌手/文件名关键字，original 仍为 true）。` };
      }
    }
    if (localFile) {
      const ext = (localFile.split('.').pop() || 'flac').toLowerCase();
      const mime: Record<string, string> = { flac: 'audio/flac', mp3: 'audio/mpeg', wav: 'audio/wav', m4a: 'audio/mp4', ogg: 'audio/ogg', aac: 'audio/aac', ape: 'audio/ape' };
      const title = basename(localFile).replace(/\.[^.]+$/, '');
      try {
        const bytes = new Uint8Array(readFileSync(localFile));
        return { text: `放原曲《${title}》（本地无损）。如果当前在 QQ 群/私聊里聊天，请用 qq_send 把这段音频发到当前会话（原曲较长，建议 voice=false 当文件发）。`, blobs: [{ bytes, mime: mime[ext] || 'audio/mpeg', name: `${title}.${ext}`, fallbackText: `（原曲《${title}》，${ext}）` }] };
      } catch (e) {
        return { text: `本地无损文件读不出来：${e instanceof Error ? e.message : String(e)}`, failed: true };
      }
    }
    // 软件歌库里的原曲（学过的歌带 original）
    try {
      const lb: any = await (await fetch(`${base}/library`, { signal: AbortSignal.timeout(15000) })).json();
      const target = norm(query);
      const hit = (lb.songs || []).find((s: any) => s.kind === 'original' && norm(s.title) && (norm(s.title) === target || (norm(s.title).length >= 3 && target.includes(norm(s.title))) || (target.length >= 3 && norm(s.title).includes(target))));
      if (hit) {
        const ar = await fetch(`${base}/audio?id=${encodeURIComponent(String(hit.id))}`);
        if (ar.ok) {
          const raw = new Uint8Array(await ar.arrayBuffer());
          const b = await audioBlob(raw, ar.headers.get('content-type') || '', String(hit.title || query));
          const title = String(hit.title || query);
          return { text: `放原曲《${title}》。如果当前在 QQ 群/私聊里聊天，请用 qq_send 把这段音频发到当前会话（原曲较长，建议 voice=false 当文件发）。`, blobs: [{ bytes: b.bytes, mime: b.mime, name: `${title}.${b.ext}`, fallbackText: `（原曲《${title}》，${b.ext}）` }] };
        }
      }
    } catch { /* 查库失败就当没有 */ }
    return { text: `歌库里没有《${query}》的原曲。想听的话说「唱 ${query}」，学完唱给你。` };
  }
}
