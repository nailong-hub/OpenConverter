'use strict';

const { test } = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const flacRepair = require('../src/main/flac-repair');

function makeSyntheticFlac({ sampleRate = 44100, totalSamples = 44100n * 180n, payload = Buffer.from([0xff, 0xf8, 0x01, 0x02]), tail = Buffer.alloc(0) } = {}) {
  const header = Buffer.alloc(4 + 4 + 34, 0);
  Buffer.from('fLaC', 'ascii').copy(header, 0);
  header[4] = 0x80; // last metadata block, type 0 (STREAMINFO)
  header[5] = 0x00;
  header[6] = 0x00;
  header[7] = 34;
  // STREAMINFO starts at byte 8; sample rate (20 bits) at 18..20.5
  header[18] = (sampleRate >>> 12) & 0xff;
  header[19] = (sampleRate >>> 4) & 0xff;
  header[20] = ((sampleRate & 0x0f) << 4) | 0x02;
  header[21] = Number((totalSamples >> 32n) & 0x0fn);
  header.writeUInt32BE(Number(totalSamples & 0xffffffffn), 22);
  return Buffer.concat([header, payload, tail]);
}

test('flac-repair: inspectFlacBuffer validates healthy and malformed structures', () => {
  const ok = flacRepair.inspectFlacBuffer(makeSyntheticFlac());
  assert.strictEqual(ok.ok, true);
  assert.strictEqual(ok.sampleRate, 44100);
  assert.strictEqual(ok.durationSec, 180);

  assert.strictEqual(flacRepair.inspectFlacBuffer(Buffer.from('fLa')).reason, 'too_short');
  assert.strictEqual(flacRepair.inspectFlacBuffer(Buffer.from('ID3\x04\x00\x00\x00\x00')).reason, 'bad_magic');

  const truncated = Buffer.from([0x66, 0x4c, 0x61, 0x43, 0x80, 0x00, 0x00, 0x22, 0x00]);
  assert.strictEqual(flacRepair.inspectFlacBuffer(truncated).reason, 'truncated_metadata_block');

  const badStreamInfo = Buffer.alloc(4 + 4 + 10, 0);
  Buffer.from('fLaC', 'ascii').copy(badStreamInfo, 0);
  badStreamInfo[4] = 0x80;
  badStreamInfo[7] = 10;
  assert.strictEqual(flacRepair.inspectFlacBuffer(badStreamInfo).reason, 'invalid_streaminfo_length');

  const missingStreamInfo = Buffer.alloc(4 + 4 + 8, 0);
  Buffer.from('fLaC', 'ascii').copy(missingStreamInfo, 0);
  missingStreamInfo[4] = 0x81; // PADDING, isLast
  missingStreamInfo[7] = 4;
  assert.strictEqual(flacRepair.inspectFlacBuffer(missingStreamInfo).reason, 'missing_streaminfo');

  assert.strictEqual(flacRepair.inspectFlacBuffer(makeSyntheticFlac({ payload: Buffer.alloc(0) })).reason, 'empty_audio_payload');
  assert.strictEqual(flacRepair.inspectFlacBuffer(makeSyntheticFlac({ tail: Buffer.from('musicex\0', 'latin1') })).reason, 'trailing_container_marker');
  assert.strictEqual(flacRepair.inspectFlacBuffer(makeSyntheticFlac({ tail: Buffer.from('QTag', 'ascii') })).reason, 'trailing_container_marker');
  assert.strictEqual(flacRepair.inspectFlacBuffer(makeSyntheticFlac({ tail: Buffer.from('STag', 'ascii') })).reason, 'trailing_container_marker');
});

test('flac-repair: verifyAndRepairFlac handles ok, repair, unrecoverable corrupt, and spawnError', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-flac-repair-'));
  try {
    const file = path.join(dir, 'track.flac');
    const clean = makeSyntheticFlac();
    fs.writeFileSync(file, clean);

    // 1. Healthy
    const okRes = await flacRepair.verifyAndRepairFlac(file, {
      runImpl: async () => ({ code: 0, stderr: '' }),
    });
    assert.strictEqual(okRes.status, 'ok');

    // 2. Trailing garbage -> remux fixes and passes 2nd verify
    const dirty = makeSyntheticFlac({ tail: Buffer.from('musicex\0', 'latin1') });
    fs.writeFileSync(file, dirty);
    let call = 0;
    const repaired = await flacRepair.verifyAndRepairFlac(file, {
      runImpl: async (_bin, args) => {
        call++;
        if (call === 1) return { code: 1, stderr: 'trailing garbage' };
        if (call === 2) {
          fs.writeFileSync(args[args.length - 1], clean);
          return { code: 0, stderr: '' };
        }
        return { code: 0, stderr: '' };
      },
    });
    assert.strictEqual(repaired.status, 'repaired');
    assert.ok(fs.readFileSync(file).equals(clean));

    // 3. Second verify fails -> original file kept and temp removed
    fs.writeFileSync(file, dirty);
    call = 0;
    const corrupt = await flacRepair.verifyAndRepairFlac(file, {
      runImpl: async (_bin, args) => {
        call++;
        if (call === 1) return { code: 1, stderr: 'crc error' };
        if (call === 2) {
          fs.writeFileSync(args[args.length - 1], dirty);
          return { code: 0, stderr: '' };
        }
        return { code: 1, stderr: 'still broken' };
      },
    });
    assert.strictEqual(corrupt.status, 'corrupt');
    assert.ok(fs.readFileSync(file).equals(dirty));
    assert.ok(!fs.existsSync(`${file}.repaired.flac`));

    // 4. ffmpeg unavailable (spawnError): clean -> skipped, dirty -> corrupt
    fs.writeFileSync(file, clean);
    assert.strictEqual((await flacRepair.verifyAndRepairFlac(file, { runImpl: async () => ({ spawnError: true }) })).status, 'skipped');
    fs.writeFileSync(file, dirty);
    assert.strictEqual((await flacRepair.verifyAndRepairFlac(file, { runImpl: async () => ({ spawnError: true }) })).status, 'corrupt');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
