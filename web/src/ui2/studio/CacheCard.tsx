/**
 * 2026-12-20：常用设置里的「学歌分步缓存」卡片——显示 work/ 占用（上限 5GB、保留最近 3 首）和一键清理。
 * 清理只删各歌曲目录下的 work/ 分步缓存，不删歌曲/成品；清掉后单节点重跑要整首重学一次。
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
      <div className="xm-panel-h">学歌分步缓存</div>
      <div className="xm-sub">{st ? `现在占 ${gbOf(st.bytes)}（${st.count} 首）· 最多保留最近 ${st.keep} 首、上限 ${gbOf(st.limitBytes)}` : '正在看占用…'}</div>
      <div className="xm-sub" style={{ marginTop: 2 }}>缓存用来做单节点重跑（只重算某个节点）。清掉不影响已经学好的歌，但之后重跑要整首重学一次。</div>
      <div style={{ marginTop: 6 }}>
        <button type="button" className="xm-btn xm-btn-sm" disabled={busy || !st || st.count === 0} onClick={() => {
          if (busy) return;
          setBusy(true); setNote('');
          void api.cacheClear().then((r) => { setNote(`清掉了 ${gbOf(r.freedBytes)}`); load(); })
            .catch((e) => setNote('没清成：' + String(e?.message ?? e)))
            .finally(() => setBusy(false));
        }}>{busy ? '清理中…' : '清理学歌缓存'}</button>
        {note ? <span className="xm-sub" role="status" style={{ marginLeft: 8 }}>{note}</span> : null}
      </div>
    </div>
  );
}
