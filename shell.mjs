/**
 * 小满的歌 · 独立壳（Node）
 *
 * 把 dsh-xiaoman-cover 插件原样跑起来，不依赖 DSH：它只用 4 个宿主能力
 * （effect / get / provide / connection.fetch.register），这里补上，其余代码一行不改。
 * 界面用插件自带的 ui2（已构建成静态页），调同一套 /api/dsh-xiaoman-cover/*。
 *
 * 用法：
 *   node shell.mjs                 # 端口 17890，数据目录 <软件目录>/data
 *   XIAOMAN_HOME=... node shell.mjs
 *   PLUGIN_LIB=<path>/lib/index.js node shell.mjs
 */
import { createServer } from 'node:http';
import { createReadStream, existsSync, readFileSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize, resolve } from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { homedir } from 'node:os';
import { execSync } from 'node:child_process';

const HERE = fileURLToPath(new URL('.', import.meta.url));
function pickHome() {
  if (process.env.XIAOMAN_HOME) return resolve(process.env.XIAOMAN_HOME);
  try {
    const f = join(HERE, 'home.txt');
    if (existsSync(f)) {
      const p = readFileSync(f, 'utf8').trim();
      if (p) return resolve(p);
    }
  } catch { /* 没有 home.txt */ }
  // 自动发现：先装过 DSH 插件版的人，数据在 ~/.dsh/dsh-xiaoman-cover，直接复用（免重下约 11.4GB）
  try {
    const osHome = process.env.USERPROFILE || process.env.HOME || homedir();
    if (osHome) {
      const dshHome = join(osHome, '.dsh');
      if (existsSync(join(dshHome, 'dsh-xiaoman-cover'))) return dshHome;
    }
  } catch { /* 探测失败就用自己 data */ }
  return join(HERE, 'data');
}
const HOME = pickHome();
const PORT = Number(process.env.XIAOMAN_SING_PORT || 17890);
const WINDOW_PROFILE = join(HERE, 'window-profile');
const UI_DIR = resolve(process.env.XIAOMAN_UI_DIR || join(HERE, 'ui'));
const NO_WINDOW = process.argv.includes('--no-window');
const PLUGIN_LIB = resolve(
  process.env.PLUGIN_LIB
    || (existsSync(join(HERE, 'plugin', 'lib', 'index.js')) ? join(HERE, 'plugin', 'lib', 'index.js') : 'F:/Xiaoman/tools/dsh-sing-xiaoman/lib/index.js'),
);

// 插件的数据目录是 <DSH_HOME>/dsh-xiaoman-cover
process.env.DSH_HOME = HOME;

// ---------- 宿主能力 ----------
const routes = [];
const connection = {
  fetch: {
    register(route) {
      routes.push(route);
      return () => {
        const i = routes.indexOf(route);
        if (i >= 0) routes.splice(i, 1);
      };
    },
  },
  // 本机独立运行：没有 Host/Origin 围栏，直接放行
  admit: () => ({ rejection: undefined }),
};
const disposers = [];
const ctx = {
  get: (name) => (name === 'connection' ? connection : undefined),
  effect(fn) {
    let off = () => {};
    try {
      off = fn() || (() => {});
    } catch (e) {
      console.error('[shell] effect 失败：', e);
    }
    disposers.push(off);
    return off;
  },
  provide() {},
  connection,
};

const mod = await import(new URL('file://' + PLUGIN_LIB.replace(/\\/g, '/')).href);
mod.apply(ctx);
console.log(`[shell] 插件已加载：${mod.name || 'dsh-xiaoman-cover'}，路由 ${routes.length} 条`);

// ---------- HTTP ----------
const MIME = {
  '.html': 'text/html; charset=utf-8', '.js': 'application/javascript', '.css': 'text/css',
  '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp',
  '.svg': 'image/svg+xml', '.json': 'application/json', '.ico': 'image/x-icon',
  '.woff2': 'font/woff2', '.map': 'application/json',
};

async function readBody(req) {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  return chunks.length ? Buffer.concat(chunks) : undefined;
}

