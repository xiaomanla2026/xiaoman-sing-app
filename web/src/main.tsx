import React from 'react';
import { createRoot } from 'react-dom/client';
import { App2 } from './ui2/App';

/** 2026-12-18 审计 P2-7：未捕获错误只写控制台 + 右下角小提示，不再把整屏铺成红色堆栈 */
function showErr(msg: string) {
  try { console.error(msg); } catch { /* ignore */ }
  let el = document.getElementById('boot-err');
  if (!el) {
    el = document.createElement('div');
    el.id = 'boot-err';
    (el as HTMLElement).style.cssText = 'color:#ffe3c2;background:rgba(24,20,20,.94);padding:11px 14px;border-radius:14px;font:12.5px/1.6 "Microsoft YaHei",sans-serif;position:fixed;right:16px;bottom:16px;max-width:360px;z-index:99999;box-shadow:0 12px 30px rgba(0,0,0,.35);cursor:pointer';
    el.title = '详细信息已写到控制台日志；点一下关闭';
    el.textContent = '出了点小状况，已记到日志；界面还能继续用。';
    el.onclick = () => el?.remove();
    document.body.appendChild(el);
  }
}
window.addEventListener('error', (e) => showErr('[error] ' + (e.message || '') + '\n' + ((e.error && e.error.stack) || '')));
window.addEventListener('unhandledrejection', (e) => showErr('[rejection] ' + String((e.reason && e.reason.stack) || e.reason)));

/** 渲染出错时的友好兜底：不整页白屏，给一个重载按钮（数据在磁盘上，不受影响） */
class ErrorBoundary extends React.Component<{ children: React.ReactNode }, { err: Error | null }> {
  state: { err: Error | null } = { err: null };
  static getDerivedStateFromError(err: Error) { return { err }; }
  componentDidCatch(err: Error, info: React.ErrorInfo) { try { console.error('[ui crash]', err, info?.componentStack || ''); } catch { /* ignore */ } }
  render() {
    if (!this.state.err) return this.props.children;
    return (
      <div style={{ position: 'fixed', inset: 0, display: 'grid', placeItems: 'center', padding: 24, background: 'linear-gradient(180deg,#eef5ff,#dbe9ff)', color: '#1e3466', fontFamily: '"Microsoft YaHei",sans-serif', zIndex: 99999 }}>
        <div style={{ maxWidth: 460, width: '100%', background: 'rgba(255,255,255,.82)', borderRadius: 22, padding: '24px 26px', boxShadow: '0 24px 60px -30px rgba(30,52,102,.5), inset 0 0 0 1px rgba(255,255,255,.7)' }}>
          <div style={{ fontSize: 12, fontWeight: 700, letterSpacing: '.08em', color: 'rgba(30,52,102,.7)' }}>小满的歌</div>
          <div style={{ marginTop: 6, fontSize: 22, fontWeight: 900 }}>页面出了点问题</div>
          <div style={{ marginTop: 8, fontSize: 13, lineHeight: 1.75, color: 'rgba(30,52,102,.78)' }}>歌库、模型和设置都存在硬盘上，没有丢。点下面的按钮重新加载界面通常就好了；如果还不行，把控制台里的报错告诉我。</div>
          <button type="button" onClick={() => window.location.reload()} style={{ marginTop: 16, height: 40, padding: '0 20px', border: 0, borderRadius: 12, background: '#25306e', color: '#fff', fontSize: 14, fontWeight: 800, cursor: 'pointer' }}>重新加载</button>
          <div title={String(this.state.err?.message || '')} style={{ marginTop: 12, fontSize: 11.5, color: 'rgba(30,52,102,.55)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{String(this.state.err?.message || '')}</div>
        </div>
      </div>
    );
  }
}

// ---------- 右键菜单：全局带 剪切/复制/粘贴/全选 + 刷新/回顶 ----------
// 剪贴板读写：软件端（shell.mjs）有本地桥 /api/xm-clipboard，WebView2 里最稳；浏览器预览退回 navigator.clipboard
const CLIP_API = '/api/xm-clipboard';
async function readClipboard(): Promise<string | null> {
  try {
    const r = await fetch(CLIP_API, { cache: 'no-store' });
    if (r.ok) { const j = await r.json(); if (j.ok && typeof j.text === 'string') return j.text; }
  } catch { /* 不是软件端壳：退回浏览器 API */ }
  try { return await navigator.clipboard.readText(); } catch { return null; }
}
async function writeClipboard(text: string): Promise<boolean> {
  try { const r = await fetch(CLIP_API, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ text }) }); if (r.ok) return true; } catch { /* ignore */ }
  try { await navigator.clipboard.writeText(text); return true; } catch { return false; }
}

