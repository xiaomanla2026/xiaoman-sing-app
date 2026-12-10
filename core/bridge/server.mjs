import { createServer, request as httpRequest } from 'node:http';
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import { randomBytes } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const BASE_PORT = Number(process.env.PORT || 9881);
let PORT = BASE_PORT;
const HOME = path.dirname(fileURLToPath(import.meta.url));
const WORK = path.join(HOME, 'work');
const LOG = path.join(HOME, 'svc-bridge.log');
const ENGINE_LOG = path.join(HOME, 'engine.log');

// 2026-11-30 换模型：DDSP-SVC 6.3（原来是 Diffusion-SVC 1 Stable 的 model_10000）
// 2026-12-06：引擎目录优先用插件传进来的（干净安装在自己的数据目录里），没有才回退到开发机上的固定路径
const DSVC_HOME = process.env.DSVC_HOME || 'F:/AI-Song/SVC Fusion/project';
const DSVC_PY = process.env.DSVC_PY || path.join(DSVC_HOME, '.conda/python.exe');
const DSVC_SERVER = process.env.DSVC_SERVER || path.join(DSVC_HOME, 'ddsp63_server.py');
const ENGINE = 'http://127.0.0.1:6844';
/** 闲置多久就把引擎停掉（释放显存）。 */
const IDLE_MS = Number(process.env.SVC_IDLE_MS || 10 * 60 * 1000);   // 空闲这么久就把引擎退掉、把显存还回去（下次换声再花十几秒加载）
/** 引擎首次加载模型的等待上限。 */
const LOAD_WAIT_MS = Number(process.env.SVC_LOAD_WAIT_MS || 240000);

mkdirSync(WORK, { recursive: true });

/** 调用凭据：桥只接受带这个头的请求（/health 除外）。首次启动会生成并写进 <HOME>/token。 */
function loadToken() {
  if (process.env.SVC_BRIDGE_TOKEN) return process.env.SVC_BRIDGE_TOKEN;
  const f = path.join(HOME, 'token');
  try { const t = readFileSync(f, 'utf8').trim(); if (t) return t; } catch {}
  const t = randomBytes(24).toString('hex');
  try { writeFileSync(f, t, { mode: 0o600 }); } catch {}
  return t;
}
const AUTH_TOKEN = loadToken();
/** 可以在哪些目录里换模型（只认 .pt/.pth，且必须在这几个根目录下）。 */
const CKPT_ROOTS = [process.env.SVC_CKPT_ROOT, path.join(DSVC_HOME, 'exp')].filter(Boolean).map((r) => path.resolve(r));
function ckptAllowed(p) {
  if (!/\.(pt|pth)$/i.test(p)) return false;
  const abs = path.resolve(p);
  return CKPT_ROOTS.some((r) => abs === r || abs.startsWith(r + path.sep));
}

function log(...args) {
  const line = new Date().toISOString() + ' ' + args.map(String).join(' ');
  appendFileSync(LOG, line + '\n');
  console.log(line);
}

/** 串行队列：引擎一次只吃一句。 */
let chain = Promise.resolve();
function enqueue(fn) {
  busy += 1;
  const next = chain.then(fn, fn).finally(() => { busy -= 1; });
  chain = next.then(() => undefined, () => undefined);
  return next;
}

let engine = null;
let enginePid = 0;
let engineReady = false;
/** 换声模型：插件 POST /reload 时填进来，下次起引擎用它（桥进程重启后要再送一次） */
let ckptOverride = '';
let warming = null;
let lastUsed = 0;
/** 排队中/进行中的换声数：有活的时候不能按“闲置”停引擎 */
let busy = 0;
let lastError = null;

async function probe() {
  try {
    const r = await fetch(ENGINE + '/health', { signal: AbortSignal.timeout(1500) });
    return r.ok;
  } catch {
    return false;
  }
}

async function pidOf() {
  try {
    const r = await fetch(ENGINE + '/health', { signal: AbortSignal.timeout(1500) });
    const j = await r.json();
    return Number(j.pid || 0);
  } catch { return 0; }
}

