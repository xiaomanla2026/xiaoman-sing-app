/**
 * Coopanion 网页端：「小满的歌」World 页的「点歌设置」面板。
 *
 * 2026-12-24 哥哥要的：三个点歌插件（QQ 点歌、AstrBot 点歌、Coopanion 世界扩展）都要有
 * 和 DSH「点歌设置」一样的设置界面。这里把 Coopanion 这个插件自己的点歌设置画成同一套观感
 * （深蓝渐变 + 圆角卡片 + 提示条）。字段是 Coopanion 扩展实际有的两项：
 *   - 小满的歌软件地址（worlds.xiaoman-sing.serverUrl）
 *   - 学一首最多等多久（worlds.xiaoman-sing.maxWaitMinutes）
 * 读走 ctx.invoke('load')（服务端 world.ts 的 webUi.invoke 返回当前生效值），
 * 写走 ctx.setConfig（Coopanion 框架的配置面，写 config.json 并热更新）。
 *
 * 这个文件由 esbuild 打成单文件 ESM（dist/webui.js），default export { panels: { settings: { mount(ctx) } } }；
 * 样式在 src/webui-client.css → dist/webui.css（package.json 的 cortico.webUiStyle）。
 */
interface PanelContextLike {
  root: HTMLElement;
  signal: AbortSignal;
  language?: string;
  invoke<T = unknown>(method: string, args?: unknown[]): Promise<T>;
  setConfig(groupId: string, values: Record<string, string | number | boolean | null>): Promise<string>;
}
interface Disposable { dispose(): void }
interface PanelLike { mount(ctx: PanelContextLike): void | Disposable; }

const GROUP = 'world:xiaoman-sing';
const KEY_URL = 'worlds.xiaoman-sing.serverUrl';
const KEY_WAIT = 'worlds.xiaoman-sing.maxWaitMinutes';
const KEY_DIRS = 'worlds.xiaoman-sing.localDirs';
const DEFAULT_URL = 'http://127.0.0.1:17890';
const DEFAULT_WAIT = 15;

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  if (cls) el.className = cls;
  if (text !== undefined) el.textContent = text;
  return el;
}

