'use strict';

const { test } = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const qmc = require('../src/decoders/qmc');
const { classifyError } = require('../src/main/error-classifier');

function makeValidFlacPayload(size = 512) {
  const buf = Buffer.alloc(size, 0xaa);
  Buffer.from('fLaC', 'ascii').copy(buf, 0);
  buf[4] = 0x80; // last block, STREAMINFO
  buf[5] = 0x00;
  buf[6] = 0x00;
  buf[7] = 34;
  return buf;
}

function buildMusicexTail(songMid, filename, extraSize = 0) {
  const tailSize = 184 + extraSize;
  const tail = Buffer.alloc(tailSize, 0);
  Buffer.from(songMid, 'utf16le').copy(tail, 28, 0, Math.min(60, Buffer.byteLength(songMid, 'utf16le')));
  Buffer.from(filename, 'utf16le').copy(tail, 88, 0, Math.min(96, Buffer.byteLength(filename, 'utf16le')));
  const footer = Buffer.alloc(16, 0);
  footer.writeUInt32LE(tailSize, 0);
  Buffer.from('musicex\0', 'latin1').copy(footer, 8);
  return Buffer.concat([tail, footer]);
}

test('qmc musicex: preserves _L / variant filenames when fetching ekey', async () => {
  const cases = [
    { songMid: '0039MnYb0qxYhV', rawFilename: 'F0000039MnYb0qxYhV.mflac', ext: '.mflac' },
    { songMid: '000ThqP30Wzpcy', rawFilename: 'F0M0004M1llh41p23p.mflac', ext: '.mflac' },
    { songMid: '0039MnYb0qxYhV', rawFilename: 'F0000039MnYb0qxYhV_L.mflac', ext: '.mflac' },
    { songMid: '0039MnYb0qxYhV', rawFilename: 'F0000039MnYb0qxYhV.mflac2', ext: '.mflac2' },
    { songMid: '001AbCdEfGhIjK', rawFilename: 'O600001AbCdEfGhIjK.mgg', ext: '.mgg' },
    { songMid: '001AbCdEfGhIjK', rawFilename: 'O600001AbCdEfGhIjK.mggl', ext: '.mggl' },
  ];

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-musicex-'));
  const origFetch = global.fetch;
  try {
    for (const c of cases) {
      const seenFilenames = [];
      const plain = makeValidFlacPayload(1024);
      const ekeyRaw = Buffer.alloc(64, 0x33).toString('base64');
      // Encrypt plain with qmc.decryptV2Buffer (XOR/RC4 is symmetric).
      const encAudio = qmc.decryptV2Buffer(plain, ekeyRaw);
      const fileBytes = Buffer.concat([encAudio, buildMusicexTail(c.songMid, c.rawFilename)]);
      const inPath = path.join(tmpDir, `${c.rawFilename}`);
      fs.writeFileSync(inPath, fileBytes);

      global.fetch = async (url, init) => {
        const body = JSON.parse(init.body);
        seenFilenames.push(body.req_1.param.filename[0]);
        assert.strictEqual(url, 'https://u.y.qq.com/cgi-bin/musicu.fcg');
        assert.strictEqual(body.req_1.param.songmid[0], c.songMid);
        assert.strictEqual(body.req_1.param.uin, '123456789');
        return {
          json: async () => ({
            req_1: { data: { midurlinfo: [{ ekey: ekeyRaw }] } },
          }),
        };
      };

      const outDir = path.join(tmpDir, `out-${c.rawFilename.replace(/\W/g, '_')}`);
      const res = await qmc.decodeFile(inPath, outDir, {
        qqCookie: 'qqmusic_uin=123456789; qqmusic_guid=99887766; qqmusic_key=fake',
      });
      assert.deepStrictEqual(seenFilenames, [c.rawFilename]);
      assert.strictEqual(res.format, 'flac');
      assert.ok(fs.readFileSync(res.outputPath).equals(plain));
    }
  } finally {
    global.fetch = origFetch;
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('qmc musicex: caches resolved ekey locally so repeat decode stays offline', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-musicex-cache-'));
  const origFetch = global.fetch;
  let calls = 0;
  try {
    const plain = makeValidFlacPayload(512);
    const ekeyRaw = Buffer.alloc(64, 0x44).toString('base64');
    const encAudio = qmc.decryptV2Buffer(plain, ekeyRaw);
    const inPath = path.join(tmpDir, 'F0000039MnYb0qxYhV.mflac');
    fs.writeFileSync(inPath, Buffer.concat([encAudio, buildMusicexTail('0039MnYb0qxYhV', 'F0000039MnYb0qxYhV.mflac')]));
    const cachePath = path.join(tmpDir, 'qmc-ekey-cache.json');

    global.fetch = async () => {
      calls++;
      return { json: async () => ({ req_1: { data: { midurlinfo: [{ ekey: ekeyRaw }] } } }) };
    };
    const r1 = await qmc.decodeFile(inPath, path.join(tmpDir, 'out1'), {
      qqCookie: 'qqmusic_uin=123456789; qqmusic_guid=99887766',
      ekeyCachePath: cachePath,
    });
    assert.strictEqual(calls, 1);
    assert.ok(fs.readFileSync(r1.outputPath).equals(plain));

    // Offline repeat decode without cookie or network
    global.fetch = async () => { throw new Error('must not call network when cached'); };
    const r2 = await qmc.decodeFile(inPath, path.join(tmpDir, 'out2'), { ekeyCachePath: cachePath });
    assert.strictEqual(calls, 1);
    assert.ok(fs.readFileSync(r2.outputPath).equals(plain));
  } finally {
    global.fetch = origFetch;
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('qmc musicex: without cookie throws actionable message', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-musicex-nocookie-'));
  try {
    const inPath = path.join(tmpDir, 'song.mflac');
    fs.writeFileSync(inPath, Buffer.concat([makeValidFlacPayload(128), buildMusicexTail('000ThqP30Wzpcy', 'F0M0004M1llh41p23p.mflac', 8)]));
    await assert.rejects(
      qmc.decodeFile(inPath, path.join(tmpDir, 'out'), {}),
      (err) => {
        assert.match(err.message, /musicex/i);
        assert.match(err.message, /Cookie/i);
        const c = classifyError(err);
        assert.strictEqual(c.code, 'auth_required');
        assert.match(c.message, /musicex/);
        return true;
      },
    );
    const rej = classifyError(new Error('API rejected request. Response: {"retcode":0}'));
    assert.strictEqual(rej.code, 'auth_required');
    assert.match(rej.message, /ekey/);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('qmc musicex: recovers final FLAC byte before constant 15-byte trailer', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-musicex-trailer-'));
  const origFetch = global.fetch;
  try {
    const flac = makeValidFlacPayload(512);
    flac[flac.length - 1] = 0xb1; // simulates final FLAC CRC-16 byte sitting at len - 208
    const trailer15 = Buffer.from('f000ff0f44444048463c360e55fff0', 'hex');
    const ekeyRaw = Buffer.alloc(64, 0x37).toString('base64');
    // Encrypt flac + 15-byte trailer together, then append the 192-byte footer (inclusive tailSize=192).
    const encStream = qmc.decryptV2Buffer(Buffer.concat([flac, trailer15]), ekeyRaw);
    const footer192 = Buffer.alloc(192, 0);
    footer192.writeUInt32LE(123456, 0);
    Buffer.from('000ThqP30Wzpcy', 'utf16le').copy(footer192, 12);
    Buffer.from('F0M0004M1llh41p23p.mflac', 'utf16le').copy(footer192, 72);
    footer192.writeUInt32LE(192, 176);
    footer192.writeUInt32LE(1, 180);
    Buffer.from('musicex\0', 'latin1').copy(footer192, 184);

    const inPath = path.join(tmpDir, 'F0M0004M1llh41p23p.mflac');
    fs.writeFileSync(inPath, Buffer.concat([encStream, footer192]));
    global.fetch = async () => ({ json: async () => ({ req_1: { data: { midurlinfo: [{ ekey: ekeyRaw }] } } }) });

    const res = await qmc.decodeFile(inPath, path.join(tmpDir, 'out'), {
      qqCookie: 'qqmusic_uin=123456789; qqmusic_guid=99887766; qqmusic_key=fake',
    });
    assert.strictEqual(res.format, 'flac');
    const recovered = fs.readFileSync(res.outputPath);
    assert.strictEqual(recovered.length, flac.length, 'must include final FLAC byte and strip 15-byte trailer');
    assert.ok(recovered.equals(flac));
  } finally {
    global.fetch = origFetch;
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('qmc STag tail without key asks for redacted head/tail sample only', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-stag-tail-'));
  try {
    const inPath = path.join(tmpDir, 'sample.mflac');
    const buf = Buffer.alloc(128, 0x11);
    Buffer.from('STag', 'ascii').copy(buf, buf.length - 4);
    fs.writeFileSync(inPath, buf);
    await assert.rejects(
      qmc.decodeFile(inPath, path.join(tmpDir, 'out'), {}),
      (err) => {
        assert.match(err.message, /脱敏样本/);
        assert.match(err.message, /勿提交完整版权音频/);
        assert.doesNotMatch(err.message, /Issue #7/i);
        return true;
      },
    );
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});