/** 停引擎：自己起的杀子进程；已经在外面跑的（复用的）叫它 /shutdown 自己退。两种下次换声都会自动重起 */
async function stopEngine(why) {
  log(why + '，stopping engine' + (enginePid ? ' pid=' + enginePid : ''));
  if (engine) {
    try { engine.kill(); } catch { /* 已经没了 */ }
  } else if (enginePid) {
    try { await fetch(ENGINE + '/shutdown', { method: 'POST', signal: AbortSignal.timeout(3000) }); } catch { /* 引擎已经不在 */ }
  }
  engine = null;
  enginePid = 0;
  engineReady = false;
  lastUsed = 0;
}

async function startEngine() {
  if (await probe()) {
    engineReady = true;
    enginePid = await pidOf();
    log('engine already listening, reuse' + (enginePid ? ' pid=' + enginePid : ''));
    return;
  }
  log('engine starting (loading model)');
  engine = spawn(DSVC_PY, ['-u', DSVC_SERVER], {
    cwd: DSVC_HOME,
    env: { ...process.env, ...(ckptOverride ? { DSVC_CKPT: ckptOverride } : {}), MIOPEN_FIND_MODE: 'FAST', MIOPEN_DEBUG_DISABLE_FIND_DB: '1' },
    windowsHide: true,
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  enginePid = engine.pid || 0;
  engine.stdout.on('data', (d) => appendFileSync(ENGINE_LOG, d.toString()));
  engine.stderr.on('data', (d) => appendFileSync(ENGINE_LOG, d.toString()));
  engine.on('exit', (c) => {
    log('engine exit code=' + c);
    engine = null;
    enginePid = 0;
    engineReady = false;
  });
  const t0 = Date.now();
  while (Date.now() - t0 < LOAD_WAIT_MS) {
    await new Promise((r) => setTimeout(r, 1000));
    if (await probe()) {
      engineReady = true;
      log('engine ready in ' + (Date.now() - t0) + 'ms');
      return;
    }
    if (!engine) throw new Error('engine died during load, see engine.log');
  }
  throw new Error('engine load timeout');
}

function ensureEngine() {
  if (engineReady) return Promise.resolve();
  if (!warming) warming = startEngine().finally(() => { warming = null; });
  return warming;
}


/** 直接走 node:http 调引擎：Node 的 fetch(undici) 有 300 秒响应头超时，整首长歌会在这里被掐断（实测 5 分 18 秒必断）。
 *  这里自己控制 socket 超时，默认 15 分钟，够 4 分钟歌 50 步推理。 */
function enginePost(fields, fileField, filename, payload, timeoutMs = 900000) {
  const boundary = '----svcbridge' + randomBytes(8).toString('hex');
  const parts = [];
  for (const [k, v] of Object.entries(fields)) {
    parts.push(Buffer.from('--' + boundary + '\r\nContent-Disposition: form-data; name="' + k + '"\r\n\r\n' + v + '\r\n'));
  }
  parts.push(Buffer.from('--' + boundary + '\r\nContent-Disposition: form-data; name="' + fileField + '"; filename="' + filename + '"\r\nContent-Type: audio/wav\r\n\r\n'));
  parts.push(payload);
  parts.push(Buffer.from('\r\n--' + boundary + '--\r\n'));
  const body = Buffer.concat(parts);
  const u = new URL('/voiceChangeModel', ENGINE);
  return new Promise((resolve, reject) => {
    const req = httpRequest({
      hostname: u.hostname, port: u.port, path: u.pathname, method: 'POST',
      headers: { 'content-type': 'multipart/form-data; boundary=' + boundary, 'content-length': body.length },
    }, (res) => {
      const bufs = [];
      res.on('data', (c) => bufs.push(c));
      res.on('end', () => {
        const out = Buffer.concat(bufs);
        if (res.statusCode !== 200) reject(new Error('engine ' + res.statusCode + ' ' + out.toString('utf8').slice(0, 300)));
        else resolve(out);
      });
    });
    req.setTimeout(timeoutMs, () => req.destroy(new Error('engine timeout ' + timeoutMs + 'ms')));
    req.on('error', reject);
    req.end(body);
  });
}

async function convert(buf, key, f0, step = 0) {
  await ensureEngine();
  lastUsed = Date.now();
  const fd = new FormData();
  fd.append('sampleRate', '44100');
  if (f0) fd.append('f0', String(f0));
  fd.append('sample_method', 'None');
  fd.append('sample_interval', '10');
  fd.append('skip_steps', '0');
  fd.append('fPitchChange', String(key || 0));
  fd.append('sSpeakId', '0');
  if (step) fd.append('inferStep', String(step));
  fd.append('sample', new Blob([buf], { type: 'audio/wav' }), 'in.wav');
const fields = { sampleRate: '44100', sample_method: 'None', sample_interval: '10', skip_steps: '0', fPitchChange: String(key || 0), sSpeakId: '0' };
  if (f0) fields.f0 = String(f0);
  if (step) fields.inferStep = String(step);
  return enginePost(fields, 'sample', 'in.wav', buf);
}

setInterval(() => {
  // 复用的外部引擎也要算：engine 是 null 但 enginePid 有值，一样退掉，不然它一直占着显存
  if (!engineReady) return;
  // 正在换声时不能停：整首 4 分钟的歌 DDSP-SVC 6.3 要 5 分钟以上，而 lastUsed 只在请求开始那一刻刷新过，
  // 闲置计时会在转换中途把引擎杀掉（引擎没了 → fetch failed → 插件静默降级成原唱）。
  if (busy > 0) { lastUsed = Date.now(); return; }
  // 刚起还没用过：从现在开始算闲置。否则 lastUsed=0 会被算成闲置了一辈子，模型刚加载完就被停掉
  if (!lastUsed) { lastUsed = Date.now(); return; }
  const idle = Date.now() - lastUsed;
  if (idle < IDLE_MS) return;
  void stopEngine('idle ' + Math.round(idle / 1000) + 's');
}, 30000);

function parseMultipart(buf, boundary) {
  const out = [];
  const sep = Buffer.from('--' + boundary);
  let idx = buf.indexOf(sep);
  while (idx !== -1) {
    const next = buf.indexOf(sep, idx + sep.length);
    if (next === -1) break;
    const chunk = buf.subarray(idx + sep.length, next);
    const he = chunk.indexOf('\r\n\r\n');
    if (he > 0) {
      const headers = chunk.subarray(0, he).toString('utf8');
      let data = chunk.subarray(he + 4);
      if (data.subarray(data.length - 2).toString() === '\r\n') data = data.subarray(0, data.length - 2);
      const name = /name="([^"]*)"/.exec(headers);
      out.push({ name: name ? name[1] : '', headers, data });
    }
    idx = next;
  }
  return out;
}