const settingsPanel: PanelLike = {
  mount(ctx: PanelContextLike) {
    const panel = h('div', 'xm-ord-panel');

    const head = h('div', 'xm-ord-head');
    head.append(h('div', 'xm-ord-title', '点歌设置'), h('div', 'xm-ord-sub', '谁能在哪儿点歌，就在这里改'));

    // 1) 软件地址
    const c1 = h('div', 'xm-ord-card');
    c1.append(
      h('h3', undefined, '小满的歌软件地址'),
      h('p', 'xm-ord-hint', '小满的歌软件开在哪。默认 http://127.0.0.1:17890（软件打开就是这个）。'),
    );
    const row1 = h('div', 'xm-ord-row');
    const inpUrl = h('input', 'xm-ord-input');
    inpUrl.type = 'text';
    inpUrl.placeholder = DEFAULT_URL;
    inpUrl.spellcheck = false;
    inpUrl.autocomplete = 'off';
    inpUrl.setAttribute('aria-label', '小满的歌软件地址');
    row1.append(inpUrl);
    c1.append(row1);

    // 2) 最长等待
    const c2 = h('div', 'xm-ord-card');
    c2.append(
      h('h3', undefined, '学一首最多等多久'),
      h('p', 'xm-ord-hint', '一首歌要学几分钟。超过这么多分钟还没好，就先回一句「还在学」，过一会儿再看。'),
    );
    const row2 = h('div', 'xm-ord-row');
    const inpWait = h('input', 'xm-ord-input');
    inpWait.type = 'number';
    inpWait.min = '1';
    inpWait.max = '60';
    inpWait.step = '1';
    inpWait.placeholder = String(DEFAULT_WAIT);
    inpWait.setAttribute('aria-label', '学一首最多等多少分钟');
    row2.append(inpWait, h('span', 'xm-ord-unit', '分钟'));
    c2.append(row2);

    // 2.5) 本地无损曲库目录（可选；2026-12-28 加）——只读 Coopanion 自己的配置，不读别的插件
    const cDirs = h('div', 'xm-ord-card');
    cDirs.append(
      h('h3', undefined, '本地无损曲库目录（可选）'),
      h('p', 'xm-ord-hint', '你有本地无损歌库（flac/wav/mp3）就填这里，点歌时本地有就用本地音源学；留空 = 不找本地库，直接搜 B 站。多个目录用逗号分隔。'),
    );
    const rowD = h('div', 'xm-ord-row');
    const inpDirs = h('input', 'xm-ord-input');
    inpDirs.type = 'text';
    inpDirs.placeholder = '例如 F:/张靓颖, F:/YINYUE';
    inpDirs.spellcheck = false;
    inpDirs.autocomplete = 'off';
    inpDirs.setAttribute('aria-label', '本地无损曲库目录（可选，逗号分隔）');
    rowD.append(inpDirs);
    cDirs.append(rowD);

    // 3) 保存
    const c3 = h('div', 'xm-ord-card');
    const row3 = h('div', 'xm-ord-row');
    const btn = h('button', 'xm-ord-btn', '保存');
    btn.type = 'button';
    const note = h('div', 'xm-ord-note');
    note.setAttribute('role', 'status');
    row3.append(btn, h('span', 'xm-ord-sub', '改完保存，立刻生效。'));
    c3.append(row3, note);

    const warn = h('div', 'xm-ord-warn', '这是 Coopanion 里「小满的歌」这个点歌插件的设置，存在 Coopanion 的配置里（worlds.xiaoman-sing）；QQ 点歌、AstrBot 点歌的设置各自在它们自己的页面里。');

    panel.append(head, c1, c2, cDirs, c3, warn);
    ctx.root.append(panel);

    let saving = false;
    const setNote = (text: string, bad: boolean): void => {
      note.textContent = text;
      note.className = bad ? 'xm-ord-note bad' : 'xm-ord-note';
    };

    const save = async (): Promise<void> => {
      if (saving) return;
      const url = inpUrl.value.trim();
      if (!/^https?:\/\/\S+$/i.test(url)) {
        setNote('软件地址要以 http:// 或 https:// 开头，例如 http://127.0.0.1:17890', true);
        inpUrl.focus();
        return;
      }
      const wait = Number(inpWait.value);
      if (!Number.isFinite(wait) || wait < 1 || wait > 60) {
        setNote('等待时间填 1–60 分钟。', true);
        inpWait.focus();
        return;
      }
      const rounded = Math.round(wait);
      saving = true;
      btn.disabled = true;
      btn.textContent = '保存中…';
      setNote('', false);
      try {
        const dirs = inpDirs.value.trim();
        await ctx.setConfig(GROUP, { [KEY_URL]: url, [KEY_WAIT]: rounded, [KEY_DIRS]: dirs });
        inpUrl.value = url;
        inpWait.value = String(rounded);
        inpDirs.value = dirs;
        setNote('已保存。', false);
      } catch (e) {
        setNote('保存失败：' + (e instanceof Error ? e.message : String(e)), true);
      } finally {
        saving = false;
        btn.disabled = false;
        btn.textContent = '保存';
      }
    };

    btn.addEventListener('click', () => void save(), { signal: ctx.signal });
    inpWait.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.isComposing) void save();
    }, { signal: ctx.signal });
    inpDirs.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.isComposing) void save();
    }, { signal: ctx.signal });

    // 读当前值（软件地址 / 最长等待）；读不到就用默认值
    btn.disabled = true;
    void (async () => {
      try {
        const d = await ctx.invoke<{ serverUrl?: string; maxWaitMinutes?: number; localDirs?: string }>('load');
        inpUrl.value = String(d?.serverUrl || DEFAULT_URL);
        inpWait.value = String(d?.maxWaitMinutes || DEFAULT_WAIT);
        inpDirs.value = String(d?.localDirs || '');
      } catch {
        inpUrl.value = DEFAULT_URL;
        inpWait.value = String(DEFAULT_WAIT);
        inpDirs.value = '';
      } finally {
        btn.disabled = false;
      }
    })();

    return {
      dispose(): void {
        panel.remove();
      },
    };
  },
};

export default { panels: { settings: settingsPanel } };
