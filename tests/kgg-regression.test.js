'use strict';

/**
 * KGG v5 regression checklist modeled after community report thread-2134661:
 *   1. v5 audioHash / encryptionKeyId header parsing edge cases (incl. v7 Issue #6)
 *   2. KGMusicV3.db auto-discovery & merge (Win11 24H2-safe, no wmic dependency)
 *   3. Full TC-TEA encrypt -> ekey.unwrap() -> QMC2 decrypt round-trip (V1 & EncV2)
 *   4. RC4 / MapCipher boundary conditions (128B, 300B vs 301B, 5120B, 10240B, >0x7fff, chunk parity)
 *   5. 55-file batch conversion with failure isolation & Chinese error classification
 */

const { test } = require('node:test');
const assert = require('node:assert');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const initSqlJs = require('sql.js');

const kgg = require('../src/decoders/kgg');
const kggKeys = require('../src/main/kgg-keys');
const pipeline = require('../src/main/pipeline');
const { classifyError } = require('../src/main/error-classifier');

const TEA_DELTA = 0x9e3779b9n;
const MASK32 = 0xffffffffn;

function teaEncryptBlock(block, key) {
  const keys = [
    BigInt(key.readUInt32BE(0)) & MASK32,
    BigInt(key.readUInt32BE(4)) & MASK32,
    BigInt(key.readUInt32BE(8)) & MASK32,
    BigInt(key.readUInt32BE(12)) & MASK32,
  ];
  let v0 = BigInt(block.readUInt32BE(0)) & MASK32;
  let v1 = BigInt(block.readUInt32BE(4)) & MASK32;
  let sum = 0n;
  for (let i = 0; i < 16; i++) {
    sum = (sum + TEA_DELTA) & MASK32;
    v0 = (v0 + (((v1 << 4n) + keys[0]) ^ (v1 + sum) ^ ((v1 >> 5n) + keys[1]))) & MASK32;
    v1 = (v1 + (((v0 << 4n) + keys[2]) ^ (v0 + sum) ^ ((v0 >> 5n) + keys[3]))) & MASK32;
  }
  const out = Buffer.alloc(8);
  out.writeUInt32BE(Number(v0 & MASK32), 0);
  out.writeUInt32BE(Number(v1 & MASK32), 4);
  return out;
}

function encryptTencentTea(plain, key) {
  const padLen = (8 - ((plain.length + 10) % 8)) % 8;
  const padded = Buffer.alloc(1 + padLen + 2 + plain.length + 7, 0);
  padded[0] = padLen; // upper bits 0, lower 3 bits = padLen
  plain.copy(padded, 1 + padLen + 2);

  const out = Buffer.alloc(padded.length);
  let prevPlain = Buffer.alloc(8);
  let prevCipher = Buffer.alloc(8);
  for (let off = 0; off < padded.length; off += 8) {
    const xored = Buffer.alloc(8);
    for (let i = 0; i < 8; i++) xored[i] = padded[off + i] ^ prevCipher[i];
    const enc = teaEncryptBlock(xored, key);
    for (let i = 0; i < 8; i++) enc[i] ^= prevPlain[i];
    enc.copy(out, off);
    prevPlain = xored;
    prevCipher = enc;
  }
  return out;
}

function wrapV1Ekey(v1Key) {
  const prefix8 = v1Key.subarray(0, 8);
  const teaKey = Buffer.alloc(16);
  for (let i = 0; i < 8; i++) {
    teaKey[i * 2] = kgg.ekey.SIMPLE_KEY[i];
    teaKey[i * 2 + 1] = prefix8[i];
  }
  const suffixEnc = encryptTencentTea(v1Key.subarray(8), teaKey);
  return Buffer.concat([prefix8, suffixEnc]).toString('base64');
}

function wrapV2Ekey(v1Key) {
  const innerB64 = Buffer.from(wrapV1Ekey(v1Key), 'ascii');
  const layer2 = encryptTencentTea(innerB64, kgg.ekey.V2_KEY_2);
  const layer1 = encryptTencentTea(layer2, kgg.ekey.V2_KEY_1);
  return Buffer.concat([kgg.ekey.V2_PREFIX, layer1]).toString('base64');
}

function buildKggV5(keyId, v1Key, plainAudio, { version = 5, headerLength = 1024 } = {}) {
  const header = Buffer.alloc(headerLength, 0);
  kgg.header.MAGIC.copy(header, 0);
  header.writeUInt32LE(headerLength, 0x10);
  header.writeUInt32LE(version, 0x14);
  const idBuf = Buffer.from(keyId, 'utf8');
  header.writeUInt32LE(idBuf.length, 0x44);
  idBuf.copy(header, 0x48);
  const encAudio = Buffer.from(plainAudio);
  kgg.qmc2.makeCipher(v1Key).apply(encAudio, encAudio.length, 0n);
  return Buffer.concat([header, encAudio]);
}

function makeFakeFlac(size) {
  const buf = crypto.randomBytes(size);
  Buffer.from('fLaC', 'ascii').copy(buf, 0);
  return buf;
}

