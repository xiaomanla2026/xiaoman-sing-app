/**
 * 2026-12-20：常用设置里的「学歌分步缓存」卡片——显示 work/ 占用和一键清理。
 * 2026-12-22（哥哥）：学完自动整理——只保留最新一首的完整中间产物（work/ + edit/ 全，供修音和单节点重跑）；
 * 更早的歌只留成品、歌词、封面、伴奏 inst.mp3、干声 dry.flac（不转码：无损保持无损、MP3 保持 MP3）。
 */
import React, { useEffect, useState } from 'react';
import { api } from '../../core/api';

function gbOf(bytes: number): string {
  const g = bytes / 1024 ** 3;
  if (g >= 1) return g.toFixed(1) + ' GB';
  return Math.max(1, Math.round(bytes / 1024 / 1024)) + ' MB';
}

export function CacheCard() {
  const [st, setSt] = useState<{ bytes: number; count: number; limitBytes: number; keep: number } | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState('');
  const load = () => { void api.cacheStats().then((r) => setSt(r)).catch(() => setSt(null)); };
  useEffect(() => { load(); }, []);
  return (
    <div className="xm-cfg-cache" style={{ marginTop: 10 }}>
      <div className="xm-panel-h">学歌中间产物</div>
      <div className="xm-sub">{st ? `分步缓存现在占 ${gbOf(st.bytes)}（${st.count} 首）· 只保留最新 ${st.keep} 首的完整中间产物` : '正在看占用…'}</div>
      <div className="xm-sub" style={{ marginTop: 2 }}>每学完一首会自动整理：最新那一首保留完整分步缓存（继续修音、单节点重跑用）；更早的歌只留成品、歌词、封面、伴奏和干声（无损仍然是无损、MP3 仍然是 MP3）。</div>
      <div style={{ marginTop: 6, display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
        <button type="button" className="xm-btn xm-btn-sm" disabled={busy} onClick={() => {
          if (busy) return;
          setBusy(true); setNote('');
          void api.cacheTidy().then((r) => { setNote(`整理好了：释放 ${gbOf(r.freedBytes)}${r.slimmed.length ? `（${r.slimmed.length} 首旧歌）` : ''}`); load(); })
            .catch((e) => setNote('没整理成：' + String(e?.message ?? e)))
            .finally(() => setBusy(false));
        }}>{busy ? '整理中…' : '整理旧歌（立即释放）'}</button>
        <button type="button" className="xm-btn xm-btn-sm" disabled={busy || !st || st.count === 0} onClick={() => {
          if (busy) return;
          setBusy(true); setNote('');
          void api.cacheClear().then((r) => { setNote(`清掉了 ${gbOf(r.freedBytes)}`); load(); })
            .catch((e) => setNote('没清成：' + String(e?.message ?? e)))
            .finally(() => setBusy(false));
        }}>{busy ? '清理中…' : '清空全部分步缓存'}</button>
        {note ? <span className="xm-sub" role="status" style={{ marginLeft: 8 }}>{note}</span> : null}
      </div>
    </div>
  );
}
