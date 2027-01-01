/**
 * 分页框架的两个独立页：模型（货架）、关于（版本/更新/许可）。
 * 2026-12-14：把原来藏在「学歌设置」抽屉里的货架和版本信息提出来做成分页。
 */
import React, { useEffect, useRef, useState } from 'react';
import { checkUpdate, fetchAppVersion, startAppUpdate, getInstallStatus, installStatusText, isPluginBuild, UPDATE_SOURCES, UPDATE_SOURCE_NOTE, type UpdateInfo, type UpdateSource, type InstallStatus } from './updates';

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

type EngineTab = 'all' | 'msst' | 'uvr6';
const USE_GROUPS: Array<{ key: string; step: string; uvr6Step: string; title: string; hint: string }> = [
  { key: 'separate', step: 'separate', uvr6Step: 'uvr6-separate', title: '人声 / 伴奏分离', hint: '把人声和伴奏分开' },
  { key: 'karaoke', step: 'karaoke', uvr6Step: 'uvr6-karaoke', title: '拆主唱 / 和声', hint: '把主唱从和声里分出来' },
  { key: 'dereverb', step: 'dereverb', uvr6Step: 'uvr6-dereverb', title: '去混响', hint: '去掉房间混响' },
];
const SHARED_GROUPS: Array<{ step: string; title: string; hint: string }> = [
  { step: 'pitch-engine', title: '音高提取器', hint: '换声时用哪个模型听音高' },
  { step: 'lyrics', title: '听词 / 歌词', hint: '认歌词、对时间' },
  { step: '__other', title: '其他 / 训练底模', hint: '' },
];
/** MSST 专用模型细分：专用类（说话人/气声/降噪/修复/六轨、串音/单声道）单独抽屉，日常模型留在常规抽屉 */
const MSST_SPECIAL: Record<string, string[]> = {
  separate: ['logic-roformer', 'sep-speech-alice', 'sep-speech-mel-alice', 'sep-aspiration', 'sep-aspiration-less-aggr', 'sep-denoise-aufr33', 'sep-denoise-aufr33-aggr', 'sep-apollo-restore', 'sep-bandit-plus-dnr'],
  dereverb: ['derev-bleed-suppressor', 'derev-mono', 'sep-mono-anvuew'],
};
const MSST_DRAWERS: Array<{ key: string; step: string; special?: boolean; title: string; hint: string }> = [
  { key: 'sep-general', step: 'separate', special: false, title: '人声 / 伴奏分离（常规）', hint: '日常人声和伴奏分离' },
  { key: 'sep-special', step: 'separate', special: true, title: '人声 / 伴奏分离（特殊用途）', hint: '说话人、气声、降噪、修复、六轨等' },
  { key: 'karaoke', step: 'karaoke', title: '拆主唱 / 和声', hint: '把主唱从和声里分出来' },
  { key: 'duet', step: 'duet', title: '拆男女声', hint: '对唱 / 双声部歌曲：把整条人声拆成男声、女声两轨' },
  { key: 'dereverb-general', step: 'dereverb', special: false, title: '去混响（常规）', hint: '去掉房间回声' },
  { key: 'dereverb-special', step: 'dereverb', special: true, title: '去混响（特殊用途）', hint: '去串音、单声道' },
];
const UVR6_PICK_FALLBACK: Record<string, { model: string; method: 'mdx' | 'vr' | 'demucs' }> = {
  'uvr6-kim-vocal-2': { model: 'Kim Vocal 2', method: 'mdx' },
  'uvr6-karaoke': { model: 'UVR-MDX-NET Karaoke', method: 'mdx' },
  'uvr6-deecho-dereverb': { model: 'UVR-DeEcho-DeReverb', method: 'vr' },
  'sep-kim': { model: 'MB-Roformer-Kim', method: 'mdx' },
  'kara-becruily': { model: 'mel_band_roformer_karaoke_becruily.ckpt', method: 'mdx' },
  'derev-anvuew': { model: 'dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt', method: 'mdx' },
  'kara-anvuew': { model: 'karaoke_bs_roformer_anvuew.ckpt', method: 'mdx' },
  'derev-bs-anvuew': { model: 'dereverb_bs_roformer_anvuew_sdr_22.5050.ckpt', method: 'mdx' },
  'kara-aufr33-viperx': { model: 'MB-Ro-Kara-Aufr33-Viperx', method: 'mdx' },
};

interface ModelStatus {
  id: string; step: string; name: string; note: string; license: string; desc?: string;
  installed: boolean; bytes: number; downloading?: { done: number; total: number }; error?: string;
  /** UVR6 货架/共用条目的 UVR6 模型名与方法；有这两个字段就说明 UVR6 也能用 */
  uvrDir?: string;
  uvr6Model?: string; uvr6Method?: 'mdx' | 'vr' | 'demucs';
  /** 后端标记：同时有 msst + uvrDir，两套引擎都能用 */
  shared?: boolean;
}

type ModelRole = 'separate' | 'karaoke' | 'dereverb' | 'pitch-engine';
const ROLE_META: Array<{ role: ModelRole; label: string; hint: string }> = [
  { role: 'separate', label: '人声 / 伴奏分离', hint: '把歌拆成人声和伴奏' },
  { role: 'karaoke', label: '拆主唱 / 和声', hint: '把主唱从和声里分出来' },
  { role: 'dereverb', label: '去混响', hint: '去掉房间回声' },
  { role: 'pitch-engine', label: '音高提取', hint: '换声时用来对音高' },
];

