/** 2026-12-18 审计 P2-5：自动更新元数据解析与安装包校验（纯函数 + 文件哈希，供 shell.mjs 与测试共用）。 */
import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';

/** normalize a 64-hex SHA-256 string (optional "sha256:" prefix / uppercase / spaces); invalid -> null */
export function normalizeSha256(value) {
  if (typeof value !== 'string') return null;
  const hex = value.trim().replace(/^sha256:/i, '').replace(/\s+/g, '');
  return /^[0-9a-f]{64}$/i.test(hex) ? hex.toLowerCase() : null;
}

/** CHANGELOG[version] can be a legacy string array, or { date, notes, sha256 }. */
export function parseUpdateEntry(changelog, version) {
  const e = changelog && version ? changelog[version] : null;
  if (!e) return { notes: [], sha256: null };
  if (Array.isArray(e)) return { notes: e.map(String), sha256: null };
  if (typeof e === 'object') {
    const notes = Array.isArray(e.notes) ? e.notes.map(String) : [];
    const sha256 = normalizeSha256(e.sha256 ?? e.sha256sum ?? e.hash);
    return { notes, sha256 };
  }
  return { notes: [], sha256: null };
}

/** streaming SHA-256 of an existing file (used for both downloaded .part and cached installers) */
export function sha256File(path) {
  return new Promise((resolve, reject) => {
    const hash = createHash('sha256');
    const stream = createReadStream(path);
    stream.on('data', (chunk) => hash.update(chunk));
    stream.on('error', reject);
    stream.on('end', () => resolve(hash.digest('hex')));
  });
}

/** pure decision: metadata SHA-256 wins; otherwise require a valid Authenticode signature (never install unverified). */
export function judgeInstallerSecurity({ sha256 = null, actualSha256 = null, signatureStatus = null } = {}) {
  const expected = normalizeSha256(sha256);
  if (expected) {
    const actual = normalizeSha256(actualSha256);
    if (!actual) return { ok: false, error: '没有拿到安装包的 SHA-256' };
    if (actual !== expected) return { ok: false, error: `SHA-256 校验失败（期望 ${expected}，实际 ${actual}）` };
    return { ok: true, via: 'sha256', sha256: expected };
  }
  if (String(signatureStatus || '').trim().toLowerCase() === 'valid') return { ok: true, via: 'authenticode', sha256: normalizeSha256(actualSha256) };
  return { ok: false, error: `发布元数据缺少 SHA-256，且安装包没有有效的数字签名（${signatureStatus || '未知'}），为安全不自动安装` };
}
