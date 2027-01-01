/**
 * 作品卡（2027-01-01 UX 首批·第二阶段）：试听 / 原唱对比 / 修音 / 导出分享。
 * 真实能力：
 *  - 试听：engine.playSong（/audio）
 *  - 原唱对比：/edit-audio?name=orig（仅保留了 edit 分轨的较新歌曲有；没有就隐藏）
 *  - 修音：交给现有 Edit 页
 *  - 导出：下载 /audio（当前成品实际格式）、/cover（封面）；复制分享文案；打开歌曲文件夹
 * 后端目前没有多 take / 版本历史 / 修前干声存盘，所以「再唱一版 / v1/v2」不在此组件放按钮（不虚报）。
 */
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { api, type SongDetail } from '../core/api';
import { getEngine } from '../core/engine';

function fmtSec(n: number): string {
  const sec = Math.max(0, Math.floor(n || 0));
  return Math.floor(sec / 60) + ':' + String(sec % 60).padStart(2, '0');
}

const MIME_EXT: Record<string, string> = {
  'audio/flac': 'flac', 'audio/x-flac': 'flac', 'audio/wav': 'wav', 'audio/x-wav': 'wav', 'audio/wave': 'wav',
  'audio/mpeg': 'mp3', 'audio/mp3': 'mp3', 'audio/mp4': 'm4a', 'audio/aac': 'aac', 'audio/ogg': 'ogg',
  'image/jpeg': 'jpg', 'image/jpg': 'jpg', 'image/png': 'png', 'image/webp': 'webp', 'image/avif': 'avif',
};

