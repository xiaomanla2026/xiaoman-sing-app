/**
 * Song learning: one song at a time (there is only one GPU), the rest queue up.
 * One song = fetch audio from Bilibili → run assets/sing/prepare.py (separation, vocal extraction, dereverb, lyrics alignment, pitch correction, key detection, quality check, voice conversion to her voice, mixing)
 * → song.json and mix.mp3 appear in <library>/<BV>-p<part>/, and the song is in the library.
 * prepare.py prints one JSON line per finished step; progress and the step name are forwarded to the page verbatim. If learning fails (quality check fails), prepare.py states the reason, shown to the user verbatim.
 *
 * Learns locally by default; if remote (user@host:port) is filled in settings, send the audio over to learn on that machine, then fetch the song package back.
 */

import { cleanTitle } from './library';
import { downloadYoutube } from './youtube';
import { spawn, type ChildProcess } from 'node:child_process';
import { appendFileSync, closeSync, copyFileSync, createWriteStream, existsSync, mkdirSync, openSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { constants, setPriority, totalmem } from 'node:os';
import { dirname, join } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import type { Bili } from './bili';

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
  /** M4-2：单节点重跑任务——对哪首歌、从哪个节点起重算 */
  rerun?: { songId: string; step: string };
}

export interface LearnRequest {
  /** learn from Bilibili: BV number */
  bvid?: string;
  /** learn from a local file: absolute path (wav/mp3/flac/m4a all work; ffmpeg converts to one format) */
  file?: string;
  /** learn from YouTube: video id */
  ytId?: string;
  page?: number;
  title: string;
  artist?: string;
  autoplay?: boolean;
  session?: string;
  relearn?: boolean;
}

export interface LearnerOptions {
  /** learned songs go here (library directory) */
  songsDir: string;
  /** keep recent learning records */
  stateFile: string;
  /** assets/sing/prepare.py */
  script: string;
  maxSec(): number;
  /** what's still missing for learning (environment not installed, models not downloaded, no voice...); null = can learn */
  check(): Promise<string | null>;
  /** what to run to learn this one: recipe mode generates the config on the fly and writes it into out; manual mode uses the Python and sing.json from settings */
  plan(out: string): Promise<Plan>;
  onChange(): void;
}

export interface Plan {
  python: string;
  config: string;
  /** null = auto key detection */
  key: number | null;
  /** learn on another machine: user@host:port; empty = local */
  remote: string;
  env: NodeJS.ProcessEnv;
  /** which recipe was used (recorded in the learning record) */
  recipe: string;
}

/** name and progress share of each step (based on measured time: separation 15, vocal extraction 30, dereverb 13, lyrics 36, pitch correction 30, voice conversion 13, analysis 2, mixing 6 seconds) */
const STEPS: Array<{ step: string; label: string; weight: number }> = [
  { step: 'download', label: '去 B 站取这首歌', weight: 3 },
  { step: 'separate', label: '把人声和伴奏分开', weight: 11 },
  { step: 'karaoke', label: '找出主唱', weight: 21 },
  { step: 'dereverb', label: '擦干净人声', weight: 9 },
  { step: 'gate', label: '确认是一首歌', weight: 1 },
  { step: 'pitch', label: '听准每个音', weight: 20 },
  { step: 'key', label: '找适合她的调', weight: 1 },
  { step: 'quality', label: '检查学得好不好', weight: 1 },
  { step: 'convert', label: '换成她的声音', weight: 9 },
  { step: 'analyze', label: '找节拍', weight: 1 },
  { step: 'mix', label: '混音', weight: 4 },
  // 2026-11-30 21:30: lyrics moved to the end — once mixing is done the result is complete; lyrics only affect the word PV inside the plugin page
  { step: 'lyrics', label: '对歌词（成品已出来）', weight: 4 },
];
const TOTAL = STEPS.reduce((s, x) => s + x.weight, 0);

/** 取歌这一步按来源显示：本地文件 / YouTube / B 站（默认）。 */
export function fetchStepLabel(job?: { file?: string; ytId?: string }): string {
  if (job?.file) return '读取本地音源';
  if (job?.ytId) return '去 YouTube 取这首歌';
  return STEPS[0].label;
}
const LEARN_TIMEOUT_MS = 25 * 60_000;

