/**
 * 「接入记录」页（2026-12-24）：谁在远端点了歌 / 调用了本软件、是不是被批准的接入。
 * 上半：接入名单（允许 / 停用）；下半：最近调用记录（放行的任务 + 被拦下的尝试）。
 */
import React, { useCallback, useEffect, useRef, useState } from 'react';
import { api, type AccessClient, type AccessRecord } from '../core/api';

const STATUS_TEXT: Record<string, string> = { approved: '已批准', pending: '待批准', blocked: '已停用' };

function fmtTime(ts?: number): string {
  if (!ts) return '—';
  const d = new Date(ts);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

function viaLabel(r: AccessRecord): string {
  const o = r.origin || {};
  const via = String(r.via || o.via || '');
  if (via === 'qq') {
    const g = o.groupName ? `QQ 群「${o.groupName}」` : (o.groupId ? `QQ 群 ${o.groupId}` : 'QQ');
    const who = [o.nick, o.userId].filter(Boolean).join(' · ');
    return g + (who ? ' · ' + who : '');
  }
  if (via === 'astrbot') {
    const plat = o.groupName ? `AstrBot · ${o.groupName}` : 'AstrBot';
    const who = [o.nick, o.userId].filter(Boolean).join(' · ');
    return plat + (who ? ' · ' + who : '');
  }
  if (via === 'coopanion') return 'Coopanion' + (o.nick ? ' · ' + o.nick : '');
  if (via === 'dsh') return 'DSH「小满的歌」插件';
  if (via === 'desktop') return '桌面界面';
  if (via) return via;
  return r.name || '未登记调用';
}

function sourceLabel(s?: string): string {
  if (s === 'local') return '本地音源';
  if (s === 'youtube') return 'YouTube';
  if (s === 'bilibili') return 'B 站';
  return '';
}

function outcome(r: AccessRecord): { text: string; cls: string } {
  if (r.outcome === 'denied') {
    const why = r.reason === 'pending' ? '未获批准'
      : r.reason === 'blocked' ? '接入已停用'
      : r.reason === 'bad-token' ? '密钥不对'
      : r.reason === 'unknown-client' ? '未登记的接入'
      : '未带接入密钥';
    return { text: '已拦截 · ' + why, cls: 'is-bad' };
  }
  if (r.action === 'serve') return { text: '已放行 · 直接播放成品', cls: 'is-ok' };
  if (r.state === 'done') return { text: '学会了', cls: 'is-ok' };
  if (r.state === 'failed') return { text: '没学成' + (r.label ? ' · ' + r.label : ''), cls: 'is-bad' };
  if (r.state === 'running' || r.state === 'queued') {
    const pct = typeof r.progress === 'number' && r.state === 'running' ? ` · ${Math.round(r.progress * 100)}%` : '';
    return { text: (r.state === 'queued' ? '排队中' : (r.label || '正在学')) + pct, cls: 'is-run' };
  }
  return { text: '已放行', cls: 'is-muted' };
}

export function AccessPage({ onClose }: { onClose?: () => void }) {
  const [clients, setClients] = useState<AccessClient[]>([]);
  const [records, setRecords] = useState<AccessRecord[]>([]);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState('');
  const alive = useRef(true);
  const load = useCallback(async () => {
    try {
      const [c, r] = await Promise.all([api.access(), api.accessLog()]);
      if (!alive.current) return;
      setClients(c);
      setRecords(r);
      setErr('');
    } catch (e) {
      if (alive.current) setErr(String((e as Error).message || e));
    }
  }, []);
  useEffect(() => {
    alive.current = true;
    void load();
    const t = window.setInterval(() => { void load(); }, 2500);
    return () => { alive.current = false; window.clearInterval(t); };
  }, [load]);
  async function set(id: string, status: 'approved' | 'blocked') {
    setBusy(id);
    try {
      await api.accessSet(id, status);
      await load();
    } catch (e) {
      setErr(String((e as Error).message || e));
    }
    setBusy('');
  }
  const remote = clients.filter((c) => c.id !== 'desktop');
  const desktop = clients.find((c) => c.id === 'desktop');
  return (
    <div className="xm-page-inner xm-access-page">
      <div className="xm-page-head">
        <div>
          <div className="xm-page-kicker">接入审核</div>
          <div className="xm-page-title">接入记录</div>
          <div className="xm-page-sub">谁在远端点了歌、调用了本软件——只放行你批准过的接入，没批准或被停用的会被拦下来并记在这里。</div>
        </div>
        {onClose ? <button className="xm-btn xm-btn-sm" style={{ marginLeft: 'auto' }} onClick={onClose}>← 更多</button> : null}
      </div>
      {err ? <div className="xm-access-err">读不到接入状态：{err}</div> : null}
      <section className="xm-setcard xm-access-card">
        <div className="xm-setcard-h"><span className="xm-setcard-k">接入名单</span><span className="xm-access-tip">批准后，这个接入才能让软件学歌</span></div>
        <div className="xm-access-list">
          {desktop ? (
            <div className="xm-access-row">
              <div className="xm-access-main">
                <div className="xm-access-name">{desktop.name}</div>
                <div className="xm-access-note">{desktop.note}</div>
              </div>
              <span className="xm-access-state is-ok">始终允许</span>
            </div>
          ) : null}
          {remote.map((c) => (
            <div key={c.id} className="xm-access-row">
              <div className="xm-access-main">
                <div className="xm-access-name">
                  {c.name}
                  <span className={'xm-access-badge is-' + c.status}>{STATUS_TEXT[c.status] || c.status}</span>
                </div>
                <div className="xm-access-note">{c.note}{c.lastSeenAt ? ` · 最近调用 ${fmtTime(c.lastSeenAt)}` : ' · 还没调用过'}</div>
              </div>
              <div className="xm-access-ops">
                {c.status !== 'approved' ? (
                  <button className="xm-btn xm-btn-sm xm-btn-primary" disabled={busy === c.id} onClick={() => void set(c.id, 'approved')}>
                    {c.status === 'blocked' ? '重新允许' : '允许'}
                  </button>
                ) : null}
                {c.status !== 'blocked' ? (
                  <button className="xm-btn xm-btn-sm" disabled={busy === c.id} onClick={() => void set(c.id, 'blocked')}>
                    {c.status === 'pending' ? '拒绝' : '停用'}
                  </button>
                ) : null}
              </div>
            </div>
          ))}
        </div>
      </section>
      <section className="xm-setcard xm-access-card">
        <div className="xm-setcard-h"><span className="xm-setcard-k">最近调用</span><span className="xm-access-tip">新的在最上面 · 自动刷新</span></div>
        {records.length === 0 ? (
          <div className="xm-access-empty">还没有调用记录。有人从 QQ、AstrBot、Coopanion 或 DSH 点歌时会出现在这里。</div>
        ) : (
          <div className="xm-access-log">
            {records.map((r, i) => {
              const oc = outcome(r);
              return (
                <div key={r.ts + '-' + i} className="xm-access-logrow">
                  <div className="xm-access-logmain">
                    <div className="xm-access-name">
                      {r.outcome === 'allowed' ? (r.songTitle || r.title || '（没写歌名）') : (r.title || '（没写歌名）')}
                      {sourceLabel(r.source) ? <span className="xm-access-src">{sourceLabel(r.source)}</span> : null}
                    </div>
                    <div className="xm-access-note">{viaLabel(r)}{r.name ? ` · ${r.name}` : ''}</div>
                  </div>
                  <div className="xm-access-logside">
                    <span className={'xm-access-state ' + oc.cls}>{oc.text}</span>
                    <span className="xm-access-time">{fmtTime(r.ts)}</span>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