function safeName(title: string): string {
  return (title || '小满的歌').replace(/[\\/:*?"<>|\r\n]+/g, '_').trim().slice(0, 60) || '小满的歌';
}

export function WorkCard({ id, onClose, onEdit }: { id: string; onClose: () => void; onEdit?: (id: string) => void }) {
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  const [w, setW] = useState<SongDetail | null>(null);
  const [err, setErr] = useState('');
  const [coverErr, setCoverErr] = useState(false);
  const [ab, setAb] = useState<'mine' | 'orig'>('mine');
  const [origOk, setOrigOk] = useState<boolean | null>(null);
  const [shareOpen, setShareOpen] = useState(false);
  const [text, setText] = useState('');
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState<'' | 'audio' | 'cover'>('');
  const origRef = useRef<HTMLAudioElement | null>(null);
  const textRef = useRef<HTMLTextAreaElement | null>(null);
  const msgTimer = useRef(0);

  const flash = (t: string) => {
    setMsg(t);
    window.clearTimeout(msgTimer.current);
    msgTimer.current = window.setTimeout(() => setMsg((cur) => (cur === t ? '' : cur)), 4000);
  };

  // 打开/换歌：拉歌曲详情、探测原唱分轨是否可用
  useEffect(() => {
    let alive = true;
    setW(null); setErr(''); setCoverErr(false); setOrigOk(null); setAb('mine'); setShareOpen(false); setMsg('');
    api.song(id).then((song) => {
      if (!alive) return;
      setW(song);
      const isCover = song.kind !== 'original';
      setText(isCover
        ? `🎤 我用小满的声音翻唱了《${song.title}》\n${song.artist ? '原唱：' + song.artist + '\n' : ''}#小满的歌 #AI翻唱`
        : `🎧 在听《${song.title}》${song.artist ? ' - ' + song.artist : ''}\n来自「小满的歌」`);
      if (isCover) {
        fetch(api.editAudioUrl(id, 'orig', 0), { headers: { Range: 'bytes=0-0' }, credentials: 'same-origin', cache: 'no-store' })
          .then((r) => { if (alive) setOrigOk(r.ok || r.status === 206); try { void r.body?.cancel?.(); } catch { /* ignore */ } })
          .catch(() => { if (alive) setOrigOk(false); });
      } else {
        setOrigOk(false);
      }
    }).catch((e) => { if (alive) setErr(String(e?.message ?? e)); });
    return () => { alive = false; };
  }, [id]);

  // 关闭 / 卸载：停掉对比用的原唱音频，清定时器
  useEffect(() => () => {
    origRef.current?.pause();
    window.clearTimeout(msgTimer.current);
  }, []);

  // Esc 关闭
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault(); e.stopPropagation();
      onClose();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [onClose]);

  // 切到原唱：自动播原唱分轨；切回我的：停原唱
  useEffect(() => {
    if (ab === 'orig' && origOk === true) {
      const a = origRef.current;
      if (a) { try { a.currentTime = 0; } catch { /* ignore */ } void a.play().catch(() => { /* 拦了自动播放也不挡，控件能点 */ }); }
    } else {
      origRef.current?.pause();
    }
  }, [ab, origOk]);

  const isCurrent = s.current?.id === id;
  const minePlaying = isCurrent && s.playing && ab === 'mine';
  const canCompare = !!w && w.kind !== 'original' && origOk === true;

  const togglePlay = () => {
    if (ab === 'orig') {
      origRef.current?.pause();
      setAb('mine');
      void engine.playSong(id);
      return;
    }
    if (isCurrent && s.playing) engine.pause();
    else void engine.playSong(id);
  };

  const chooseOrig = () => {
    if (!canCompare || ab === 'orig') return;
    if (s.playing) engine.pause();
    setAb('orig');
  };

  const chooseMine = () => {
    if (ab === 'mine') { if (!minePlaying) void engine.playSong(id); return; }
    origRef.current?.pause();
    setAb('mine');
    void engine.playSong(id);
  };

  const saveBlob = async (kind: 'audio' | 'cover') => {
    if (!w || busy) return;
    setBusy(kind); setMsg('');
    try {
      const url = kind === 'audio' ? api.audioUrl(id) : api.coverUrl(id);
      const r = await fetch(url, { credentials: 'same-origin', cache: kind === 'cover' ? 'default' : 'no-store' });
      if (!r.ok) throw new Error('HTTP ' + r.status);
      const blob = await r.blob();
      if (!blob.size) throw new Error('文件是空的');
      const type = ((r.headers.get('content-type') || '') + ';' + blob.type).toLowerCase();
      const mime = Object.keys(MIME_EXT).find((k) => type.includes(k));
      const ext = (mime && MIME_EXT[mime]) || (kind === 'audio' ? 'flac' : 'jpg');
      const name = kind === 'audio' ? `${safeName(w.title)} - 小满翻唱.${ext}` : `${safeName(w.title)} - 封面.${ext}`;
      const u = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = u; a.download = name; a.style.display = 'none';
      document.body.appendChild(a); a.click(); a.remove();
      window.setTimeout(() => URL.revokeObjectURL(u), 8000);
      flash(kind === 'audio' ? `已保存音频：${name}` : `已保存封面：${name}`);
    } catch (e) {
      flash((kind === 'audio' ? '音频' : '封面') + '没导出成功：' + String((e as Error)?.message ?? e));
    } finally {
      setBusy('');
    }
  };

  const copyText = async () => {
    try {
      if (navigator.clipboard?.writeText) await navigator.clipboard.writeText(text);
      else throw new Error('no clipboard');
      flash('分享文案已复制，直接粘贴去发吧');
    } catch {
      try {
        const ta = textRef.current;
        if (!ta) throw new Error('no textarea');
        ta.focus(); ta.select();
        const ok = document.execCommand('copy');
        flash(ok ? '分享文案已复制，直接粘贴去发吧' : '复制失败：请手动全选复制');
      } catch {
        flash('复制失败：请手动全选复制');
      }
    }
  };

  const openDir = async () => {
    try { await api.openSongDir(id); flash('已在文件夹中打开这首'); }
    catch (e) { flash('打开文件夹失败：' + String((e as Error)?.message ?? e)); }
  };

  return (
    <div className="xm-ux-modal xm-wc-modal" role="dialog" aria-modal="true" aria-label="作品卡" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="xm-ux-card xm-wc-card">
        <div className="xm-ux-top">
          <span className="xm-ux-brand">作品卡{w && w.kind !== 'original' ? ' · 我的翻唱' : w ? ' · 原曲' : ''}</span>
          <button type="button" className="xm-btn xm-btn-sm" onClick={onClose} aria-label="关闭作品卡">✕ 关闭</button>
        </div>
        {!w && !err ? <div className="xm-wc-loading">正在打开作品卡…</div> : null}
        {err ? (
          <div>
            <div className="xm-wc-err">读不出这首歌：{err}</div>
            <button type="button" className="xm-btn xm-btn-sm" onClick={onClose}>关闭</button>
          </div>
        ) : null}
        {w && !shareOpen ? (
          <>
            <div className="xm-wc-hero">
              <div className="xm-wc-cover">
                {coverErr ? <span>♪</span> : <img src={api.coverUrl(w.id)} alt="歌曲封面" onError={() => setCoverErr(true)} />}
              </div>
              <div className="xm-wc-info">
                <div className="xm-wc-tag">{w.kind === 'cover' ? '小满的声音' : '原曲'}</div>
                <h2 className="xm-wc-title">{w.title}</h2>
                <div className="xm-wc-sub">
                  {w.artist || '本地'} · {fmtSec(w.durationSec)}{w.bpm ? ` · ${Math.round(w.bpm)} BPM` : ''}
                </div>
                <div className="xm-wc-playrow">
                  <button type="button" className="xm-btn xm-btn-primary xm-wc-play" onClick={togglePlay}>
                    {minePlaying ? '⏸ 暂停' : '▶ 试听我的翻唱'}
                  </button>
                  {canCompare ? (
                    <div className="xm-wc-ab" role="group" aria-label="对比试听">
                      <button type="button" className={ab === 'mine' ? 'is-on' : ''} onClick={chooseMine} aria-pressed={ab === 'mine'}>我的翻唱</button>
                      <button type="button" className={ab === 'orig' ? 'is-on' : ''} onClick={chooseOrig} aria-pressed={ab === 'orig'}>原唱</button>
                    </div>
                  ) : null}
                </div>
                {canCompare ? (
                  <div className="xm-wc-ab-note">{ab === 'orig' ? '正在听：原唱（原调，保留分轨的版本）' : '我的翻唱 = 自动修音 + 换声 + 自动压伴奏'}</div>
                ) : w.kind !== 'original' && origOk === false ? (
                  <div className="xm-wc-ab-note">这首歌没保留原唱分轨，重学一遍后可以和原唱对比</div>
                ) : null}
                {ab === 'orig' && canCompare ? (
                  <audio ref={origRef} className="xm-wc-audio" controls src={api.editAudioUrl(w.id, 'orig', 0)} aria-label="原唱试听" />
                ) : null}
              </div>
            </div>
            <div className="xm-wc-actions">
              {onEdit && w.kind !== 'original' ? (
                <button type="button" className="xm-wc-act" onClick={() => { onClose(); onEdit(w.id); }}>
                  <b>✎ 修音</b><span>改音高、自动修音；保存后整首重唱</span>
                </button>
              ) : null}
              <button type="button" className="xm-wc-act is-primary" onClick={() => { setShareOpen(true); setMsg(''); }}>
                <b>⬇ 导出 / 分享</b><span>保存音频、封面、分享文案</span>
              </button>
              <button type="button" className="xm-wc-act" onClick={() => { void openDir(); }}>
                <b>📁 打开文件夹</b><span>找到这首的全部文件</span>
              </button>
            </div>
            {msg ? <div className="xm-wc-msg" role="status" aria-live="polite">{msg}</div> : null}
            <div className="xm-wc-foot">改完修音点「保存并重唱」会覆盖当前这一版；「再唱一版 / 多版本对比」要等后端支持多 take 保存后再加。</div>
          </>
        ) : null}
        {w && shareOpen ? (
          <>
            <div className="xm-wc-sharehead">
              <button type="button" className="xm-btn xm-btn-sm" onClick={() => { setShareOpen(false); setMsg(''); }}>← 返回作品卡</button>
              <span className="xm-wc-share-title">导出 / 分享 · {w.title}</span>
            </div>
            <div className="xm-wc-export">
              <button type="button" className="xm-btn" disabled={!!busy} onClick={() => { void saveBlob('audio'); }}>{busy === 'audio' ? '正在导出音频…' : '⬇ 保存成品音频'}</button>
              <button type="button" className="xm-btn" disabled={!!busy} onClick={() => { void saveBlob('cover'); }}>{busy === 'cover' ? '正在保存封面…' : '🖼 保存封面图'}</button>
              <button type="button" className="xm-btn xm-btn-primary" onClick={() => { void copyText(); }}>📋 复制分享文案</button>
            </div>
            <label className="xm-wc-label" htmlFor="xm-wc-share-text">分享文案（可改）</label>
            <textarea id="xm-wc-share-text" ref={textRef} className="xm-input xm-wc-textarea" value={text} onChange={(e) => setText(e.target.value)} rows={4} />
            <div className="xm-wc-share-note">
              音频导出的是当前这一版成品（实际格式由文件决定，通常是 FLAC）；封面保存为图片；分享文案会复制到剪贴板。竖屏歌词视频暂不做。
            </div>
            {msg ? <div className="xm-wc-msg" role="status" aria-live="polite">{msg}</div> : null}
          </>
        ) : null}
      </div>
    </div>
  );
}
