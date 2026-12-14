/**
 * 分页框架的两个独立页：模型（货架）、关于（版本/更新/许可）。
 * 2026-12-14：把原来藏在「学歌设置」抽屉里的货架和版本信息提出来做成分页。
 */
import React, { useEffect, useState } from 'react';
import { checkUpdate, startAppUpdate, type UpdateInfo } from './updates';

const BASE = '/api/dsh-xiaoman-cover';
const post = (path: string, body?: unknown) => fetch(BASE + '/' + path, {
  method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body ?? {}),
}).then((r) => r.json()).catch(() => ({ ok: false, error: '连不上插件接口' }));

const gb = (b: number) => (b >= 1e9 ? (b / 1e9).toFixed(1) + ' GB' : Math.max(1, Math.round(b / 1e6)) + ' MB');
const cleanName = (n: string) => n
  .replace(/[（(]([^（）()]*?)[，,][0-9.]+\s*(?:MB|GB)\s*[）)]/gi, '（$1）')
  .replace(/[（(]\s*[0-9.]+\s*(?:MB|GB)\s*[）)]/gi, '')
  .replace(/\s+/g, ' ')
  .trim() || n;

const SHELF_GROUPS: Array<{ step: string; title: string; hint: string }> = [
  { step: 'separate', title: '人声分离', hint: '把歌拆成「人声 + 伴奏」' },
  { step: 'karaoke', title: '拆主唱 / 和声', hint: '把主唱从和声、伴唱里拆出来' },
  { step: 'dereverb', title: '去混响', hint: '去掉房间回声，让干声更实' },
  { step: 'lyrics', title: '听词 / 歌词', hint: '认歌词、对时间' },
];

interface ModelStatus {
  id: string; step: string; name: string; note: string; license: string; desc?: string;
  installed: boolean; bytes: number; downloading?: { done: number; total: number }; error?: string;
}

