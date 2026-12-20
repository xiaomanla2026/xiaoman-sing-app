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
      const { jobs, missing, commands } = await api.jobs(Math.max(0, this.lastCommand));
      // she said "play this one" in the chat: only record the id on the first poll, do not act on older ones
      const skip = this.lastCommand < 0;
      for (const c of commands) {
        if (!skip) this.runCommand(c);
        this.lastCommand = Math.max(this.lastCommand, c.id);
      }
      if (this.lastCommand < 0) this.lastCommand = 0;
      // 2026-12-20：按 id+endedAt 判完成事件（重跑/重学沿用歌曲 id，只按 id 会漏掉第二次完成 → 不刷新/不提示/不自动播放）
      const fresh = jobs.filter((j) => j.state === 'done' && !this.seenDone.has(jobDoneKey(j)));
      // 只提示「刚刚」失败的：jobs.json 里躺着的历史失败记录不该每次打开页面又弹一遍
      const now = Date.now();
      const failed = jobs.filter((j) => j.state === 'failed' && !this.seenDone.has(jobDoneKey(j))
        && now - Number((j as { endedAt?: number }).endedAt ?? 0) < 10 * 60_000);
      for (const j of [...fresh, ...failed]) this.seenDone.add(jobDoneKey(j));
      this.set({ jobs, learnMissing: missing });
      // the first fetch is old history; do not show a toast
      if (this.jobsLoaded) {
        for (const j of failed) this.notify(`《${j.title}》没学成：${j.reason ?? ''}`);
        if (fresh.length) {
          await this.refresh();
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
    this.jobTimer = window.setTimeout(this.pollJobs, active ? 1500 : 8000);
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

  async learn(req: { bvid?: string; ytId?: string; file?: string; page?: number; title: string; artist?: string; relearn?: boolean }): Promise<void> {
    try {
      await api.learn({ ...req, autoplay: true });
      this.notify(`开始学《${req.title}》`);
      void this.pollJobs();
    } catch (err) {
      const msg = (err as Error).message;
      // not ready yet: just open learn settings, where one-click prepare lives
      if (/还没准备好|还没有她的声音|还缺模型/.test(msg)) this.set({ studioAsk: Date.now() });
      this.notify(msg);
    }
  }

  openStudio(): void {
    this.set({ studioAsk: Date.now() });
  }

  /** This "open learn settings" request has been handled: without clearing it the panel would pop up again on the next plugin remount */
  consumeStudioAsk(): void {
    if (this.state.studioAsk) this.set({ studioAsk: 0 });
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

  /** Start playing from a song; if queue is omitted use the whole library in its current order */
  async playSong(id: string, queue?: string[]): Promise<void> {
    // already playing this exact song (e.g. the library mini bar was tapped while it plays): do not restart it
    if (!queue && this.state.current?.id === id && !this.audio.paused) return;
    const order = queue ?? this.state.songs.map((s) => s.id);
    const q = this.state.shuffle ? shuffled(order, id) : order;
    this.set({ queue: q, index: Math.max(0, q.indexOf(id)) });
    await this.load(id, true);
  }

  private async load(id: string, autoplay: boolean): Promise<void> {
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
    if (this.audio.paused) void this.audio.play().catch(() => {});
    else this.pause();
  }

  /** Things like "pause" or "next song" she says: playback commands coming from the chat */
  private runCommand(c: { type: 'play' | 'edited' | 'pause' | 'resume' | 'stop' | 'next' | 'prev' | 'seek' | 'volume'; songId?: string; value?: number }): void {
    switch (c.type) {
      case 'play': if (c.songId) void this.refresh().then(() => this.playSong(c.songId!)); break;
      case 'edited': if (c.songId) { this.reloadSong(c.songId); this.set({ edited: { songId: c.songId, at: Date.now() } }); } break;
      case 'pause': this.pause(); break;
      case 'resume': this.resume(); break;
      case 'stop': this.stop(); break;
      case 'next': this.step(1); break;
      case 'prev': this.step(-1); break;
      case 'seek': this.seek(c.value ?? 0); break;
      case 'volume': this.setVolume(c.value ?? 0.6); break;
    }
  }

  pause(): void { if (!this.audio.paused) this.audio.pause(); this.claim('stop'); }

  resume(): void {
    if (!this.state.current) { this.toggle(); return; }
    this.wire();
    if (this.audio.paused) void this.audio.play().catch(() => {});
  }

  stop(): void {
    this.audio.pause();
    this.seek(0);
    this.claim('stop');
  }

  /** 关闭播放条：停掉声音并清掉当前曲（歌库和队列不动；底部 Dock 随后收成小导航） */
  closeBar(): void {
    this.audio.pause();
    this.claim('stop');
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
