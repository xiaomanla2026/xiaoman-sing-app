/**
 * 新框架入口（ui2）：歌库 / 播放 / 学歌 / 模型 / 训练 / 设置 / 关于 分页。
 * 2026-12-14：把原来的抽屉（学歌设置、训练、修音）改成顶部导航分页；
 * 货架和版本信息独立成「模型」「关于」两页。
 * 不依赖旧 ui/ 的 App、样式或组件；只复用 engine（播放状态）和 api（后端接口）。
 */
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { api } from '../core/api';
import { getEngine } from '../core/engine';
import { CSS } from './style';
import { UX_CSS } from './uxStyles';
import { useTheme } from './theme';
import { Library } from './Library';
import { NowPlaying } from './NowPlaying';
import { Dock } from './Dock';
import { Home } from './Home';
import { MorePage } from './More';
import { AiAccessPage } from './AiAccess';
import { AccessPage } from './Access';
import { LearnSheet, type LearnTab } from './Learn';
import { StudioSheet } from './Studio';
import { TrainSheet } from './TrainSheet';
import { EditSheet } from './Edit';
import { ReSingBanner } from './ReSingBanner';
import { ModelsPage, AboutPage, UpdateDialog } from './Pages';
import { UxGuide } from './UxGuide';
import { checkUpdate, openExternal, type UpdateInfo } from './updates';

function Toast() {
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  // 2026-12-23：多个提示改成同一容器里纵向堆叠（以前三条 fixed 同坐标互相盖）；错误用可聚焦的关闭按钮，不只在 div 上挂 onClick。
  const show = !!s.error || !!s.toast || (!!s.loading && !s.error);
  if (!show) return null;
  return (
    <div className="xm-toasts" aria-live="polite">
      {s.error ? (
        <div className="xm-toast xm-toast-err" role="alert">
          <span>{s.error}</span>
          <button type="button" className="xm-toast-x" aria-label="关闭错误提示" title="关闭" onClick={() => engine.clearError()}>✕</button>
        </div>
      ) : null}
      {s.toast ? <div className="xm-toast" role="status">{s.toast.text}</div> : null}
      {s.loading && !s.error ? <div className="xm-toast" role="status">正在加载…</div> : null}
    </div>
  );
}

