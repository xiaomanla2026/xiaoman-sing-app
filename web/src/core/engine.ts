/**
 * Player engine: a singleton living outside the page. Closing the panel or switching to chat keeps the song playing; coming back to the panel resumes the display.
 * One <audio> plays songs; on the first play a WebAudio analyser is hooked up to read low-frequency energy for the background and glow.
 */

import { api, type Job, type SongDetail, type SongSummary } from './api';
import { jobDoneKey } from './jobKeys';

export type Repeat = 'off' | 'all' | 'one';

export interface PlayerState {
  songs: SongSummary[];
  queue: string[];
  index: number;
  current: SongDetail | null;
  loading: boolean;
  playing: boolean;
  duration: number;
  volume: number;
  shuffle: boolean;
  repeat: Repeat;
  error: string | null;
  /** Learn jobs (currently learning, queued, recently finished) */
  jobs: Job[];
  /** What settings are still missing for learning; null = ready to learn */
  learnMissing: string | null;
  /** A toast (learned / failed) */
  toast: { id: number; text: string; songId?: string } | null;
  /** Request to open "learn settings" (clicked learn but not ready yet) */
  studioAsk: number;
  /** The song whose pitch editor should open */
  editing: string | null;
  /** Which song's pitch 大肥鱼 changed in the chat (refresh the pitch editor if it is open on that song) */
  edited: { songId: string; at: number } | null;
}

type Listener = () => void;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

function readVolume(): number {
  try {
    const v = Number(localStorage.getItem('dsh-xiaoman-cover.volume'));
    return Number.isFinite(v) && v > 0 ? clamp(v, 0, 1) : 0.8;
  } catch {
    return 0.8;
  }
}

class Engine {
  readonly audio: HTMLAudioElement;
  ctx: AudioContext | null = null;
  private analyser: AnalyserNode | null = null;
  private bins: Uint8Array<ArrayBuffer> | null = null;
  private listeners = new Set<Listener>();
  private loadSeq = 0;
  state: PlayerState = {
    songs: [], queue: [], index: -1, current: null, loading: false, playing: false,
    duration: 0, volume: readVolume(), shuffle: false, repeat: 'off', error: null,
    jobs: [], learnMissing: null, toast: null, studioAsk: 0, editing: null, edited: null,
  };
  private jobTimer = 0;
  /** 2026-12-20：/jobs 轮询单飞 + 飞行中被再次触发就本轮结束后立即补一次（避免并发响应互相覆盖、定时器叠加） */
  private pollBusy = false;
  private pollSoon = false;
  private seenDone = new Set<string>();
  private jobsLoaded = false;
  private lastCommand = -1;
  /** 2026-12-23 Batch 34：后端进程启动标识（服务重启后命令 id 从 1 重新开始，游标必须重置） */
  private svcBoot: number | null = null;
  /** 后续命令（stop/pause/next…）到来时作废还没落地的异步 play */
  private cmdSeq = 0;
  /** 正在执行来自 /jobs 的远端命令：此时不把 stop 再广播回后端，避免自己发给自己/循环 */
  private remoteCmd = false;
  private toastTimer = 0;
  /** Fetch the whole song as a blob before playing: streaming audio often ignores seeks, a blob can always scrub */
  private blobUrl: string | null = null;
  /** Two panel instances (two windows/tabs) each have a player, and playing both means double audio: whoever starts first holds it, and newcomers yield when they receive it */
  private ch: BroadcastChannel | null = null;
  private tabId = Math.random().toString(36).slice(2);