const menu = document.createElement('div');
menu.id = 'xm-menu';
// 2027-01-01：弹层（.xm-overlay / .xm-ux-modal）会被提到 top layer（popover），普通 z-index 再高也会被它盖住。
// 右键菜单自己也作为手动 popover 打开，保证在「让我学这首」等弹层的毛玻璃/面板之上。
menu.setAttribute('popover', 'manual');
Object.assign(menu.style, {
  position: 'fixed', zIndex: '99998', display: 'none', minWidth: '156px', margin: '0', inset: 'auto', width: 'auto', height: 'auto',
  background: 'rgba(23,27,41,.97)', border: '1px solid #2c3348', borderRadius: '10px',
  padding: '6px', boxShadow: '0 12px 40px rgba(0,0,0,.45)', fontSize: '13px',
  color: '#e8ecf3', backdropFilter: 'blur(10px)',
});
document.body.appendChild(menu);
// 点菜单项时别把输入框的选区/焦点抢走
menu.addEventListener('mousedown', (e) => e.preventDefault());

function menuItem(label: string, onClick: () => void, disabled = false) {
  const it = document.createElement('div');
  it.textContent = label;
  Object.assign(it.style, {
    padding: '8px 12px', borderRadius: '7px', cursor: disabled ? 'default' : 'pointer', userSelect: 'none',
    opacity: disabled ? '.38' : '1',
  });
  it.onmouseenter = () => { if (!disabled) it.style.background = 'rgba(255,255,255,.08)'; };
  it.onmouseleave = () => { it.style.background = 'transparent'; };
  it.onclick = () => { if (disabled) return; hideMenu(); onClick(); };
  return it;
}
function menuSep() {
  const s = document.createElement('div');
  Object.assign(s.style, { height: '1px', background: '#2c3348', margin: '5px 4px' });
  return s;
}
function hideMenu() {
  try { if (menu.matches(':popover-open')) menu.hidePopover(); } catch { /* ignore */ }
  menu.style.display = 'none';
}

type EditEl = HTMLInputElement | HTMLTextAreaElement | HTMLElement;
let ctxEdit: EditEl | null = null;
let ctxSelText = '';
let ctxRange: Range | null = null;
let ctxStart = 0;
let ctxEnd = 0;

function editableOf(t: EventTarget | null): EditEl | null {
  const el = t as HTMLElement | null;
  const found = el?.closest?.('input, textarea, [contenteditable="true"], [contenteditable=""]') as EditEl | null;
  return found || null;
}
function editWritable(ed: EditEl): boolean {
  if (ed instanceof HTMLInputElement || ed instanceof HTMLTextAreaElement) return !ed.disabled && !ed.readOnly;
  return ed.isContentEditable;
}
function editSelectedText(ed: EditEl): string {
  if (ed instanceof HTMLInputElement || ed instanceof HTMLTextAreaElement) {
    try { return ed.value.slice(ed.selectionStart ?? 0, ed.selectionEnd ?? 0); } catch { return ''; }
  }
  return window.getSelection()?.toString() ?? '';
}
function focusEdit(ed: EditEl) {
  try { ed.focus({ preventScroll: true }); } catch { try { ed.focus(); } catch { /* ignore */ } }
}
function restoreEditSelection(ed: EditEl) {
  if (ed instanceof HTMLInputElement || ed instanceof HTMLTextAreaElement) {
    try { ed.setSelectionRange(ctxStart, ctxEnd); } catch { /* number 等输入框不支持选区 */ }
  } else if (ctxRange) {
    const sel = window.getSelection();
    if (sel) { sel.removeAllRanges(); sel.addRange(ctxRange); }
  }
}
function restoreWindowSelection() {
  if (!ctxRange) return;
  const sel = window.getSelection();
  if (sel) { sel.removeAllRanges(); sel.addRange(ctxRange); }
}
function insertIntoEdit(ed: EditEl, text: string) {
  if (!editWritable(ed)) return;
  if (ed instanceof HTMLInputElement || ed instanceof HTMLTextAreaElement) {
    let start = ctxStart;
    let end = ctxEnd;
    try { if (ctxEdit !== ed) { start = ed.selectionStart ?? ed.value.length; end = ed.selectionEnd ?? start; } } catch { start = start ?? ed.value.length; end = start; }
    const next = ed.value.slice(0, start) + text + ed.value.slice(end);
    const proto = ed instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
    try { if (setter) setter.call(ed, next); else ed.value = next; } catch { ed.value = next; }
    try { ed.setSelectionRange(start + text.length, start + text.length); } catch { /* ignore */ }
    ed.dispatchEvent(new Event('input', { bubbles: true }));
    return;
  }
  focusEdit(ed);
  restoreEditSelection(ed);
  try {
    if (document.execCommand('insertText', false, text)) return;
  } catch { /* fallthrough */ }
  const sel = window.getSelection();
  if (!sel || !sel.rangeCount) return;
  const range = sel.getRangeAt(0);
  range.deleteContents();
  const node = document.createTextNode(text);
  range.insertNode(node);
  range.setStartAfter(node); range.collapse(true);
  sel.removeAllRanges(); sel.addRange(range);
  ed.dispatchEvent(new Event('input', { bubbles: true }));
}