/** 学歌进度推送（SSE）：客户端连上就不必轮询，状态一变就推。 */
function serveEvents(req, res) {
  res.writeHead(200, {
    'content-type': 'text/event-stream; charset=utf-8',
    'cache-control': 'no-cache',
    connection: 'keep-alive',
  });
  res.write(': connected\n\n');
  let last = '';
  let closed = false;
  req.on('close', () => { closed = true; });
  const tick = async () => {
    if (closed) return;
    try {
      const jobsRoute = routes.find((r) => r.path === '/api/dsh-xiaoman-cover/jobs');
      if (!jobsRoute) return;
      const response = await jobsRoute.fetch(new Request(`http://127.0.0.1:${PORT}/api/dsh-xiaoman-cover/jobs`));
      const data = await response.json();
      const jobs = data.jobs || [];
      const sig = JSON.stringify(jobs.map((j) => [j.id, j.state, Math.round((j.progress || 0) * 100)]));
      if (sig !== last) {
        last = sig;
        res.write(`data: ${JSON.stringify({ jobs })}\n\n`);
      } else {
        res.write(': ping\n\n');
      }
    } catch (e) { /* 下一轮再试 */ }
  };
  const timer = setInterval(tick, 1500);
  req.on('close', () => clearInterval(timer));
  tick();
}

/** 调插件内部的某条路由（供对外 API 用）。 */
async function pluginCall(path, method = 'GET', body) {
  const route = routes.find((r) => r.path === `/api/dsh-xiaoman-cover/${path}` && (r.methods || []).includes(method));
  if (!route) throw new Error(`插件没有 ${path}`);
  const request = new Request(`http://127.0.0.1:${PORT}/api/dsh-xiaoman-cover/${path}`, {
    method,
    ...(body ? { headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) } : {}),
  });
  const response = await route.fetch(request);
  const data = await response.json().catch(() => ({}));
  return { status: response.status, data };
}

/**
 * 对外 API：给任何机器人/插件用的简单接口（不用懂插件那 48 条内部路由）。
 *   GET  /api/health          服务在不在、学歌环境就绪没、歌库几首
 *   GET  /api/songs           歌库
 *   POST /api/sing {query|file}  点一首（搜歌+学歌一步到位）
 *   GET  /api/job/<id>        学习进度
 *   GET  /api/file/<id>       成品 mp3
 *   GET  /api/events          SSE：学歌状态变化主动推送
 */