  constructor() {
    this.audio = new Audio();
    this.audio.preload = 'auto';
    this.audio.volume = this.state.volume;
    this.audio.addEventListener('play', () => { this.set({ playing: true }); this.claim('play'); });
    this.audio.addEventListener('pause', () => this.set({ playing: false }));
    this.audio.addEventListener('durationchange', () => this.set({ duration: this.audio.duration || this.state.current?.durationSec || 0 }));
    this.audio.addEventListener('ended', () => this.onEnded());
    this.audio.addEventListener('error', () => {
      if (this.state.current) this.set({ error: '这首放不出来（音频读不到）', playing: false });
    });
    try {
      this.ch = new BroadcastChannel('dsh-xiaoman-cover.player');
      this.ch.onmessage = (ev: MessageEvent) => {
        const m = ev.data as { type?: string; from?: string } | null;
        if (!m || m.from === this.tabId) return;
        // another instance is playing (or was stopped): yield here too so the two players never sound at once
        if ((m.type === 'play' || m.type === 'stop') && !this.audio.paused) {
          this.audio.pause();
          this.set({ playing: false });
        }
      };
    } catch {
      this.ch = null;
    }
    // 系统媒体控制（媒体键 / 托盘媒体面板）：窗口收托盘时也能暂停、切歌、拖进度
    if (typeof navigator !== 'undefined' && 'mediaSession' in navigator) {
      try {
        const ms = navigator.mediaSession;
        const set = (action: MediaSessionAction, fn: MediaSessionActionHandler) => { try { ms.setActionHandler(action, fn); } catch { /* unsupported */ } };
        set('play', () => this.toggle());
        set('pause', () => this.pause());
        set('stop', () => this.stop());
        set('previoustrack', () => this.step(-1));
        set('nexttrack', () => this.step(1));
        set('seekbackward', () => this.seek(this.time - 10));
        set('seekforward', () => this.seek(this.time + 10));
      } catch { /* ignore */ }
    }
  }

  private claim(type: 'play' | 'stop'): void {
    try { this.ch?.postMessage({ type, from: this.tabId, at: Date.now() }); } catch { /* ignore it if unsupported */ }
  }

