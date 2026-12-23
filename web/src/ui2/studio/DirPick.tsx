import React, { useEffect, useState } from 'react';
import { IcoTrash, IcoBroom, IcoFolder, IcoVolume, IcoMusic, IcoDoc, IcoDisc, IcoCheck } from '../icons';
import { BASE } from './shared';

export function DirPick({ start, title, hint, multi, fileMode, ext, onPick, onClose }: { start: string; title: string; hint?: string; multi?: boolean; fileMode?: boolean; ext?: string; onPick: (p: string) => void; onClose: () => void }) {
  const [list, setList] = useState<{ dir: string; parent: string; dirs: string[]; places?: { name: string; path: string; audios: number; dirs: number }[]; files?: { name: string; path: string }[] }>({ dir: '', parent: '', dirs: [] });
  // 多选：从歌曲拆的时候一次勾几首歌（files 是这个目录里的音频文件）；fileMode：选单个文件（比如声音模型 .pt），点一下文件就选中
  const [sel, setSel] = useState<string[]>([]);
  const [err, setErr] = useState('');
  // 2026-12-23 Batch 49：首次读目录/切换目录时显示「正在读…」，不再首帧显示「这里没有子文件夹」。
  const [loading, setLoading] = useState(true);
  const go = (p: string) => { setLoading(true); return fetch(BASE + '/browse?path=' + encodeURIComponent(p) + (ext ? '&ext=' + encodeURIComponent(ext) : '')).then((r) => r.json()).then((r) => {
    if (r.ok) { setList({ dir: r.dir ?? '', parent: r.parent ?? '', dirs: r.dirs ?? [], places: r.places, files: r.files ?? [] }); setErr(''); } else setErr(r.error ?? '读不了这个目录');
  }).catch(() => setErr('连不上插件接口')).finally(() => setLoading(false)); };
  useEffect(() => { void go(start || '@drives'); }, []);
  const shortName = (p: string) => String(p ?? '').split(/[\\/]/).filter(Boolean).pop() || String(p ?? '');
  const atPlaces = !list.dir && (list.places?.length ?? 0) > 0;
  const exts = (ext || '').split(',').map((x) => x.trim().toLowerCase()).filter(Boolean);
  const fileList = (list.files ?? []).filter((f) => !exts.length || exts.some((e) => f.name.toLowerCase().endsWith('.' + e)));
  const showFiles = (multi || fileMode) && fileList.length > 0;
  return (
    <div className="xm-overlay" role="dialog" aria-modal="true" aria-label={title}>
      <div className="xm-scrim" title="点空白处关闭" onClick={onClose} />
      <div className="xm-drawer xm-pick">
        <div className="xm-drawer-head">
          <div className="xm-drawer-title">{title}</div>
          <button className="xm-x" onClick={onClose} title="关闭" aria-label="关闭">✕</button>
        </div>
        {hint ? <div className="xm-sub" style={{ marginTop: 2 }}>{hint}</div> : null}
        {err ? <div className="xm-warn is-bad">{err}</div> : null}
        {loading ? <div className="xm-sub">正在读…</div> : atPlaces ? (
          <div className="xm-place-grid">
            {(list.places ?? []).map((p) => (
              <button key={p.path} className="xm-place-card" onClick={() => void go(p.path)}>
                <span className="xm-place-ico">{p.name === '音乐' ? <IcoMusic /> : <IcoDisc />}</span>
                <span className="xm-place-name">{p.name}</span>
                <span className="xm-place-sub">{p.audios > 0 ? `${p.audios} 首音频` : p.dirs > 0 ? `${p.dirs} 个文件夹` : '空'}</span>
              </button>
            ))}
          </div>
        ) : (
          <>
            <div className="xm-crumb-bar">
              <button className="xm-btn xm-btn-sm" onClick={() => void go(list.parent || '@drives')}>← 返回</button>
              <span className="xm-crumb-now">{shortName(list.dir)}</span>
            </div>
            <div className="xm-pick-grid">
              {list.dirs.map((d) => (
                <button key={d} className="xm-pick-card" onClick={() => void go(d)}>
                  <span><IcoFolder /></span>
                  <span className="xm-pick-card-name">{shortName(d)}</span>
                </button>
              ))}
            </div>
            {showFiles ? (
              <div className="xm-pick-list" style={{ marginTop: 8 }}>
                {fileList.map((f) => {
                  const on = multi ? sel.includes(f.path) : false;
                  return (
                    <button key={f.path} className={'xm-pick-item' + (on ? ' is-on' : '')} title={f.path}
                      onClick={() => { if (fileMode) { onPick(f.path); onClose(); return; } setSel((v) => (on ? v.filter((x) => x !== f.path) : [...v, f.path])); }}>
                      <span className="xm-pick-ico">{fileMode ? <IcoMusic /> : <IcoCheck on={on} />}</span>
                      <span>{f.name}</span>
                    </button>
                  );
                })}
              </div>
            ) : null}
            {!loading && !list.dirs.length && !showFiles ? <div className="xm-sub">{multi || fileMode ? '这里没有可用文件' : '这里没有子文件夹'}</div> : null}
          </>
        )}
        <div className="xm-pick-foot">
          {!atPlaces && !fileMode ? (
            <button className="xm-btn" onClick={() => onPick(multi ? sel.join('\n') : list.dir)} disabled={multi ? !sel.length : !list.dir}>
              {multi ? (sel.length ? `选这些（${sel.length} 首）` : '先勾选歌') : '就放这里'}
            </button>
          ) : null}
          {fileMode ? <span className="xm-sub" style={{ margin: 0 }}>点文件即选中</span> : null}
          <button className="xm-btn xm-btn-sm" onClick={onClose}>取消</button>
        </div>
      </div>
    </div>
  );
}