/** 2026-12-03: PolarFormer+PoPE once grew to 44 GB and froze Windows; never let a learn child do that again. Cap at 60% of physical RAM, clamped to 6-24 GB. */
function learnMemLimitMb(): number {
  const totalMb = Math.round(totalmem() / (1024 * 1024));
  return Math.max(6 * 1024, Math.min(24 * 1024, Math.round(totalMb * 0.6)));
}

function watchMemory(child: ChildProcess, onOver: (mb: number) => void): () => void {
  if (process.platform !== 'win32' || !child.pid) return () => {};
  const pid = String(child.pid);
  const timer = setInterval(() => {
    const ps = spawn('tasklist', ['/FI', 'PID eq ' + pid, '/FO', 'CSV', '/NH'], { windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] });
    let buf = '';
    ps.stdout?.setEncoding('utf8').on('data', (c: string) => { buf += c; });
    ps.on('error', () => {});
    ps.on('close', () => {
      const m = /"([0-9,]+) K"/.exec(buf);
      const mb = m ? Number(m[1].replace(/,/g, '')) / 1024 : 0;
      if (mb >= learnMemLimitMb()) onOver(mb);
    });
  }, 10_000);
  return () => clearInterval(timer);
}

/** stop a learning process: on Windows child.kill() only kills python itself, and the ffmpeg / msst child processes stay in the background eating the GPU for nothing; only taskkill /T uproots them. */
function killTree(child: ChildProcess): void {
  try {
    if (process.platform === 'win32' && child.pid) {
      spawn('taskkill', ['/pid', String(child.pid), '/T', '/F'], { windowsHide: true, stdio: 'ignore' });
      return;
    }
    child.kill();
  } catch {
    child.kill();
  }
}
const KEEP_FINISHED = 30;

/** one line of prepare.py → overall progress and the next step's name; unknown lines return null */
export function stepProgress(line: { step?: string; state?: string }, job?: { file?: string; ytId?: string }): { progress: number; label: string } | null {
  const at = STEPS.findIndex((s) => s.step === line.step);
  if (at < 0 || !line.state) return null;
  const passed = STEPS.slice(0, at).reduce((sum, s) => sum + s.weight, 0);
  const finished = line.state === 'done' || line.state === 'cached' || line.state === 'skipped' || line.state === 'report';
  return {
    progress: (passed + (finished ? STEPS[at].weight : STEPS[at].weight * 0.15)) / TOTAL,
    label: finished ? STEPS[at + 1]?.label ?? '收尾' : (at === 0 ? fetchStepLabel(job) : STEPS[at].label),
  };
}

function run(command: string, args: string[]): Promise<void> {
  return new Promise((resolve, reject) => {
    const child = spawn(command, args, { stdio: ['ignore', 'ignore', 'pipe'], windowsHide: true });
    let tail = '';
    child.stderr.setEncoding('utf8').on('data', (c: string) => { tail = (tail + c).slice(-300); });
    child.on('error', reject);
    child.on('close', (code) => (code === 0 ? resolve() : reject(new Error(`${command} 失败（${code}）：${tail.trim().slice(-200)}`))));
  });
}

export class Learner {
  jobs: Job[] = [];
  /** notification when one song finishes or fails (the AI tools use it to tell the session that asked) */
  readonly ended = new Set<(job: Job) => void>();
  private stopRunning: (() => void) | null = null;
  private busy = false;

  constructor(private readonly bili: Bili, private readonly options: LearnerOptions) {
    mkdirSync(options.songsDir, { recursive: true });
    try {
      const saved = JSON.parse(readFileSync(options.stateFile, 'utf8')) as Job[];
      // 2026-12-03: do NOT re-queue unfinished jobs. A crash/OOM loop used to restart itself on every DSH launch and freeze Windows again.
      this.jobs = saved.map((j) => (j.state === 'running' ? { ...j, state: 'failed' as const, label: '上次没跑完', reason: '上次学歌被中断（重启或崩溃），没有自动续跑；点「重学」再来一次' } : j));
    } catch { /* first run */ }
    void this.next();
  }