export function ModelsPage({ onClose }: { onClose?: () => void }) {
  const [models, setModels] = useState<ModelStatus[] | null>(null);
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const [msg, setMsg] = useState('');
  const [refreshing, setRefreshing] = useState(false);
  const [stamp, setStamp] = useState('');
  const load = () => fetch(BASE + '/studio').then((r) => r.json()).then((r) => {
    if (r.ok) setModels(r.models ?? []);
  }).catch(() => setMsg('连不上插件接口'));
  useEffect(() => {
    void load();
    const t = window.setInterval(() => void load(), 3000);
    return () => window.clearInterval(t);
  }, []);
  const groups = [...SHELF_GROUPS, { step: '__other', title: '其他 / 训练底模', hint: '' }].map((g) => ({
    ...g,
    items: g.step === '__other'
      ? (models ?? []).filter((m) => !SHELF_GROUPS.some((x) => x.step === m.step))
      : (models ?? []).filter((m) => m.step === g.step),
  })).filter((g) => g.items.length);
  return (
    <div className="xm-page-inner">
      <div className="xm-page-head">
        <div>
          <div className="xm-page-title">模型</div>
          <div className="xm-sub" style={{ margin: 0 }}>「一键准备」按当前配方装好那几样；这里其他模型是给想折腾的人</div>
        </div>
        <div style={{ marginLeft: 'auto', display: 'flex', alignItems: 'center', gap: 8 }}>
          {stamp ? <span className="xm-sub" style={{ margin: 0 }}>{stamp}</span> : null}
          <button className="xm-btn xm-btn-sm" disabled={refreshing} onClick={() => { setRefreshing(true); void load().finally(() => { setRefreshing(false); setStamp('已刷新 ' + new Date().toLocaleTimeString()); window.setTimeout(() => setStamp(''), 4000); }); }}>{refreshing ? '刷新中…' : '刷新'}</button>
          {onClose ? <button className="xm-x" onClick={onClose}>✕</button> : null}
        </div>
      </div>
      {msg ? <div className="xm-warn is-bad">{msg}</div> : null}
      {models === null ? <div className="xm-sub">正在读货架…</div> : (
        <div className="xm-models">
          {groups.map((g) => (
            <div key={g.step} className="xm-model-group">
              <div className="xm-model-group-h" style={{ cursor: 'pointer' }} onClick={() => setOpen((o) => ({ ...o, [g.step]: !o[g.step] }))}>
                <b>{g.title}</b>{g.hint ? <span className="xm-sub" style={{ margin: 0 }}>{g.hint}</span> : null}
                <span className="xm-sub xm-toggle" style={{ marginLeft: 'auto', marginRight: 0 }}>{open[g.step] ? '收起' : '展开'}</span>
              </div>
              {open[g.step] ? g.items.map((m) => (
                <div key={m.id} className="xm-model">
                  <div className="xm-model-text">
                    <div className="xm-model-name">{cleanName(m.name)}{m.installed ? null : <em>{gb(m.bytes)}</em>}</div>
                    <div className="xm-model-note">{m.desc ? m.desc + ' · ' + m.license : m.note + ' · ' + m.license}</div>
                    {m.error ? <div className="xm-warn is-bad" style={{ marginTop: 6 }}>{m.error}</div> : null}
                  </div>
                  {m.installed ? <span className="xm-model-ok">已下好</span>
                    : m.downloading ? <span className="xm-model-ok">{Math.round((m.downloading.done / Math.max(1, m.downloading.total)) * 100)}%</span>
                      : <button className="xm-btn xm-btn-sm" onClick={() => { void post('model', { id: m.id }).then(() => void load()); }}>下载</button>}
                </div>
              )) : null}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

/** 打开软件/页面时弹的更新提示：有小满的歌本身（app）或 DSH 插件两种；说明从后端拿。 */
export function UpdateDialog({ info, onClose }: { info: UpdateInfo; onClose: () => void }) {
  const isApp = info.kind === 'app';
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const go = async () => {
    setErr('');
    setBusy(true);
    const r = await startAppUpdate();
    if (!r.ok) { setBusy(false); setErr(r.error || '更新没启动起来'); }
  };
  return (
    <div className="xm-tour" role="dialog" aria-modal="true">
      <div className="xm-tour-card">
        <div className="xm-tour-h">{info.latest ? `有新版本 v${info.latest}` : '有新版本'}</div>
        <p className="xm-tour-lead">{isApp ? '小满的歌' : 'DSH 插件 dsh-xiaoman-cover'} 现在是 v{info.local}。</p>
        {info.notes.length ? (
          <>
            <div className="xm-tour-sec">这一版有什么</div>
            <ul className="xm-tour-list">{info.notes.map((n, i) => <li key={i}>{n}</li>)}</ul>
          </>
        ) : (
          <p className="xm-tour-p">这一版的更新说明还没发出来。</p>
        )}
        {busy ? <p className="xm-tour-p">正在下载安装包…下好之后软件会自动关一下，装完自己回来。歌库、模型都不会动。</p> : null}
        {err ? <p className="xm-tour-p" style={{ color: '#ff9a9a' }}>{err}</p> : null}
        <div style={{ display: 'flex', gap: 8, marginTop: 8 }}>
          {isApp ? (
            <button className="xm-tour-ok" style={{ flex: 1, marginTop: 0 }} disabled={busy} onClick={() => void go()}>{busy ? '正在更新…' : '立即更新'}</button>
          ) : null}
          <button className="xm-tour-ok" style={{ flex: isApp ? 1 : undefined, marginTop: 0, background: 'transparent', color: 'inherit' }} disabled={busy} onClick={onClose}>{isApp ? '稍后再说' : '知道了'}</button>
        </div>
        <div className="xm-tour-foot">{isApp ? '更新时会自动退出并重新打开小满的歌；只换程序文件，不碰数据。' : '插件的更新在 DSH 的插件页里操作。'}</div>
      </div>
    </div>
  );
}

export function AboutPage() {
  const [ver, setVer] = useState<UpdateInfo | null>(null);
  const [checking, setChecking] = useState(false);
  const [checkedAt, setCheckedAt] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const check = (force = false) => {
    setChecking(true);
    checkUpdate(force)
      .then((u) => { if (u) setVer(u); })
      .catch(() => {})
      .finally(() => { setChecking(false); setCheckedAt('上次检查 ' + new Date().toLocaleTimeString()); });
  };
  useEffect(() => { check(false); }, []);
  const go = async () => {
    setErr('');
    setBusy(true);
    const r = await startAppUpdate();
    if (!r.ok) { setBusy(false); setErr(r.error || '更新没启动起来'); }
  };
  return (
    <div className="xm-page-inner">
      <div className="xm-page-head">
        <div>
          <div className="xm-page-title">关于</div>
          <div className="xm-sub" style={{ margin: 0 }}>小满的歌</div>
        </div>
      </div>
      <section className="xm-panel">
        <div className="xm-panel-h">版本</div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginTop: 8 }}>
          <b style={{ fontSize: 20 }}>{ver?.local ? 'v' + ver.local : '…'}</b>
          {ver ? (
            ver.update
              ? <span className="xm-warn is-tip" style={{ margin: 0, padding: '4px 10px' }}>有新版本 {ver.latest}</span>
              : <span className="xm-sub" style={{ margin: 0 }}>已是最新</span>
          ) : null}
          {checkedAt ? <span className="xm-sub" style={{ margin: 0, marginLeft: 'auto' }}>{checkedAt}</span> : null}
          <button className="xm-btn xm-btn-sm" style={{ marginLeft: checkedAt ? 8 : 'auto' }} disabled={checking} onClick={() => check(true)}>{checking ? '检查中…' : '检查更新'}</button>
        </div>
        {ver?.update ? (
          <>
            <div className="xm-panel-h" style={{ marginTop: 14 }}>这一版有什么</div>
            {ver.notes.length ? (
              <ul className="xm-tour-list" style={{ marginTop: 6 }}>{ver.notes.map((n, i) => <li key={i}>{n}</li>)}</ul>
            ) : (
              <div className="xm-sub" style={{ marginTop: 6 }}>这一版的更新说明还没发出来。</div>
            )}
            {ver.kind === 'app' ? (
              <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginTop: 10, flexWrap: 'wrap' }}>
                <button className="xm-btn xm-btn-sm" disabled={busy} onClick={() => void go()}>{busy ? '正在更新…' : '立即更新'}</button>
                {busy
                  ? <span className="xm-sub" style={{ margin: 0 }}>下好会自动退出软件并重新打开，稍等一会儿…</span>
                  : <span className="xm-sub" style={{ margin: 0 }}>自动下载安装包并安装，歌库和模型不会动。</span>}
                {err ? <span className="xm-warn" style={{ margin: 0 }}>{err}</span> : null}
              </div>
            ) : (
              <div className="xm-sub" style={{ marginTop: 10 }}>插件更新在 DSH 的插件页里操作。</div>
            )}
            <div className="xm-sub" style={{ marginTop: 10 }}>
              也可以手动下载：<a href="https://www.modelscope.cn/models/xiaomanla2026/xiaoman-sing-app" target="_blank" rel="noreferrer">ModelScope</a>
              {' · '}<a href="https://www.modelscope.ai/models/xiaomanla2026/xiaoman-sing-app" target="_blank" rel="noreferrer">ModelScope 国际站</a>
              {' · '}<a href="https://github.com/xiaomanla2026/xiaoman-sing-app/releases/latest" target="_blank" rel="noreferrer">GitHub</a>
              {' · '}<a href="https://huggingface.co/datasets/mmsljy/xiaoman-sing-app" target="_blank" rel="noreferrer">Hugging Face</a>
            </div>
          </>
        ) : null}
      </section>
      <section className="xm-panel">
        <div className="xm-panel-h">许可与来路</div>
        <div className="xm-sub" style={{ marginTop: 8 }}>
          桌面软件：PolyForm Noncommercial License 1.0.0（可免费用/改/再分发，不允许商业使用）。<br />
          DSH 插件：同一许可。<br />
          开源组件：DDSP-SVC 6.3（MIT）、Music-Source-Separation-Training（MIT）、OpenTune（AGPL-3.0，可选外部工具）、Qwen3-ASR（Apache-2.0）。
        </div>
        <div className="xm-sub" style={{ marginTop: 8 }}>
          插件仓库：<a href="https://github.com/xiaomanla2026/dsh-xiaoman-cover" target="_blank" rel="noreferrer">dsh-xiaoman-cover</a>
          {' · '}桌面软件：<a href="https://github.com/xiaomanla2026/xiaoman-sing-app" target="_blank" rel="noreferrer">xiaoman-sing-app</a>
        </div>
      </section>
    </div>
  );
}