export function ModelsPage({ onClose }: { onClose?: () => void }) {
  const [models, setModels] = useState<ModelStatus[] | null>(null);
  // 2027-01-01：货架「人声模型」（换声音色）：默认小满 / 专业女声 / 男声 / 社区 DDSP-SVC 6.3 音色
  const [voiceShelf, setVoiceShelf] = useState<NonNullable<NonNullable<import('./studio/shared').StudioState['officialVoices']>['voices']>>([]);
  const [curVoice, setCurVoice] = useState('');
  const [voiceBusy, setVoiceBusy] = useState('');
  const [tab, setTab] = useState<EngineTab>(() => {
    try { const v = localStorage.getItem('dsh-xiaoman-cover.modelsTab.v3'); if (v === 'all' || v === 'msst' || v === 'uvr6') return v; } catch { /* 存不了就按默认 */ }
    return 'all';
  });
  // 2026-12-18：不再用多层折叠抽屉；改为用途 chips 筛选 + 分组平铺，默认全部可见
  const [group, setGroup] = useState<string>('all');
  const [showAllModels, setShowAllModels] = useState(false);
  const [openKeys, setOpenKeys] = useState<Record<string, boolean>>({});
  const [subOpen, setSubOpen] = useState<Record<string, boolean>>({});
  // 2026-12-18 重做：默认「当前配置」页；想换哪个环节再开只含该环节候选的抽屉；浏览全部收进第二层
  const [view, setView] = useState<'config' | 'browse'>('config');
  // 2026-12-20 结构重做（实验副本）：抽屉 → 左栏 4 环节 + 右栏候选列表；selRole 常驻选中
  const [selRole, setSelRole] = useState<ModelRole>('separate');
  const [search, setSearch] = useState('');
  const [engineBusy, setEngineBusy] = useState(false);
  const [recUse, setRecUse] = useState<Record<string, any>>({});
  const [drawerDown, setDrawerDown] = useState(false);
  const [toast, setToast] = useState('');
  const [picking, setPicking] = useState('');
  const [dlBusy, setDlBusy] = useState('');
  const [msg, setMsg] = useState('');
  const [refreshing, setRefreshing] = useState(false);
  const [stamp, setStamp] = useState('');
  const [pitch, setPitch] = useState('judge');
  const [current, setCurrent] = useState<{
    engine: 'msst' | 'uvr6'; separate?: string; karaoke?: string; dereverb?: string;
    msstSeparate?: string | null; msstKaraoke?: string | null; msstDereverb?: string | null;
    ensemble?: string[];
  }>({ engine: 'msst' });
  const [recipe, setRecipe] = useState<{ id: string; use: Record<string, any> }>({ id: 'recommended', use: {} });
  const recipeRef = useRef(recipe);
  const pendingRecipe = useRef(0);
  const load = () => fetch(BASE + '/studio').then((r) => r.json()).then((r) => {
    if (r.ok) {
      setModels(r.models ?? []);
      setVoiceShelf(Array.isArray(r.officialVoices?.voices) ? r.officialVoices.voices : []);
      setCurVoice(typeof r.voice === 'string' ? r.voice : '');
      setPitch(r.pitchEngine ?? 'judge');
      const use = r.recipe?.use ?? {};
      // 有保存中的配方时不要用轮询旧值覆盖本地乐观状态
      if (pendingRecipe.current === 0) { recipeRef.current = { id: r.recipe?.id ?? 'recommended', use }; setRecipe(recipeRef.current); }
      const rc = (r.recipes ?? []).find((x: { id?: string }) => x.id === 'recommended');
      if (rc?.use) setRecUse(rc.use);
      setCurrent({
        engine: r.separatorEngine === 'uvr6' ? 'uvr6' : 'msst',
        separate: r.uvr6Model, karaoke: r.uvr6KaraokeModel, dereverb: r.uvr6DereverbModel,
        msstSeparate: use.separate, msstKaraoke: use.karaoke, msstDereverb: use.dereverb,
        ensemble: Array.isArray(r.uvr6EnsembleModels) ? r.uvr6EnsembleModels : [],
      });
    }
  }).catch(() => setMsg('连不上插件接口'));
  useEffect(() => {
    void load();
    const t = window.setInterval(() => void load(), 3000);
    return () => window.clearInterval(t);
  }, []);
  const allModels = models ?? [];
  const SEP_STEPS = ['separate', 'karaoke', 'dereverb', 'duet'];
  const roleOf = (m: ModelStatus) => m.step === 'uvr6-separate' ? 'separate' : m.step === 'uvr6-karaoke' ? 'karaoke' : m.step === 'uvr6-dereverb' ? 'dereverb' : m.step;
  // 共用的分离模型（两套引擎都能跑）+ 只用 MSST 的 + 只用 UVR6 的
  const sharedSep = allModels.filter((m) => m.shared && SEP_STEPS.includes(roleOf(m)));
  const otherShared = allModels.filter((m) => m.shared && !SEP_STEPS.includes(roleOf(m)));
  const msstOnly = allModels.filter((m) => !m.shared && SEP_STEPS.includes(roleOf(m)) && !m.step.startsWith('uvr6-'));
  const uvr6Only = allModels.filter((m) => !m.shared && (m.step.startsWith('uvr6-') || (!SEP_STEPS.includes(roleOf(m)) && !!m.uvrDir)));
  const installed = (arr: ModelStatus[]) => arr.filter((m) => m.installed);
  // 引擎页只列已经下载、该引擎能用的模型（共用已装 + 该引擎专属已装）
  const msstUsable = installed([...sharedSep, ...msstOnly]);
  const uvr6Usable = installed([...sharedSep, ...uvr6Only]);
  const sharedOtherGroups = SHARED_GROUPS.map((g) => ({
    ...g,
    items: g.step === '__other'
      ? otherShared.filter((m) => !['pitch-engine', 'lyrics'].includes(m.step))
      : otherShared.filter((m) => m.step === g.step),
  })).filter((g) => g.items.length);
  const specialSep = new Set(MSST_SPECIAL.separate);
  const specialDereverb = new Set(MSST_SPECIAL.dereverb);
  // 全部模型页：取消“共用/专用”归属分类，所有模型按用途放在一起；引擎专属只在模型行上打「仅 MSST / 仅 UVR6」标记
  const allDrawers = [
    { key: 'all:sep-general', title: '人声 / 伴奏分离（常规）', hint: '日常人声和伴奏分离', items: allModels.filter((m) => (m.step === 'separate' || m.step === 'uvr6-separate') && !specialSep.has(m.id)) },
    { key: 'all:sep-special', title: '人声 / 伴奏分离（特殊用途）', hint: '说话人、气声、降噪、修复、六轨等', items: allModels.filter((m) => specialSep.has(m.id)) },
    { key: 'all:karaoke', title: '拆主唱 / 和声', hint: '把主唱从和声里分出来', items: allModels.filter((m) => m.step === 'karaoke' || m.step === 'uvr6-karaoke') },
    { key: 'all:duet', title: '拆男女声', hint: '对唱 / 双声部歌曲：把整条人声拆成男声、女声两轨', items: allModels.filter((m) => m.step === 'duet') },
    { key: 'all:dereverb-general', title: '去混响（常规）', hint: '去掉房间回声', items: allModels.filter((m) => (m.step === 'dereverb' || m.step === 'uvr6-dereverb') && !specialDereverb.has(m.id)) },
    { key: 'all:dereverb-special', title: '去混响（特殊用途）', hint: '去串音、单声道', items: allModels.filter((m) => specialDereverb.has(m.id)) },
    ...sharedOtherGroups.map((g) => ({ key: 'all:' + g.step, title: g.title, hint: g.hint, items: g.items })),
  ].filter((g) => g.items.length);
  // 引擎页的用途抽屉（只放已下载的；共用模型归到常规用途）
  const msstEngineDrawers = MSST_DRAWERS.map((d) => {
    const special = new Set(MSST_SPECIAL[d.step] ?? []);
    const items = msstUsable.filter((m) => {
      if (roleOf(m) !== d.step) return false;
      if (d.special === undefined) return true;
      const isSpecial = !m.uvrDir && special.has(m.id);
      return d.special ? isSpecial : !isSpecial;
    });
    return { ...d, items };
  }).filter((d) => d.items.length);
  const uvr6EngineDrawers = USE_GROUPS.map((g) => ({
    ...g,
    items: uvr6Usable.filter((m) => roleOf(m) === g.step || m.step === g.uvr6Step),
  })).filter((g) => g.items.length);
  // 引擎页下方的专属货架：列该引擎专属的全部模型（含未下载，可下载）
  const msstShelfDrawers = MSST_DRAWERS.map((d) => {
    const special = new Set(MSST_SPECIAL[d.step] ?? []);
    const items = msstOnly.filter((m) => {
      if (roleOf(m) !== d.step) return false;
      if (d.special === undefined) return true;
      return d.special ? special.has(m.id) : !special.has(m.id);
    });
    return { ...d, items };
  }).filter((d) => d.items.length);
  const uvr6ShelfDrawers = USE_GROUPS.map((g) => ({
    ...g,
    items: uvr6Only.filter((m) => roleOf(m) === g.step || m.step === g.uvr6Step),
  })).filter((g) => g.items.length);
  const switchTab = (t: EngineTab) => {
    setTab(t);
    setGroup('all');
    try { localStorage.setItem('dsh-xiaoman-cover.modelsTab.v3', t); } catch { /* ignore */ }
  };
  const notify = (text: string) => {
    setStamp(text);
    setToast(text);
    window.setTimeout(() => setToast((cur) => (cur === text ? '' : cur)), 3500);
  };
  const uvr6Pick = (m: ModelStatus) => {
    const fb = UVR6_PICK_FALLBACK[m.id];
    const model = m.uvr6Model || fb?.model;
    const method = m.uvr6Method || fb?.method || 'mdx';
    return model ? { model, method } : null;
  };
  const chooseMsst = (m: ModelStatus, sepUse: string) => {
    if (!sepUse || picking) return;
    setPicking(m.id);
    const label = cleanName(m.name);
    const done = () => {
      notify('MSST 已选「' + label + '」，下一首学歌生效');
      void load();
    };
    const fail = (error?: string) => { setPicking(''); setMsg(error ?? '没设上'); notify('没设上：' + (error ?? '请稍后再试')); };
    const use = recipeRef.current.use ?? {};
    const nextUse: Record<string, any> = { ...use, [sepUse]: m.id };
    // 自定义链路显式写了 steps 时，如果选的这一步还不在链路里，把它插到合适位置
    if (Array.isArray(use.steps) && use.steps.length && !use.steps.some((x: any) => x?.id === sepUse)) {
      const steps = use.steps.map((x: any) => ({ ...x }));
      const after = (id: string) => { const i = steps.findIndex((x: any) => x.id === id); return i >= 0 ? i + 1 : -1; };
      let at = steps.length;
      if (sepUse === 'separate') { const i = after('load'); if (i >= 0) at = i; }
      else if (sepUse === 'karaoke') { const i = after('separate'); if (i >= 0) at = i; }
      else { const k = after('karaoke'); const s = after('separate'); at = k >= 0 ? k : s >= 0 ? s : steps.length; }
      steps.splice(at, 0, { id: sepUse });
      nextUse.steps = steps;
    }
    pendingRecipe.current += 1;
    recipeRef.current = { id: 'custom', use: nextUse };
    setRecipe(recipeRef.current);
    void post('recipe', { id: 'custom', custom: nextUse }).then((r) => {
      if (!r.ok) { pendingRecipe.current = Math.max(0, pendingRecipe.current - 1); fail(r.error); return; }
      if (current.engine !== 'msst') {
        void post('settings', { separatorEngine: 'msst' }).then((sr) => { pendingRecipe.current = Math.max(0, pendingRecipe.current - 1); setPicking(''); if (sr.ok) done(); else fail(sr.error); });
      } else { pendingRecipe.current = Math.max(0, pendingRecipe.current - 1); setPicking(''); done(); }
    }).catch((e) => { pendingRecipe.current = Math.max(0, pendingRecipe.current - 1); fail(String(e?.message ?? e)); });
  };
  const displayName = (m: ModelStatus) => cleanName(m.name).replace(/^UVR6\s*[·•:：\-]\s*/i, '');
  const roleModels = (role: ModelRole) => allModels.filter((m) => roleOf(m) === role);
  const canUseForRole = (m: ModelStatus, role: ModelRole) => {
    if (role === 'pitch-engine') return m.step === 'pitch-engine';
    if (current.engine === 'uvr6') return !!uvr6Pick(m);
    return !!m.shared || (SEP_STEPS.includes(m.step) && !m.step.startsWith('uvr6-'));
  };
  const currentModelFor = (role: ModelRole): ModelStatus | undefined => {
    if (role === 'pitch-engine') return allModels.find((m) => m.step === 'pitch-engine' && m.id === pitch);
    if (current.engine === 'uvr6') {
      const chosen = role === 'separate' ? current.separate : role === 'karaoke' ? current.karaoke : current.dereverb;
      return allModels.find((m) => { const pk = uvr6Pick(m); return !!pk && pk.model === chosen; });
    }
    const id = role === 'separate' ? current.msstSeparate : role === 'karaoke' ? current.msstKaraoke : current.msstDereverb;
    return allModels.find((m) => m.id === id);
  };
  const roleTag = (m: ModelStatus) => {
    if (m.shared) return '';
    const u = !!uvr6Pick(m); const ms = !!m.shared || (SEP_STEPS.includes(m.step) && !m.step.startsWith('uvr6-'));
    if (ms && u) return '';
    return ms ? '仅 MSST' : u ? '仅 UVR6' : '';
  };
  const chooseUvr6For = (m: ModelStatus, role: 'separate' | 'karaoke' | 'dereverb') => {
    const pick = uvr6Pick(m);
    if (!pick || picking) return;
    setPicking(m.id);
    const patch = role === 'separate' ? { separatorEngine: 'uvr6', uvr6Model: pick.model, uvr6Method: pick.method }
      : role === 'karaoke' ? { separatorEngine: 'uvr6', uvr6KaraokeModel: pick.model, uvr6KaraokeMethod: pick.method }
        : { separatorEngine: 'uvr6', uvr6DereverbModel: pick.model, uvr6DereverbMethod: pick.method };
    void post('settings', patch).then(async (r) => {
      setPicking('');
      if (r.ok) {
        // 2026-12-20：从模型页切引擎到 UVR6 也遵守「配方回推荐」规则（与顶部 switchEngine 一致），避免 UVR6 配着不拆主唱/不去混响的 fast 链
        if (recipeRef.current.id !== 'recommended') {
          const rr = await post('recipe', { id: 'recommended' });
          if (!rr || rr.ok === false) { setMsg('引擎已切到 UVR6，但推荐链路没戴上：' + String(rr?.error ?? '稍后再试')); await load(); return; }
          notify('UVR6 已选「' + cleanName(m.name) + '」，配方已回「推荐」，下一首学歌生效');
        } else notify('UVR6 已选「' + cleanName(m.name) + '」，下一首学歌生效');
        void load();
      }
      else { setMsg(r.error ?? '没设上'); notify('没设上：' + (r.error ?? '请稍后再试')); }
    });
  };
  const useCandidate = (m: ModelStatus) => {
    if (selRole === 'pitch-engine') {
      if (picking) return; setPicking(m.id);
      void post('settings', { pitchEngine: m.id }).then((r) => { setPicking(''); if (r.ok) { setPitch(m.id); notify('已选「' + displayName(m) + '」，下一首换声生效'); } else notify('没设上：' + (r.error ?? '请稍后再试')); });
      return;
    }
    if (current.engine === 'uvr6') chooseUvr6For(m, selRole); else chooseMsst(m, selRole);
  };
  // 2026-12-23：下载按钮加防连点 + 失败提示（3 秒轮询刷新前不再能重复点）
  const startDownload = (m: ModelStatus) => {
    if (dlBusy) return;
    setDlBusy(m.id);
    setMsg('');
    void post('model', { id: m.id }).then((r) => {
      if (!r || r.ok === false) { setMsg('下载没开始：' + String((r && r.error) || '稍后再试')); setDlBusy(''); return; }
      // 后台下载开始后轮询会显示进度；这里多留两秒防连点
      window.setTimeout(() => { setDlBusy(''); void load(); }, 2000);
    });
  };
  // ---- 2027-01-01：货架「人声模型」下载 / 选用 ----
  const startVoiceDownload = (vid: string) => {
    if (voiceBusy) return;
    setVoiceBusy(vid);
    setMsg('');
    void post('voice-download', { id: vid }).then((r) => {
      if (!r || r.ok === false) { setMsg('下载没开始：' + String((r && r.error) || '稍后再试')); setVoiceBusy(''); return; }
      window.setTimeout(() => { setVoiceBusy(''); void load(); }, 2000);
    });
  };
  const useVoice = (vid: string) => {
    if (voiceBusy) return;
    setVoiceBusy(vid);
    setMsg('');
    void post('settings', { voice: vid }).then((r) => {
      setVoiceBusy('');
      if (r && r.ok !== false) { setCurVoice(vid); notify('已选为当前换声音色，下一首学歌生效'); void load(); }
      else setMsg('没设上：' + String((r && r.error) || '稍后再试'));
    });
  };
  const voiceQ = search.trim().toLowerCase();
  const voiceMatch = (v: { id: string; name: string; desc?: string }) => !voiceQ || v.name.toLowerCase().includes(voiceQ) || v.id.toLowerCase().includes(voiceQ) || String(v.desc || '').toLowerCase().includes(voiceQ);
  // 新装环境 settings.voice 还是 null 时，实际生效的是默认音色（小满）——别把默认行显示成「选用」
  const defaultVoiceId = voiceShelf.find((v) => v.default)?.id || '';
  const effectiveCurVoice = curVoice || (voiceShelf.some((v) => v.default && v.installed) ? defaultVoiceId : '');
  const renderVoiceShelf = () => {
    const list = voiceShelf.filter(voiceMatch);
    if (!list.length) return null;
    const nInst = voiceShelf.filter((v) => v.installed).length;
    return (
      <section className="xm-mgroup xm-voice-shelf" aria-label="人声模型">
        <div className="xm-mgroup-h">
          <b>人声模型（换声音色）</b>
          <i className="xm-i" title="翻唱时换成的音色（DDSP-SVC 6.3）。一键准备会装好默认的小满；专业女声、男声和社区模型可以在这里下载后选用。">i</i>
          <span className="xm-mgroup-meta is-ok">{nInst}/{voiceShelf.length} 已下</span>
        </div>
        <div className="xm-models">
          {list.map((v) => {
            const pct = Math.round(((v.downloading?.done ?? 0) / Math.max(1, v.downloading?.total ?? 1)) * 100);
            return (
              <div key={v.id} className="xm-model" data-voice-id={v.id}>
                <div className="xm-model-text">
                  <div className="xm-model-name">{v.name}{typeof v.bytes === 'number' && v.bytes > 0 ? <em className="xm-model-size">{gb(v.bytes)}</em> : null}{v.default ? <span className="xm-mc-recommend">默认</span> : null}<i className="xm-i" title={(v.desc || '') + ' · ' + (v.license || '') + (v.source ? ' · 来源：' + v.source : '')}>i</i></div>
                  {v.desc ? <div className="xm-mc-item-sub">{v.desc}</div> : null}
                  {v.error ? <div className="xm-warn is-bad" style={{ marginTop: 6 }}>{v.error}</div> : null}
                </div>
                <div className="xm-model-act"><div className="xm-model-act-body">
                  {v.downloading ? <span className="xm-mc-dl" role="status" aria-label={v.name + ' 下载进度 ' + pct + '%'}><span>{pct}%</span><span className="xm-mc-bar"><i style={{ width: pct + '%' }} /></span></span>
                    : v.installed ? (effectiveCurVoice === v.id ? <span className="xm-model-ok">当前使用</span> : <button type="button" className="xm-btn xm-btn-sm" disabled={!!voiceBusy} onClick={() => useVoice(v.id)}>{voiceBusy === v.id ? '设置中…' : '选用'}</button>)
                      : <button type="button" className="xm-btn xm-btn-sm" disabled={!!voiceBusy} onClick={() => startVoiceDownload(v.id)}>{voiceBusy === v.id ? '开始下载…' : '下载'}</button>}
                </div></div>
              </div>
            );
          })}
        </div>
      </section>
    );
  };
  const renderModel = (m: ModelStatus, engineView: boolean) => {
    const sepUse = m.step === 'separate' || m.step === 'uvr6-separate' ? 'separate'
      : m.step === 'karaoke' || m.step === 'uvr6-karaoke' ? 'karaoke'
        : m.step === 'dereverb' || m.step === 'uvr6-dereverb' ? 'dereverb' : '';
    const pick = sepUse ? uvr6Pick(m) : null;
    const isUvr6Capable = !!pick;
    const isMsstCapable = !!sepUse && (m.shared || SEP_STEPS.includes(m.step));
    const chosenUvr6 = sepUse === 'separate' ? current.separate : sepUse === 'karaoke' ? current.karaoke : sepUse === 'dereverb' ? current.dereverb : undefined;
    const archTag = pick ? (pick.method === 'vr' ? 'VR Arc' : pick.method === 'demucs' ? 'Demucs' : 'MDX-Net') + ': ' + pick.model : '';
    const ensembleActive = sepUse === 'separate' && (current.ensemble?.length ?? 0) >= 2;
    const isCurrentUvr6 = isUvr6Capable && current.engine === 'uvr6' && !!pick && (ensembleActive ? (current.ensemble ?? []).includes(archTag) : chosenUvr6 === pick.model);
    const chosenMsst = sepUse === 'separate' ? current.msstSeparate : sepUse === 'karaoke' ? current.msstKaraoke : sepUse === 'dereverb' ? current.msstDereverb : undefined;
    const isCurrentMsst = !!sepUse && current.engine === 'msst' && chosenMsst === m.id;
    // 共用模型标「共用」，只属于一个引擎的标「仅 MSST / 仅 UVR6」
    const onlyTag = m.shared ? 'shared' : sepUse && isMsstCapable && !isUvr6Capable ? 'msst' : sepUse && isUvr6Capable && !isMsstCapable ? 'uvr6' : '';
    const download = () => { startDownload(m); };
    const chooseUvr6 = () => {
      if (!pick || !sepUse || picking) return;
      setPicking(m.id);
      const patch = sepUse === 'separate' ? { separatorEngine: 'uvr6', uvr6Model: pick.model, uvr6Method: pick.method }
        : sepUse === 'karaoke' ? { separatorEngine: 'uvr6', uvr6KaraokeModel: pick.model, uvr6KaraokeMethod: pick.method }
          : { separatorEngine: 'uvr6', uvr6DereverbModel: pick.model, uvr6DereverbMethod: pick.method };
      void post('settings', patch).then(async (r) => {
        setPicking('');
        if (r.ok) {
          if (recipeRef.current.id !== 'recommended') {
            const rr = await post('recipe', { id: 'recommended' });
            if (!rr || rr.ok === false) { setMsg('引擎已切到 UVR6，但推荐链路没戴上：' + String(rr?.error ?? '稍后再试')); await load(); return; }
            notify('UVR6 已选「' + cleanName(m.name) + '」，配方已回「推荐」，下一首学歌生效');
          } else notify('UVR6 已选「' + cleanName(m.name) + '」，下一首学歌生效');
          void load();
        }
        else { setMsg(r.error ?? '没设上'); notify('没设上：' + (r.error ?? '请稍后再试')); }
      });
    };
    let action: React.ReactNode;
    const busy = picking === m.id;
    const curTag = <span className="xm-model-ok">当前使用</span>;
    const okTag = <span className="xm-model-ok">已下好</span>;
    const pickBtn = (kind: 'msst' | 'uvr6', label: string) => (
      <button className="xm-btn xm-btn-sm" disabled={busy} onClick={kind === 'msst' ? () => chooseMsst(m, sepUse) : chooseUvr6}>{busy ? '设置中…' : label}</button>
    );
    if (engineView && tab === 'msst') {
      action = isCurrentMsst ? curTag
        : <span className="xm-act-inner">{okTag}<span className="xm-act-btns">{isMsstCapable ? pickBtn('msst', '选用') : null}</span></span>;
    } else if (engineView && tab === 'uvr6') {
      action = !isUvr6Capable ? okTag
        : isCurrentUvr6 ? curTag
          : <span className="xm-act-inner">{okTag}<span className="xm-act-btns">{pickBtn('uvr6', '选用')}</span></span>;
    } else if (m.step === 'pitch-engine') {
      action = !m.installed
        ? (m.downloading ? dlProgress(m)
          : <button className="xm-btn xm-btn-sm" disabled={!!dlBusy} onClick={download}>{dlBusy === m.id ? '开始下载…' : '下载'}</button>)
        : pitch === m.id ? curTag
          : <button className="xm-btn xm-btn-sm" disabled={busy} onClick={() => { setPicking(m.id); void post('settings', { pitchEngine: m.id }).then((r) => { setPicking(''); if (r.ok) { setPitch(m.id); notify('已选「' + cleanName(m.name) + '」，下一首换声生效'); } else { setMsg(r.error ?? '没设上'); notify('没设上：' + (r.error ?? '请稍后再试')); } }); }}>{busy ? '设置中…' : '选用'}</button>;
    } else if (m.installed) {
      if (sepUse && (isMsstCapable || isUvr6Capable)) {
        const both = isMsstCapable && isUvr6Capable;
        const active = isCurrentMsst || isCurrentUvr6;
        // 当前引擎正在用的这个模型：不再给“选用”按钮，直接显示当前使用；共用的另一个引擎仍可切换
        const msstBtn = isMsstCapable && !isCurrentMsst ? pickBtn('msst', both ? '选给 MSST' : '选用') : null;
        const uvr6Btn = isUvr6Capable && !isCurrentUvr6 ? pickBtn('uvr6', both ? '选给 UVR6' : '选用') : null;
        action = (
          <span className="xm-act-inner">
            {active ? curTag : okTag}
            <span className="xm-act-btns">{msstBtn}{uvr6Btn}</span>
          </span>
        );
      } else {
        action = okTag;
      }
    } else if (m.downloading) {
      action = dlProgress(m);
    } else {
      action = <button className="xm-btn xm-btn-sm" disabled={!!dlBusy} onClick={download}>{dlBusy === m.id ? '开始下载…' : '下载'}</button>;
    }
    const fullNote = m.desc ? m.desc + ' · ' + m.license : m.note + ' · ' + m.license;
    return (
      <div key={m.id} className="xm-model">
        <div className="xm-model-text">
          <div className="xm-model-name">{cleanName(m.name).replace(/^UVR6\s*[·•:：\-]\s*/i, '')}{typeof m.bytes === 'number' && m.bytes > 0 ? <em className="xm-model-size">{gb(m.bytes)}</em> : null}<i className="xm-i" title={fullNote}>i</i></div>
          {m.error ? <div className="xm-warn is-bad" style={{ marginTop: 6 }}>{m.error}</div> : null}
        </div>
        <div className="xm-model-act">{onlyTag && onlyTag !== 'shared' ? <span className={'xm-only-tag xm-model-tag is-' + onlyTag}>{onlyTag === 'msst' ? '仅 MSST' : '仅 UVR6'}</span> : <span className="xm-model-tag is-empty" aria-hidden="true" />}<div className="xm-model-act-body">{action}</div></div>
      </div>
    );
  };
  // 2026-12-18 可下模型：引擎大组下面再按流派分小节
  const streamOf = (m: ModelStatus) => {
    const t = String(m.step || '');
    if (t.includes('separate')) return '人声 / 伴奏分离';
    if (t.includes('karaoke')) return '拆主唱 / 和声';
    if (t.includes('dereverb')) return '去混响';
    if (t.includes('pitch')) return '音高提取';
    if (t.includes('lyric')) return '听词';
    return '其他';
  };
  const renderGroup = (key: string, title: string, hint: string, items: ModelStatus[], installedOnly = false) => {
    const n = items.filter((m) => m.installed).length;
    const shopView = tab === 'all' && showAllModels;
    const meta = shopView ? `${items.length} 个可下载` : installedOnly ? `${items.length} 个已装` : `${n}/${items.length} 已下`;
    // 2026-12-18：每个用途分组默认折叠，点右边箭头展开；用用途 chips 筛到某一类时那一类自动展开
    const isOpen = !!openKeys[key] || (group !== 'all' && baseKey(key) === group);
    const toggle = () => setOpenKeys((o) => ({ ...o, [key]: !isOpen }));
    return (
      <section key={key} className="xm-mgroup">
        {shopView ? (
          <div className="xm-mgroup-h">
            <b>{title}</b>
            {hint ? <i className="xm-i" title={hint}>i</i> : null}
            <span className={'xm-mgroup-meta' + ' is-ok'}>{meta}</span>
          </div>
        ) : (
          <div className="xm-mgroup-h" style={{ cursor: 'pointer' }} onClick={toggle}>
            <b>{title}</b>
            {hint ? <i className="xm-i" title={hint}>i</i> : null}
            <span className={'xm-mgroup-meta' + (!installedOnly && n === items.length ? ' is-ok' : '')}>{meta}</span>
            <button type="button" className="xm-arrowbtn" aria-expanded={isOpen} aria-label={isOpen ? '收起' : '展开'} title={isOpen ? '收起' : '展开'} onClick={(e) => { e.stopPropagation(); toggle(); }}><svg className={isOpen ? 'is-open' : ''} viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg></button>
          </div>
        )}
        {shopView || isOpen ? <div className="xm-mgroup-b">{shopView ? (() => {
          const order = ['人声 / 伴奏分离', '拆主唱 / 和声', '去混响', '音高提取', '听词', '其他'];
          const buckets: Record<string, ModelStatus[]> = {};
          items.forEach((m) => { const k = streamOf(m); (buckets[k] = buckets[k] || []).push(m); });
          return order.filter((k) => buckets[k] && buckets[k].length).map((k) => {
            const sk = key + '|' + k;
            const so = !!subOpen[sk];
            const stopen = () => setSubOpen((o) => ({ ...o, [sk]: !so }));
            return (
              <div key={k} className="xm-msub">
                <div className="xm-msub-h" style={{ cursor: 'pointer' }} onClick={stopen}>
                  <span>{k}</span><small>{buckets[k].length}</small>
                  <button type="button" className="xm-arrowbtn xm-arrowbtn-sm" aria-expanded={so} aria-label={so ? '收起' : '展开'} title={so ? '收起' : '展开'} onClick={(e) => { e.stopPropagation(); stopen(); }}><svg className={so ? 'is-open' : ''} viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg></button>
                </div>
                {so ? buckets[k].map((m) => renderModel(m, installedOnly)) : null}
              </div>
            );
          });
        })() : items.map((m) => renderModel(m, installedOnly))}</div> : null}
      </section>
    );
  };
  const renderTab = (id: EngineTab, title: string, sub: string, count: string, badge?: string) => {
    const on = tab === id;
    return (
      <button type="button" className={'xm-engine-tab' + (on ? ' is-on' : '')} aria-pressed={on} onClick={() => switchTab(id)}>
        <span className="xm-engine-tab-h"><b>{title}</b>{badge ? <span className="xm-engine-pill">{badge}</span> : null}</span>
        <span className="xm-engine-tab-sub">{sub}</span>
        <span className="xm-engine-tab-count">{count}</span>
      </button>
    );
  };
  const allInstalled = allModels.filter((m) => m.installed).length;
  // 当前 tab 要平铺的分组（引擎页 = 已下载可用 + 专属货架），chips 按用途筛选
  const baseKey = (k: string) => k.replace(/^all:/, '').replace(/^(msst|uvr6)(-shelf)?:/, '');
  // 2026-12-18：可下模型视图按引擎归属分组（仅 MSST / 仅 UVR6 / 共用），和可用模型分开；同样默认折叠
  const shopUvr6 = allModels.filter((m) => !m.installed && uvr6Only.includes(m));
  const shopGroups: Array<{ key: string; title: string; hint: string; items: ModelStatus[]; installedOnly: boolean }> = [
    { key: 'shop:msst', title: '仅 MSST', hint: '只能给 MSST 用、还没装的模型', items: allModels.filter((m) => !m.installed && !m.shared && !shopUvr6.includes(m)), installedOnly: false },
    { key: 'shop:uvr6', title: '仅 UVR6', hint: '只能给 UVR6 用、还没装的模型', items: shopUvr6, installedOnly: false },
    { key: 'shop:shared', title: '共用', hint: '两套引擎都能用、还没装的模型', items: allModels.filter((m) => !m.installed && !!m.shared), installedOnly: false },
  ].filter((g) => g.items.length);
  const flatGroups: Array<{ key: string; title: string; hint: string; items: ModelStatus[]; installedOnly: boolean }> = tab === 'all'
    ? (showAllModels ? shopGroups : allDrawers.map((g) => ({ ...g, installedOnly: false })))
    : tab === 'msst'
      ? [
          ...msstEngineDrawers.map((d) => ({ key: 'msst:' + d.key, title: d.title, hint: d.hint, items: d.items, installedOnly: true })),
          ...msstShelfDrawers.map((d) => ({ key: 'msst-shelf:' + d.key, title: d.title + ' · 可下载', hint: d.hint, items: d.items, installedOnly: false })),
        ]
      : [
          ...uvr6EngineDrawers.map((g) => ({ key: 'uvr6:' + g.key, title: g.title, hint: g.hint, items: g.items, installedOnly: true })),
          ...uvr6ShelfDrawers.map((g) => ({ key: 'uvr6-shelf:' + g.key, title: g.title + ' · 可下载', hint: g.hint, items: g.items, installedOnly: false })),
        ];
  const SHORT: Record<string, string> = { 'sep-general': '常规分离', 'sep-special': '特殊分离', karaoke: '拆主唱', 'dereverb-general': '常规去混响', 'dereverb-special': '特殊去混响', 'pitch-engine': '音高提取', lyrics: '听词', __other: '其他', separate: '人声伴奏分离', dereverb: '去混响' };
  const chips = Array.from(new Map(flatGroups.map((g) => [baseKey(g.key), SHORT[baseKey(g.key)] || g.title.replace(/ · 可下载$/, '')])).entries());
  const shownAll = flatGroups.filter((g) => group === 'all' || baseKey(g.key) === group);
  // 2026-12-18：可用模型 = 只列已装好的；可下模型 = 只列还没装的（两边不重复）
  const shown = tab === 'all'
    ? shownAll.map((g) => ({ ...g, items: g.items.filter((m) => showAllModels ? !m.installed : !!m.installed) })).filter((g) => g.items.length)
    : shownAll;
  const switchEngine = async (eng: 'msst' | 'uvr6') => {
    if (engineBusy || current.engine === eng) return;
    setEngineBusy(true); setMsg('');
    try {
      const r = await post('settings', { separatorEngine: eng });
      if (!r.ok) { setMsg(r.error ?? '引擎没切成'); return; }
      if (eng === 'uvr6' && recipeRef.current.id !== 'recommended') {
        const rr = await post('recipe', { id: 'recommended' });
        if (!rr.ok) { setMsg('引擎已切到 UVR6，但推荐链路没戴上：' + (rr.error ?? '稍后再试')); await load(); return; }
      }
      await load();
      notify(eng === 'uvr6' ? '已切到 UVR6 引擎，下一首学歌生效' : '已切到 MSST 引擎，下一首学歌生效');
    } catch (e) { setMsg(String((e as Error)?.message ?? e)); }
    finally { setEngineBusy(false); }
  };
  const recommendedId = (role: ModelRole): string | null => {
    if (role === 'pitch-engine') return 'judge';
    if (current.engine === 'uvr6') {
      const want = role === 'separate' ? 'MB-Roformer-Kim' : role === 'karaoke' ? 'mel_band_roformer_karaoke_becruily.ckpt' : 'dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt';
      const hit = allModels.find((m) => { const pk = uvr6Pick(m); return !!pk && pk.model === want; });
      return hit?.id ?? null;
    }
    return ((recUse as Record<string, unknown>)[role] as string | undefined) ?? null;
  };
  const dlProgress = (m: ModelStatus) => {
    const pct = Math.round(((m.downloading?.done ?? 0) / Math.max(1, m.downloading?.total ?? 1)) * 100);
    return <span className="xm-mc-dl" role="status" aria-label={displayName(m) + ' 下载进度 ' + pct + '%'}><span>{pct}%</span><span className="xm-mc-bar"><i style={{ width: pct + '%' }} /></span></span>;
  };
  const q = search.trim().toLowerCase();
  const matchQ = (m: ModelStatus) => !q || displayName(m).toLowerCase().includes(q) || m.name.toLowerCase().includes(q) || m.id.toLowerCase().includes(q);
  const shownQ = shown.map((g) => ({ ...g, items: g.items.filter(matchQ) })).filter((g) => g.items.length);
  const installedBytes = allModels.filter((m) => m.installed).reduce((a, m) => a + (typeof m.bytes === 'number' ? m.bytes : 0), 0);
  return (
    <div className="xm-page-inner xm-models-page">
      <div className="xm-page-head">
        <div>
          <div className="xm-page-title">模型</div>
          <div className="xm-page-sub">正在用的都在这；点左边选环节，右边挑模型。</div>
        </div>
        <div className="xm-mc-head-r">
          {onClose ? <button className="xm-btn xm-btn-sm" onClick={onClose}>← 更多</button> : null}
          <span className="xm-mc-stat" title="已装模型">已装 {allInstalled} 个{installedBytes > 0 ? ` · ${gb(installedBytes)}` : ''}</span>
          <div className="xm-mc-eng" role="group" aria-label="分离引擎">
            <button type="button" className={current.engine !== 'uvr6' ? 'is-on' : ''} disabled={engineBusy} aria-pressed={current.engine !== 'uvr6'} onClick={() => void switchEngine('msst')}>MSST</button>
            <button type="button" className={current.engine === 'uvr6' ? 'is-on' : ''} disabled={engineBusy} aria-pressed={current.engine === 'uvr6'} onClick={() => void switchEngine('uvr6')}>UVR6</button>
          </div>
          {stamp ? <span className="xm-sub" style={{ margin: 0 }}>{stamp}</span> : null}
          <button className="xm-btn xm-btn-sm" disabled={refreshing} onClick={() => { setRefreshing(true); void load().finally(() => { setRefreshing(false); setStamp('已刷新 ' + new Date().toLocaleTimeString()); window.setTimeout(() => setStamp(''), 4000); }); }}>{refreshing ? '刷新中…' : '刷新'}</button>
        </div>
      </div>
      {msg ? <div className="xm-warn is-bad" role="alert">{msg}</div> : null}
      {models === null ? <div className="xm-sub">正在读模型…</div> : (
        <div className="xm-mc-cols">
          <aside className="xm-mc-left">
            <div className="xm-mc-ph"><span>当前配置</span><small>{ROLE_META.length} 个环节</small></div>
            <div className="xm-mc-roles">
              {ROLE_META.map(({ role, label, hint }) => {
                const cm = currentModelFor(role);
                const eng = role === 'pitch-engine' ? '' : current.engine === 'uvr6' ? 'UVR6 · ' : 'MSST · ';
                const meta = cm ? eng + (typeof cm.bytes === 'number' && cm.bytes > 0 ? gb(cm.bytes) : '已装好') : '点开选一个';
                const on = view === 'config' && selRole === role;
                return (
                  <button key={role} type="button" className={'xm-mc-role' + (on ? ' is-on' : '')} onClick={() => { setSelRole(role); setView('config'); setSearch(''); }}>
                    <span className="xm-mc-role-h"><b>{label}</b><span className={'xm-mc-state' + (cm ? ' is-ok' : ' is-missing')}>{cm ? '当前使用' : '未选定'}</span></span>
                    <span className="xm-mc-role-m">{cm ? displayName(cm) : '还没选定'}<em>{hint}</em></span>
                    <span className="xm-mc-role-meta">{meta}</span>
                  </button>
                );
              })}
            </div>
            <button type="button" className={'xm-mc-allbtn' + (view === 'browse' ? ' is-on' : '')} onClick={() => { setView(view === 'browse' ? 'config' : 'browse'); setSearch(''); }}>{view === 'browse' ? '← 回到当前配置' : `全部模型与下载（${allModels.length}）`}</button>
          </aside>
          <section className="xm-mc-right">
            {view === 'browse' ? (
              <>
                <div className="xm-mc-ph"><span>全部模型</span><small>高级：在这里挑任意模型</small></div>
                <div className="xm-mc-search"><input className="xm-mc-input" type="search" value={search} placeholder="按名字搜模型…" aria-label="搜索模型" onChange={(e) => setSearch(e.target.value)} /></div>
                <div className="xm-mc-scroll">
                  <div className="xm-engine-tabs">
                    {renderTab('all', '全部模型', '所有可选和已下好的', `已下 ${allInstalled}/${allModels.length}`)}
                    {renderTab('msst', 'MSST', '已下载可用', `${msstUsable.length} 个已下`, current.engine === 'msst' ? '当前引擎' : undefined)}
                    {renderTab('uvr6', 'UVR6', '已下载可用', `${uvr6Usable.length} 个已下`, current.engine === 'uvr6' ? '当前引擎' : undefined)}
                  </div>
                  <div className="xm-chips" role="group" aria-label="按用途筛选">
                    {chips.map(([k, label]) => (
                      <button key={k} type="button" className={'xm-chip' + (group === k ? ' is-on' : '')} aria-pressed={group === k} onClick={() => setGroup(group === k ? 'all' : k)}>{label}</button>
                    ))}
                    {tab === 'all' ? (
                      <span className="xm-models-seg" role="group" aria-label="显示范围">
                        <button type="button" className={!showAllModels ? 'is-on' : ''} aria-pressed={!showAllModels} onClick={() => { setShowAllModels(false); setGroup('all'); }}>可用模型</button>
                        <button type="button" className={showAllModels ? 'is-on' : ''} aria-pressed={showAllModels} onClick={() => { setShowAllModels(true); setGroup('all'); }}>可下模型</button>
                      </span>
                    ) : null}
                  </div>
                  {tab === 'all' ? renderVoiceShelf() : null}
                  {shownQ.length ? (
                    <div className="xm-models">
                      {shownQ.map((g) => renderGroup(g.key, g.title, g.hint, g.items, g.installedOnly))}
                    </div>
                  ) : null}
                  {!shownQ.length && !(tab === 'all' && voiceShelf.some(voiceMatch)) ? <div className="xm-sub" style={{ marginTop: 10 }}>{q ? '没有匹配的模型。' : tab === 'msst' ? '还没有已下载的 MSST 模型。' : tab === 'uvr6' ? '还没有已下载的 UVR6 模型。' : '这个用途下还没有模型。'}</div> : null}
                </div>
              </>
            ) : (() => {
              const meta = ROLE_META.find((x) => x.role === selRole)!;
              const cur = currentModelFor(selRole);
              const allC = roleModels(selRole).filter((m) => canUseForRole(m, selRole));
              const recId = recommendedId(selRole);
              const rank = (m: ModelStatus) => (m.id === recId ? 0 : 1);
              const candsQ = allC.filter(matchQ);
              const mine = candsQ.filter((m) => m.installed).sort((a, b) => rank(a) - rank(b));
              const down = candsQ.filter((m) => !m.installed).sort((a, b) => rank(a) - rank(b));
              const item = (m: ModelStatus) => {
                const isCur = !!cur && cur.id === m.id;
                const tg = roleTag(m);
                const sz = typeof m.bytes === 'number' && m.bytes > 0 ? gb(m.bytes) : '';
                const isRec = m.id === recId;
                return (
                  <div key={m.id} className={'xm-mc-item' + (isCur ? ' is-cur' : '')}>
                    <div className="xm-mc-item-dot" aria-hidden="true" />
                    <div className="xm-mc-item-text">
                      <div className="xm-mc-item-name">{displayName(m)}{isRec ? <span className="xm-mc-recommend">推荐</span> : null}{tg ? <span className={'xm-only-tag is-' + (tg === '仅 MSST' ? 'msst' : 'uvr6')}>{tg}</span> : null}</div>
                      <div className="xm-mc-item-sub">{sz}{m.desc ? ' · ' + m.desc : ''}</div>
                    </div>
                    <div className="xm-mc-item-act">
                      {m.installed ? (isCur ? <span className="xm-model-ok">当前使用</span> : <button type="button" className="xm-btn xm-btn-sm" disabled={!!picking} onClick={() => useCandidate(m)}>{picking === m.id ? '设置中…' : '选用'}</button>)
                        : (m.downloading ? dlProgress(m) : <button type="button" className="xm-btn xm-btn-sm" disabled={!!dlBusy} onClick={() => startDownload(m)}>{dlBusy === m.id ? '开始下载…' : '下载'}</button>)}
                    </div>
                  </div>
                );
              };
              return (
                <>
                  <div className="xm-mc-ph"><span>更换模型 · {meta.label}</span><small>当前引擎：{selRole === 'pitch-engine' ? '两套引擎共用' : current.engine === 'uvr6' ? 'UVR6' : 'MSST'}　只列这一步能用的模型</small></div>
                  <div className="xm-mc-search"><input className="xm-mc-input" type="search" value={search} placeholder={'在「' + meta.label + '」里搜模型…'} aria-label="搜索模型" onChange={(e) => setSearch(e.target.value)} /></div>
                  <div className="xm-mc-scroll">
                    <div className="xm-mc-sec">已装好可用 · {mine.length}</div>
                    {mine.map(item)}
                    {!mine.length ? <div className="xm-sub">这一步还没有装好的模型，可以下载下面的。</div> : null}
                    {down.length ? (<>
                      <button type="button" className="xm-rp-more" aria-expanded={drawerDown} onClick={() => setDrawerDown((v) => !v)}>{drawerDown ? '收起还没装的' : '还没装的（可下载 ' + down.length + ' 个）'}</button>
                      {drawerDown ? down.map(item) : null}
                    </>) : null}
                  </div>
                  <div className="xm-mc-foot">选完对下一首新学的歌生效；已学会的不变。</div>
                </>
              );
            })()}
          </section>
        </div>
      )}
      {toast ? <div className="xm-toast" role="status" aria-live="polite">{toast}</div> : null}
    </div>
  );
}

