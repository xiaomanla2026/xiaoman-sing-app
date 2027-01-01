/**
 * 更新检查（ui2 两处共用）：
 *  - 独立桌面软件：/api/version（ModelScope 上最新的安装包 + CHANGELOG.json）
 *  - DSH 插件：没有 /api/version，退回插件自己的 /api/dsh-xiaoman-cover/update（npm）
 */
// 构建时注入的本插件版本号（DSH 插件 build.mjs 里 define；桌面 vite 构建没有这个常量）
declare const __SING_VERSION__: string;

export type UpdateInfo = {
  kind: 'app' | 'plugin';
  local: string;
  latest: string | null;
  update: boolean;
  notes: string[];
  /** 桌面版：新版安装包下载直链（2026-12-25 起 Rust 壳 /api/version 返回 url） */
  url?: string;
};

export async function checkUpdate(force = false): Promise<UpdateInfo | null> {
  const q = force ? '?force=1' : '';
  // 2026-12-23 Batch 47：桌面构建没有注入 __SING_VERSION__（DSH 插件 build.mjs 才有）→ 只走桌面线；
  // Rust 壳已删 /api/version*（一律 404），绝不能再回退到 npm 插件线（会显示成「DSH 插件 dsh-xiaoman-cover 有新版本」、点更新 404）。
  const isPluginBuild = typeof __SING_VERSION__ !== 'undefined';
  if (!isPluginBuild) {
    try {
      const r = await fetch('/api/version' + q);
      if (r.ok && (r.headers.get('content-type') || '').includes('application/json')) {
        const j = await r.json();
        if (j && j.ok && typeof j.local === 'string' && j.local) {
          return {
            kind: 'app',
            local: j.local,
            latest: j.latest ? String(j.latest) : null,
            update: !!j.update,
            notes: Array.isArray(j.notes) ? j.notes.map(String) : [],
            url: typeof j.url === 'string' ? j.url : '',
          };
        }
      }
    } catch { /* 桌面壳无更新接口：当作没有更新信息 */ }
    return null;
  }
  // DSH 插件线
  try {
    const r = await fetch('/api/dsh-xiaoman-cover/update' + q);
    const j = await r.json();
    if (j && j.ok) {
      // 2026-12-23：local 兜底——后端读不到版本（bundle-runtime/plugin/package.json 缺）时以前返回空串，
      // 「latest > ''」会误弹「有新版本」且显示「现在是 v。」；这里退回构建时注入的版本号，并且两个版本号缺一个就不提示更新。
      const local = String(j.local || '').trim() || (typeof __SING_VERSION__ !== 'undefined' ? String(__SING_VERSION__) : '');
      const latest = j.latest ? String(j.latest) : null;
      return {
        kind: 'plugin',
        local,
        latest,
        update: !!j.update && !!local && !!latest,
        notes: Array.isArray(j.notes) ? j.notes.map(String) : [],
      };
    }
  } catch { /* 都没连上 */ }
  return null;
}

/**
 * 桌面版版本号兜底（2026-12-25）：/api/version 没拿到时，用 /api/health 带回来的 version 先显示当前版本，不再显示「…」。
 * 插件构建（有 __SING_VERSION__）不调用它。
 */
export async function fetchAppVersion(): Promise<string> {
  if (typeof __SING_VERSION__ !== 'undefined') return '';
  try {
    const r = await fetch('/api/health');
    if (!r.ok) return '';
    const j = await r.json();
    return j && typeof j.version === 'string' ? j.version : '';
  } catch { return ''; }
}