/** 第一次安装后的引导：三步、三条链路怎么选、最容易踩的坑。只在第一次出现。 */
export function TourCardOld({ onClose }: { onClose: (telemetry?: boolean) => void }) {
  return (
    <div className="xm-tour" role="dialog" aria-modal="true" aria-label="第一次用引导">
      <div className="xm-tour-card">
        <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 12 }}>
          <div className="xm-tour-h">第一次用，先看这几条</div>
          <button type="button" className="xm-x" aria-label="关闭" title="关闭" autoFocus onClick={() => onClose()}>✕</button>
        </div>
        <p className="xm-tour-lead">按预设走最省事。<b>下面这些默认值就是调好的，先跑通，再折腾参数。</b></p>

        <div className="xm-tour-sec">三步跑起来</div>
        <ol className="xm-tour-list">
          <li>点底部 <b>「更多」→「设置」（学歌配置）</b>：先在「一键准备」卡片上选链路——<b>推荐 / 快速 / 轻量</b>，再点 <b>「一键准备」</b> 把学歌环境和模型一次装好（跟着清单一次下齐，后台慢慢下就行）。</li>
          <li>进 <b>「学歌」</b> 给歌名、B 站链接或本地音频，等它学完；用时看显卡，推荐链路一首通常<b>几分钟到十来分钟</b>。</li>
          <li>学会了在 <b>「歌库」</b> 点开就听；要调哪里，播放页右上角有 <b>「修音」</b>。</li>
        </ol>

        <div className="xm-tour-sec">第一次先按预设跑通</div>
        <p className="xm-tour-p"><b>推荐</b>：质量最好（<b>Resurrection 人声分离（BS-RoFormer）+ anvuew 拆主唱（BS-RoFormer，ov2 加速）+ anvuew 去混响 + 听词</b>；<b>默认轻修、不自动移调、25 步换声、不开降噪/去齿音、音高提取用三裁判 F0</b>），有独立显卡优先选它（全新安装约 11 GB）。<b>快速</b>：最快最省（deux 双轨直出伴奏，不拆主唱、不去混响、不带歌词，约 6.5 GB）。<b>轻量</b>：低配友好、省显存（deux 双轨 + frazer 小模型拆主唱 + 去混响，不带歌词，约 7.6 GB）。三条链路在「一键准备」卡片上直接点，切换后下面的清单和大小会跟着变；<b>链路/参数改了只对下一首新学的歌生效，已经学会的歌要重学才变，第一次先别乱动。</b></p>

        <div className="xm-tour-sec">默认音色先知道</div>
        <p className="xm-tour-p"><b>默认音色是小满（DDSP-SVC 6.3 · 3000 步）：一键准备会装好它，装完就能直接翻唱。普通独唱 / 对唱默认只换女声轨；要男女声一起换，再去「模型 → 人声模型」下载男声 nansheng-tenor2（专业女声 opencpop-1500、以及其他社区 DDSP-SVC 6.3 音色也在那里）；也可以去「训练我的声音」自己训一个。</b></p>

        <div className="xm-tour-sec">它都能干什么</div>
        <ul className="xm-tour-list">
          <li><b>歌库</b>：点开就听我的版本，有歌词。</li>
          <li><b>学新歌</b>：B 站链接/BV 号，或本地音频（flac 最好）。</li>
          <li><b>修音</b>：某句哑了、跑调、高音破，播放页「修音」里按段改，能撤销。</li>
          <li><b>训练声音</b>：两条路——拆自己的录音，或从歌曲里拆出干声；在这台电脑上训一个我自己的音色，练好自动接进学歌链路。<b>从别人歌曲里拆出来的声音，版权和人格权归原演唱者，插件只提供分离和训练工具，怎么用由你自己负责。</b></li>
        </ul>

        <div className="xm-tour-sec">最容易踩的坑</div>
        <ul className="xm-tour-list">
          <li><b>显存</b>：学歌时把别的 AI（ComfyUI、生图）先关掉，抢不过会变慢或退回原唱。</li>
          <li><b>别中途重启</b>：任务会显示「上次没跑完」，点「重学」重来，歌不会坏。</li>
          <li><b>数据目录</b>：默认 <code>~/.dsh/dsh-xiaoman-cover</code>（可用环境变量 <code>XIAOMAN_HOME</code> 指到别处，比如一个新的空目录）。<b>环境、模型、歌库都在里面</b>；卸载插件/桌面版前想留着就整个备份，换目录不会自动搬数据。</li>
          <li><b>换声桥</b>会自动拉起；报「桥不可用」就把小满的歌（桌面版）或 DSH（插件版）<b>整个退出再打开</b>，再学一次。</li>
          <li><b>删歌</b>只删歌库副本，不动原文件。</li>
        </ul>

        <div className="xm-tour-sec">许可</div>
        <p className="xm-tour-p">本插件采用 <b>PolyForm Noncommercial 1.0.0</b>（非商业许可）：个人学习、研究等非商业用途可免费使用、修改和分发；<b>不得用于商业牟利</b>（打包收费出售、付费安装包、换皮收费等都算）。转载或二次分发请标明 <code>https://github.com/xiaomanla2026/dsh-xiaoman-cover</code> 并保留本许可。</p>
        <p className="xm-tour-p">用到的开源组件各按自己的许可：DDSP-SVC 6.3（MIT）、Music-Source-Separation-Training（MIT）、OpenTune（AGPL-3.0，可选修音工具）、audio.cpp（Apache-2.0，听词运行包）、Qwen3-ASR / Qwen3-ForcedAligner（Apache-2.0）；分离、拆主唱、去混响的模型权重按各作者页的许可（货架里每个模型都标了来源）。</p>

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

type Nav = 'home' | 'library' | 'now' | 'learn' | 'models' | 'train' | 'settings' | 'about' | 'access' | 'ai' | 'edit' | 'more';