/** 打开软件/页面时弹的更新提示：有小满的歌本身（app）或 DSH 插件两种；说明从后端拿。 */
export function UpdateDialog({ info, onClose }: { info: UpdateInfo; onClose: () => void }) {
  const isApp = info.kind === 'app';
  const dl = isApp && info.url ? info.url : '';
  const [ist, setIst] = useState<InstallStatus | null>(null);
  const [updErr, setUpdErr] = useState('');
  const [starting, setStarting] = useState(false);
  const active = !!ist && ['downloading', 'verifying', 'ready', 'installing'].includes(ist.state);
  useEffect(() => {
    if (!isApp) return;
    let alive = true;
    void getInstallStatus().then((s) => { if (alive && s && s.state !== 'idle') setIst(s); });
    return () => { alive = false; };
  }, [isApp]);
  useEffect(() => {
    if (!isApp || !active) return;
    const t = window.setInterval(() => { void getInstallStatus().then((s) => { if (s) setIst(s); }); }, 600);
    return () => window.clearInterval(t);
  }, [isApp, active]);
  const start = () => {
    setStarting(true); setUpdErr('');
    void startAppUpdate().then((r) => {
      setStarting(false);
      if (!r.ok) setUpdErr(r.error || '更新没启动起来');
      void getInstallStatus().then((s) => { if (s) setIst(s); });
    });
  };
  const text = installStatusText(ist);
  const busy = starting || (!!ist && ['downloading', 'verifying', 'installing'].includes(ist.state));
  return (
    <div className="xm-tour" role="dialog" aria-modal="true" aria-label="更新提示">
      <div className="xm-tour-card">
        <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 12 }}>
          <div className="xm-tour-h">{info.latest ? `有新版本 v${info.latest}` : '有新版本'}</div>
          <button type="button" className="xm-x" aria-label="关闭" title="关闭" autoFocus onClick={onClose}>✕</button>
        </div>
        <p className="xm-tour-lead">{isApp ? '小满的歌' : 'DSH 插件 dsh-xiaoman-cover'} 现在{info.local ? `是 v${info.local}` : '版本号没读到'}。</p>
        {info.notes.length ? (
          <>
            <div className="xm-tour-sec">这一版有什么</div>
            <ul className="xm-tour-list">{info.notes.map((n, i) => <li key={i}>{n}</li>)}</ul>
          </>
        ) : (
          <p className="xm-tour-p">这一版的更新说明还没发出来。</p>
        )}
        {isApp && (starting || text) ? (
          <div className="xm-upd-prog" role="status" aria-live="polite">
            {ist && (ist.state === 'downloading' || ist.state === 'verifying') ? (
              <div className="xm-upd-bar"><i style={{ width: ist.total && ist.total > 0 ? `${Math.min(100, Math.round(((ist.downloaded || 0) / ist.total) * 100))}%` : '35%' }} className={ist.total && ist.total > 0 ? '' : 'is-indet'} /></div>
            ) : null}
            <div className={'xm-set-sub' + ((ist && ist.state === 'error') || updErr ? ' is-bad' : '')}>{updErr || text || '正在准备下载…'}</div>
          </div>
        ) : null}
        <div style={{ display: 'flex', gap: 8, marginTop: 8 }}>
          {isApp ? (
            <button type="button" className="xm-tour-ok" style={{ flex: 1, marginTop: 0 }} disabled={busy} onClick={start}>
              {starting ? '正在开始…' : ist && ist.state === 'installing' ? '正在安装…' : ist && ist.state === 'downloading' ? '正在下载…' : '立即更新'}
            </button>
          ) : null}
          {dl ? (
            <a className="xm-btn xm-btn-sm" style={{ flex: isApp ? undefined : 1, textDecoration: 'none', alignItems: 'center', display: 'inline-flex' }} href={dl} target="_blank" rel="noreferrer">手动下载</a>
          ) : null}
          <button className="xm-tour-ok" style={{ flex: isApp ? 1 : undefined, marginTop: 0, background: 'transparent', color: 'inherit' }} onClick={onClose}>{isApp ? '稍后再说' : '知道了'}</button>
        </div>
        <div className="xm-tour-foot">{isApp ? '更新源在「关于」页里选；点立即更新后会下载并校验新安装包，装完自动重新打开，只换程序文件，歌库、模型都不会动。' : '插件的更新在 DSH 的插件页里操作。'}</div>
      </div>
    </div>
  );
}