/** 2026-12-30 0.4.9：桌面软件「更新源」偏好（存 settings.updateSource）；2027-01-01 ⑤ 单列 Hugging Face */
export type UpdateSource = 'auto' | 'github' | 'mirror' | 'hf' | 'proxy';
export const UPDATE_SOURCES: Array<{ id: UpdateSource; label: string }> = [
  { id: 'auto', label: '自动（推荐，按顺序换源）' },
  { id: 'github', label: '仅连接 GitHub' },
  { id: 'mirror', label: '仅使用 ModelScope' },
  { id: 'hf', label: '仅使用 Hugging Face' },
  { id: 'proxy', label: '仅使用加速代理' },
];
/** 2026-12-30：选项文字精简（长标签会把关于页卡片撑破）；真实源名放在下拉下面一行小字里 */
export const UPDATE_SOURCE_NOTE: Record<UpdateSource, string> = {
  auto: '按顺序试：ModelScope 国内 → ModelScope 国际站 → Hugging Face → GitHub → 加速代理（哪个能下载就用哪个）',
  github: '只从 GitHub Releases 下载安装包',
  mirror: '只从 ModelScope 下载安装包',
  hf: '只从 Hugging Face 下载安装包（huggingface.co）',
  proxy: '只走加速代理（gh-proxy）下载 GitHub 上的安装包',
};
export const isPluginBuild = typeof __SING_VERSION__ !== 'undefined';

export type InstallStatus = {
  ok: boolean;
  state: 'idle' | 'downloading' | 'verifying' | 'ready' | 'installing' | 'error';
  version?: string;
  source?: string;
  url?: string;
  downloaded?: number;
  total?: number;
  error?: string;
  file?: string;
};

/** 桌面软件：读取「立即更新」的下载/安装进度。 */
export async function getInstallStatus(): Promise<InstallStatus | null> {
  if (typeof __SING_VERSION__ !== 'undefined') return null;
  try {
    const r = await fetch('/api/version/install-status');
    if (!r.ok) return null;
    const j = await r.json();
    return j && j.ok ? (j as InstallStatus) : null;
  } catch { return null; }
}

/** 把进度状态翻成一句人话（两处共用）。 */
export function installStatusText(st: InstallStatus | null): string {
  if (!st || st.state === 'idle') return '';
  const mb = (n?: number) => (Math.max(0, Number(n) || 0) / 1048576).toFixed(1);
  if (st.state === 'downloading') {
    const pct = st.total && st.total > 0 ? `（${Math.min(100, Math.round(((st.downloaded || 0) / st.total) * 100))}%）` : '';
    return `正在下载${st.version ? ' v' + st.version : ''}${pct} · 已下载 ${mb(st.downloaded)} MB / ${st.total ? mb(st.total) + ' MB' : '…'} · 来源：${st.source || '自动'}`;
  }
  if (st.state === 'verifying') return '正在校验安装包（SHA-256）…';
  if (st.state === 'ready') return '下载好了，正在准备安装…';
  if (st.state === 'installing') return '正在安装新版，软件马上会自动重启…';
  if (st.state === 'error') return st.error || '更新没成功';
  return '';
}

/** 桌面软件：让壳按更新源下载安装包、校验后静默安装并重启；成功返回后壳会自己退出并重启。 */
export async function startAppUpdate(source?: UpdateSource): Promise<{ ok: boolean; error?: string; version?: string }> {
  try {
    const r = await fetch('/api/version/install', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(source ? { source } : {}),
    });
    const j = await r.json();
    if (j && j.ok) return { ok: true, version: j.version ? String(j.version) : undefined };
    return { ok: false, error: String((j && j.error) || '更新没启动起来') };
  } catch {
    return { ok: false, error: '连不上软件接口' };
  }
}

/**
 * 用系统默认浏览器打开外链（2026-12-27）：
 * Linux 壳（WebKitGTK）不会自己处理 `<a target="_blank">` 的新窗口，点击等于没反应；
 * 桌面壳（和 DSH 内嵌页）统一调后端 /api/open-url 用 xdg-open / rundll32 打开。
 * 连不上或后端拒绝时返回 false，调用方回退到 window.open。
 */
export async function openExternal(url: string): Promise<boolean> {
  try {
    const r = await fetch('/api/open-url', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ url }),
    });
    if (!r.ok) return false;
    const j = await r.json();
    return !!(j && j.ok);
  } catch {
    return false;
  }
}