test('kgg regression: v5 audioHash parsing edges and v7 Issue #6 classification', () => {
  const audioHash = '0123456789abcdef0123456789abcdef';
  const hdrBuf = Buffer.alloc(1024, 0);
  kgg.header.MAGIC.copy(hdrBuf, 0);
  hdrBuf.writeUInt32LE(1024, 0x10);
  hdrBuf.writeUInt32LE(5, 0x14);
  hdrBuf.writeUInt32LE(audioHash.length, 0x44);
  Buffer.from(audioHash, 'utf8').copy(hdrBuf, 0x48);
  assert.strictEqual(kgg.header.parse(hdrBuf).encryptionKeyId, audioHash);

  // Version 7 -> Issue #6 message -> classified as variant_unsupported
  const v7 = Buffer.from(hdrBuf);
  v7.writeUInt32LE(7, 0x14);
  assert.throws(() => kgg.header.parse(v7), (err) => {
    assert.match(err.message, /Issue #6/);
    assert.strictEqual(classifyError(err).code, 'variant_unsupported');
    return true;
  });

  // Invalid UTF-8 keyId rejected
  const badUtf8 = Buffer.from(hdrBuf);
  badUtf8[0x48] = 0xff;
  badUtf8[0x49] = 0xfe;
  assert.throws(() => kgg.header.parse(badUtf8), /not valid UTF-8/);

  // id exceeds headerLength rejected
  const overflow = Buffer.from(hdrBuf);
  overflow.writeUInt32LE(80, 0x10);
  overflow.writeUInt32LE(32, 0x44);
  assert.throws(() => kgg.header.parse(overflow), /exceeds header length/);
});

test('kgg regression: full TC-TEA -> ekey.unwrap -> QMC2 round-trip (V1 & EncV2)', () => {
  const plain = makeFakeFlac(12000);
  const shortKey = crypto.randomBytes(160); // <=300 -> MapCipher
  const longKey = crypto.randomBytes(360);  // >300 -> Rc4Cipher

  for (const [label, v1Key, wrapped] of [
    ['v1-map', shortKey, wrapV1Ekey(shortKey)],
    ['v2-map', shortKey, wrapV2Ekey(shortKey)],
    ['v1-rc4', longKey, wrapV1Ekey(longKey)],
    ['v2-rc4', longKey, wrapV2Ekey(longKey)],
  ]) {
    assert.ok(kgg.ekey.unwrap(wrapped).equals(v1Key), `${label} unwrap mismatch`);
    const keyId = 'aabbccddeeff00112233445566778899';
    const fileBytes = buildKggV5(keyId, v1Key, plain);
    const out = kgg.decrypt(fileBytes, kgg.memoryKeyProvider(new Map([[keyId, wrapped]])));
    assert.strictEqual(out.format, 'flac', `${label} format mismatch`);
    assert.ok(out.audio.equals(plain), `${label} audio mismatch`);
  }
});

test('kgg regression: RC4/MapCipher boundaries (128B, 300B vs 301B, 5120B, 10240B, >0x7fff, chunk parity)', () => {
  // 300B (MapCipher) crossing 0x7fff wrap boundary
  const key300 = crypto.randomBytes(300);
  const bigPlain = crypto.randomBytes(0x8200);
  const mapCipherFull = Buffer.from(bigPlain);
  kgg.qmc2.makeCipher(key300).apply(mapCipherFull, mapCipherFull.length, 0n);

  const mapChunked = Buffer.from(bigPlain);
  for (const step of [64, 1024, 65536]) {
    const tmp = Buffer.from(mapCipherFull);
    for (let off = 0; off < tmp.length; off += step) {
      const slice = tmp.subarray(off, Math.min(off + step, tmp.length));
      kgg.qmc2.makeCipher(key300).apply(slice, slice.length, BigInt(off));
    }
    assert.ok(tmp.equals(bigPlain), `map chunk=${step} parity failed`);
  }
  assert.ok(mapChunked.equals(bigPlain));

  // 301B (Rc4Cipher) across 128, 5120, 10240 boundaries
  const key301 = crypto.randomBytes(301);
  for (const size of [128, 129, 5119, 5120, 5121, 10240, 10245]) {
    const src = crypto.randomBytes(size);
    const enc = Buffer.from(src);
    kgg.qmc2.makeCipher(key301).apply(enc, enc.length, 0n);
    for (const chunk of [64, 1024, 5120]) {
      const dec = Buffer.from(enc);
      for (let off = 0; off < dec.length; off += chunk) {
        const slice = dec.subarray(off, Math.min(off + chunk, dec.length));
        kgg.qmc2.makeCipher(key301).apply(slice, slice.length, BigInt(off));
      }
      assert.ok(dec.equals(src), `rc4 size=${size} chunk=${chunk} parity failed`);
    }
  }
});

test('kgg regression: KGMusicV3.db auto-discovery via mockDrives (no wmic)', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-kgg-scan-'));
  try {
    const userData = path.join(tmpDir, 'userdata');
    const mockDrive = path.join(tmpDir, 'drive-d');
    const dbDir = path.join(mockDrive, 'KuGou', 'KGMusic');
    fs.mkdirSync(userData, { recursive: true });
    fs.mkdirSync(dbDir, { recursive: true });

    const SQL = await initSqlJs();
    const db = new SQL.Database();
    db.run('CREATE TABLE ShareFileItems (EncryptionKeyId TEXT, EncryptionKey TEXT);');
    db.run("INSERT INTO ShareFileItems VALUES ('hash1', 'key1'), ('hash2', 'key2'), ('', 'skip');");
    fs.writeFileSync(path.join(dbDir, 'KGMusicV3.db'), Buffer.from(db.export()));
    db.close();

    // Empty mockDrives finds nothing (does not probe host drives)
    const empty = await kggKeys.autoScanKeys(userData, {
      mockPlatform: 'win32',
      mockEnv: { ALLUSERSPROFILE: path.join(tmpDir, 'none'), APPDATA: path.join(tmpDir, 'none') },
      mockDrives: [],
    });
    assert.deepStrictEqual(empty, { added: 0, total: 0 });

    const found = await kggKeys.autoScanKeys(userData, {
      mockPlatform: 'win32',
      mockEnv: { ALLUSERSPROFILE: path.join(tmpDir, 'none'), APPDATA: path.join(tmpDir, 'none') },
      mockDrives: [mockDrive],
    });
    assert.deepStrictEqual(found, { added: 2, total: 2 });
    const loaded = kggKeys.loadKeysMap(path.join(userData, 'kgg.keys'));
    assert.strictEqual(loaded.get('hash1'), 'key1');
    assert.strictEqual(loaded.get('hash2'), 'key2');
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('kgg regression: 55-file batch isolates missing-key and corrupt items', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-kgg-batch-'));
  try {
    const outDir = path.join(tmpDir, 'out');
    const keyMap = new Map();
    const jobs = [];

    for (let i = 0; i < 55; i++) {
      const id = i.toString(16).padStart(32, '0');
      const v1Key = crypto.randomBytes(320);
      const wrapped = wrapV2Ekey(v1Key);
      const plain = makeFakeFlac(2048);
      const filePath = path.join(tmpDir, `track-${i}.kgg`);

      if (i === 54) {
        fs.writeFileSync(filePath, crypto.randomBytes(256)); // corrupt
      } else {
        fs.writeFileSync(filePath, buildKggV5(id, v1Key, plain));
        if (i < 52) keyMap.set(id, wrapped); // 52 present, 2 missing
      }
      jobs.push({ i, filePath, plain });
    }

    const keyPath = path.join(tmpDir, 'kgg.keys');
    fs.writeFileSync(keyPath, kgg.serializeKeyMap(keyMap), 'utf8');

    const outcomes = await pipeline.parallelLimit(4, jobs.map((j) => async () => {
      try {
        const res = kgg.decodeFile(j.filePath, outDir, { keyPath });
        return { ok: true, i: j.i, res, plain: j.plain };
      } catch (err) {
        return { ok: false, i: j.i, classified: classifyError(err) };
      }
    }));

    const passed = outcomes.filter((o) => o.ok);
    const failed = outcomes.filter((o) => !o.ok);
    assert.strictEqual(passed.length, 52);
    assert.strictEqual(failed.length, 3);
    for (const p of passed) {
      assert.strictEqual(p.res.format, 'flac');
      assert.ok(fs.readFileSync(p.res.outputPath).equals(p.plain));
    }
    assert.strictEqual(failed.find((f) => f.i === 52).classified.code, 'key_missing');
    assert.strictEqual(failed.find((f) => f.i === 53).classified.code, 'key_missing');
    assert.strictEqual(failed.find((f) => f.i === 54).classified.code, 'corrupt_file');
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('kgg regression: strips constant 15-byte trailing FLAC marker in decrypt and decodeFile', () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-kgg-trailer-'));
  try {
    const keyId = 'fedcba98765432100123456789abcdef';
    const v1Key = crypto.randomBytes(256);
    const wrapped = wrapV2Ekey(v1Key);
    const flac = makeFakeFlac(70000); // spans multiple 64KB stream chunks
    const withTrailer = Buffer.concat([flac, kgg.KGG_FLAC_TRAILER]);
    const kggBytes = buildKggV5(keyId, v1Key, withTrailer);

    // Buffer path
    const memOut = kgg.decrypt(kggBytes, kgg.memoryKeyProvider(new Map([[keyId, wrapped]])));
    assert.strictEqual(memOut.format, 'flac');
    assert.ok(memOut.audio.equals(flac), 'decrypt must strip the 15-byte FLAC trailer');

    // Streaming file path
    const inPath = path.join(tmpDir, 'sample.kgg');
    const keyPath = path.join(tmpDir, 'kgg.keys');
    fs.writeFileSync(inPath, kggBytes);
    fs.writeFileSync(keyPath, kgg.serializeKeyMap(new Map([[keyId, wrapped]])), 'utf8');
    const fileOut = kgg.decodeFile(inPath, path.join(tmpDir, 'out'), { keyPath });
    assert.strictEqual(fileOut.format, 'flac');
    assert.ok(fs.readFileSync(fileOut.outputPath).equals(flac), 'decodeFile must strip the 15-byte FLAC trailer');
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});
