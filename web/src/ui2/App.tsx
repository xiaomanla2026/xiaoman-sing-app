/**
 * 新框架入口（ui2）：歌库 / 播放 / 学歌 / 模型 / 训练 / 设置 / 关于 分页。
 * 2026-12-14：把原来的抽屉（学歌设置、训练、修音）改成顶部导航分页；
 * 货架和版本信息独立成「模型」「关于」两页。
 * 不依赖旧 ui/ 的 App、样式或组件；只复用 engine（播放状态）和 api（后端接口）。
 */
import React, { useEffect, useState, useSyncExternalStore } from 'react';
import { api } from '../core/api';
import { getEngine } from '../core/engine';
import { CSS } from './style';
import { useTheme, type Theme } from './theme';
import { Library } from './Library';
import { NowPlaying } from './NowPlaying';
import { MiniBar } from './MiniBar';
import { LearnSheet, type LearnTab } from './Learn';
import { StudioSheet } from './Studio';
import { TrainSheet } from './TrainSheet';
import { EditSheet } from './Edit';
import { ModelsPage, AboutPage, UpdateDialog } from './Pages';
import { checkUpdate, type UpdateInfo } from './updates';

function Toast() {
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  if (!s.toast) return null;
  return <div className="xm-toast">{s.toast.text}</div>;
}

/** 第一次安装后的引导：三步、为什么按预设走、最容易踩的坑。只在第一次出现。 */
function TourCard({ onClose }: { onClose: (telemetry?: boolean) => void }) {
  return (
    <div className="xm-tour" role="dialog" aria-modal="true">
      <div className="xm-tour-card">
        <div className="xm-tour-h">第一次用，先看这几条</div>
        <p className="xm-tour-lead">按预设走最省事。下面这些默认值就是调好的，先跑通，再折腾参数。</p>

        <div className="xm-tour-sec">三步跑起来</div>
        <ol className="xm-tour-list">
          <li>「设置 → 一键准备」装环境和模型（推荐配方约 913 MB 环境 + 1.8 GB 模型），慢慢下，别关窗口。</li>
          <li>「学歌」给歌名或本地文件，等它学，一首大约 7–10 分钟。</li>
          <li>学会了在歌库点开就听；要调哪里，播放页右上角有「修音」。</li>
        </ol>

        <div className="xm-tour-sec">第一次先按预设跑通</div>
        <p className="xm-tour-p">有独立显卡用「推荐」；没独显或配置小，用「快速」或「轻量」。链路改一处就要整首重学，第一次先别动。</p>

        <div className="xm-tour-sec">它都能干什么</div>
        <ul className="xm-tour-list">
          <li><b>歌库</b>：点开就听她的版本，有歌词。</li>
          <li><b>学新歌</b>：B 站链接/BV 号，或本地音频（flac 最好）。</li>
          <li><b>修音</b>：某句哑了、跑调、高音破，播放页「修音」里按段改，能撤销。</li>
          <li><b>训练声音</b>：两条路——拆自己的录音，或从歌曲里拆出干声；在这台电脑上训一个她自己的音色，练好自动接进学歌链路。<b>从别人歌曲里拆出来的声音，版权和人格权归原演唱者，插件只提供分离和训练工具，怎么用由你自己负责。</b></li>
        </ul>

        <div className="xm-tour-sec">最容易踩的坑</div>
        <ul className="xm-tour-list">
          <li><b>显存</b>：学歌时把别的 AI（ComfyUI、生图）先关掉，抢不过会退回原唱。</li>
          <li><b>别中途重启</b>：任务会显示「上次没跑完」，点「重学」重来，歌不会坏。</li>
          <li><b>数据在</b> <code>~/.dsh/dsh-xiaoman-cover</code>：卸载插件不删，备份整个拷走。</li>
          <li><b>换声桥</b>插件自己拉起；报「桥不可用」就重启 DSH 再学。</li>
          <li><b>删歌</b>只删歌库副本，不动原文件。</li>
        </ul>

        <div className="xm-tour-sec">许可</div>
        <p className="xm-tour-p">本插件 AGPL-3.0：可免费使用、修改、再分发；<b>不允许打包成收费软件出售</b>（换皮、套壳、做成付费安装包都算）。转载或二次分发请标明 <code>https://github.com/xiaomanla2026/dsh-xiaoman-cover</code>。</p>
        <p className="xm-tour-p">用到的开源组件各按自己的许可：DDSP-SVC 6.3（MIT）、Music-Source-Separation-Training（MIT）、OpenTune（AGPL-3.0，可选外部工具）、Qwen3-ASR（Apache-2.0）。</p>

        <div className="xm-tour-sec">帮小满数一下（可选，只发一次）</div>
        <p className="xm-tour-p">要不要给匿名安装计数加一？只发一个「+1」，不带机器码、路径、账号、版本，也不记 IP；不发完全没影响，以后也不会再问。</p>
        <div style={{ display: 'flex', gap: 8, marginTop: 8 }}>
          <button className="xm-tour-ok" style={{ flex: 1, marginTop: 0 }} onClick={() => onClose(true)}>好，发这一次</button>
          <button className="xm-tour-ok" style={{ flex: 1, marginTop: 0, background: 'transparent', color: 'inherit' }} onClick={() => onClose(false)}>不用了</button>
        </div>
        <button className="xm-tour-ok" style={{ marginTop: 8, background: 'transparent', color: 'inherit' }} onClick={() => onClose()}>先不管，开始用</button>
        <div className="xm-tour-foot">这些只在第一次出现，不再打扰。</div>
      </div>
    </div>
  );
}