const server = createServer(async (req, res) => {
  const url = (req.url || '/').split('?')[0];
  if (url !== '/health' && String(req.headers['x-svc-token'] || '') !== AUTH_TOKEN) {
    res.writeHead(401, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ error: 'unauthorized' }));
    return;
  }
  const json = (code, obj) => {
    res.writeHead(code, { 'content-type': 'application/json' });
    res.end(JSON.stringify(obj));
  };

  if (req.method === 'GET' && url === '/health') {
    return json(200, {
      ready: true,
      engine: 'ddsp63',
      model: ckptOverride ? ckptOverride.split(/[\\/]/).pop() : '待加载',
      engineWarm: engineReady,
      ckpt: ckptOverride || null,
      home: HOME,
      idleMs: lastUsed ? Date.now() - lastUsed : null,
      pid: enginePid,
      lastError,
    });
  }

  if (req.method === 'GET' && url === '/stop-engine') {
    await stopEngine('stopped by request');
    return json(200, { ok: true });
  }

  // 换一个音色模型：插件把训练出来的 .pt 发过来，这里杀掉旧引擎、用新模型后台预热
  if (req.method === 'POST' && url === '/reload') {
    let raw = '';
    for await (const c of req) raw += c;
    let ckpt = '';
    try { ckpt = String(JSON.parse(raw || '{}').ckpt || '').trim(); } catch { /* 当成空 */ }
    if (!ckpt) return json(400, { error: '缺 ckpt：要一个 .pt 的绝对路径' });
    if (!existsSync(ckpt)) return json(400, { error: '这个路径上没有文件：' + ckpt });
    if (!ckptAllowed(ckpt)) return json(400, { error: 'ckpt 只能是模型目录下的 .pt/.pth：' + CKPT_ROOTS.join(' 或 ') });
    ckptOverride = ckpt;
    if (engine) { try { engine.kill(); } catch {} }
    engine = null;
    engineReady = false;
    // 只换模型、不在这里把引擎拉起来：学歌前插件会先 restSvc（让出显存），
    // 这里再起一个 18GB 的引擎就会和分离/去混响抢显存（实测会把引擎撑死）。
    // 真正的加载推迟到下一次 /convert。
    log('ckpt -> ' + ckpt + '（下次换声时加载）');
    return json(200, { ok: true, ckpt, warm: false });
  }

  if (req.method === 'POST' && url === '/f0') {
    try {
      const chunks = [];
      for await (const c of req) chunks.push(c);
      const buf = Buffer.concat(chunks);
      const bm = /boundary=(.+)$/.exec(String(req.headers['content-type'] || ''));
      if (!bm) return json(400, { error: '不是 multipart 请求' });
      const file = parseMultipart(buf, bm[1].trim()).find((p) => p.name === 'file');
      if (!file || !file.data.length) return json(400, { error: '没收到 file 字段' });
      await ensureEngine();
      const fd = new FormData();
      fd.append('sample', new Blob([file.data], { type: 'audio/wav' }), 'in.wav');
      const r = await fetch(ENGINE + '/f0', { method: 'POST', body: fd, signal: AbortSignal.timeout(180000) });
      if (!r.ok) throw new Error('engine ' + r.status + ' ' + (await r.text()).slice(0, 200));
      const body = await r.text();
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(body);
      log('f0 ok bytes=' + file.data.length);
    } catch (e) {
      lastError = String((e && e.message) || e).slice(0, 300);
      log('f0 fail ' + lastError);
      return json(500, { error: lastError });
    }
    return;
  }

  if (req.method === 'POST' && url === '/convert') {
    const started = Date.now();
    try {
      const chunks = [];
      for await (const c of req) chunks.push(c);
      const buf = Buffer.concat(chunks);
      const ct = String(req.headers['content-type'] || '');
      const bm = /boundary=(.+)$/.exec(ct);
      if (!bm) return json(400, { error: '不是 multipart 请求' });
      const parts = parseMultipart(buf, bm[1].trim());
      const file = parts.find((p) => p.name === 'file');
      if (!file || !file.data.length) return json(400, { error: '没收到 file 字段' });
      const pitch = Number((parts.find((p) => p.name === 'pitch') || {}).data?.toString() || 0) || 0;
      const step = Number((parts.find((p) => p.name === 'inferStep') || {}).data?.toString() || 0) || 0;
      const f0 = (parts.find((p) => p.name === 'f0') || {}).data?.toString() || '';
      log('convert in bytes=' + file.data.length + ' pitch=' + pitch + ' f0=' + (f0 ? f0.length : 0) + ' warm=' + engineReady);
      const audio = await enqueue(() => convert(file.data, pitch, f0, step));
      lastError = null;
      log('convert ok bytes=' + audio.length + ' ms=' + (Date.now() - started));
      res.writeHead(200, { 'content-type': 'audio/wav', 'content-length': audio.length });
      res.end(audio);
    } catch (e) {
      lastError = String((e && e.message) || e).slice(0, 300);
      log('convert fail ' + lastError);
      return json(500, { error: lastError });
    }
    return;
  }

  json(404, { error: 'not found' });
});

// 端口被别的桥占着时自己往后找一个：多开 DSH / 别的插件也起桥，就不会互相顶掉
server.on('error', (e) => {
  if (e && e.code === 'EADDRINUSE' && PORT < BASE_PORT + 20) {
    PORT += 1;
    log('port ' + (PORT - 1) + ' taken, trying ' + PORT);
    setTimeout(() => server.listen(PORT, '127.0.0.1'), 60);
    return;
  }
  log('listen fail ' + String((e && e.message) || e));
  process.exit(1);
});
server.on('listening', () => {
  try {
    mkdirSync(HOME, { recursive: true });
    writeFileSync(path.join(HOME, 'port'), String(PORT), 'utf8');
  } catch {
    /* 写不了 port 文件也不影响本次运行 */
  }
  log('listening on 127.0.0.1:' + PORT);
});
server.listen(PORT, '127.0.0.1');
