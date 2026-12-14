/**
 * 更新检查（ui2 两处共用）：
 *  - 独立桌面软件：/api/version（ModelScope 上最新的安装包 + CHANGELOG.json）
 *  - DSH 插件：没有 /api/version，退回插件自己的 /api/dsh-xiaoman-cover/update（npm）
 */
export type UpdateInfo = {
  kind: 'app' | 'plugin';
  local: string;
  latest: string | null;
  update: boolean;
  notes: string[];
};

export async function checkUpdate(force = false): Promise<UpdateInfo | null> {
  const q = force ? '?force=1' : '';
  // 1) 独立桌面软件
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
        };
      }
    }
  } catch { /* 不是独立软件：继续试插件 */ }
  // 2) DSH 插件
  try {
    const r = await fetch('/api/dsh-xiaoman-cover/update' + q);
    const j = await r.json();
    if (j && j.ok) {
      return {
        kind: 'plugin',
        local: String(j.local || ''),
        latest: j.latest ? String(j.latest) : null,
        update: !!j.update,
        notes: Array.isArray(j.notes) ? j.notes.map(String) : [],
      };
    }
  } catch { /* 都没连上 */ }
  return null;
}

/** 桌面软件：让壳下载安装包并拉起更新；成功返回后壳会自己退出并重启。 */
export async function startAppUpdate(): Promise<{ ok: boolean; error?: string }> {
  try {
    const r = await fetch('/api/version/install', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: '{}',
    });
    const j = await r.json();
    if (j && j.ok) return { ok: true };
    return { ok: false, error: String((j && j.error) || '更新没启动起来') };
  } catch {
    return { ok: false, error: '连不上软件接口' };
  }
}