async function handleApi(req, res, path) {
  const send = (status, obj) => {
    res.writeHead(status, { 'content-type': 'application/json; charset=utf-8' });
    res.end(JSON.stringify(obj));
  };
  try {
    if (path === '/api/health') {
      const st = await pluginCall('studio');
      const lb = await pluginCall('library').catch(() => ({ data: { songs: [] } }));
      return send(200, {
        ok: true, service: 'xiaoman-sing', ready: !!st.data.ready,
        needs: st.data.needs || [], songs: (lb.data.songs || []).length,
      });
    }
    if (path === '/api/songs') {
      const lb = await pluginCall('library');
      return send(200, { ok: true, songs: lb.data.songs || [] });
    }
    if (path === '/api/sing' && req.method === 'POST') {
      const raw = await readBody(req);
      const input = JSON.parse(raw ? raw.toString('utf8') : '{}');
      const q = String(input.query || '').trim();
      const file = String(input.file || '').trim();
      if (!q && !file) return send(400, { ok: false, error: 'query 或 file 要有一个' });
      let bvid = '';
      let page = 1;
      let title = q;
      if (!file) {
        // 先查歌库：已经有了就直接给，不重复去 B 站学
        try {
          const lb = await pluginCall('library');
          const songs = lb.data.songs || [];
          const norm = (v) => String(v || '').replace(/[《》【】\[\]()（）\-_·!！?？,，.。:：'"“”‘’\s]/g, '').toLowerCase();
          const target = norm(q);
          const hit = songs.find((s) => {
            const t = norm(s.title);
            return t && (t.includes(target) || target.includes(t));
          });
          if (hit) {
            return send(200, { ok: true, jobId: `library-${hit.id}`, title: hit.title, state: 'done', file: hit.id, fromLibrary: true });
          }
        } catch (e) { /* 查库失败就照常去学 */ }
        const m = q.match(/BV[0-9A-Za-z]{10}/);
        if (m) {
          bvid = m[0];
        } else {
          // 搜歌：先搜歌名，像歌的把握不够再补搜一次「歌名 原唱」，按「像不像一首歌」打分挑
          const norm = (v) => String(v || '').replace(/[《》【】\[\]()（）\-_·!！?？,，.。:：'"“”‘’\s]/g, '').toLowerCase();
          const escapeRe = (t) => t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
          const scoreHit = (h) => {
            const t = String(h.title || '');
            const d = Number(h.durationSec ?? h.duration ?? 0);
            const book = new RegExp(`《\\s*${escapeRe(q)}`).test(t) ? 3 : 0;
            const lyric = /歌|原唱|无损|完整版|Hi-?Res|MV|伴奏|翻唱|现场|歌词/.test(t) ? 1 : 0;
            const duration = d >= 120 && d <= 420 ? 2 : (d >= 45 && d <= 480 ? 1 : 0);
            return book + lyric + duration;
          };
          const search = async (term) => {
            const sr = await pluginCall('search', 'POST', { q: term });
            return sr.data.hits || [];
          };
          const first = await search(q);
          let best = (first || []).slice().sort((a, b) => scoreHit(b) - scoreHit(a))[0] || null;
          let bestScore = best ? scoreHit(best) : 0;
          if (bestScore < 3) {
            const second = await search(`${q} 原唱`);
            const cand = (second || []).slice().sort((a, b) => scoreHit(b) - scoreHit(a))[0] || null;
            if (cand && scoreHit(cand) > bestScore) { best = cand; bestScore = scoreHit(cand); }
          }
          if (!best) {
            return send(404, { ok: false, error: `没搜到「${q}」` });
          }
          if (bestScore < 2) {
            return send(404, {
              ok: false,
              error: `没搜到像「${q}」这首歌的视频（搜到的是：${(first || []).slice(0, 3).map((h) => h.title).join(' / ')}）。给个 BV 号或说「歌手 歌名」更准。`,
            });
          }
          const hit = best;
          bvid = hit.bvid;
          page = hit.page || 1;
          title = hit.title || q;
        }
      }
      const lr = await pluginCall('learn', 'POST', {
        ...(file ? { file } : { bvid, page }),
        title, artist: String(input.artist || ''), autoplay: false,
      });
      if (!lr.data.ok) return send(lr.status, lr.data);
      const job = lr.data.job || {};
      return send(200, { ok: true, jobId: job.id, title: job.title || title, bvid, state: job.state });
    }
    const m1 = path.match(/^\/api\/job\/([\w.-]+)$/);
    if (m1) {
      const jr = await pluginCall('jobs');
      const job = (jr.data.jobs || []).find((j) => j.id === m1[1]);
      if (!job) return send(404, { ok: false, error: '没这个任务' });
      return send(200, { ok: true, job });
    }
    // 兼容旧写法 /files/<id>.mp3 → 转发到 /api/file/<id>
    const legacy = path.match(/^\/files\/([\w.-]+?)(?:\.mp3)?$/);
    if (legacy) {
      const route = routes.find((r) => r.path === '/api/dsh-xiaoman-cover/audio' && (r.methods || []).includes('GET'));
      if (!route) return send(500, { ok: false, error: '插件没有 audio 路由' });
      const resp = await route.fetch(new Request(`http://127.0.0.1:${PORT}/api/dsh-xiaoman-cover/audio?id=${encodeURIComponent(legacy[1])}`));
      res.writeHead(resp.status, { 'content-type': 'audio/mpeg' });
      const reader = resp.body.getReader();
      while (true) { const { done, value } = await reader.read(); if (done) break; res.write(value); }
      res.end();
      return;
    }
    const m2 = path.match(/^\/api\/file\/([\w.-]+)$/);
    if (m2) {
      const route = routes.find((r) => r.path === '/api/dsh-xiaoman-cover/audio' && (r.methods || []).includes('GET'));
      if (!route) return send(500, { ok: false, error: '插件没有 audio 路由' });
      const resp = await route.fetch(new Request(`http://127.0.0.1:${PORT}/api/dsh-xiaoman-cover/audio?id=${encodeURIComponent(m2[1])}`));
      res.writeHead(resp.status, { 'content-type': 'audio/mpeg' });
      const reader = resp.body.getReader();
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        res.write(value);
      }
      res.end();
      return;
    }
    return send(404, { ok: false, error: 'not found' });
  } catch (e) {
    return send(500, { ok: false, error: String((e && e.message) || e) });
  }
}

const server = createServer(async (req, res) => {
  const url = new URL(req.url, `http://127.0.0.1:${PORT}`);
  const path = url.pathname;

  try {
    if (path === '/api/events') {
      serveEvents(req, res);
      return;
    }
    // 静态界面
    if (path === '/' || path.startsWith('/ui/')) {
      let rel = path === '/' ? 'index.html' : path.slice('/ui/'.length);
      rel = rel.replace(/^\/+/, '');
      if (rel === '' ) rel = 'index.html';
      if (rel.endsWith('/')) rel += 'index.html';
      // 构建产物在 ui/app/ 下；手写页在 ui/ 根
      const candidates = [join(UI_DIR, rel), join(UI_DIR, 'app', rel)];
      const fp = candidates.find((p) => existsSync(p) && !normalize(p).includes('..'));
      if (fp) {
        res.writeHead(200, { 'content-type': MIME[extname(fp).toLowerCase()] || 'application/octet-stream' });
        createReadStream(fp).pipe(res);
        return;
      }
    }

    // 对外 API（任何机器人/插件用的简单接口）
    if ((path.startsWith('/api/') && !path.startsWith('/api/dsh-xiaoman-cover/')) || path.startsWith('/files/')) {
      return await handleApi(req, res, path);
    }

    // 插件路由（精确路径匹配）
    const route = routes.find((r) => r.path === path && (r.methods || []).includes(req.method));
    if (route) {
      const body = req.method === 'GET' || req.method === 'HEAD' ? undefined : await readBody(req);
      const headers = {};
      for (const [k, v] of Object.entries(req.headers)) {
        if (typeof v === 'string') headers[k] = v;
      }
      const request = new Request(`http://127.0.0.1:${PORT}${path}${url.search}`, {
        method: req.method, headers, body, duplex: body ? 'half' : undefined,
      });
      const response = await route.fetch(request);
      const outHeaders = {};
      response.headers.forEach((v, k) => { outHeaders[k] = v; });
      res.writeHead(response.status, outHeaders);
      if (!response.body) return res.end();
      const reader = response.body.getReader();
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        res.write(value);
      }
      res.end();
      return;
    }

    res.writeHead(404, { 'content-type': 'application/json; charset=utf-8' });
    res.end(JSON.stringify({ ok: false, error: 'not found' }));
  } catch (e) {
    console.error('[shell]', req.method, path, e);
    if (!res.headersSent) {
      res.writeHead(500, { 'content-type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ ok: false, error: String((e && e.message) || e) }));
    } else {
      res.end();
    }
  }
});

function findBrowser() {
  if (process.platform !== 'win32') {
    // Linux：优先 Chrome/Chromium/Edge（--app 无地址栏窗口）
    const cands = [
      '/usr/bin/google-chrome', '/usr/bin/google-chrome-stable', '/usr/bin/chromium',
      '/usr/bin/chromium-browser', '/snap/bin/chromium', '/usr/bin/microsoft-edge',
      '/usr/bin/microsoft-edge-stable', '/opt/google/chrome/chrome',
    ];
    const found = cands.find((p) => existsSync(p));
    if (found) return found;
    try {
      const out = execSync('command -v google-chrome || command -v google-chrome-stable || command -v chromium || command -v chromium-browser || command -v microsoft-edge', { timeout: 3000 }).toString().trim();
      return out ? out.split('\n')[0] : null;
    } catch { return null; }
  }
  const cands = [
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
    join(process.env.LOCALAPPDATA || '', 'Microsoft/Edge/Application/msedge.exe'),
  ];
  return cands.find((p) => p && existsSync(p)) || null;
}

function appWindowExists() {
  if (process.platform !== 'win32') {
    try {
      const out = execSync('pgrep -f "window-profile"', { timeout: 3000 }).toString();
      return out.trim().length > 0;
    } catch { return false; }
  }
  try {
    const out = execSync(
      `powershell -NoProfile -Command "Get-CimInstance Win32_Process | Where-Object {$_.Name -eq 'msedge.exe'} | Select-Object -ExpandProperty CommandLine"`,
      { windowsHide: true, timeout: 6000 },
    ).toString();
    return out.includes('window-profile');
  } catch { return false; }
}

function openWindow() {
  const url = `http://127.0.0.1:${PORT}/ui/app/`;
  try {
    if (process.platform === 'linux') {
      const b = findBrowser();
      if (b) {
        spawn(b, [`--app=${url}`, '--window-size=1120,780',
          `--user-data-dir=${WINDOW_PROFILE}`, '--disable-extensions',
          '--disable-component-extensions-with-background-pages'],
        { detached: true, stdio: 'ignore' }).unref();
      } else {
        spawn('xdg-open', [url], { detached: true, stdio: 'ignore' }).unref();
      }
      return;
    }
    // 优先原生窗口（C# + WebView2，没有浏览器菜单）
    const native = join(HERE, 'xiaoman-sing.exe');
    if (process.platform === 'win32' && existsSync(native)) {
      spawn(native, [url], { detached: true, stdio: 'ignore' }).unref();
      return;
    }
    const edge = findBrowser();
    if (edge) {
      spawn(edge, [`--app=${url}`, '--window-size=1120,780',
        `--user-data-dir=${WINDOW_PROFILE}`, '--disable-extensions', '--disable-component-extensions-with-background-pages'],
      { detached: true, stdio: 'ignore' }).unref();
    } else if (process.platform === 'win32') {
      spawn('cmd', ['/c', 'start', '', url], { detached: true, stdio: 'ignore' }).unref();
    }
  } catch (e) {
    console.error('[shell] 开窗口失败：', e);
  }
}

server.on('error', (e) => {
  if (e.code === 'EADDRINUSE') {
    // 已经有一份在跑：窗口开着就退出（单实例），窗口关了才补开
    if (NO_WINDOW) { console.log(`[shell] ${PORT} 已占用，退出`); process.exit(0); }
    if (appWindowExists()) {
      console.log(`[shell] ${PORT} 已占用且窗口已开，退出`);
      process.exit(0);
    }
    console.log(`[shell] ${PORT} 已被占用，补开窗口`);
    setTimeout(openWindow, 300);
  } else {
    console.error('[shell] 监听失败：', e);
  }
});

function startTray() {
  const exe = join(HERE, 'tray.exe');
  if (!existsSync(exe)) return;
  try {
    spawn(exe, [], { detached: true, stdio: 'ignore', windowsHide: true }).unref();
  } catch (e) { console.error('[shell] 托盘启动失败：', e); }
}

// 诊断：记录本次启动的 HOME 与相关环境（排查自动发现失效）
try {
  const { writeFileSync } = await import('node:fs');
  writeFileSync(join(HERE, 'home.log'), JSON.stringify({
    HOME,
    USERPROFILE: process.env.USERPROFILE,
    HOME_env: process.env.HOME,
    homedir: homedir(),
    argv: process.argv,
    cwd: process.cwd(),
  }, null, 2));
} catch (e) {}

server.listen(PORT, '127.0.0.1', () => {
  console.log(`[shell] 小满的歌 on http://127.0.0.1:${PORT}  data=${HOME}`);
  if (!NO_WINDOW) setTimeout(openWindow, 300);
  if (!NO_WINDOW) setTimeout(startTray, 800);
});
