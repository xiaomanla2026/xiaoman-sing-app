import React, { useEffect, useState, useSyncExternalStore } from 'react';
import { getReSing, subscribeReSing } from './resing';

/** 全局重唱状态条：修音页保存后离开页面，也能在首页/歌库/设置看到重唱进度。 */
export function ReSingBanner({ hidden }: { hidden?: boolean }) {
  const st = useSyncExternalStore(subscribeReSing, getReSing);
  const [, setTick] = useState(0);
  useEffect(() => {
    if (!st || st.phase !== 'running') return;
    const t = setInterval(() => setTick((x) => x + 1), 1000);
    return () => clearInterval(t);
  }, [st?.phase, st?.startedAt]);
  if (!st || hidden) return null;
  const sec = Math.max(0, Math.floor((Date.now() - st.startedAt) / 1000));
  return (
    <div className="xm-resing" role="status" aria-live="polite">
      {st.phase === 'running'
        ? `正在重唱《${st.title}》… 已用 ${sec} 秒（通常 2–3 分钟）`
        : `《${st.title}》重唱完成${st.durationSec != null ? `（${st.durationSec} 秒）` : ''}`}
    </div>
  );
}