  private save(): void {
    try { writeFileSync(this.options.stateFile, JSON.stringify(this.jobs, null, 1)); } catch { /* failing to save doesn't affect learning */ }
    this.options.onChange();
  }

  private patch(job: Job, p: Partial<Job>): void {
    // progress only moves forward: after lyrics moved to the end, mix's 0.99 would be pushed back by lyrics' 0.96
    if (typeof p.progress === 'number' && typeof job.progress === 'number') {
      p = { ...p, progress: Math.max(job.progress, p.progress) };
    }
    Object.assign(job, p);
    this.save();
  }

  learn(req: LearnRequest): Job {
    const page = Math.max(1, Math.floor(req.page ?? 1));
    // 2026-11-29 fork: support learning from local files (file gives an absolute path), id slugged from the file name
    const file = req.file
      ? String(req.file).trim().replace(/^["'“”‘’]+|["'“”‘’]+$/g, '').trim()
      : '';
    const slug = file ? file.replace(/^.*[\\/]/, '').replace(/\.[^.]+$/, '').replace(/[^\w\u4e00-\u9fa5-]+/g, '-').slice(0, 48) || '本地歌曲' : '';
    const id = file ? `local-${slug}` : `${req.bvid ?? ''}-p${page}`;
    const active = this.jobs.find((j) => j.id === id && (j.state === 'queued' || j.state === 'running'));
    if (active) {
      if (req.autoplay) active.autoplay = true;
      if (req.session) active.session = req.session;
      return active;
    }
    this.jobs = this.jobs.filter((j) => j.id !== id);
    const job: Job = {
      id, bvid: req.bvid ?? '', page, ...(file ? { file } : {}), title: cleanTitle((req.title ?? '').trim()).slice(0, 60) || (file ? slug : req.bvid ?? ''), artist: (req.artist ?? '').trim().slice(0, 40), who: '', cover: '',
      state: 'queued', label: '排队中', progress: 0, autoplay: req.autoplay ?? true, ...(req.session ? { session: req.session } : {}), ...(req.relearn ? { relearn: true } : {}), queuedAt: Date.now(),
    };
    this.jobs.push(job);
    const finished = this.jobs.filter((j) => j.state === 'done' || j.state === 'failed');
    if (finished.length > KEEP_FINISHED) {
      const drop = new Set(finished.slice(0, finished.length - KEEP_FINISHED));
      this.jobs = this.jobs.filter((j) => !drop.has(j));
    }
    this.save();
    void this.next();
    return job;
  }

  /** cancel: remove queued ones directly, stop the one being learned */
  cancel(id: string): boolean {
    const job = this.jobs.find((j) => j.id === id);
    if (!job) return false;
    if (job.state === 'queued') {
      this.jobs = this.jobs.filter((j) => j !== job);
      this.save();
      return true;
    }
    if (job.state === 'running') {
      this.patch(job, { reason: '取消了' });
      this.stopRunning?.();
      return true;
    }
    this.jobs = this.jobs.filter((j) => j !== job);
    this.save();
    return true;
  }

  /** remove one finished job record (right-click → 删除); running/queued ones must be cancelled first */
  remove(id: string): boolean {
    const job = this.jobs.find((j) => j.id === id);
    if (!job) return false;
    if (job.state === 'running' || job.state === 'queued') return false;
    this.jobs = this.jobs.filter((j) => j !== job);
    this.save();
    return true;
  }

  close(): void {
    this.stopRunning?.();
  }

  private async next(): Promise<void> {
    if (this.busy) return;
    const job = this.jobs.find((j) => j.state === 'queued');
    if (!job) return;
    this.busy = true;
    this.patch(job, { state: 'running', startedAt: Date.now(), label: fetchStepLabel(job), progress: 0, reason: undefined });
    try {
      await this.work(job);
      this.patch(job, { state: 'done', progress: 1, label: '学会了', endedAt: Date.now() });
    } catch (err) {
      const e = err as Error & { skipped?: boolean };
      if (e.skipped) {
        // this song was learned before: don't relearn, but say so clearly so the user doesn't think it was just learned
        this.patch(job, { state: 'done', progress: 1, label: e.message, reason: undefined, endedAt: Date.now() });
      } else {
        this.patch(job, { state: 'failed', reason: job.reason === '取消了' ? '取消了' : e.message, endedAt: Date.now() });
      }
    } finally {
      this.busy = false;
      this.stopRunning = null;
      for (const listener of this.ended) {
        try { listener(job); } catch { /* a failed notification doesn't affect learning the next song */ }
      }
      void this.next();
    }
  }

  private async work(job: Job): Promise<void> {
    const lack = await this.options.check();
    if (lack) throw new Error(lack);
    const final = join(this.options.songsDir, job.id);
    const learned = existsSync(join(final, 'song.json')) && (existsSync(join(final, 'mix.mp3')) || existsSync(join(final, 'mix.flac')));
    if (learned && !job.relearn) throw Object.assign(new Error('这首以前学过，没重学（要重学就跟我说「重学」）'), { skipped: true }); // already learned
    // relearn: learn into the adjacent .relearn-<id> first (the library doesn't list dot-prefixed directories), then swap out the old one; if learning fails the old one remains
    const out = learned ? join(this.options.songsDir, `.relearn-${job.id}`) : final;
    if (learned) rmSync(out, { recursive: true, force: true });
    const maxSec = this.options.maxSec();
    mkdirSync(out, { recursive: true });
    // 先拿 plan：YouTube 下载要用学歌环境的 python（recipe 模式在这生成配置，放在下载前不影响结果）
    const plan = await this.options.plan(out);
    const audio = job.ytId ? join(out, 'source.wav') : join(out, 'source.m4a');
    let meta: { title: string; artist: string; source: string; who: string };
    let lossless = false;
    if (job.file) {
      // 2026-11-29 fork: local files (wav/mp3/flac/m4a all work; ffmpeg converts later)
      if (!existsSync(job.file)) throw new Error(`找不到这个文件：${job.file}`);
      // 本地无损源：成品也存无损（flac），MP3 只在 QQ 点歌侧需要时再转
      lossless = /\\.(flac|wav|ape|aiff)$/i.test(job.file);
      this.patch(job, { who: '本地', cover: '' });
      if (!existsSync(audio)) copyFileSync(job.file, audio);
      meta = { title: job.title, artist: job.artist, source: job.file, who: '本地' };
    } else if (job.ytId) {
      // YouTube：用学歌环境里的 yt-dlp 搜/下，下载成 44.1k wav 再走同一条链路
      if (!existsSync(audio)) {
        await downloadYoutube(plan.python, job.ytId, dirname(audio), 'source');
      }
      meta = { title: job.title, artist: job.artist, source: 'https://www.youtube.com/watch?v=' + job.ytId, who: 'YouTube' };
    } else {
      const info = await this.bili.info(job.bvid);
      if (!info) throw new Error('B 站上找不到这个视频（可能删了或者要登录才能看）');
      const part = info.parts.find((p) => p.page === job.page) ?? info.parts[0];
      if (!part) throw new Error('这个视频没有可以播放的分 P');
      this.patch(job, { who: info.up, cover: info.cover });
      if (part.durationSec > maxSec) throw new Error(`这首有 ${Math.round(part.durationSec / 60)} 分钟，太长了（最长 ${Math.round(maxSec / 60)} 分钟）`);
      if (!existsSync(audio)) {
        const src = await this.bili.audio(job.bvid, part.cid);
        if (!src) throw new Error('B 站没给这个视频的音频');
        const res = await fetch(src.url, { headers: src.headers, signal: AbortSignal.timeout(120_000) });
        if (!res.ok || !res.body) throw new Error(`音频下载失败（${res.status}）`);
        await pipeline(Readable.fromWeb(res.body as import('node:stream/web').ReadableStream), createWriteStream(`${audio}.part`));
        renameSync(`${audio}.part`, audio);
      }
      meta = { title: job.title, artist: job.artist, source: `https://www.bilibili.com/video/${job.bvid}?p=${part.page}`, who: info.up };
    }
    this.patch(job, { progress: 3 / TOTAL, label: STEPS[1].label });
    if (plan.remote) await this.prepareRemote(job, out, audio, meta, plan, maxSec);
    else {
      await this.runPrepare(job, plan.python, [this.options.script, '--config', plan.config, '--audio', audio, '--out', out,
        '--title', meta.title, '--artist', meta.artist, '--source', meta.source, '--who', meta.who, '--max-sec', String(maxSec), '--no-lyrics',
        '--out-format', lossless ? 'flac' : 'mp3',
        ...(plan.key !== null ? ['--key', String(plan.key)] : [])], plan.env);
    }
    rmSync(audio, { force: true });
    if (!existsSync(join(out, 'song.json')) || (!existsSync(join(out, 'mix.mp3')) && !existsSync(join(out, 'mix.flac')))) throw new Error('学完了却没有生成歌曲文件');
    if (out !== final) {
      for (const name of readdirSync(out)) {
        rmSync(join(final, name), { recursive: true, force: true });
        renameSync(join(out, name), join(final, name));
      }
      rmSync(out, { recursive: true, force: true });
    }
    // 歌词不挡播放：换声混音完就算学完，歌词放到后台补（独立步骤，不算进学歌完成）
    try {
      // pythonw 没有控制台窗口：后台补歌词时不会闪黑窗
      const pyw = plan.python.replace(/python\.exe$/i, 'pythonw.exe');
      const exe = existsSync(pyw) ? pyw : plan.python;
      // --lyrics-only 需要 --audio（听词对时间用干声；没有干声就用原曲）
      const dryForLyr = join(final, 'edit', 'dry.flac');
      const srcForLyr = existsSync(dryForLyr) ? dryForLyr : join(final, 'orig.mp3');
      const logPath = join(this.options.songsDir, '..', 'lyrics-spawn.log');
      const logFd = openSync(logPath, 'a');
      // 重学时 plan.config 在临时 .relearn-<id> 里，歌换好之后那个目录就没了 —— 用最终目录里的 recipe.json
      const lyr = spawn(exe, [this.options.script, '--lyrics-only', '--config', join(final, 'recipe.json'), '--audio', srcForLyr, '--out', final,
        '--title', meta.title, '--artist', meta.artist], { stdio: ['ignore', logFd, logFd], windowsHide: true, detached: true, env: plan.env });
      lyr.on('error', (e) => { try { appendFileSync(logPath, new Date().toISOString() + ' spawn error ' + (e as Error).message + ' exe=' + exe + ' script=' + this.options.script + '\n'); } catch { /* 记不了日志就算了 */ } });
      lyr.on('exit', (code) => { try { appendFileSync(logPath, new Date().toISOString() + ' exit ' + String(code) + '\n'); } catch { /* 同上 */ } });
      lyr.unref();
    } catch (e) { try { appendFileSync(join(this.options.songsDir, '..', 'lyrics-spawn.log'), new Date().toISOString() + ' spawn threw ' + String(e) + ' script=' + this.options.script + '\n'); } catch { /* 同上 */ } }
  }

  /** 打开一首歌发现没有歌词：后台补一次（独立步骤，不算学歌完成；已经在补就不重复） */
  async fillLyrics(dir: string, title: string, artist: string): Promise<boolean> {
    const cfg = join(dir, 'recipe.json');
    if (!existsSync(cfg)) return false;
    const dry = join(dir, 'edit', 'dry.flac');
    const audio = existsSync(dry) ? dry : join(dir, 'orig.mp3');
    const plan = await this.options.plan(dir);
    const pyw = plan.python.replace(/python\.exe$/i, 'pythonw.exe');
    const exe = existsSync(pyw) ? pyw : plan.python;
    const ch = spawn(exe, [this.options.script, '--lyrics-only', '--config', cfg, '--audio', audio, '--out', dir,
      '--title', title, '--artist', artist], { stdio: 'ignore', windowsHide: true, detached: true, env: plan.env });
    ch.unref();
    return true;
  }

  /** send the audio over, run prepare.py on that machine (the same prepare.py must sit next to sing.json on that machine), and fetch the song package back */
  private async prepareRemote(job: Job, out: string, audio: string, meta: object, s: Plan, maxSec: number): Promise<void> {
    const at = s.remote.lastIndexOf(':');
    const host = at > 0 ? s.remote.slice(0, at) : s.remote, port = at > 0 ? s.remote.slice(at + 1) : '22';
    const ssh = ['-p', port, '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=15', host];
    const scp = ['-P', port, '-q', '-o', 'BatchMode=yes'];
    const dir = s.config.slice(0, s.config.lastIndexOf('/'));
    const root = `${dir}/jobs/dsh-xiaoman-cover-${job.id}`;
    writeFileSync(join(out, 'meta.json'), JSON.stringify(meta));
    await run('ssh', [...ssh, `mkdir -p ${root}`]);
    await run('scp', [...scp, audio, join(out, 'meta.json'), `${host}:${root}/`]);
    await this.runPrepare(job, 'ssh', [...ssh,
      `${s.python} ${dir}/prepare.py --config ${s.config} --audio ${root}/source.m4a --out ${root}/out --meta ${root}/meta.json --max-sec ${maxSec} --out-format ${lossless ? 'flac' : 'mp3'}${s.key !== null ? ` --key ${s.key}` : ''}`], s.env);
    await run('scp', [...scp, `${host}:${root}/out/song.json`, `${host}:${root}/out/${lossless ? 'mix.flac' : 'mix.mp3'}`, out]);
    rmSync(join(out, 'meta.json'), { force: true });
    await run('ssh', [...ssh, `rm -rf ${root}`]).catch(() => {});
  }

  private runPrepare(job: Job, command: string, args: string[], env: NodeJS.ProcessEnv): Promise<void> {
    return new Promise((resolve, reject) => {
      const child = spawn(command, args, { stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true, env });
      // low priority: don't compete with foreground (playback, DSH itself)
      try { if (child.pid) setPriority(child.pid, constants.priority.PRIORITY_BELOW_NORMAL); } catch { /* can't change it, never mind */ }
      let timedOut = false;
      const timer = setTimeout(() => { timedOut = true; killTree(child); }, LEARN_TIMEOUT_MS);
      this.stopRunning = () => killTree(child);
      let reason = '', tail = '', buffer = '', memOver = 0;
      const stopMem = watchMemory(child, (mb) => { memOver = Math.round(mb / 1024); killTree(child); });
      child.stdout.setEncoding('utf8').on('data', (chunk: string) => {
        buffer += chunk;
        const lines = buffer.split('\n');
        buffer = lines.pop() ?? '';
        for (const raw of lines) {
          try {
            const line = JSON.parse(raw) as { step?: string; state?: string; reason?: string };
            if (line.state === 'failed') reason = line.reason ?? '';
            const p = stepProgress(line, job);
            if (p) this.patch(job, p);
            // once the result (mix) is out, lyrics no longer matter: give out the "learned" perception first; lyrics only fill in the word PV
            if (line.step === 'mix' && line.state === 'done') this.patch(job, { label: '成品出来了，正在补歌词', progress: 0.99 });
          } catch { /* not a progress line */ }
        }
      });
      child.stderr.setEncoding('utf8').on('data', (c: string) => { tail = (tail + c).slice(-500); });
      child.on('error', (err) => { clearTimeout(timer); stopMem(); reject(err); });
      child.on('close', (code) => {
        clearTimeout(timer);
        stopMem();
        if (memOver) return reject(new Error('内存超限：学歌程序占用 ' + memOver + ' GB，已自动停下（这个配方不适合这台显卡，换「推荐」配方）'));
        if (code === 0) return resolve();
        if (timedOut) return reject(new Error('学得太久，停了（超过 25 分钟）'));
        const tailText = tail.trim();
        reject(new Error(reason || (code === null ? '学歌进程意外结束' : tailText
          ? `学歌程序出错（${code}）：${tailText.slice(-200)}`
          : `学歌程序出错（${code}），但没有错误输出——多半是显卡显存不够、进程被系统结束了。关掉别的占显存的程序（或换「推荐」配方）再试`)));
      });
    });
  }
}