window.addEventListener('contextmenu', (e) => {
  const t = e.target as HTMLElement;
  // 组件自己认领了右键（学歌进度 / 歌库卡片）：不弹全局菜单；属性 + 类名双保险
  const path = typeof e.composedPath === 'function' ? e.composedPath() : [];
  const claim = path.some((n) => {
    const el = n as HTMLElement;
    return !!el && typeof el.matches === 'function' && (el.dataset?.xmMenu !== undefined || el.matches('.xm-card, .xm-job'));
  }) || !!t.closest?.('[data-xm-menu], .xm-card, .xm-job');
  if (claim) return;
  e.preventDefault();

  // 记下当时的输入框/选区：点菜单时用
  const ed = editableOf(e.target);
  ctxEdit = ed;
  ctxSelText = ed ? editSelectedText(ed) : (window.getSelection()?.toString() ?? '');
  ctxRange = null;
  const wsel = window.getSelection();
  if (wsel && wsel.rangeCount > 0) ctxRange = wsel.getRangeAt(0).cloneRange();
  ctxStart = 0; ctxEnd = 0;
  if (ed instanceof HTMLInputElement || ed instanceof HTMLTextAreaElement) {
    try { ctxStart = ed.selectionStart ?? 0; ctxEnd = ed.selectionEnd ?? ctxStart; } catch { /* ignore */ }
  }
  const writable = !!ed && editWritable(ed);
  const hasSel = !!ctxSelText;

  menu.innerHTML = '';
  const copy = () => {
    if (ed) {
      focusEdit(ed);
      restoreEditSelection(ed);
      const txt = ctxSelText || editSelectedText(ed);
      if (!txt) return;
      try { if (document.execCommand('copy')) return; } catch { /* fallback */ }
      void writeClipboard(txt);
      return;
    }
    restoreWindowSelection();
    if (!ctxSelText) return;
    try { if (document.execCommand('copy')) return; } catch { /* fallback */ }
    void writeClipboard(ctxSelText);
  };
  const cut = () => {
    if (!ed || !writable || !ctxSelText) return;
    focusEdit(ed);
    restoreEditSelection(ed);
    try { if (document.execCommand('cut')) return; } catch { /* fallback */ }
    void writeClipboard(ctxSelText);
    insertIntoEdit(ed, '');
  };
  const paste = () => {
    if (!ed || !writable) return;
    const target = ed;
    void readClipboard().then((text) => {
      if (text == null) return;
      focusEdit(target);
      restoreEditSelection(target);
      insertIntoEdit(target, text);
    });
  };
  const selectAll = () => {
    if (ed) {
      focusEdit(ed);
      if (ed instanceof HTMLInputElement || ed instanceof HTMLTextAreaElement) {
        try { ed.select(); } catch { try { ed.setSelectionRange(0, ed.value.length); } catch { /* ignore */ } }
      } else {
        const range = document.createRange();
        range.selectNodeContents(ed);
        const sel = window.getSelection();
        if (sel) { sel.removeAllRanges(); sel.addRange(range); }
      }
      return;
    }
    const sel = window.getSelection();
    if (sel) { sel.removeAllRanges(); const range = document.createRange(); range.selectNodeContents(document.body); sel.addRange(range); }
  };

  menu.appendChild(menuItem('剪切', cut, !(writable && hasSel)));
  menu.appendChild(menuItem('复制', copy, !hasSel));
  menu.appendChild(menuItem('粘贴', paste, !writable));
  menu.appendChild(menuItem('全选', selectAll));
  menu.appendChild(menuSep());
  menu.appendChild(menuItem('刷新页面', () => location.reload()));
  menu.appendChild(menuItem('回到顶部', () => {
    // 界面内容在 ui2 自己的滚动容器里（.xm-lib 等）；直接归零，不用 smooth（WebView2 里 smooth 不保证生效）
    const scrollables = [...document.querySelectorAll('*')].filter((el) => {
      const st = getComputedStyle(el as HTMLElement);
      return (el as HTMLElement).scrollHeight > (el as HTMLElement).clientHeight + 20 && /auto|scroll|overlay/.test(st.overflowY);
    });
    scrollables.forEach((el) => { try { (el as HTMLElement).scrollTop = 0; } catch { /* ignore */ } });
    document.scrollingElement?.scrollTo({ top: 0 });
    try { document.documentElement.scrollTop = 0; document.body.scrollTop = 0; } catch { /* ignore */ }
    window.scrollTo(0, 0);
  }));
  menu.style.display = 'block';
  menu.style.visibility = 'hidden';
  try {
    const m = menu as HTMLDivElement & { showPopover?: () => void };
    if (typeof m.showPopover === 'function' && !menu.matches(':popover-open')) m.showPopover();
  } catch { /* 旧内核没有 popover：退化为普通 fixed 层 */ }
  const rect = menu.getBoundingClientRect();
  const x = Math.max(4, Math.min(e.clientX, window.innerWidth - rect.width - 6));
  const y = Math.max(4, Math.min(e.clientY, window.innerHeight - rect.height - 6));
  menu.style.left = x + 'px';
  menu.style.top = y + 'px';
  menu.style.visibility = 'visible';
}, { capture: true });

