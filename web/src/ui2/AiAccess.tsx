/**
 * 「AI 访问」页（2026-12-30 0.4.9）：MCP 开关（默认关）+ 可复制的 MCP 配置。
 * 入口在「更多 → 其他工具」的独立卡片；后端 MCP 是同一份 xiaoman-rust-shell.exe 的 --mcp 模式。
 */
import React, { useCallback, useEffect, useState } from 'react';
import { BASE, post } from './studio/shared';

export function AiAccessPage({ onClose }: { onClose?: () => void }) {
  const [st, setSt] = useState<{ aiAccess: boolean; mcpExe: string } | null>(null);
  const [err, setErr] = useState('');
  const [note, setNote] = useState('');
  const [busy, setBusy] = useState(false);
  const load = useCallback(async () => {
    try {
      const r = await fetch(BASE + '/studio');
      const j = await r.json();
      setSt({ aiAccess: !!j.aiAccess, mcpExe: String(j.mcpExe || '') });
      setErr('');
    } catch (e) {
      setErr(String((e as Error).message || e));
    }
  }, []);
  useEffect(() => { void load(); }, [load]);
  const on = !!(st && st.aiAccess);
  const mcpConfig = JSON.stringify({ mcpServers: { 'xiaoman-sing': { command: (st && st.mcpExe) || 'xiaoman-rust-shell.exe', args: ['--mcp'] } } }, null, 2);
  const toggle = (want: boolean) => {
    setBusy(true); setNote('');
    void post('settings', { aiAccess: want }).then((r) => {
      setBusy(false);
      if (r && r.ok) {
        setNote(want ? '打开了：AI 客户端可以操作「小满的歌」' : '关掉了：AI 客户端连上也不会执行');
        void load();
      } else {
        setNote((r && r.error) || '没存上');
      }
    });
  };
  const copy = () => {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      void navigator.clipboard.writeText(mcpConfig)
        .then(() => setNote('MCP 配置复制好了'))
        .catch(() => setNote('复制没成，手动复制框里的文字'));
    } else {
      setNote('复制没成，手动复制框里的文字');
    }
  };
  return (
    <div className="xm-page-inner">
      <div className="xm-page-head">
        <div>
          <div className="xm-page-kicker">MCP</div>
          <div className="xm-page-title">AI 访问</div>
          <div className="xm-page-sub">让支持 MCP 的 AI 客户端（DSH、Argus 等）来操作「小满的歌」：查状态、学歌、播放、修音。默认关；关闭时 AI 客户端连上也不会执行。</div>
        </div>
        {onClose ? <button className="xm-btn xm-btn-sm" style={{ marginLeft: 'auto' }} onClick={onClose}>← 更多</button> : null}
      </div>
      {err ? <div className="xm-access-err">读不到 AI 访问状态：{err}</div> : null}
      <section className="xm-setcard xm-access-card">
        <div className="xm-setcard-h">
          <span className="xm-setcard-k">允许 AI 客户端访问</span>
          <span className="xm-access-tip">{on ? '开' : '关'}</span>
        </div>
        <div className="xm-row" style={{ marginTop: 8, display: 'flex', alignItems: 'center', gap: 10 }}>
          <label className="xm-switch">
            <input type="checkbox" aria-label="允许 AI 客户端访问（MCP）" checked={on} disabled={!st || busy} onChange={(e) => toggle(e.target.checked)} />
            <i />
          </label>
          <span className="xm-sub" style={{ margin: 0 }}>{on ? '开：AI 客户端可以操作' : '关：AI 客户端连上也不会执行'}</span>
        </div>
        <div className="xm-sub" style={{ marginTop: 8 }}>用的时候「小满的歌」软件（或 DSH 里的小满的歌插件）要开着；关掉后立刻不响应。重启软件或 DSH 后仍按这里的设置。</div>
      </section>
      <section className="xm-setcard xm-access-card">
        <div className="xm-setcard-h">
          <span className="xm-setcard-k">MCP 配置</span>
          <span className="xm-access-tip">复制到 AI 客户端</span>
        </div>
        <textarea className="xm-input" readOnly rows={7} aria-label="MCP 配置" style={{ fontFamily: 'monospace', fontSize: 12, lineHeight: 1.5, resize: 'vertical', width: '100%', height: 210, minHeight: 210, padding: '10px 14px', borderRadius: 16, whiteSpace: 'pre', boxSizing: 'border-box' }} value={mcpConfig} />
        <div className="xm-row" style={{ marginTop: 8, display: 'flex', alignItems: 'center', gap: 8 }}>
          <button className="xm-btn xm-btn-sm" onClick={copy}>复制配置</button>
          <span className="xm-sub" style={{ margin: 0 }}>command 是当前这份程序的完整路径；打开左边开关后，AI 客户端才能操作。</span>
        </div>
        {note ? <div className="xm-sub" style={{ marginTop: 8 }}>{note}</div> : null}
      </section>
      <p className="xm-more-note">提供 12 个工具：状态 / 一键准备 / 导入声音 / 训练进度 / 搜歌 / 学歌 / 播放 / 播放控制 / 音高报告 / 改音高 / 撤销修音。</p>
    </div>
  );
}
