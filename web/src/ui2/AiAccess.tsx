/**
 * 「AI 访问」页（2026-12-30 0.4.9；2026-12-30 改版：参考 Argus 的分组行布局）
 * 一页四行：允许 AI 客户端访问（开关）/ 访问状态 / 交给 AI 配置（复制指令）/ 客户端配置（复制配置、复制命令）。
 * 默认关；后端 MCP 是同一份 xiaoman-rust-shell.exe 的 --mcp 模式（12 个工具与 DSH 插件的 music_* 一一对应）。
 */
import React, { useCallback, useEffect, useState } from 'react';
import { BASE, post } from './studio/shared';

const S = {
  viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 1.8,
  strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const, 'aria-hidden': true,
};

const ICON_BOT = (<><rect x="4" y="8" width="16" height="11" rx="3" /><path d="M12 4v4" /><path d="M9 13v.01M15 13v.01" /><path d="M9 16h6" /></>);
const ICON_PULSE = (<path d="M3 12h4l2.5-6 4 12 2.5-6H21" />);
const ICON_CHAT = (<path d="M20 14a2 2 0 0 1-2 2H8l-4 4V6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v8z" />);
const ICON_TERM = (<><rect x="3" y="4" width="18" height="16" rx="3" /><path d="m7 10 3 2-3 2" /><path d="M12 14h5" /></>);
const ICON_SHIELD = (<><path d="M12 3 5 6v6c0 4.2 2.9 7.4 7 9 4.1-1.6 7-4.8 7-9V6l-7-3z" /><path d="m9 12 2 2 4-4" /></>);

