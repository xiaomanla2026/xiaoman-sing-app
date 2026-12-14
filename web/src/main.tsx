import React from 'react';
import { createRoot } from 'react-dom/client';
import { App2 } from './ui2/App';

function showErr(msg: string) {
  let el = document.getElementById('boot-err');
  if (!el) {
    el = document.createElement('pre');
    el.id = 'boot-err';
    (el as HTMLElement).style.cssText = 'color:#ff9a9a;background:#140b0b;padding:16px;font:12px/1.5 monospace;white-space:pre-wrap;position:fixed;inset:0;z-index:99999;overflow:auto';
    document.body.appendChild(el);
  }
  el.textContent += msg + '\n\n';
}
window.addEventListener('error', (e) => showErr('[error] ' + (e.message || '') + '\n' + ((e.error && e.error.stack) || '')));
window.addEventListener('unhandledrejection', (e) => showErr('[rejection] ' + String((e.reason && e.reason.stack) || e.reason)));

// ---------- 右键：用自己的菜单，不出浏览器的 ----------
const menu = document.createElement('div');
menu.id = 'xm-menu';
Object.assign(menu.style, {
  position: 'fixed', zIndex: '99998', display: 'none', minWidth: '132px',
  background: 'rgba(23,27,41,.97)', border: '1px solid #2c3348', borderRadius: '10px',
  padding: '6px', boxShadow: '0 12px 40px rgba(0,0,0,.45)', fontSize: '13px',
  color: '#e8ecf3', backdropFilter: 'blur(10px)',
});
document.body.appendChild(menu);

function menuItem(label: string, onClick: () => void) {
  const it = document.createElement('div');
  it.textContent = label;
  Object.assign(it.style, {
    padding: '8px 12px', borderRadius: '7px', cursor: 'pointer', userSelect: 'none',
  });
  it.onmouseenter = () => { it.style.background = 'rgba(255,255,255,.08)'; };
  it.onmouseleave = () => { it.style.background = 'transparent'; };
  it.onclick = () => { hideMenu(); onClick(); };
  return it;
}

function hideMenu() { menu.style.display = 'none'; }

window.addEventListener('contextmenu', (e) => {
  const t = e.target as HTMLElement;
  // 输入框/可编辑区：放给浏览器原生菜单（剪切/复制/粘贴）
  if (t.closest?.('input, textarea, [contenteditable="true"], [contenteditable=""]')) return;
  // 组件自己认领了右键（学歌进度 / 歌库卡片）：不弹全局菜单；属性 + 类名双保险
  const path = typeof e.composedPath === 'function' ? e.composedPath() : [];
  const claim = path.some((n) => {
    const el = n as HTMLElement;
    return !!el && typeof el.matches === 'function' && (el.dataset?.xmMenu !== undefined || el.matches('.xm-card, .xm-job'));
  }) || !!t.closest?.('[data-xm-menu], .xm-card, .xm-job');
  if (claim) return;
  e.preventDefault();
  menu.innerHTML = '';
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
  const x = Math.min(e.clientX, window.innerWidth - 150);
  const y = Math.min(e.clientY, window.innerHeight - 130);
  menu.style.left = x + 'px';
  menu.style.top = y + 'px';
}, { capture: true });

window.addEventListener('mousedown', (e) => {
  if (!menu.contains(e.target as Node)) hideMenu();
});
window.addEventListener('keydown', (e) => { if (e.key === 'Escape') hideMenu(); });

try {
  createRoot(document.getElementById('root')!).render(<App2 />);
} catch (e: any) {
  showErr('[render] ' + (e && e.stack || e));
}