  /** Learn status: poll every 1.5 s while something is learning, every 8 s otherwise */
  private pollJobs = async (): Promise<void> => {
    if (this.pollBusy) { this.pollSoon = true; return; }
    this.pollBusy = true;
    clearTimeout(this.jobTimer);
    try {
      // 2026-12-23 Batch 45（P1-1）：首轮（lastCommand<0）不发 claim —— 否则这一轮按设计跳过执行，却已在服务端把待播命令标成已领，别人再也拿不到（刷新/新开页面时点歌没声音）。
      let skip = this.lastCommand < 0;
      let after = Math.max(0, this.lastCommand);
      type JobsResp = Awaited<ReturnType<typeof api.jobs>>;
      let resp: JobsResp = await api.jobs(after, { claim: !skip, origin: this.tabId });
      if (this.svcBoot !== null && resp.boot !== undefined && resp.boot !== this.svcBoot) {
        // 服务换了进程：命令 id 从 1 重新开始。清空已见完成事件（不弹旧 toast），重新按 after=0 拉新进程的命令；
        // 这些命令是重启后新发的，正常执行（不再走「首轮只记录」的丢弃逻辑）。
        this.seenDone.clear();
        this.jobsLoaded = false;
        this.svcBoot = resp.boot;
        if (after > 0) resp = await api.jobs(0, { claim: true, origin: this.tabId });
        this.lastCommand = 0;
        skip = false;
      } else if (resp.boot !== undefined) {
        this.svcBoot = resp.boot;
      }
      if (this.lastCommand < 0) this.lastCommand = 0;
      const { jobs, missing, commands } = resp;
      for (const c of commands) {
        if (!skip) this.runCommand(c);
        this.lastCommand = Math.max(this.lastCommand, c.id);
      }
      // 2026-12-20：按 id+endedAt 判完成事件（重跑/重学沿用歌曲 id，只按 id 会漏掉第二次完成 → 不刷新/不提示/不自动播放）
      const doneKey = (j: Job) => jobDoneKey(j);
      const isFresh = (j: Job) => !this.seenDone.has(doneKey(j));
      // 2026-12-23 Batch 45：重唱（kind=resing）与单节点重跑（j.rerun）不是「学了一首新歌」——分开提示，不自动播放、不当作学会。
      const fresh = jobs.filter((j) => j.state === 'done' && j.kind !== 'resing' && !(j as { rerun?: unknown }).rerun && isFresh(j));
      const resingDone = jobs.filter((j) => j.state === 'done' && j.kind === 'resing' && isFresh(j));
      const rerunDone = jobs.filter((j) => j.state === 'done' && j.kind !== 'resing' && !!(j as { rerun?: unknown }).rerun && isFresh(j));
      // 只提示「刚刚」失败的：jobs.json 里躺着的历史失败记录不该每次打开页面又弹一遍
      const now = Date.now();
      const recent = (j: Job) => now - Number((j as { endedAt?: number }).endedAt ?? 0) < 10 * 60_000;
      const failed = jobs.filter((j) => j.state === 'failed' && j.kind !== 'resing' && !(j as { rerun?: unknown }).rerun && recent(j) && isFresh(j));
      const resingFailed = jobs.filter((j) => j.state === 'failed' && j.kind === 'resing' && recent(j) && isFresh(j));
      const rerunFailed = jobs.filter((j) => j.state === 'failed' && j.kind !== 'resing' && !!(j as { rerun?: unknown }).rerun && recent(j) && isFresh(j));
      for (const j of [...fresh, ...resingDone, ...rerunDone, ...failed, ...resingFailed, ...rerunFailed]) this.seenDone.add(doneKey(j));
      this.set({ jobs, learnMissing: missing });
      // the first fetch is old history; do not show a toast
      if (this.jobsLoaded) {
        for (const j of failed) this.notify(`《${j.title}》没学成：${j.reason ?? ''}`);
        for (const j of resingFailed) this.notify(`《${j.title}》重唱没成：${j.reason ?? ''}`);
        for (const j of rerunFailed) this.notify(`《${j.title}》重跑没成：${j.reason ?? ''}`);
        for (const j of resingDone) this.notify(`《${j.title}》重唱好了`);
        for (const j of rerunDone) this.notify(`《${j.title}》重跑完成`);
        if (fresh.length || resingDone.length || rerunDone.length) await this.refresh();
        if (fresh.length) {
          const last = fresh[fresh.length - 1];
          if (last.autoplay) this.playLearned(last.id, last.title);
          else this.notify(`学会了《${last.title}》`, last.id);
        }
      }
      this.jobsLoaded = true;
    } catch { /* ask again next time */ } finally {
      this.pollBusy = false;
    }
    const active = this.state.jobs.some((j) => j.state === 'running' || j.state === 'queued');
    clearTimeout(this.jobTimer);
    // 正在出声时也保持 1.5s 轮询：另一个窗口/页面（桌面版 ↔ DSH 页面不同源，BroadcastChannel 传不过去）点的停止才能很快传过来
    this.jobTimer = window.setTimeout(this.pollJobs, active || !this.audio.paused ? 1500 : 8000);
    if (this.pollSoon) { this.pollSoon = false; clearTimeout(this.jobTimer); this.jobTimer = 0; void this.pollJobs(); }
  };

  notify(text: string, songId?: string): void {
    const id = Date.now();
    this.set({ toast: { id, text, ...(songId ? { songId } : {}) } });
    // 提示会自己消失：6 秒后清掉；这期间又来了新提示就不动它
    window.clearTimeout(this.toastTimer);
    this.toastTimer = window.setTimeout(() => {
      if (this.getState().toast?.id === id) this.set({ toast: null });
    }, 6000);
  }

  /** Learned: play it right away if idle; otherwise queue it next and show a toast */
  private playLearned(id: string, title: string): void {
    if (!this.state.playing) {
      void this.playSong(id);
      this.notify(`学会了《${title}》，唱给你听`);
      return;
    }
    this.playNext(id);
    this.notify(`学会了《${title}》，这首放完就唱`, id);
  }

  /** Insert after the current song */
  playNext(id: string): void {
    const queue = this.state.queue.filter((x) => x !== id);
    const at = Math.max(0, queue.indexOf(this.state.queue[this.state.index]));
    queue.splice(at + 1, 0, id);
    this.set({ queue, index: at });
  }

  async learn(req: { bvid?: string; ytId?: string; file?: string; page?: number; title: string; artist?: string; relearn?: boolean }): Promise<boolean> {
    try {
      await api.learn({ ...req, autoplay: true });
      this.notify(`开始学《${req.title}》`);
      void this.pollJobs();
      return true;
    } catch (err) {
      const msg = (err as Error).message;
      // not ready yet: just open learn settings, where one-click prepare lives
      if (/还没准备好|还没有她的声音|还缺模型/.test(msg)) this.set({ studioAsk: Date.now() });
      this.notify(msg);
      return false;
    }
  }

