'use strict';

/**
 * yt-dlp sidecar updater (version check + SHA-256 verified download).
 *
 * Uses GitHub's official latest release API and SHA2-256SUMS manifest verified
 * live on 2026-12-20 (`yt-dlp/yt-dlp` release `2026.12.12`). Refuses to swap
 * the binary unless the computed SHA-256 matches the published checksum.
 */

const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const { spawn } = require('node:child_process');

const LATEST_API = 'https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest';
const HEADERS = { 'User-Agent': 'OpenConverter', Accept: 'application/vnd.github+json' };

function assetNameFor(platform = process.platform, arch = process.arch) {
  if (platform === 'win32') return 'yt-dlp.exe';
  if (platform === 'linux') return arch === 'arm64' ? 'yt-dlp_linux_aarch64' : 'yt-dlp_linux';
  if (platform === 'darwin') return 'yt-dlp_macos';
  return 'yt-dlp';
}

function parseSha256Sums(text, targetAsset) {
  const lines = String(text || '').split(/\r?\n/);
  for (const line of lines) {
    const m = /^([a-fA-F0-9]{64})\s+\*?(.+)$/.exec(line.trim());
    if (m && m[2].trim() === targetAsset) {
      return m[1].toLowerCase();
    }
  }
  return null;
}

function compareVersions(a, b) {
  const pa = String(a || '').split('.').map((n) => parseInt(n, 10) || 0);
  const pb = String(b || '').split('.').map((n) => parseInt(n, 10) || 0);
  const len = Math.max(pa.length, pb.length);
  for (let i = 0; i < len; i++) {
    const d = (pa[i] || 0) - (pb[i] || 0);
    if (d !== 0) return d;
  }
  return 0;
}

function getCurrentVersion(binPath = 'yt-dlp', spawnImpl = spawn) {
  return new Promise((resolve) => {
    let out = '';
    let proc;
    try {
      proc = spawnImpl(binPath || 'yt-dlp', ['--version'], { windowsHide: true });
    } catch {
      resolve(null);
      return;
    }
    proc.stdout.on('data', (c) => { out += c.toString(); });
    proc.on('error', () => resolve(null));
    proc.on('close', (code) => resolve(code === 0 && out.trim() ? out.trim() : null));
  });
}

async function checkUpdate(opts = {}) {
  const fetchImpl = opts.fetchImpl || fetch;
  const platform = opts.platform || process.platform;
  const arch = opts.arch || process.arch;
  const current = opts.currentVersion !== undefined
    ? opts.currentVersion
    : await getCurrentVersion(opts.ytdlpPath || 'yt-dlp', opts.spawnImpl);

  let res;
  try {
    res = await fetchImpl(LATEST_API, { headers: HEADERS, signal: opts.signal });
  } catch (err) {
    throw new Error(`网络失败：无法连接 GitHub 检查 yt-dlp 更新（${err.message}）。可手动前往 https://github.com/yt-dlp/yt-dlp/releases 下载`);
  }
  if (!res.ok) {
    throw new Error(`检查 yt-dlp 更新失败（HTTP ${res.status}）。可稍后重试或手动下载`);
  }
  const release = await res.json();
  const latest = String(release?.tag_name || '').trim();
  const assetName = assetNameFor(platform, arch);
  const asset = (release?.assets || []).find((a) => a.name === assetName);
  const checksumAsset = (release?.assets || []).find((a) => a.name === 'SHA2-256SUMS');
  if (!latest || !asset?.browser_download_url || !checksumAsset?.browser_download_url) {
    throw new Error(`未在 yt-dlp 最新版本（${latest || '未知'}）中找到适配 ${platform}/${arch} 的安装包或校验文件`);
  }
  return {
    current,
    latest,
    hasUpdate: !current || compareVersions(latest, current) > 0,
    assetName,
    downloadUrl: asset.browser_download_url,
    checksumUrl: checksumAsset.browser_download_url,
    size: asset.size || 0,
  };
}

async function downloadAndInstall(targetDir, opts = {}) {
  const fetchImpl = opts.fetchImpl || fetch;
  const platform = opts.platform || process.platform;
  const info = opts.releaseInfo || await checkUpdate(opts);

  // 1. Fetch official SHA2-256SUMS
  const sumRes = await fetchImpl(info.checksumUrl, { headers: HEADERS, signal: opts.signal });
  if (!sumRes.ok) {
    throw new Error(`下载 yt-dlp 校验清单失败（HTTP ${sumRes.status}），已取消更新`);
  }
  const expectedSha = parseSha256Sums(await sumRes.text(), info.assetName);
  if (!expectedSha) {
    throw new Error(`校验清单中缺少 ${info.assetName} 的 SHA-256，已取消更新`);
  }

  // 2. Download binary
  const binRes = await fetchImpl(info.downloadUrl, { headers: HEADERS, signal: opts.signal });
  if (!binRes.ok) {
    throw new Error(`下载 yt-dlp 失败（HTTP ${binRes.status}）。可手动前往 GitHub Releases 下载并填入设置路径`);
  }
  const buf = Buffer.from(await binRes.arrayBuffer());
  const actualSha = crypto.createHash('sha256').update(buf).digest('hex');
  if (actualSha !== expectedSha) {
    throw new Error(`yt-dlp SHA-256 校验失败（预期 ${expectedSha.slice(0, 12)}…，实际 ${actualSha.slice(0, 12)}…），已拒绝替换`);
  }

  // 3. Atomic replace
  fs.mkdirSync(targetDir, { recursive: true });
  const finalPath = path.join(targetDir, info.assetName);
  const tmpPath = `${finalPath}.part`;
  try {
    fs.writeFileSync(tmpPath, buf);
    if (platform !== 'win32') fs.chmodSync(tmpPath, 0o755);
    fs.renameSync(tmpPath, finalPath);
  } catch (err) {
    try { fs.unlinkSync(tmpPath); } catch {}
    throw new Error(`写入 yt-dlp 组件失败：${err.message}`);
  }
  return { path: finalPath, version: info.latest, sha256: actualSha };
}

module.exports = {
  LATEST_API,
  assetNameFor,
  parseSha256Sums,
  compareVersions,
  getCurrentVersion,
  checkUpdate,
  downloadAndInstall,
};
