/** 2026-12-23 Batch 49：统一的线性 SVG 图标（替代界面里的 emoji/Unicode 结构图标，跨字体渲染一致、随文字颜色变化）。 */
import React from 'react';

const base = { viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 1.9, strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const, width: '1em', height: '1em', 'aria-hidden': true as const };

export const IcoTrash = () => <svg {...base}><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6" /></svg>;
export const IcoBroom = () => <svg {...base}><path d="M14 4l6 6M12 6l6 6M13 9l-7 7-2 5 5-2 7-7M5 14l5 5" /></svg>;
export const IcoFolder = () => <svg {...base}><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /></svg>;
export const IcoMusic = () => <svg {...base}><path d="M9 18V5l11-2v13M9 18a3 3 0 1 1-3-3 3 3 0 0 1 3 3zM20 16a3 3 0 1 1-3-3 3 3 0 0 1 3 3z" /></svg>;
export const IcoDoc = () => <svg {...base}><path d="M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6" /></svg>;
export const IcoDisc = () => <svg {...base}><circle cx="12" cy="12" r="9" /><circle cx="12" cy="12" r="2.5" /></svg>;
export const IcoVolume = ({ on }: { on: boolean }) => on
  ? <svg {...base}><path d="M4 9v6h4l5 4V5L8 9zM16 9a4 4 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11" /></svg>
  : <svg {...base}><path d="M4 9v6h4l5 4V5L8 9zM17 9l5 6M22 9l-5 6" /></svg>;
export const IcoCheck = ({ on }: { on: boolean }) => on
  ? <svg {...base}><rect x="4" y="4" width="16" height="16" rx="3" fill="currentColor" /><path d="M8 12l3 3 5-6" stroke="#fff" /></svg>
  : <svg {...base}><rect x="4" y="4" width="16" height="16" rx="3" /></svg>;
