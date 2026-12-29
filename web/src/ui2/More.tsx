/**
 * 「更多」页（2026-12-18 效果图）：低频的管理入口都收在这里——模型 / 训练 / 设置 / 关于。
 */
import React from 'react';

type MoreTarget = 'models' | 'train' | 'settings' | 'about' | 'access' | 'ai';

const ITEMS: Array<{ id: MoreTarget; title: string; sub: string; icon: React.ReactNode }> = [
  {
    id: 'models', title: '模型', sub: '正在用的都装好了；想换更好的再来看',
    icon: <><path d="M12 2 2 7l10 5 10-5-10-5z" /><path d="m2 17 10 5 10-5" /><path d="m2 12 10 5 10-5" /></>,
  },
  {
    id: 'train', title: '训练我的声音', sub: '给我一段干净的干声，唱起来会更像本人',
    icon: <path d="M3 12h2l2.5-7 4 14 3-9 2 3h4.5" />,
  },
  {
    id: 'access', title: '接入记录', sub: '谁在远端点了歌、是不是被批准的接入',
    icon: <><path d="M12 3 5 6v6c0 4.2 2.9 7.4 7 9 4.1-1.6 7-4.8 7-9V6l-7-3z" /><path d="m9 12 2 2 4-4" /></>,
  },
  {
    id: 'ai', title: 'AI 访问', sub: 'MCP：让 AI 客户端来学歌、点歌、修音（默认关）',
    icon: <><rect x="4" y="8" width="16" height="11" rx="3" /><path d="M12 4v4" /><path d="M9 13v.01M15 13v.01" /><path d="M9 16h6" /></>,
  },
  {
    id: 'settings', title: '设置', sub: '我的声音、一键准备、路径、主题',
    icon: <><circle cx="12" cy="12" r="3" /><path d="M12 2v3M12 19v3M4.9 4.9 7 7M17 17l2.1 2.1M2 12h3M19 12h3M4.9 19.1 7 17M17 7l2.1-2.1" /></>,
  },
  {
    id: 'about', title: '关于', sub: '版本与更新',
    icon: <><circle cx="12" cy="12" r="10" /><path d="M12 16v-4" /><path d="M12 8h.01" /></>,
  },
];

export function MorePage({ onGo }: { onGo: (nav: MoreTarget) => void }) {
  const ico = {
    viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 1.8,
    strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const, 'aria-hidden': true,
  };
  return (
    <div className="xm-page-inner">
      <div className="xm-page-head">
        <div>
          
          <div className="xm-page-title">其他工具</div>
              <div className="xm-page-sub">想换模型、训练音色或改设置时再来。</div>
        </div>
      </div>
      <div className="xm-more-grid">
        {ITEMS.map((it) => (
          <button key={it.id} type="button" className="xm-tile" onClick={() => onGo(it.id)}>
            <span className="xm-tile-ico"><svg {...ico}>{it.icon}</svg></span>
            <span className="xm-tile-text"><b>{it.title}</b><span>{it.sub}</span></span>
            <span className="xm-tile-arrow" aria-hidden>→</span>
          </button>
        ))}
      </div>
      <p className="xm-more-note">这里都是可选项；不碰也能正常听、正常学。</p>
    </div>
  );
}