  openStudio(): void {
    this.set({ studioAsk: Date.now() });
  }

  /** 清除播放/歌库错误提示（用户点掉错误横幅） */
  clearError(): void {
    if (this.state.error) this.set({ error: null });
  }

  /** This "open learn settings" request has been handled: without clearing it the panel would pop up again on the next plugin remount */
  consumeStudioAsk(): void {
    if (this.state.studioAsk) this.set({ studioAsk: 0 });
  }

  /** 2026-12-23 Batch 45：修音页「打开修音」请求已被 App 消费（清掉 editing，避免反复触发/循环）。 */
  consumeEditing(): void {
    if (this.state.editing) this.set({ editing: null });
  }

  openEditor(id: string | null): void {
    if (id) this.audio.pause(); // the pitch editor previews on its own; stop the player first so they don't overlap
    this.set({ editing: id });
  }

  /** 补歌词完成后把当前歌的元数据拉一遍（歌词/歌词来源更新到播放页） */
  async refreshSong(id: string): Promise<void> {
    try {
      const s = await api.song(id);
      if (this.state.current?.id === id) this.set({ current: s });
    } catch { /* 拉不到就算了 */ }
  }

  /** After a pitch-editor save the library's mix.mp3 changed: if this song is playing, continue the new one from the same position */
  reloadSong(id: string): void {
    if (this.state.current?.id !== id) return;
    const at = this.audio.currentTime, was = !this.audio.paused;
    this.audio.src = `${api.audioUrl(id)}&v=${Date.now()}`;
    this.audio.addEventListener('loadedmetadata', () => {
      this.audio.currentTime = at;
      if (was) void this.audio.play().catch(() => {});
    }, { once: true });
  }

  /** M4-2：单节点重跑（发起后马上刷新学歌进度，让任务页/工作流页看到新任务） */
  async rerunStep(id: string, step: string): Promise<{ ok: boolean; error?: string }> {
    try {
      await api.rerun(id, step);
      void this.pollJobs();
      return { ok: true };
    } catch (err) {
      return { ok: false, error: String((err as Error)?.message ?? err) };
    }
  }

  async cancelJob(id: string): Promise<void> {
    await api.cancel(id).catch(() => {});
    void this.pollJobs();
  }

  /** 学歌进度右键「删除」：只删已完成/失败/取消的记录 */
  async removeJob(id: string): Promise<void> {
    await api.removeJob(id).catch(() => {});
    void this.pollJobs();
  }

  startJobs(): void {
    if (!this.jobTimer) void this.pollJobs();
  }

  subscribe = (fn: Listener) => {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  };

  getState = () => this.state;

  private set(patch: Partial<PlayerState>) {
    this.state = { ...this.state, ...patch };
    this.syncMediaSession();
    for (const fn of this.listeners) fn();
  }

  private syncMediaSession(): void {
    if (typeof navigator === 'undefined' || !('mediaSession' in navigator)) return;
    try {
      const ms = navigator.mediaSession;
      const cur = this.state.current;
      if (cur && typeof MediaMetadata !== 'undefined') {
        ms.metadata = new MediaMetadata({
          title: String(cur.title || '小满的歌'),
          artist: String(cur.artist || '小满'),
          album: '小满的歌',
        });
      }
      ms.playbackState = this.state.playing ? 'playing' : 'paused';
    } catch { /* ignore */ }
  }

  get time(): number {
    return this.audio.currentTime || 0;
  }

  async refresh(): Promise<void> {
    try {
      const songs = await api.library();
      this.set({ songs, error: null });
    } catch (err) {
      this.set({ error: `歌库读不出来：${(err as Error).message}` });
    }
  }