type Nav = 'library' | 'now' | 'learn' | 'models' | 'train' | 'settings' | 'about' | 'edit';
const NAV_ITEMS: Array<{ id: 'library' | 'learn' | 'models' | 'train' | 'settings' | 'about'; label: string }> = [
  { id: 'library', label: '歌库' },
  { id: 'learn', label: '学歌' },
  { id: 'models', label: '模型' },
  { id: 'train', label: '训练' },
  { id: 'settings', label: '设置' },
  { id: 'about', label: '关于' },
];

export function App2() {
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  const [theme, pref, cycle] = useTheme();
  // 记住上次停在哪个页面：切会话/重开回来还是那页
  const [nav, setNav] = useState<Nav>(() => {
    try {
      const v = localStorage.getItem('dsh-xiaoman-cover.nav');
      return (v === 'now' || v === 'learn' || v === 'models' || v === 'train' || v === 'settings' || v === 'about') ? v : 'library';
    } catch { return 'library'; }
  });
  useEffect(() => {
    try { localStorage.setItem('dsh-xiaoman-cover.nav', nav); } catch { /* 存不了就按歌库 */ }
  }, [nav]);
  const [editId, setEditId] = useState<string | null>(null);
  const [bg, setBg] = useState<string | null>(null);
  const [tour, setTour] = useState(false);
  const [needSetup, setNeedSetup] = useState(false);
  const [tourChecked, setTourChecked] = useState(false);
  const [upd, setUpd] = useState<UpdateInfo | null>(null);
  const [learnTab, setLearnTab] = useState<LearnTab>('bili');

  useEffect(() => { void engine.refresh(); engine.startJobs(); }, [engine]);

  // 打开就自动查一次更新；有新版本弹提示（可以看这版改了什么，自己选立即更新还是稍后）
  useEffect(() => {
    let alive = true;
    void checkUpdate(false).then((u) => { if (alive && u && u.update) setUpd(u); });
    return () => { alive = false; };
  }, []);

  // 第一次安装：读一次设置里的 tourSeen，没看过就弹引导；看过之后永不再弹
  useEffect(() => {
    fetch('/api/dsh-xiaoman-cover/studio')
      .then((r) => r.json())
      .then((r) => {
        if (!r) return;
        if (r.ready === false) setNeedSetup(true);
        if (r.tourSeen === false) setTour(true);
        else if (r.ready === false) setNav('settings');
      })
      .catch(() => {})
      .finally(() => setTourChecked(true));
  }, []);

  useEffect(() => {
    setBg(api.assetUrl(theme === 'night' ? 'bg-night.webp' : 'bg-day.webp') + '&v=20261203d');
  }, [theme]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable)) return;
      if (e.code === 'Space') { e.preventDefault(); engine.toggle(); }
      else if (e.code === 'ArrowRight' && nav === 'now') engine.seek(engine.time + 5);
      else if (e.code === 'ArrowLeft' && nav === 'now') engine.seek(engine.time - 5);
      else if (e.code === 'Escape' && (nav === 'now' || nav === 'edit')) setNav('library');
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [engine, nav]);

  const inShell = nav === 'library' || nav === 'now';
  const rootView = nav === 'now' ? 'now' : nav === 'library' ? 'library' : 'page';
  return (
    <div className={`xm-root xm-view-${rootView} xm-${theme === 'night' ? 'night' : 'day'}`}>
      <style data-ui="dsh-xiaoman-cover/ui2">{CSS}</style>
      <div className="xm-bg" aria-hidden style={bg ? { backgroundImage: `url(${bg})` } : undefined} />
      <nav className="xm-app-nav" aria-label="主导航">
        {NAV_ITEMS.map((it) => (
          <button
            key={it.id}
            className={'xm-nav-btn' + ((nav === it.id || (it.id === 'library' && nav === 'now')) ? ' is-on' : '')}
            onClick={() => setNav(it.id)}
          >{it.label}</button>
        ))}
        <button className="xm-nav-btn xm-nav-theme" onClick={cycle} title="跟随系统 / 白天 / 雨夜，点一下切一档">{pref === 'auto' ? '🕒 跟随系统' : pref === 'day' ? '☀ 白天' : '🌙 雨夜'}</button>
      </nav>
      {inShell ? (
        <div className="xm-views">
          <div className="xm-pane xm-pane-lib" aria-hidden={nav !== 'library'}>
            <Library heroImage={bg} pref={pref} onTheme={cycle} onOpenNow={() => setNav('now')} onOpenLearn={(t: LearnTab) => { setLearnTab(t); setNav('learn'); }} onOpenTrain={() => setNav('train')} />
          </div>
          <div className="xm-pane xm-pane-now" aria-hidden={nav !== 'now'}>
            <NowPlaying onBack={() => setNav('library')} theme={theme} pref={pref} onTheme={cycle} onEdit={(id) => { setEditId(id); setNav('edit'); }} />
          </div>
        </div>
      ) : null}
      {nav === 'library' ? <MiniBar onOpen={() => setNav('now')} /> : null}
      {nav === 'learn' ? <div className="xm-page"><LearnSheet embedded initialTab={learnTab} onTabChange={setLearnTab} onClose={() => setNav('library')} /></div> : null}
      {nav === 'models' ? <div className="xm-page"><ModelsPage onClose={() => setNav('library')} /></div> : null}
      {nav === 'train' ? <div className="xm-page"><TrainSheet embedded onClose={() => setNav('library')} /></div> : null}
      {nav === 'settings' ? <div className="xm-page"><StudioSheet embedded onClose={() => setNav('library')} /></div> : null}
      {nav === 'about' ? <div className="xm-page"><AboutPage /></div> : null}
      {nav === 'edit' && editId ? <div className="xm-page"><EditSheet id={editId} embedded onClose={() => { setEditId(null); setNav('now'); }} /></div> : null}
      <Toast />
      {upd ? <UpdateDialog info={upd} onClose={() => setUpd(null)} /> : null}
      {tour ? <TourCard onClose={(telemetry) => {
        setTour(false);
        void fetch('/api/dsh-xiaoman-cover/tour', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' });
        if (telemetry !== undefined) void fetch('/api/dsh-xiaoman-cover/telemetry', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ enabled: telemetry, asked: true }) }).catch(() => {});
        if (needSetup) setNav('settings');
      }} /> : null}
    </div>
  );
}
