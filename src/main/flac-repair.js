'use strict';

/**
 * Independent FLAC container integrity checker & lossless tail repair.
 *
 * Behavior modeled after the problem statement described in community reports
 * (52pojie thread-2124865): raw decrypted FLAC streams (e.g. newer MFLAC/KGG
 * payloads) sometimes carry truncated metadata blocks or trailing non-audio
 * garbage past the declared stream duration.
 *
 * Two-layer check:
 *   1. Pure-byte METADATA_BLOCK structure validation (no ffmpeg required).
 *   2. Optional ffmpeg null-decode verification + lossless remux rebuild
 *      (`-fflags +genpts -c:a copy`) + second verification pass.
 */

const fs = require('node:fs');
const { spawn } = require('node:child_process');

const FLAC_MAGIC = Buffer.from('fLaC', 'ascii');
const STREAMINFO_LEN = 34;

/**
 * Inspect FLAC header and metadata block chain without decoding audio frames.
 *
 * @param {Buffer} buf
 * @returns {{ ok: boolean, reason?: string, sampleRate?: number, totalSamples?: bigint, durationSec?: number, audioOffset?: number, hasStreamInfo?: boolean, blocks?: number }}
 */
function inspectFlacBuffer(buf) {
  if (!Buffer.isBuffer(buf) || buf.length < 8) {
    return { ok: false, reason: 'too_short' };
  }
  if (!buf.subarray(0, 4).equals(FLAC_MAGIC)) {
    return { ok: false, reason: 'bad_magic' };
  }

  let offset = 4;
  let blocks = 0;
  let hasStreamInfo = false;
  let sampleRate = 0;
  let totalSamples = 0n;

  while (offset + 4 <= buf.length) {
    const header = buf[offset];
    const isLast = (header & 0x80) !== 0;
    const type = header & 0x7f;
    const length = (buf[offset + 1] << 16) | (buf[offset + 2] << 8) | buf[offset + 3];
    offset += 4;
    blocks++;

    if (type === 127) {
      return { ok: false, reason: 'invalid_block_type', blocks };
    }
    if (offset + length > buf.length) {
      return { ok: false, reason: 'truncated_metadata_block', blocks };
    }

    if (type === 0) {
      if (length !== STREAMINFO_LEN) {
        return { ok: false, reason: 'invalid_streaminfo_length', blocks };
      }
      hasStreamInfo = true;
      // Bytes 10..18 of STREAMINFO: 20-bit sample rate, 3-bit channels-1,
      // 5-bit bps-1, 36-bit total samples.
      const sr = (buf[offset + 10] << 12) | (buf[offset + 11] << 4) | ((buf[offset + 12] & 0xf0) >>> 4);
      const tsHi = BigInt(buf[offset + 13] & 0x0f);
      const tsLo = BigInt(buf.readUInt32BE(offset + 14));
      sampleRate = sr;
      totalSamples = (tsHi << 32n) | tsLo;
    }

    offset += length;
    if (isLast) {
      if (!hasStreamInfo) {
        return { ok: false, reason: 'missing_streaminfo', blocks, audioOffset: offset };
      }
      const durationSec = sampleRate > 0 && totalSamples > 0n
        ? Number(totalSamples) / sampleRate
        : 0;
      const tailBytes = buf.length - offset;
      if (tailBytes === 0) {
        return { ok: false, reason: 'empty_audio_payload', sampleRate, totalSamples, durationSec, audioOffset: offset, hasStreamInfo, blocks };
      }
      // Check if an obvious trailing container tag remains appended to the raw FLAC payload.
      const tailMarker = buf.length >= 8 ? buf.subarray(buf.length - 8).toString('latin1') : '';
      const tail4 = buf.length >= 4 ? buf.subarray(buf.length - 4).toString('ascii') : '';
      if (tailMarker === 'musicex\0' || tail4 === 'QTag' || tail4 === 'STag') {
        return { ok: false, reason: 'trailing_container_marker', sampleRate, totalSamples, durationSec, audioOffset: offset, hasStreamInfo, blocks };
      }
      return { ok: true, sampleRate, totalSamples, durationSec, audioOffset: offset, hasStreamInfo, blocks };
    }
  }

  return { ok: false, reason: 'unterminated_metadata', blocks };
}

