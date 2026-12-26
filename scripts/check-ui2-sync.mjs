#!/usr/bin/env node
/**
 * 2026-12-27：ui2 同步检查（入库版）。
 * 两个仓库各放一份逐字节相同的本文件：xiaoman-sing-app/scripts/ 与 dsh-xiaoman-cover/scripts/。
 * 真源（正本）＝ xiaoman-sing-app/web/src/ui2；镜像 ＝ dsh-xiaoman-cover/src/ui2（发布用副本，别手改）。
 *
 * 用法：
 *   node scripts/check-ui2-sync.mjs           # 只检查；有差异/缺文件退出 1
 *   node scripts/check-ui2-sync.mjs --fix     # 以 app 为源：归一化成 LF 并同步到 plugin（清掉 plugin 多余文件）
 * 定位：从脚本所在仓库出发，找并排的另一个仓库（repos/xiaoman-sing-app 与 repos/dsh-xiaoman-cover）。
 *       找不到时可用 --app <仓库根> / --plugin <仓库根>，或环境变量 XIAOMAN_APP_REPO / XIAOMAN_PLUGIN_REPO。
 */
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, unlinkSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const FIX = args.includes('--fix');
const argVal = (k) => { const i = args.indexOf(k); return i >= 0 ? args[i + 1] : null; };

function findRepos() {
  let d = HERE;
  for (let i = 0; i < 8; i++) {
    if (existsSync(join(d, 'web', 'src', 'ui2')) && existsSync(join(d, 'rust-shell'))) {
      return { appRepo: d, pluginRepo: join(dirname(d), 'dsh-xiaoman-cover') };
    }
    if (existsSync(join(d, 'src', 'ui2')) && existsSync(join(d, 'build.mjs'))) {
      return { pluginRepo: d, appRepo: join(dirname(d), 'xiaoman-sing-app') };
    }
    d = dirname(d);
  }
  return null;
}
const found = findRepos() || {};
const appRepo = resolve(argVal('--app') || process.env.XIAOMAN_APP_REPO || found.appRepo || '');
const pluginRepo = resolve(argVal('--plugin') || process.env.XIAOMAN_PLUGIN_REPO || found.pluginRepo || '');
const APP = join(appRepo, 'web', 'src', 'ui2');
const PLUGIN = join(pluginRepo, 'src', 'ui2');
if (!appRepo || !existsSync(APP)) {
  console.error('找不到 app 的 ui2 目录（' + APP + '）。请把 xiaoman-sing-app 与 dsh-xiaoman-cover 并排放在同一目录，或用 --app 指定 xiaoman-sing-app 仓库根。');
  process.exit(2);
}

function walk(dir) {
  const out = new Map();
  if (!existsSync(dir)) return out;
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    const st = statSync(p);
    if (st.isDirectory()) {
      for (const [rel, full] of walk(p)) out.set(name + '/' + rel, full);
    } else if (st.isFile()) out.set(name, p);
  }
  return out;
}
const lf = (buf) => buf.toString('utf8').replace(/\r\n/g, '\n');

const a = walk(APP);
const b = walk(PLUGIN);
const all = [...new Set([...a.keys(), ...b.keys()])].sort();
const diffs = [];
let fixed = 0;
for (const rel of all) {
  const ap = a.get(rel);
  const bp = b.get(rel);
  if (!ap || !bp) {
    diffs.push(`${rel}: ${ap ? '只在 app' : '只在 plugin'}`);
    if (FIX && ap) {
      const dst = join(PLUGIN, rel);
      mkdirSync(dirname(dst), { recursive: true });
      const text = lf(readFileSync(ap));
      writeFileSync(dst, text, 'utf8');
      fixed++;
    } else if (FIX && bp) {
      unlinkSync(bp);
      fixed++;
    }
    continue;
  }
  const ab = readFileSync(ap);
  const bb = readFileSync(bp);
  if (ab.equals(bb)) continue;
  const sameText = lf(ab) === lf(bb);
  diffs.push(`${rel}: ${sameText ? '仅行尾/编码差异' : '内容不同'}`);
  if (FIX) {
    const text = lf(ab);
    writeFileSync(ap, text, 'utf8');
    writeFileSync(bp, text, 'utf8');
    fixed++;
  }
}
if (!diffs.length) {
  console.log(`ui2 copies in sync (${a.size} files, LF)`);
  process.exit(0);
}
if (FIX) {
  console.log(`ui2 copies synced from app -> plugin (${fixed} file(s) updated)`);
  process.exit(0);
}
console.error(`ui2 copies differ (${diffs.length}):`);
for (const d of diffs) console.error('  - ' + d);
console.error('真源：xiaoman-sing-app/web/src/ui2。改完跑 node scripts/check-ui2-sync.mjs --fix（在任意一个仓库根）把改动同步到 dsh-xiaoman-cover/src/ui2。');
process.exit(1);