window.addEventListener('mousedown', (e) => {
  if (!menu.contains(e.target as Node)) hideMenu();
});
window.addEventListener('keydown', (e) => { if (e.key === 'Escape') hideMenu(); });

// 2026-12-20：桌面端迷你播放器窗口（?mini=1）——主窗口放歌时关闭到托盘，原生壳弹出这个小工具窗
import { MiniPlayerWindow } from './MiniPlayerWindow';
import { getEngine } from './core/engine';
const MINI = new URLSearchParams(location.search).has('mini');
if (!MINI) {
  try {
    // 把播放状态报给原生壳（WebView2 postMessage）：关窗口时「正在放歌」才弹迷你播放器
    const engine = getEngine();
    const postState = () => {
      try {
        const st = engine.getState();
        (window as unknown as { chrome?: { webview?: { postMessage: (m: unknown) => void } } }).chrome?.webview?.postMessage({ type: 'xm-state', playing: !!st.playing, hasSong: !!st.current });
      } catch { /* 普通浏览器预览里没有壳 */ }
    };
    engine.subscribe(postState);
    window.setTimeout(postState, 800);

    // 2026-12-20：迷你播放器窗口是另一个 WebView2 页面，有自己的 JS 环境/引擎——通过 BroadcastChannel 把主窗口的播放状态
    // 广播给它（它只显示/发命令），否则迷你窗里会是空的「还没有在播放的歌」。命令由主窗口的引擎执行。
    try {
      if (typeof BroadcastChannel !== 'undefined') {
        const ch = new BroadcastChannel('xm-player-bridge');
        const snap = () => {
          const st = engine.getState();
          return {
            t: engine.time || 0, playing: !!st.playing, duration: st.duration || 0, volume: st.volume,
            current: st.current ? { id: st.current.id, title: st.current.title, artist: st.current.artist, kind: (st.current as { kind?: string }).kind, lyrics: st.current.lyrics || [] } : null,
            error: st.error || null,
          };
        };
        const push = () => { try { ch.postMessage({ type: 'state', snap: snap() }); } catch { /* ignore */ } };
        ch.onmessage = (ev) => {
          const m = ev.data as { type?: string; cmd?: string; delta?: number; t?: number; v?: number; id?: string; queue?: string[] } | null;
          if (!m) return;
          if (m.type === 'hello') { push(); return; }
          if (m.type !== 'cmd') return;
          try {
            if (m.cmd === 'toggle') engine.toggle();
            else if (m.cmd === 'step') engine.step(m.delta === -1 ? -1 : 1);
            else if (m.cmd === 'seek') engine.seek(Math.max(0, Number(m.t) || 0));
            else if (m.cmd === 'volume') engine.setVolume(Math.max(0, Math.min(1, Number((m as { v?: number }).v) || 0)));
            else if (m.cmd === 'stop') engine.stop();
            else if (m.cmd === 'pause') engine.pause();
            else if (m.cmd === 'play' && m.id) void engine.playSong(String(m.id), Array.isArray((m as { queue?: unknown }).queue) ? ((m as { queue?: string[] }).queue as string[]) : undefined);
          } catch { /* ignore */ }
          push();
          // seek 后 audio.currentTime 可能下一拍才更新：再补发两次
          window.setTimeout(push, 60);
          window.setTimeout(push, 260);
        };
        engine.subscribe(push);
        window.setTimeout(push, 600);
      }
    } catch { /* ignore */ }
  } catch { /* ignore */ }
}
try {
  createRoot(document.getElementById('root')!).render(<ErrorBoundary>{MINI ? <MiniPlayerWindow /> : <App2 />}</ErrorBoundary>);
} catch (e: any) {
  showErr('[render] ' + (e && e.stack || e));
}