export function AboutPage({ onClose, onShowTour }: { onClose?: () => void; onShowTour?: () => void }) {
  const [ver, setVer] = useState<UpdateInfo | null>(null);
  const [healthVer, setHealthVer] = useState('');
  const [checking, setChecking] = useState(false);
  const [checkedAt, setCheckedAt] = useState('');
  const [err, setErr] = useState('');
  const [manualMsg, setManualMsg] = useState('');
  const [updSrc, setUpdSrc] = useState<UpdateSource>('auto');
  const [ist, setIst] = useState<InstallStatus | null>(null);
  const [updErr, setUpdErr] = useState('');
  const [starting, setStarting] = useState(false);
  const updActive = !!ist && ['downloading', 'verifying', 'ready', 'installing'].includes(ist.state);
  const openManual = () => {
    setManualMsg('');
    fetch('/api/dsh-xiaoman-cover/open-manual', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' })
      .then((r) => r.json().then((j) => ({ ok: r.ok, j })))
      .then(({ ok, j }) => { if (!ok || !(j && j.ok)) setManualMsg((j && j.error) || '打不开说明书：这台机器上没有说明书文件（DSH 插件版可以看在线版或 B 站教学）'); })
      .catch(() => setManualMsg('打不开说明书：服务没连上'));
  };
  const check = (force = false) => {
    setChecking(true);
    checkUpdate(force)
      .then((u) => { if (u) { setVer(u); setErr(''); } else if (force) setErr('检查更新失败（连不上更新服务，或这个版本没有更新接口）'); })
      .catch(() => { if (force) setErr('检查更新失败（连不上更新服务）'); })
      .finally(() => { setChecking(false); setCheckedAt('上次检查 ' + new Date().toLocaleTimeString()); });
  };
  useEffect(() => { check(false); }, []);
  // 2026-12-25：/api/version 暂时没结果时，用 /api/health 的 version 先显示当前版本（不再一直「…」）
  useEffect(() => {
    let alive = true;
    void fetchAppVersion().then((v) => { if (alive && v) setHealthVer(v); });
    return () => { alive = false; };
  }, []);
  useEffect(() => {
    if (isPluginBuild) return;
    let alive = true;
    void fetch(BASE + '/studio').then((r) => r.json()).then((j) => { if (alive && j && typeof j.updateSource === 'string') setUpdSrc(j.updateSource as UpdateSource); }).catch(() => {});
    void getInstallStatus().then((s) => { if (alive && s && s.state !== 'idle') setIst(s); });
    return () => { alive = false; };
  }, []);
  useEffect(() => {
    if (isPluginBuild || !updActive) return;
    const t = window.setInterval(() => { void getInstallStatus().then((s) => { if (s) setIst(s); }); }, 600);
    return () => window.clearInterval(t);
  }, [updActive]);
  const saveSrc = (v: UpdateSource) => {
    setUpdSrc(v);
    void post('settings', { updateSource: v }).catch(() => {});
  };
  const startUpdate = () => {
    setStarting(true); setUpdErr('');
    void startAppUpdate(updSrc).then((r) => {
      setStarting(false);
      if (!r.ok) setUpdErr(r.error || '更新没启动起来');
      void getInstallStatus().then((s) => { if (s) setIst(s); });
    });
  };
  return (
    <div className="xm-page-inner xm-about-page">
      <div className="xm-page-head">
        <div>
          <div className="xm-page-title">关于</div>
          <div className="xm-page-sub">小满的歌 · 版本、更新与许可信息。</div>
        </div>
        {onClose ? <button className="xm-btn xm-btn-sm" style={{ marginLeft: 'auto' }} onClick={onClose}>← 更多</button> : null}
      </div>
      <div className="xm-about-cards">
        <section className="xm-setcard">
          <div className="xm-setcard-h"><span className="xm-setcard-k">版本</span></div>
          <div className="xm-set-current">
            {ver?.local ? 'v' + ver.local : healthVer ? 'v' + healthVer : '…'}
            {ver ? (ver.update
              ? <span className="xm-set-badge is-warn">有新版本 {ver.latest}</span>
              : <span className="xm-set-badge">已是最新</span>) : null}
          </div>
          {checkedAt ? <div className="xm-set-sub">{checkedAt}</div> : null}
          {!isPluginBuild ? (
            <>
            <div className="xm-upd-src">
              <span className="xm-setcard-k">更新源</span>
              <select className="xm-input" aria-label="更新源" value={updSrc} onChange={(e) => saveSrc(e.target.value as UpdateSource)}>
                {UPDATE_SOURCES.map((o) => <option key={o.id} value={o.id}>{o.label}</option>)}
              </select>
            </div>
            <div className="xm-upd-note">{UPDATE_SOURCE_NOTE[updSrc] ?? ''}</div>
            </>
          ) : null}
          <div className="xm-setcard-actions">
            {ver?.update && ver.kind === 'app' && !isPluginBuild ? (
              <button className="xm-btn xm-btn-sm xm-btn-primary" disabled={starting || updActive} onClick={startUpdate}>
                {starting ? '正在开始…' : ist?.state === 'downloading' ? '正在下载…' : ist?.state === 'installing' ? '正在安装…' : '立即更新'}
              </button>
            ) : null}
            <button className="xm-btn xm-btn-sm" disabled={checking} onClick={() => check(true)}>{checking ? '检查中…' : '检查更新'}</button>
          </div>
          {err ? <div className="xm-warn is-bad" style={{ marginTop: 8 }}>{err}</div> : null}
          {updErr ? <div className="xm-warn is-bad" style={{ marginTop: 8 }}>{updErr}</div> : null}
          {!isPluginBuild && ist && ist.state !== 'idle' ? (
            <div className="xm-upd-prog" role="status" aria-live="polite">
              {ist.state === 'downloading' || ist.state === 'verifying' ? (
                <div className="xm-upd-bar"><i style={{ width: ist.total && ist.total > 0 ? `${Math.min(100, Math.round(((ist.downloaded || 0) / ist.total) * 100))}%` : '35%' }} className={ist.total && ist.total > 0 ? '' : 'is-indet'} /></div>
              ) : null}
              <div className={'xm-set-sub' + (ist.state === 'error' ? ' is-bad' : '')}>{installStatusText(ist)}</div>
              {ist.state === 'error' ? <button className="xm-btn xm-btn-sm" style={{ marginTop: 6 }} onClick={() => { setIst(null); startUpdate(); }}>重试</button> : null}
            </div>
          ) : null}
          {ver?.update ? (
            <div className="xm-about-update">
              <div className="xm-setcard-k" style={{ marginTop: 8 }}>这一版有什么</div>
              {ver.notes.length ? (
                <ul className="xm-tour-list">{ver.notes.map((n, i) => <li key={i}>{n}</li>)}</ul>
              ) : (
                <div className="xm-set-sub">这一版的更新说明还没发出来。</div>
              )}
              {ver.kind === 'app' ? (
                <>
                  <div className="xm-setcard-actions">
                    {ver.url ? <a className="xm-btn xm-btn-sm" href={ver.url} target="_blank" rel="noreferrer">手动下载安装包</a> : null}
                  </div>
                  <div className="xm-set-sub">下载后先退出小满的歌，再运行安装包；只换程序文件，歌库和模型都不会动。</div>
                </>
              ) : (
                <div className="xm-set-sub">插件更新在 DSH 的插件页里操作。</div>
              )}
              <div className="xm-set-sub">
                也可以手动下载：<a href="https://www.modelscope.cn/models/xiaomanla2026/xiaoman-sing-app" target="_blank" rel="noreferrer">ModelScope</a>
                {' · '}<a href="https://www.modelscope.ai/models/xiaomanla2026/xiaoman-sing-app" target="_blank" rel="noreferrer">ModelScope 国际站</a>
                {' · '}<a href="https://github.com/xiaomanla2026/xiaoman-sing-app/releases/latest" target="_blank" rel="noreferrer">GitHub</a>
                {' · '}<a href="https://huggingface.co/datasets/mmsljy/xiaoman-sing-app" target="_blank" rel="noreferrer">Hugging Face</a>
              </div>
            </div>
          ) : null}
        </section>
        <section className="xm-setcard">
          <div className="xm-setcard-h"><span className="xm-setcard-k">新手指引</span></div>
          <div className="xm-about-text">第一次用可以跟着分步引导走一遍（准备 → 学歌 → 听歌）；想看更详细的（功能、常见问题、许可）可以打开说明书。</div>
          <div className="xm-setcard-actions">
            {onShowTour ? <button className="xm-btn xm-btn-sm" onClick={onShowTour}>再看一遍新手指引</button> : null}
            <button className="xm-btn xm-btn-sm" onClick={openManual}>打开详细说明书</button>
          </div>
          {manualMsg ? <div className="xm-set-sub">{manualMsg}</div> : null}
        </section>
        <section className="xm-setcard">
          <div className="xm-setcard-h"><span className="xm-setcard-k">许可与来路</span></div>
          <div className="xm-about-text">
            桌面软件：PolyForm Noncommercial 1.0.0 + NO CLAUDE 附加条款（可免费用/改/再分发，不允许商业使用；不向 Anthropic 及其关联方授予任何权利，详见 LICENSE）。<br />
            DSH 插件：同一许可（同样附带 NO CLAUDE 附加条款）。<br />
            开源组件：DDSP-SVC 6.3（MIT）、Music-Source-Separation-Training（MIT）、Ultimate Vocal Remover 6 / UVR6（MIT，内置推理源码；模型各自遵循作者许可）、OpenTune（AGPL-3.0，可选外部工具）、Qwen3-ASR（Apache-2.0）。
          </div>
          <div className="xm-set-sub">
            插件仓库：<a href="https://github.com/xiaomanla2026/dsh-xiaoman-cover" target="_blank" rel="noreferrer">dsh-xiaoman-cover</a>
            {' · '}桌面软件：<a href="https://github.com/xiaomanla2026/xiaoman-sing-app" target="_blank" rel="noreferrer">xiaoman-sing-app</a>
          </div>
        </section>
      </div>
    </div>
  );
}