export function AiAccessPage({ onClose }: { onClose?: () => void }) {
  const [st, setSt] = useState<{ aiAccess: boolean; mcpExe: string } | null>(null);
  const [err, setErr] = useState('');
  const [note, setNote] = useState('');
  const [noteBad, setNoteBad] = useState(false);
  const [busy, setBusy] = useState(false);
  const load = useCallback(async () => {
    try {
      const r = await fetch(BASE + '/studio');
      const j = await r.json();
      setSt({ aiAccess: !!j.aiAccess, mcpExe: String(j.mcpExe || '') });
      setErr('');
    } catch (e) {
      setErr(String((e as Error).message || e || '连不上接口'));
    }
  }, []);
  useEffect(() => { void load(); }, [load]);
  const on = !!(st && st.aiAccess);
  const exe = (st && st.mcpExe) || 'xiaoman-rust-shell.exe';
  const mcpConfig = JSON.stringify({ mcpServers: { 'xiaoman-sing': { command: exe, args: ['--mcp'] } } }, null, 2);
  const cmdLine = `"${exe}" --mcp`;
  const aiPrompt = `请将「小满的歌」添加为本机的 MCP 服务器（名称 xiaoman-sing，传输方式 stdio，命令 "${exe}"，参数 "--mcp"），写入当前 AI 客户端的 MCP 配置，并说明如何重新加载使其生效。`;
  const flash = (msg: string, bad = false) => { setNote(msg); setNoteBad(bad); };
  const copyText = (text: string, okMsg: string) => {
    const done = () => flash(okMsg);
    const fail = () => flash('没复制上，请手动选中文本复制', true);
    const legacy = () => {
      try {
        const ta = document.createElement('textarea');
        ta.value = text; ta.setAttribute('readonly', '');
        ta.style.position = 'fixed'; ta.style.top = '-999px'; ta.style.opacity = '0';
        document.body.appendChild(ta); ta.focus(); ta.select();
        const ok = document.execCommand('copy');
        document.body.removeChild(ta);
        if (ok) done(); else fail();
      } catch { fail(); }
    };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      void navigator.clipboard.writeText(text).then(done).catch(legacy);
    } else legacy();
  };
  const toggle = (want: boolean) => {
    setBusy(true); setNote('');
    void post('settings', { aiAccess: want }).then((r) => {
      setBusy(false);
      if (r && r.ok) {
        flash(want ? '打开了：AI 客户端可以操作「小满的歌」' : '关掉了：AI 客户端连上也不会执行');
        void load();
      } else {
        flash((r && r.error) || '没存上，再试一次', true);
      }
    });
  };
  return (
    <div className="xm-page-inner xm-ai-page">
      <div className="xm-page-head">
        <div>
          <div className="xm-page-kicker">MCP</div>
          <div className="xm-page-title">AI 访问</div>
          <div className="xm-page-sub">让本机的 AI 客户端通过 MCP 操作「小满的歌」：查状态、学歌、播放、修音。默认关；关闭时 AI 客户端连上也不会执行。</div>
        </div>
        {onClose ? <button type="button" className="xm-btn xm-btn-sm" style={{ marginLeft: 'auto' }} onClick={onClose}>← 更多</button> : null}
      </div>

      {err ? (
        <div className="xm-access-err" role="alert">
          读不到 AI 访问状态：{err}
          <button type="button" className="xm-btn xm-btn-sm" style={{ marginLeft: 10 }} onClick={() => void load()}>重试</button>
        </div>
      ) : null}

      <section className="xm-setcard xm-ai-card" aria-label="AI 访问">
        <div className="xm-ai-row">
          <div className="xm-ai-rowhead">
            <span className="xm-ai-ico" aria-hidden><svg {...S}>{ICON_BOT}</svg></span>
            <div className="xm-ai-rowtext">
              <div className="xm-ai-rowtitle">允许 AI 客户端访问</div>
              <div className="xm-ai-rowsub">打开后，支持 MCP 的 AI 客户端（DSH、Argus 等）可以操作「小满的歌」。用的时候软件（或 DSH 里的小满的歌插件）要保持开着。</div>
            </div>
            <div className="xm-ai-ctl">
              <span className="xm-ai-statetxt" aria-hidden>{st ? (on ? '开' : '关') : ''}</span>
              <label className="xm-switch">
                <input type="checkbox" aria-label="允许 AI 客户端访问（MCP）" checked={on} disabled={!st || busy} onChange={(e) => toggle(e.target.checked)} />
                <i />
              </label>
            </div>
          </div>
          {note ? <div className={'xm-ai-note' + (noteBad ? ' is-bad' : '')} role="status">{note}</div> : null}
        </div>

        <div className="xm-ai-row">
          <div className="xm-ai-rowhead">
            <span className="xm-ai-ico" aria-hidden><svg {...S}>{ICON_PULSE}</svg></span>
            <div className="xm-ai-rowtext">
              <div className="xm-ai-rowtitle">访问状态</div>
              <div className="xm-ai-rowsub">客户端读取数据时「小满的歌」需保持运行（端口 17890，被占时自动用 17900–17920）。重启软件或 DSH 后仍按这里的设置。</div>
            </div>
            <span className={'xm-ai-pill' + (on ? ' is-on' : '')}><i aria-hidden />{st ? (on ? '已开启' : '已关闭') : '读取中…'}</span>
          </div>
        </div>

        <div className="xm-ai-row">
          <div className="xm-ai-rowhead">
            <span className="xm-ai-ico" aria-hidden><svg {...S}>{ICON_CHAT}</svg></span>
            <div className="xm-ai-rowtext">
              <div className="xm-ai-rowtitle">交给 AI 配置</div>
              <div className="xm-ai-rowsub">复制下面这段指令，发给能执行命令或改配置的 AI 客户端，让它把「小满的歌」写进自己的 MCP 配置。</div>
            </div>
            <div className="xm-ai-ctl">
              <button type="button" className="xm-btn xm-btn-sm" onClick={() => copyText(aiPrompt, '指令复制好了')}>复制指令</button>
            </div>
          </div>
          <code className="xm-ai-code">{aiPrompt}</code>
        </div>

        <div className="xm-ai-row">
          <div className="xm-ai-rowhead">
            <span className="xm-ai-ico" aria-hidden><svg {...S}>{ICON_TERM}</svg></span>
            <div className="xm-ai-rowtext">
              <div className="xm-ai-rowtitle">客户端配置</div>
              <div className="xm-ai-rowsub">在 AI 客户端的 MCP 设置里添加（stdio）。<code>command</code> 是当前这份程序的完整路径，参数带 <code>--mcp</code>。</div>
            </div>
            <div className="xm-ai-ctl">
              <button type="button" className="xm-btn xm-btn-sm" onClick={() => copyText(mcpConfig, 'MCP 配置复制好了')}>复制配置</button>
              <button type="button" className="xm-btn xm-btn-sm xm-btn-ghost" onClick={() => copyText(cmdLine, '命令复制好了')}>复制命令</button>
            </div>
          </div>
          <pre className="xm-ai-code xm-ai-json" aria-label="MCP 配置">{mcpConfig}</pre>
          <div className="xm-ai-cmdline"><span className="xm-ai-cmdlabel">等效命令</span><code>{cmdLine}</code></div>
        </div>
      </section>

      <p className="xm-more-note">
        <svg {...S} className="xm-ai-footico">{ICON_SHIELD}</svg>
        12 个工具：music_status / music_prepare / music_import_voice / music_train / music_train_status / music_search / music_learn / music_play / music_control / music_pitch / music_pitch_edit / music_pitch_undo
      </p>
    </div>
  );
}