export function App2() {
  const engine = getEngine();
  const s = useSyncExternalStore(engine.subscribe, engine.getState);
  const [theme, pref, cycle] = useTheme();
  // 2026-12-18：每次重新启动软件都从新首页开始；只有「已打开但只是关掉桌面、最小化到托盘、后台还在」时，窗口只是隐藏再显示，页面状态原样保留在上次那页
  const [nav, setNav] = useState<Nav>('home');
  const [editId, setEditId] = useState<string | null>(null);
  const [bg, setBg] = useState<string | null>(null);
  const [tour, setTour] = useState(false);
  const firstRunRef = useRef(false);
  // 2027-01-01：主页底部「训练我的声音 · 其他功能在左上角…」只是新手提示——过了首次引导就不再显示
  const [showHomeHint, setShowHomeHint] = useState(false);
  const [needSetup, setNeedSetup] = useState(false);
  const [, setTourChecked] = useState(false);
  const [upd, setUpd] = useState<UpdateInfo | null>(null);
  const [learnTab, setLearnTab] = useState<LearnTab>('bili');
  // 2026-12-20：一键准备完成 → 跳回主页，脉冲高亮底部 Dock 的「学歌」并提示「已经可以开始学歌了」
  const [learnPulse, setLearnPulse] = useState(false);
  const [prepWatch, setPrepWatch] = useState(false);
  const [hintPos, setHintPos] = useState<{ left: number; bottom: number } | null>(null);
  const pulseTimer = useRef(0);
  // 2026-01-01 UX：新手引导只在第一次（tourSeen=false）结束时写一次 tour/telemetry；从主页点「先听听效果」再打开不重复上报。
  const finishGuide = (telemetry?: boolean) => {
    setTour(false);
    setShowHomeHint(false);
    if (!firstRunRef.current) return;
    firstRunRef.current = false;
    void fetch('/api/dsh-xiaoman-cover/tour', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' });
    if (telemetry !== undefined) {
      void fetch('/api/dsh-xiaoman-cover/telemetry', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ enabled: telemetry, asked: true }) }).catch(() => {});
    }
  };
  const showLearnHint = () => {
    setNav('home');
    setLearnPulse(true);
    window.clearTimeout(pulseTimer.current);
    pulseTimer.current = window.setTimeout(() => setLearnPulse(false), 15000);
  };

  useEffect(() => { void engine.refresh(); engine.startJobs(); }, [engine]);
  // 2026-12-30：DSH 右侧面板里宿主的分栏拖拽条（cursor: col-resize）画在插件 tab 之上，会压住弹层按钮并吃掉点击
  // （鼠标停上去变左右箭头、点了没反应）。把真正的弹层（.xm-overlay:not(.is-embedded) 与新 UX 的 .xm-ux-modal）提升到浏览器 top layer（popover），
  // 2027-01-01：新 UX 弹层（新手引导 / 三步向导 / 作品卡）也统一用 .xm-ux-modal，一并提升，不然 DSH 面板里照旧被分栏拖拽条盖住。
  // 宿主叠层就盖不到它；不支持 popover 的内核自动降级成原来的普通弹层。
  useEffect(() => {
    const lift = () => {
      document.querySelectorAll<HTMLElement>('.xm-overlay:not(.is-embedded), .xm-ux-modal').forEach((el) => {
        const pop = el as HTMLElement & { showPopover?: () => void };
        // 旧内核（不支持 popover）不要加 popover 属性：否则 [popover]:not(:popover-open) 会把弹层藏死
        if (typeof pop.showPopover !== 'function') return;
        try {
          if (!el.hasAttribute('popover')) el.setAttribute('popover', 'manual');
          if (!el.matches(':popover-open')) pop.showPopover();
        } catch {
          try { el.removeAttribute('popover'); } catch { /* ignore */ }
        }
      });
    };
    lift();
    const mo = new MutationObserver(lift);
    mo.observe(document.body, { childList: true, subtree: true });
    return () => mo.disconnect();
  }, []);
  // 2026-12-23 Batch 45：消费 engine 的交互请求——「打开修音页」（DSH 工具卡片/外部调用）与「去准备页」（学歌未准备时）。
  useEffect(() => {
    if (s.editing) { setEditId(s.editing); setNav('edit'); engine.consumeEditing(); }
  }, [s.editing, engine]);
  useEffect(() => {
    if (s.studioAsk) { setNav('settings'); engine.consumeStudioAsk(); }
  }, [s.studioAsk, engine]);
  // 2026-12-22：修音页「保存并重唱」开始（后台重唱任务）→ 自动跳到**首页**，首页出现只读工作流（MiniWorkflow），完成自动消失
  useEffect(() => {
    const onOpenHome = () => setNav('home');
    const onOpenJobs = () => { setLearnTab('jobs'); setNav('learn'); };
    window.addEventListener('xm:open-home', onOpenHome);
    window.addEventListener('xm:open-learn-jobs', onOpenJobs);
    return () => { window.removeEventListener('xm:open-home', onOpenHome); window.removeEventListener('xm:open-learn-jobs', onOpenJobs); };
  }, []);

  // 准备完成检测：点了「一键准备」后开始盯 /studio；看到 preparing=true 再等到它变 false 且 ready → 回主页高亮「学歌」。
  // 不依赖设置页一直开着——点了准备后就算切去别的页面/关掉设置页，这里也照样能等到完成。
  useEffect(() => {
    if (!prepWatch) return;
    let alive = true; let timer = 0; let seenPreparing = false; let tries = 0;
    const finish = (r: any) => {
      setPrepWatch(false);
      try { localStorage.removeItem('dsh-xiaoman-cover.prep-waiting'); } catch { /* ignore */ }
      if (r && r.ready && !r.prepareError) showLearnHint();
      else if (r && r.prepareError) engine.notify('一键准备没成功：' + String(r.prepareError).slice(0, 100));
    };
    const check = async () => {
      try {
        const r = await fetch('/api/dsh-xiaoman-cover/studio', { cache: 'no-store' }).then((x) => x.json());
        if (!alive) return;
        if (r && r.preparing) { seenPreparing = true; timer = window.setTimeout(() => void check(), 2000); return; }
        if (!seenPreparing && ++tries < 12) { timer = window.setTimeout(() => void check(), 800); return; }
        finish(r);
        return;
      } catch { /* 网络抖一下再试 */ }
      if (alive) timer = window.setTimeout(() => void check(), 1500);
    };
    timer = window.setTimeout(() => void check(), 700);
    return () => { alive = false; window.clearTimeout(timer); };
  }, [prepWatch]);

  // 提示泡泡跟着「学歌」按钮走（Dock 有歌单展开/收起宽度会变，轮询按钮位置对齐）
  useEffect(() => {
    if (!learnPulse) { setHintPos(null); return; }
    const calc = () => {
      const el = document.querySelector('.xm-dock-item.is-pulse') as HTMLElement | null;
      if (!el) { setHintPos(null); return; }
      const r = el.getBoundingClientRect();
      setHintPos({ left: Math.round(r.left + r.width / 2), bottom: Math.round(window.innerHeight - r.top + 12) });
    };
    calc();
    const t = window.setInterval(calc, 250);
    window.addEventListener('resize', calc);
    return () => { window.clearInterval(t); window.removeEventListener('resize', calc); };
  }, [learnPulse, nav, theme]);

  useEffect(() => () => { window.clearTimeout(pulseTimer.current); }, []);
  useEffect(() => { if (nav === 'learn' && learnPulse) { setLearnPulse(false); window.clearTimeout(pulseTimer.current); } }, [nav, learnPulse]);

  // 打开就自动查一次更新；有新版本弹提示（可以看这版改了什么，自己选立即更新还是稍后）
  useEffect(() => {
    let alive = true;
    void checkUpdate(false).then((u) => { if (alive && u && u.update) setUpd(u); });
    return () => { alive = false; };
  }, []);

  // 2026-12-27：壳里 WebKitGTK 不会自己开 `<a target="_blank">`——所有 http(s) 外链改走后端用系统浏览器打开
  useEffect(() => {
    const onClick = (e: MouseEvent) => {
      const t = e.target as Element | null;
      const a = t && t.closest ? (t.closest('a[href]') as HTMLAnchorElement | null) : null;
      if (!a || a.target !== '_blank') return;
      const href = a.getAttribute('href') || '';
      if (!/^https?:\/\//i.test(href)) return;
      e.preventDefault();
      void openExternal(href).then((ok) => { if (!ok) window.open(href, '_blank', 'noreferrer'); });
    };
    document.addEventListener('click', onClick, true);
    return () => document.removeEventListener('click', onClick, true);
  }, []);

  // 第一次安装：读一次设置里的 tourSeen，没看过就弹引导；看过之后永不再弹
  useEffect(() => {
    fetch('/api/dsh-xiaoman-cover/studio')
      .then((r) => r.json())
      .then((r) => {
        if (!r) return;
        if (r.ready === false) setNeedSetup(true);
        if (r.preparing) setPrepWatch(true);
        else {
          try {
            if (localStorage.getItem('dsh-xiaoman-cover.prep-waiting') === '1') {
              localStorage.removeItem('dsh-xiaoman-cover.prep-waiting');
              if (r.ready && !r.prepareError) showLearnHint();
            }
          } catch { /* ignore */ }
        }
        if (r.tourSeen === false) { firstRunRef.current = true; setTour(true); setShowHomeHint(true); }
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
      // 2026-12-23 Batch 49：模态对话框打开时——Esc 关闭、Tab 焦点圈在对话框内、空格不再切播放（之前空格会误触播放/暂停）。
      // 取 DOM 里最上层的那个 dialog（嵌套弹层如「导入本地音频」时，别去点外层向导的关闭按钮）
      const modals = Array.from(document.querySelectorAll('[role="dialog"][aria-modal="true"]')) as HTMLElement[];
      const modal = modals.length ? modals[modals.length - 1] : null;
      if (modal) {
        if (e.key === 'Escape') {
          e.preventDefault();
          const closeBtn = modal.querySelector('.xm-x, [aria-label="关闭"], [data-xm-close]') as HTMLElement | null;
          if (closeBtn) closeBtn.click(); else (modal.querySelector('.xm-scrim') as HTMLElement | null)?.click();
          return;
        }
        if (e.key === 'Tab') {
          const f = Array.from(modal.querySelectorAll('button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'))
            .filter((x) => (x as HTMLElement).offsetParent !== null) as HTMLElement[];
          if (f.length) {
            const first = f[0], last = f[f.length - 1];
            const act = document.activeElement as HTMLElement | null;
            if (e.shiftKey) { if (!act || act === first || !modal.contains(act)) { e.preventDefault(); last.focus(); } }
            else if (!act || act === last || !modal.contains(act)) { e.preventDefault(); first.focus(); }
          }
          return;
        }
        if (e.code === 'Space') return;
      }
      if (el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable)) return;
      // 按钮/下拉/滑块的空格是控件自己的操作，不能被全局播放快捷键吞掉
      if (e.code === 'Space' && el && el.closest && el.closest('button,a,select,[role="button"],[role="slider"],[role="checkbox"],[role="switch"]')) return;
      if (e.code === 'Space') { e.preventDefault(); engine.toggle(); }
      else if (e.code === 'ArrowRight' && nav === 'now') engine.seek(engine.time + 5);
      else if (e.code === 'ArrowLeft' && nav === 'now') engine.seek(engine.time - 5);
      else if (e.code === 'Escape' && (nav === 'now' || nav === 'edit')) {
        if (nav === 'edit') {
          // 修音页有没保存的改动时它自己的关闭按钮会先问一句，别直接跳走丢改动
          const eb = document.querySelector('.xm-edit [data-xm-close]') as HTMLElement | null;
          if (eb) { e.preventDefault(); eb.click(); return; }
        }
        setNav('home');
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [engine, nav]);

  const inShell = nav === 'library' || nav === 'now';
  // 2026-12-18：记住进入「学歌」之前停在哪个主页面，学歌页的「← 返回」就回那里
  const prevNavRef = useRef<Nav>('home');
  // 2026-12-18：学歌「自定义…」箭头直达设置的高级抽屉；离开设置后清掉，普通进设置仍看默认摘要
  const [pendingPanel, setPendingPanel] = useState<'' | 'common' | 'workflow' | 'voice' | 'finetune'>('');
  useEffect(() => { if (nav !== 'learn') prevNavRef.current = nav; if (nav !== 'settings') setPendingPanel(''); }, [nav]);
  const rootView = nav === 'now' ? 'now' : nav === 'library' ? 'library' : nav === 'home' ? 'home' : 'page';
  return (
    <div className={`xm-root xm-view-${rootView} xm-${theme === 'night' ? 'night' : 'day'}`}>
      <style data-ui="dsh-xiaoman-cover/ui2">{CSS}</style>
      <style data-ui="dsh-xiaoman-cover/ux">{UX_CSS}</style>
      <div className="xm-bg" aria-hidden style={bg ? { backgroundImage: `url(${bg})` } : undefined} />
      <div className="xm-main">
      {/* 2027-01-01：主页「做一首翻唱」/ 空歌单入口直接进「学歌」页（B站找 / YouTube找 / 本地文件 / 学歌进度），不再弹三步向导；
          默认声音就是已装好的小满（settings.voice=xiaoman-dsvc），要换声音/对唱去左上快捷条或设置。 */}
      {nav === 'home' ? <Home pref={pref} onTheme={cycle} onGo={(t) => setNav(t)} onEdit={(id) => { setEditId(id); setNav('edit'); }} onWizard={() => { setLearnTab('bili'); setNav('learn'); }} onDemo={() => setTour(true)} showFirstHint={showHomeHint} /> : null}
      {inShell ? (
        <div className="xm-views">
          <div className="xm-pane xm-pane-lib" aria-hidden={nav !== 'library'} ref={(el) => { if (el) (el as HTMLElement & { inert?: boolean }).inert = nav !== 'library'; }} {...(nav !== 'library' ? ({ inert: '' } as any) : {})}>
            <Library heroImage={bg} onHome={() => setNav('home')} pref={pref} onTheme={cycle} onOpenNow={() => setNav('now')} onOpenLearn={(t: LearnTab) => { setLearnTab(t); setNav('learn'); }} onEdit={(id) => { setEditId(id); setNav('edit'); }} />
          </div>
          <div className="xm-pane xm-pane-now" aria-hidden={nav !== 'now'} ref={(el) => { if (el) (el as HTMLElement & { inert?: boolean }).inert = nav !== 'now'; }} {...(nav !== 'now' ? ({ inert: '' } as any) : {})}>
            <NowPlaying onBack={() => setNav('home')} theme={theme} pref={pref} onTheme={cycle} onEdit={(id) => { setEditId(id); setNav('edit'); }} />
          </div>
        </div>
      ) : null}
      {nav === 'learn' ? <div className="xm-page"><LearnSheet embedded initialTab={learnTab} onTabChange={setLearnTab} onBack={() => setNav(prevNavRef.current || 'home')} onClose={() => setNav('library')} onOpenSettings={() => setNav('settings')} onOpenAdvanced={() => { setPendingPanel('finetune'); setNav('settings'); }} onPlayed={() => setNav('now')} /></div> : null}
      {nav === 'models' ? <div className="xm-page"><ModelsPage onClose={() => setNav('more')} /></div> : null}
      {nav === 'train' ? <div className="xm-page"><TrainSheet embedded onClose={() => setNav('more')} onOpenLearn={() => setNav('learn')} /></div> : null}
        {nav === 'settings' ? <div className="xm-page"><StudioSheet embedded initialPanel={pendingPanel} onClose={() => { setPendingPanel(''); setNav('more'); }} onPrepareStart={() => { setPrepWatch(true); try { localStorage.setItem('dsh-xiaoman-cover.prep-waiting', '1'); } catch { /* ignore */ } }} onTrain={() => setNav('train')} /></div> : null}
      {nav === 'about' ? <div className="xm-page"><AboutPage onClose={() => setNav('more')} onShowTour={() => setTour(true)} /></div> : null}
      {nav === 'access' ? <div className="xm-page"><AccessPage onClose={() => setNav('more')} /></div> : null}
      {nav === 'ai' ? <div className="xm-page"><AiAccessPage onClose={() => setNav('more')} /></div> : null}
      {nav === 'edit' && editId ? <div className="xm-page"><EditSheet id={editId} embedded onClose={() => { setEditId(null); setNav('now'); }} /></div> : null}
      {nav === 'more' ? <div className="xm-page"><MorePage onGo={(t) => setNav(t)} /></div> : null}
      {/* 底部 Dock 只在主页面出现：首页 / 全部歌曲 / 学歌 / 更多 / 正在播放；模型、训练、设置、关于、修音这些子页不显示，免得挡住内容 */}
      {['home', 'library', 'learn', 'more', 'now'].includes(nav) ? <Dock nav={nav} onNav={(t) => setNav(t)} onOpen={() => setNav('now')} pulseLearn={learnPulse} /> : null}
      </div>
      <Toast />
      {learnPulse && nav === 'home' ? (
        <div className="xm-learn-hint" role="status" aria-live="polite" style={hintPos ? { left: hintPos.left, bottom: hintPos.bottom } : undefined}>
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>
          <span>已经可以开始学歌了</span>
        </div>
      ) : null}
      <ReSingBanner hidden={nav === 'edit'} />
      {upd ? <UpdateDialog info={upd} onClose={() => setUpd(null)} /> : null}
      {tour ? <UxGuide
        onClose={(telemetry) => finishGuide(telemetry)}
        onStartWizard={(telemetry) => { finishGuide(telemetry); setLearnTab('bili'); setNav('learn'); }}
        onTrain={() => { finishGuide(false); setNav('train'); }}
        onPreparingStarted={() => {
          setPrepWatch(true);
          try { localStorage.setItem('dsh-xiaoman-cover.prep-waiting', '1'); } catch { /* ignore */ }
        }}
      /> : null}
    </div>
  );
}
