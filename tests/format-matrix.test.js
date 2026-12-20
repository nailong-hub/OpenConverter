'use strict';

const { test } = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const decoders = require('../src/decoders');
const qmc = require('../src/decoders/qmc');

const ROOT = path.resolve(__dirname, '..');

function collectKotlinExtensions() {
  const dir = path.join(ROOT, 'android/app/src/main/kotlin/com/openconverter/app/decoders');
  const files = [
    path.join(dir, 'NcmDecoder.kt'),
    path.join(dir, 'KwmDecoder.kt'),
    path.join(dir, 'KgmDecoder.kt'),
    path.join(dir, 'QmcDecoder.kt'),
    path.join(dir, 'UcDecoder.kt'),
    path.join(dir, 'kgg/KggV5Decoder.kt'),
  ];
  const exts = new Set();
  for (const file of files) {
    const src = fs.readFileSync(file, 'utf8');
    const blockMatch = /override\s+val\s+supportedExtensions[\s\S]*?setOf\(([\s\S]*?)\)/.exec(src);
    assert.ok(blockMatch, `supportedExtensions not found in ${file}`);
    for (const m of blockMatch[1].matchAll(/"(\.[^"]+)"/g)) {
      exts.add(m[1].toLowerCase());
    }
  }
  return exts;
}

// Documented platform differences (keep empty unless explicitly justified).
const DESKTOP_ONLY_ALLOWED = new Set([]);
const ANDROID_ONLY_ALLOWED = new Set([]);

test('format matrix: EXT_TO_DECODER and EXT_METADATA match 1:1', () => {
  const routed = new Set(decoders.listSupported());
  const meta = new Set(Object.keys(decoders.EXT_METADATA));

  const missingInMeta = [...routed].filter((e) => !meta.has(e));
  const missingInRouter = [...meta].filter((e) => !routed.has(e));

  assert.deepStrictEqual(missingInMeta, [], `routed but missing in EXT_METADATA: ${missingInMeta.join(', ')}`);
  assert.deepStrictEqual(missingInRouter, [], `in EXT_METADATA but missing in EXT_TO_DECODER: ${missingInRouter.join(', ')}`);
});

test('format matrix: listRequiresEkey matches EXT_METADATA keySource=ekey', () => {
  const fromFn = new Set(decoders.listRequiresEkey());
  const fromMeta = new Set(
    Object.entries(decoders.EXT_METADATA)
      .filter(([, m]) => m.requiresKey && m.keySource === 'ekey')
      .map(([ext]) => ext),
  );
  assert.deepStrictEqual([...fromFn].sort(), [...fromMeta].sort());
});

test('format matrix: every qmc.EXT_MAP_V2 extension is routed and marked requiresKey', () => {
  const routed = new Set(decoders.listSupported());
  const reqEkey = new Set(decoders.listRequiresEkey());
  for (const ext of Object.keys(qmc.EXT_MAP_V2)) {
    assert.ok(routed.has(ext), `${ext} in qmc.EXT_MAP_V2 must be registered in EXT_TO_DECODER`);
    assert.ok(reqEkey.has(ext), `${ext} in qmc.EXT_MAP_V2 must be in listRequiresEkey()`);
    assert.strictEqual(decoders.pickDecoder(`/tmp/song${ext}`), qmc, `${ext} must route to qmc decoder`);
  }
});

test('format matrix: desktop EXT_TO_DECODER and Android supportedExtensions align', () => {
  const desktop = new Set(decoders.listSupported());
  const android = collectKotlinExtensions();

  const desktopOnly = [...desktop].filter((e) => !android.has(e) && !DESKTOP_ONLY_ALLOWED.has(e));
  const androidOnly = [...android].filter((e) => !desktop.has(e) && !ANDROID_ONLY_ALLOWED.has(e));

  assert.deepStrictEqual(desktopOnly, [], `desktop-only extensions not whitelisted: ${desktopOnly.join(', ')}`);
  assert.deepStrictEqual(androidOnly, [], `android-only extensions not whitelisted: ${androidOnly.join(', ')}`);
});