function inspectFlacFile(filePath, maxHeaderRead = 1024 * 1024) {
  const stat = fs.statSync(filePath);
  const readLen = Math.min(stat.size, maxHeaderRead);
  const fd = fs.openSync(filePath, 'r');
  try {
    const head = Buffer.alloc(readLen);
    fs.readSync(fd, head, 0, readLen, 0);
    // Attach real tail bytes if file exceeds header read window.
    if (stat.size > readLen) {
      const tailSize = Math.min(16, stat.size);
      const tail = Buffer.alloc(tailSize);
      fs.readSync(fd, tail, 0, tailSize, stat.size - tailSize);
      const res = inspectFlacBuffer(head);
      if (res.reason === 'truncated_metadata_block' || res.reason === 'unterminated_metadata') {
        // Metadata chain spans past 1MB (large embedded cover); treat byte check as inconclusive.
        return { ok: true, inconclusive: true };
      }
      const tailMarker = tail.length >= 8 ? tail.subarray(tail.length - 8).toString('latin1') : '';
      const tail4 = tail.length >= 4 ? tail.subarray(tail.length - 4).toString('ascii') : '';
      if (res.ok && (tailMarker === 'musicex\0' || tail4 === 'QTag' || tail4 === 'STag')) {
        return { ...res, ok: false, reason: 'trailing_container_marker' };
      }
      return res;
    }
    return inspectFlacBuffer(head);
  } finally {
    fs.closeSync(fd);
  }
}

function runCmd(bin, args, signal) {
  return new Promise((resolve) => {
    if (signal?.aborted) { resolve({ code: -1, stderr: 'aborted', aborted: true }); return; }
    let stderr = '';
    let proc;
    try {
      proc = spawn(bin, args, { stdio: ['ignore', 'ignore', 'pipe'] });
    } catch (err) {
      resolve({ code: -1, stderr: err.message, spawnError: true });
      return;
    }
    const onAbort = () => proc.kill('SIGTERM');
    if (signal) signal.addEventListener('abort', onAbort, { once: true });
    proc.stderr.on('data', (c) => { stderr += c.toString(); });
    proc.on('error', (err) => {
      if (signal) signal.removeEventListener('abort', onAbort);
      resolve({ code: -1, stderr: err.message, spawnError: true });
    });
    proc.on('close', (code) => {
      if (signal) signal.removeEventListener('abort', onAbort);
      if (signal?.aborted) resolve({ code: -1, stderr: 'aborted', aborted: true });
      else resolve({ code, stderr: stderr.trim() });
    });
  });
}

/**
 * Verify a FLAC file with ffmpeg and, if errors are found, perform a lossless
 * remux rebuild followed by a second verification pass.
 *
 * @returns {Promise<{ status: 'ok'|'repaired'|'corrupt'|'skipped', reason?: string }>}
 */
async function verifyAndRepairFlac(filePath, opts = {}) {
  const ffmpegBin = opts.ffmpegBin || 'ffmpeg';
  const signal = opts.signal;
  const runImpl = opts.runImpl || runCmd;

  const headerCheck = inspectFlacFile(filePath);
  const firstPass = await runImpl(ffmpegBin, ['-v', 'error', '-i', filePath, '-f', 'null', '-'], signal);
  if (firstPass.aborted) throw new Error('aborted');
  if (firstPass.spawnError) {
    // ffmpeg unavailable — surface structural check outcome only.
    return headerCheck.ok ? { status: 'skipped' } : { status: 'corrupt', reason: headerCheck.reason };
  }

  if (firstPass.code === 0 && !firstPass.stderr && headerCheck.ok) {
    return { status: 'ok' };
  }

  const repairedPath = `${filePath}.repaired.flac`;
  const remux = await runImpl(
    ffmpegBin,
    ['-y', '-v', 'error', '-fflags', '+genpts', '-i', filePath, '-map', '0:a:0', '-map', '0:v?', '-c', 'copy', '-map_metadata', '0', repairedPath],
    signal,
  );
  if (remux.aborted) {
    try { fs.unlinkSync(repairedPath); } catch {}
    throw new Error('aborted');
  }
  if (remux.code !== 0 || !fs.existsSync(repairedPath)) {
    try { fs.unlinkSync(repairedPath); } catch {}
    return { status: 'corrupt', reason: headerCheck.reason || firstPass.stderr.slice(-200) || `exit ${firstPass.code}` };
  }

  const secondPass = await runImpl(ffmpegBin, ['-v', 'error', '-i', repairedPath, '-f', 'null', '-'], signal);
  if (secondPass.aborted) {
    try { fs.unlinkSync(repairedPath); } catch {}
    throw new Error('aborted');
  }
  if (secondPass.code === 0 && !secondPass.stderr) {
    for (let attempt = 0; ; attempt++) {
      try {
        fs.renameSync(repairedPath, filePath);
        break;
      } catch (err) {
        const transient = err && (err.code === 'EPERM' || err.code === 'EBUSY' || err.code === 'EACCES');
        if (!transient || attempt >= 5) throw err;
        await new Promise((r) => setTimeout(r, 50 * (attempt + 1)));
      }
    }
    return { status: 'repaired', reason: headerCheck.reason || firstPass.stderr.slice(-200) || 'tail_error' };
  }

  // Keep original if repair did not make the stream pass strict verification.
  try { fs.unlinkSync(repairedPath); } catch {}
  return { status: 'corrupt', reason: secondPass.stderr.slice(-200) || headerCheck.reason || 'verify_failed' };
}

module.exports = {
  FLAC_MAGIC,
  inspectFlacBuffer,
  inspectFlacFile,
  verifyAndRepairFlac,
};