  /** Low-frequency energy 0..1 (0 when no analyser is attached) */
  energy(): number {
    if (!this.analyser || !this.bins || !this.state.playing) return 0;
    this.analyser.getByteFrequencyData(this.bins);
    let sum = 0;
    const n = Math.min(12, this.bins.length);
    for (let i = 1; i < n; i++) sum += this.bins[i];
    return sum / ((n - 1) * 255);
  }

  /** Whole spectrum 0..1, used by the small spectrum bars */
  spectrum(out: Float32Array): void {
    if (!this.analyser || !this.bins || !this.state.playing) {
      out.fill(0);
      return;
    }
    this.analyser.getByteFrequencyData(this.bins);
    const usable = Math.floor(this.bins.length * 0.7);
    for (let i = 0; i < out.length; i++) {
      // logarithmic distribution: give low frequencies more bins
      const a = Math.floor(Math.pow(i / out.length, 1.8) * usable);
      const b = Math.max(a + 1, Math.floor(Math.pow((i + 1) / out.length, 1.8) * usable));
      let m = 0;
      for (let j = a; j < b; j++) m = Math.max(m, this.bins[j]);
      out[i] = m / 255;
    }
  }

  private wire() {
    if (this.ctx) {
      if (this.ctx.state === 'suspended') void this.ctx.resume();
      return;
    }
    try {
      // Linux 桌面壳（WebKitGTK）：MediaElementSource 在 WebKitGTK+GStreamer 上播放会卡顿，跳过分析器让 <audio> 直出（律动取 0）
      const ua = typeof navigator !== 'undefined' ? navigator.userAgent : '';
      if (/AppleWebKit/.test(ua) && !/Chrome|Chromium|Edg\//.test(ua)) return;
      this.ctx = new AudioContext();
      const src = this.ctx.createMediaElementSource(this.audio);
      this.analyser = this.ctx.createAnalyser();
      this.analyser.fftSize = 1024;
      this.analyser.smoothingTimeConstant = 0.78;
      this.bins = new Uint8Array(this.analyser.frequencyBinCount);
      src.connect(this.analyser);
      this.analyser.connect(this.ctx.destination);
    } catch {
      this.ctx = null;
      this.analyser = null;
    }
  }

  /** 广播「停」给另一个窗口/页面（桌面版窗口与 DSH 页面不同源，BroadcastChannel 通不过去）；带 origin=自己，后端不会把这条命令再发回给自己 */
  private announceStop(): void {
    try {
      void fetch('/api/dsh-xiaoman-cover/player', {
        method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ action: 'stop', origin: this.tabId }),
      }).catch(() => {});
    } catch { /* ignore */ }
  }

  /** Start playing from a song; if queue is omitted use the whole library in its current order */
  async playSong(id: string, queue?: string[]): Promise<void> {
    // 本地点了某首/自动放学会换歌：通知别的窗口/页面先停，避免桌面版与 DSH 页面同时在放
    this.announceStop();
    // already playing this exact song (e.g. the library mini bar was tapped while it plays): do not restart it
    if (!queue && this.state.current?.id === id && !this.audio.paused) return;
    const order = queue ?? this.state.songs.map((s) => s.id);
    const q = this.state.shuffle ? shuffled(order, id) : order;
    this.set({ queue: q, index: Math.max(0, q.indexOf(id)) });
    await this.load(id, true);
  }

  private async load(id: string, autoplay: boolean): Promise<void> {
    // 2026-12-23 Batch 45：本地点上一首/下一首、继续、自动续播等所有会起播的入口统一先广播 stop，另一个窗口/页面（不同源）也停下来，不再双声。
    if (autoplay && !this.remoteCmd) this.announceStop();
    const seq = ++this.loadSeq;
    this.wire();
    // 先把这首歌挂上（歌库里有就用它的信息兜底），别让播放条等 song.json 拉回来才更新
    const guess = this.state.songs.find((x) => x.id === id);
    if (!this.state.current || this.state.current.id !== id) {
      this.set({ current: (guess ? { ...guess, lyrics: [] } : { id, title: id, artist: '', lyrics: [] }) as unknown as typeof this.state.current, loading: true, error: null });
    } else {
      this.set({ loading: true, error: null });
    }
    const url = api.audioUrl(id);
    // Linux 桌面壳（WebKitGTK）：blob 播放会走 WebKit 的拉流环形缓冲（urisourcebin ring-buffer），播放中每 ~64KB / 2.8 秒会混进一段垃圾字节，mpegaudioparse 报 invalid header 后重同步 → 听感一句卡一下。改走直连 HTTP 流（本地服务端支持 Range，seek 照常）；Chromium/WebView2 仍用整首 blob
    const ua = typeof navigator !== 'undefined' ? navigator.userAgent : '';
    const directStream = /AppleWebKit/.test(ua) && !/Chrome|Chromium|Edg/.test(ua);
    if (directStream) {
      this.audio.src = url;
    } else {
      try {
        const res = await fetch(url);
        if (!res.ok) throw new Error(String(res.status));
        const blob = await res.blob();
        if (seq !== this.loadSeq) return;
        if (this.blobUrl) URL.revokeObjectURL(this.blobUrl);
        this.blobUrl = URL.createObjectURL(blob);
        this.audio.src = this.blobUrl;
      } catch {
        if (seq !== this.loadSeq) return;
        this.audio.src = url;
      }
    }
    if (autoplay) this.audio.play().catch(() => {
      // 刷新后没有用户手势时 Chromium 会拒绝自动播放；静默吞掉会让人以为「学完不放」，给个能点的提示
      this.notify('浏览器拦了自动播放，点一下歌名就能听', id);
    });
    try {
      const song = await api.song(id);
      if (seq !== this.loadSeq) return;
      this.set({ current: song, loading: false, duration: this.audio.duration || song.durationSec });
    } catch (err) {
      if (seq !== this.loadSeq) return;
      this.set({ loading: false, error: `这首读不出来：${(err as Error).message}` });
    }
  }

  /** Jump to a song in the current queue (if it's not in the queue, start playing from it in library order) */
  jump(id: string): void {
    const i = this.state.queue.indexOf(id);
    if (i < 0) { void this.playSong(id); return; }
    this.set({ index: i });
    void this.load(id, true);
  }

  toggle(): void {
    if (!this.state.current) {
      const first = this.state.songs[0];
      if (first) void this.playSong(first.id);
      return;
    }
    this.wire();
    if (this.audio.paused) { if (!this.remoteCmd) this.announceStop(); void this.audio.play().catch(() => {}); }
    else this.pause();
  }

  /** Things like "pause" or "next song" she says: playback commands coming from the chat */
  private runCommand(c: { type: 'play' | 'edited' | 'pause' | 'resume' | 'stop' | 'next' | 'prev' | 'seek' | 'volume'; songId?: string; value?: number; origin?: string }): void {
    if (c.type === 'play') {
      // 异步 refresh→playSong：若这条命令处理完又来了 stop/pause（同一批或紧接着），作废这次还没落地的 play（以前 stop 先停、play 后到 → 停了又响）
      const gen = ++this.cmdSeq;
      if (c.songId) void this.refresh().then(() => { if (gen === this.cmdSeq) void this.playSong(c.songId!); });
      return;
    }
    if (c.type !== 'edited') this.cmdSeq++;
    // 2026-12-23 Batch 45：play/next/prev/resume 是「领取制」起播命令（只发给一个实例）；执行前广播 stop，把另一个源的播放器停下。
    if (c.type === 'next' || c.type === 'prev' || c.type === 'resume') this.announceStop();
    this.remoteCmd = true;
    try {
      switch (c.type) {
        case 'edited': if (c.songId) { this.reloadSong(c.songId); this.set({ edited: { songId: c.songId, at: Date.now() } }); } break;
        case 'pause': this.pause(); break;
        case 'resume': this.resume(); break;
        case 'stop': this.stop(); break;
        case 'next': this.step(1); break;
        case 'prev': this.step(-1); break;
        case 'seek': this.seek(c.value ?? 0); break;
        case 'volume': this.setVolume(c.value ?? 0.6); break;
      }
    } finally {
      this.remoteCmd = false;
    }
  }

  pause(): void {
    this.cmdSeq++;
    if (!this.audio.paused) this.audio.pause();
    this.claim('stop');
    if (!this.remoteCmd) this.announceStop();
  }

  resume(): void {
    // 2026-12-23 Batch 45：没有在放的歌就什么都不做（之前会 toggle() 播歌库第一首；收到广播的多个实例还会同时出声）。
    if (!this.state.current) return;
    this.wire();
    if (this.audio.paused) { if (!this.remoteCmd) this.announceStop(); void this.audio.play().catch(() => {}); }
  }

  stop(): void {
    this.cmdSeq++;
    this.loadSeq++; // 作废还在缓冲中的 load（否则 stop 之后它加载完又 play 起来）
    this.audio.pause();
    this.seek(0);
    this.claim('stop');
    if (!this.remoteCmd) this.announceStop();
  }

  /** 关闭播放条：停掉声音并清掉当前曲（歌库和队列不动；底部 Dock 随后收成小导航） */
  closeBar(): void {
    this.cmdSeq++;
    this.loadSeq++;
    this.audio.pause();
    this.claim('stop');
    if (!this.remoteCmd) this.announceStop();
    this.set({ current: null, playing: false, loading: false, duration: 0, error: null });
  }

  seek(sec: number): void {
    const d = this.state.duration || this.audio.duration || 0;
    // don't touch it before the duration is known: clamping to 0 would snap back to the start on every drag, looking like "the slider is stuck"
    if (!(d > 0)) return;
    const t = clamp(sec, 0, Math.max(0, d - 0.05));
    const wasPlaying = !this.audio.paused;
    const src = this.audio.src;
    // setting currentTime directly during playback often fails on streaming audio and snaps back to the start; pause first, set it, then resume
    this.audio.pause();
    this.audio.currentTime = t;
    window.setTimeout(() => {
      if (Math.abs(this.audio.currentTime - t) > 2) {
        // still ignored: reattach the source once, then seek once it is attached
        this.audio.src = src;
        this.audio.currentTime = t;
      }
      if (wasPlaying) void this.audio.play().catch(() => {});
    }, 60);
  }

  step(delta: 1 | -1): void {
    const { queue, index } = this.state;
    if (!queue.length) return;
    if (delta === -1 && this.audio.currentTime > 3) {
      this.seek(0);
      return;
    }
    const next = (index + delta + queue.length) % queue.length;
    this.set({ index: next });
    void this.load(queue[next], true);
  }

  setVolume(v: number): void {
    const volume = clamp(v, 0, 1);
    this.audio.volume = volume;
    try { localStorage.setItem('dsh-xiaoman-cover.volume', String(volume)); } catch { /* ignore it if it cannot be saved */ }
    this.set({ volume });
  }

  toggleShuffle(): void {
    const shuffle = !this.state.shuffle;
    const cur = this.state.queue[this.state.index];
    const base = this.state.songs.map((s) => s.id);
    const queue = cur ? (shuffle ? shuffled(base, cur) : base) : this.state.queue;
    this.set({ shuffle, queue, index: cur ? queue.indexOf(cur) : this.state.index });
  }

  cycleRepeat(): void {
    const order: Repeat[] = ['all', 'one', 'off'];
    this.set({ repeat: order[(order.indexOf(this.state.repeat) + 1) % order.length] });
  }

  private onEnded(): void {
    const { repeat, index, queue } = this.state;
    if (repeat === 'one') {
      if (!this.remoteCmd) this.announceStop();
      this.seek(0);
      void this.audio.play().catch(() => {});
      return;
    }
    if (repeat === 'off' && index >= queue.length - 1) return;
    this.step(1);
  }
}

/** Shuffle, but keep first in the first position */
function shuffled(ids: string[], first: string): string[] {
  const rest = ids.filter((x) => x !== first);
  for (let i = rest.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [rest[i], rest[j]] = [rest[j], rest[i]];
  }
  return [first, ...rest];
}

// 页面可能把 client 挂两次（两个模块实例各自有作用域），单例挂在 window 上才能共用同一个播放器
export const getEngine = (): Engine => {
  const w = window as unknown as { __dshsing?: Engine };
  if (!w.__dshsing) w.__dshsing = new Engine();
  return w.__dshsing;
};
export type { Engine };
