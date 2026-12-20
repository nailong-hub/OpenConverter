'use strict';

const { test } = require('node:test');
const assert = require('node:assert');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const updater = require('../src/main/ytdlp-updater');

test('ytdlp-updater: asset naming, version compare, and SHA2-256SUMS parsing', () => {
  assert.strictEqual(updater.assetNameFor('win32', 'x64'), 'yt-dlp.exe');
  assert.strictEqual(updater.assetNameFor('linux', 'x64'), 'yt-dlp_linux');
  assert.strictEqual(updater.assetNameFor('linux', 'arm64'), 'yt-dlp_linux_aarch64');
  assert.strictEqual(updater.assetNameFor('darwin', 'arm64'), 'yt-dlp_macos');

  assert.strictEqual(updater.compareVersions('2026.12.12', '2026.11.01') > 0, true);
  assert.strictEqual(updater.compareVersions('2026.12.12', '2026.12.12'), 0);
  assert.strictEqual(updater.compareVersions('2026.10.01', '2026.12.12') < 0, true);

  const hash = 'a'.repeat(64);
  const sums = `${hash}  yt-dlp.exe\n${'b'.repeat(64)} *yt-dlp_linux\n`;
  assert.strictEqual(updater.parseSha256Sums(sums, 'yt-dlp.exe'), hash);
  assert.strictEqual(updater.parseSha256Sums(sums, 'yt-dlp_linux'), 'b'.repeat(64));
  assert.strictEqual(updater.parseSha256Sums(sums, 'yt-dlp_macos'), null);
});

test('ytdlp-updater: verifies SHA-256 on install and rejects mismatches', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-ytdlp-'));
  try {
    const payload = Buffer.from('fake-ytdlp-binary-v2026.12.12');
    const validSha = crypto.createHash('sha256').update(payload).digest('hex');
    const release = {
      tag_name: '2026.12.12',
      assets: [
        { name: 'yt-dlp.exe', browser_download_url: 'https://example.test/yt-dlp.exe', size: payload.length },
        { name: 'SHA2-256SUMS', browser_download_url: 'https://example.test/SHA2-256SUMS', size: 100 },
      ],
    };

    const info = await updater.checkUpdate({
      platform: 'win32',
      arch: 'x64',
      currentVersion: '2026.10.01',
      fetchImpl: async () => ({ ok: true, json: async () => release }),
    });
    assert.strictEqual(info.hasUpdate, true);
    assert.strictEqual(info.latest, '2026.12.12');

    // Happy path
    const installed = await updater.downloadAndInstall(dir, {
      platform: 'win32',
      releaseInfo: info,
      fetchImpl: async (url) => {
        if (url.endsWith('SHA2-256SUMS')) return { ok: true, text: async () => `${validSha}  yt-dlp.exe\n` };
        return { ok: true, arrayBuffer: async () => payload };
      },
    });
    assert.strictEqual(installed.version, '2026.12.12');
    assert.strictEqual(installed.sha256, validSha);
    assert.ok(fs.readFileSync(installed.path).equals(payload));

    // SHA-256 mismatch leaves no .part temp file
    const badDir = path.join(dir, 'bad');
    await assert.rejects(
      updater.downloadAndInstall(badDir, {
        platform: 'win32',
        releaseInfo: info,
        fetchImpl: async (url) => {
          if (url.endsWith('SHA2-256SUMS')) return { ok: true, text: async () => `${'0'.repeat(64)}  yt-dlp.exe\n` };
          return { ok: true, arrayBuffer: async () => payload };
        },
      }),
      /SHA-256 校验失败/,
    );
    assert.ok(!fs.existsSync(path.join(badDir, 'yt-dlp.exe')));
    assert.ok(!fs.existsSync(path.join(badDir, 'yt-dlp.exe.part')));

    // Network error reports Chinese guidance
    await assert.rejects(
      updater.checkUpdate({
        currentVersion: null,
        fetchImpl: async () => { throw new Error('ECONNREFUSED'); },
      }),
      /网络失败：无法连接 GitHub/,
    );
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
