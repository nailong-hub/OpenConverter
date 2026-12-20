/**
 * Conversion pipeline — Electron-free so it can be unit tested.
 *
 * One call to `convertOne()` takes a single input file through:
 *
 *   1. plain audio  → copy (same container) or ffmpeg re-encode
 *   2. encrypted    → decoder (in a worker thread) → ffmpeg re-encode / re-mux
 *
 * Progress is reported through `onProgress({ stage, percent })` where stage
 * is one of 'decrypt' | 'encode' | 'done'. Decoders don't stream, so the
 * decrypt stage is indeterminate (percent = null); the renderer shows a
 * shimmer for it instead of a fake number.
 */
const path = require('node:path');
const fs = require('node:fs');
const { Worker } = require('node:worker_threads');
const decoders = require('../decoders');
const ffmpeg = require('./ffmpeg');
const { resolveLrc } = require('./netease-lyric-resolve');
const kugouLyric = require('./kugou-lyric-http');
const multiSourceMeta = require('./multi-source-meta');
const flacRepair = require('./flac-repair');
const { writeFfmetadata } = require('./ffmetadata');

const EMBED_LYRICS_FORMATS = new Set(['mp3', 'flac', 'm4a']);

// Plain (non-encrypted) audio containers we accept as input (incl. Bilibili DASH .m4s).
const PLAIN_AUDIO_EXTS = new Set(['.mp3', '.flac', '.wav', '.m4a', '.m4s', '.aac', '.ogg', '.opus']);

const WORKER_PATH = path.join(__dirname, 'decode-worker.js');

/**
 * Run a decoder off the main thread; cancellation waits for the worker to exit.
 */
function decodeInWorker(inputPath, outputDir, opts, signal) {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) { reject(new Error('aborted')); return; }
    const worker = new Worker(WORKER_PATH, { workerData: { inputPath, outputDir, opts } });
    let settled = false;
    const finish = (fn, v) => { if (!settled) { settled = true; cleanup(); fn(v); } };
    const onAbort = () => {
      worker.terminate().then(() => finish(reject, new Error('aborted')), (error) => finish(reject, error));
    };
    const cleanup = () => { if (signal) signal.removeEventListener('abort', onAbort); };
    if (signal) {
      if (signal.aborted) return onAbort();
      signal.addEventListener('abort', onAbort, { once: true });
    }
    worker.once('message', (msg) => {
      if (msg.ok) finish(resolve, msg.result);
      else finish(reject, new Error(msg.error));
    });
    worker.once('error', (error) => {
      finish(reject, signal?.aborted ? new Error('aborted') : error);
    });
    worker.once('exit', (code) => {
      if (!settled) finish(reject, new Error(signal?.aborted ? 'aborted' : `decoder worker exited without a result (code ${code})`));
    });
  });
}

function safeUnlink(p) { if (p) { try { fs.unlinkSync(p); } catch {} } }

async function renameWithRetry(src, dst, retries = 5) {
  for (let attempt = 0; ; attempt++) {
    try {
      fs.renameSync(src, dst);
      return;
    } catch (err) {
      const transient = err && (err.code === 'EPERM' || err.code === 'EBUSY' || err.code === 'EACCES');
      if (!transient || attempt >= retries) throw err;
      await new Promise((r) => setTimeout(r, 50 * (attempt + 1)));
    }
  }
}

function maybeWriteLrc(audioPath, lrc) {
  if (!lrc) return;
  try {
    const lrcPath = audioPath.replace(/\.[^.]+$/, '') + '.lrc';
    fs.writeFileSync(lrcPath, lrc, 'utf8');
  } catch { /* fail-open */ }
}

/**
 * @param {object} job
 * @param {string} job.inputPath
 * @param {string} job.outputDir
 * @param {string} job.format          target container: mp3|flac|wav|m4a|ogg
 * @param {string} job.quality         e.g. "320k"
 * @param {object} [job.decodeOpts]    passed to the decoder (ekey, cookie, keyPath...)
 * @param {AbortSignal} [job.signal]
 * @param {function} [job.onProgress]  ({ stage, percent }) => void
 * @param {string} [job.ffmpegBin]
 * @param {string} [job.ffprobeBin]
 * @param {string} [job.ncmLyricsDir]  extra NetEase lyrics cache root
 * @param {boolean} [job.ncmLyricsEnabled=true]  skip lyrics entirely when false
 * @param {function} [job.fetchJson]  injectable NetEase lyric HTTP for tests
 * @param {function} [job.listRoots]  injectable cache-root list for tests
 * @returns {Promise<{ outputPath: string, format: string, durationMs: number, reencoded: boolean }>}
 */
async function convertOne(job) {
  if (job.signal?.aborted) throw new Error('aborted');
  fs.mkdirSync(job.outputDir, { recursive: true });
  const stagingDir = fs.mkdtempSync(path.join(job.outputDir, '.oc-job-'));
  try {
    const result = await convertStaged({ ...job, outputDir: stagingDir });
    if (job.signal?.aborted) throw new Error('aborted');
    const encryptedExtension = decoders.listSupported()
      .sort((a, b) => b.length - a.length)
      .find((extension) => job.inputPath.toLowerCase().endsWith(extension));
    const sourceName = path.basename(job.inputPath);
    // Link-resolved jobs rename their output after the video title; the temp
    // file's generated name must not leak into the user-visible output.
    const stem = job.outputBaseName
      ? String(job.outputBaseName).replace(/[\\/:*?"<>|\x00-\x1f]/g, '_').trim().slice(0, 120) || sourceName.replace(/\.[^.]+$/, '')
      : (encryptedExtension ? sourceName.slice(0, -encryptedExtension.length) : path.parse(sourceName).name);
    const outputPath = path.join(job.outputDir, `${stem}.${result.format}`);
    if (path.resolve(outputPath) === path.resolve(job.inputPath)) {
      if (!encryptedExtension && result.reencoded === false) {
        job.onProgress?.({ stage: 'done', percent: 100 });
        return { ...result, outputPath: job.inputPath };
      }
      throw new Error('Output would replace the input file; choose a different output directory');
    }
    await renameWithRetry(result.outputPath, outputPath);
    const lyricPath = result.outputPath.replace(/\.[^.]+$/, '') + '.lrc';
    if (fs.existsSync(lyricPath)) {
      try { await renameWithRetry(lyricPath, outputPath.replace(/\.[^.]+$/, '') + '.lrc'); }
      catch { /* Audio is committed; a lyric sidecar failure leaves it usable. */ }
    }
    job.onProgress?.({ stage: 'done', percent: 100 });
    // Silent-truncation guard + FLAC tail integrity check/lossless repair.
    let warning = result.warning || null;
    try {
      if (result.format === 'flac' && fs.existsSync(outputPath)) {
        const repairRes = await flacRepair.verifyAndRepairFlac(outputPath, { ffmpegBin: job.ffmpegBin, signal: job.signal });
        if (repairRes.status === 'repaired') {
          warning = { code: 'flac_repaired', reason: repairRes.reason };
        } else if (repairRes.status === 'corrupt') {
          warning = { code: 'flac_tail_corrupt', reason: repairRes.reason };
        }
      }
      if (!warning && path.resolve(outputPath) !== path.resolve(job.inputPath)) {
        const inSec = await ffmpeg.probeDuration(job.inputPath, { ffprobeBin: job.ffprobeBin });
        const outSec = await ffmpeg.probeDuration(outputPath, { ffprobeBin: job.ffprobeBin });
        if (inSec > 0 && outSec > 0 && outSec < inSec * 0.9) {
          warning = { code: 'truncated_output', inSec: Math.round(inSec), outSec: Math.round(outSec) };
        }
      }
    } catch (err) {
      if (err.message === 'aborted') throw err;
      /* duration/integrity probe is best-effort */
    }
    return { ...result, outputPath, warning };
  } finally {
    fs.rmSync(stagingDir, { recursive: true, force: true });
  }
}

async function convertStaged(job) {
  const { inputPath, outputDir, format = 'mp3', quality = '320k', decodeOpts = {}, signal, ffmpegBin, ffprobeBin, ncmLyricsDir, ncmLyricsEnabled, onlineCoverEnabled, lyricMatchThreshold, fetchJson, listRoots, kugouFetch, multiSourceFetch } = job;
  const onProgress = job.onProgress || (() => {});
  const started = Date.now();
  fs.mkdirSync(outputDir, { recursive: true });

  const ext = path.extname(inputPath).toLowerCase();
  // Link-resolved jobs name their output from the video title instead of the
  // temp file's generated name; sanitize defensively either way.
  const baseName = job.outputBaseName
    ? String(job.outputBaseName).replace(/[\\/:*?"<>|\x00-\x1f]/g, '_').trim().slice(0, 120) || path.basename(inputPath, path.extname(inputPath))
    : path.basename(inputPath, path.extname(inputPath));
  const targetPath = path.join(outputDir, `${baseName}.${format}`);
  const ffmpegOpts = { format, quality, signal, ffmpegBin, ffprobeBin, onProgress: ({ percent }) => onProgress({ stage: 'encode', percent }) };
  const finish = (outputPath, reencoded) => ({ outputPath, format, durationMs: Date.now() - started, reencoded });

  // Path 1: plain audio. Same container → straight copy (never lossy
  // re-encode an mp3 into an mp3); `.m4s` (DASH fMP4) is remuxed to `.m4a`
  // losslessly via `-c:a copy` when target is m4a, else transcoded.
  if (!decoders.pickDecoder(inputPath) && PLAIN_AUDIO_EXTS.has(ext)) {
    if (ext === '.m4s' && format === 'm4a') {
      await ffmpeg.run(inputPath, targetPath, { ...ffmpegOpts, copyAudio: true });
      return finish(targetPath, false);
    }
    if (ext.slice(1) === format) {
      if (path.resolve(inputPath) !== path.resolve(targetPath)) fs.copyFileSync(inputPath, targetPath);
      return finish(targetPath, false);
    }
    await ffmpeg.run(inputPath, targetPath, ffmpegOpts);
    return finish(targetPath, true);
  }

  // Path 2: encrypted audio.
  if (!decoders.pickDecoder(inputPath)) {
    throw new Error(`No decoder for file: ${path.basename(inputPath)} (unsupported format: ${ext})`);
  }
  onProgress({ stage: 'decrypt', percent: null });
  let decoded;
  try {
    decoded = await decodeInWorker(inputPath, outputDir, decodeOpts, signal);
  } catch (e) {
    if (e.message === 'aborted') throw e;
    throw new Error(`Decryption failed: ${e.message}`);
  }
  const decryptedPath = decoded.outputPath;
  let coverPath = decoded.coverPath || null;
  let fetchedCoverPath = null;
  const tags = decoded.tags || null;
  const decryptedExt = path.extname(decryptedPath).slice(1).toLowerCase();

  let lrc = null;
  if (ncmLyricsEnabled !== false && decoded.musicId) {
    try {
      lrc = await resolveLrc({
        musicId: decoded.musicId,
        enabled: ncmLyricsEnabled !== false,
        signal,
        extraRootDir: ncmLyricsDir,
        fetchJson,
        listRoots,
      });
    } catch (error) {
      if (signal?.aborted) throw new Error('aborted');
      lrc = null;
    }
  }
  if (!lrc && ncmLyricsEnabled !== false) {
    const companionLrc = inputPath.replace(/\.[^./]+$/, '') + '.lrc';
    const companionKrc = inputPath.replace(/\.[^./]+$/, '') + '.krc';
    if (fs.existsSync(companionLrc)) {
      try { lrc = fs.readFileSync(companionLrc, 'utf8'); } catch {}
    } else if (fs.existsSync(companionKrc)) {
      try {
        const krcBytes = fs.readFileSync(companionKrc);
        const { decodeKrcToLrc } = require('./krc-decoder');
        lrc = decodeKrcToLrc(krcBytes);
      } catch {}
    }
  }
  let probedDurationSec = null;
  const ensureDuration = async () => {
    if (probedDurationSec !== null) return probedDurationSec;
    try {
      probedDurationSec = await ffmpeg.probeDuration(decryptedPath, { ffprobeBin, signal });
    } catch (err) {
      if (err.message === 'aborted') throw err;
      probedDurationSec = 0;
    }
    return probedDurationSec;
  };
  const artistStr = tags && tags.artist
    ? (Array.isArray(tags.artist) ? tags.artist.map((a) => (Array.isArray(a) ? a[0] : a)).join('/') : String(tags.artist))
    : '';
  const threshold = Number.isFinite(Number(lyricMatchThreshold)) ? Number(lyricMatchThreshold) : undefined;

  if (!lrc && ncmLyricsEnabled !== false && tags && tags.title) {
    // Legacy injected kugouFetch test seam stays intact when provided.
    if (kugouFetch) {
      try {
        const durationSec = await ensureDuration();
        lrc = await kugouLyric.fetchKugouLyricByTags(
          { title: tags.title, artist: artistStr, durationSec },
          { signal, fetchImpl: kugouFetch },
        );
      } catch (error) {
        if (signal?.aborted) throw new Error('aborted');
        lrc = null;
      }
    } else {
      try {
        const durationSec = await ensureDuration();
        const hit = await multiSourceMeta.resolveMultiSourceLyric(
          { title: tags.title, artist: artistStr, filename: path.basename(inputPath), durationSec },
          { signal, threshold, neteaseFetch: multiSourceFetch?.netease, kugouFetch: multiSourceFetch?.kugou, qqFetch: multiSourceFetch?.qq },
        );
        if (hit?.lrc) lrc = hit.lrc;
      } catch (error) {
        if (signal?.aborted) throw new Error('aborted');
        lrc = null;
      }
    }
  } else if (!lrc && ncmLyricsEnabled !== false && !kugouFetch && (!tags || !tags.title)) {
    // No tags exposed by decoder (e.g. QMC/KGM/KWM/KGG/UC): fuzzy-match from filename + duration.
    try {
      const durationSec = await ensureDuration();
      const hit = await multiSourceMeta.resolveMultiSourceLyric(
        { filename: path.basename(inputPath), durationSec },
        { signal, threshold, neteaseFetch: multiSourceFetch?.netease, kugouFetch: multiSourceFetch?.kugou, qqFetch: multiSourceFetch?.qq },
      );
      if (hit?.lrc) lrc = hit.lrc;
    } catch (error) {
      if (signal?.aborted) throw new Error('aborted');
      lrc = null;
    }
  }

  // Online album cover fallback (only when decoder provided no embedded cover).
  if (!coverPath && onlineCoverEnabled === true && ffmpeg.COVER_CAPABLE.has(format)) {
    try {
      const durationSec = await ensureDuration();
      const coverHit = await multiSourceMeta.resolveMultiSourceCover(
        { musicId: decoded.musicId, title: tags?.title, artist: artistStr, filename: path.basename(inputPath), durationSec },
        decryptedPath + '.online-cover',
        {
          signal, threshold,
          neteaseFetch: multiSourceFetch?.netease,
          kugouFetch: multiSourceFetch?.kugou,
          qqFetch: multiSourceFetch?.qq,
          downloadImage: multiSourceFetch?.downloadImage,
        },
      );
      if (coverHit?.coverPath) {
        coverPath = coverHit.coverPath;
        fetchedCoverPath = coverHit.coverPath;
      }
    } catch (error) {
      if (signal?.aborted) throw new Error('aborted');
    }
  }
  if (signal?.aborted) throw new Error('aborted');

  let metadataFile = null;
  if (lrc && EMBED_LYRICS_FORMATS.has(format)) {
    metadataFile = decryptedPath + '.ffmetadata';
    try {
      let existingTags = {};
      try {
        existingTags = await ffmpeg.probeTags(decryptedPath, { ffprobeBin, signal });
      } catch (err) {
        if (err.message === 'aborted') throw err;
        existingTags = {};
      }
      // `-map_metadata <idx>` replaces input 0's container tags with the
      // FFMETADATA1 file, so merge probed tags first and let explicit decoder
      // tags override case-insensitively before setting lyrics.
      const merged = { ...existingTags };
      const overrideKeys = new Set(
        Object.keys(tags || {})
          .filter((k) => tags[k] !== undefined && tags[k] !== null && String(tags[k]).length > 0)
          .map((k) => k.toLowerCase()),
      );
      overrideKeys.add('lyrics');
      for (const k of Object.keys(merged)) {
        if (overrideKeys.has(k.toLowerCase())) delete merged[k];
      }
      writeFfmetadata(metadataFile, { ...merged, ...(tags || {}), lyrics: lrc });
    } catch (err) {
      safeUnlink(metadataFile);
      if (err.message === 'aborted') throw err;
      metadataFile = null;
    }
  }
  const metaKw = metadataFile ? { metadataFile } : { metadata: tags };

  const finishEncrypted = (outputPath, reencoded) => {
    maybeWriteLrc(outputPath, lrc);
    return finish(outputPath, reencoded);
  };

  try {
    if (decryptedExt === format) {
      // Already the wanted container. If the decoder gave us tags or a cover,
      // re-mux with `-c:a copy` so they get embedded losslessly. Return tmpOut
      // directly instead of overwriting decryptedPath (avoids Windows EPERM/EBUSY races).
      if (!tags && !coverPath && !metadataFile) return finishEncrypted(decryptedPath, false);
      const tmpOut = decryptedPath.replace(/\.[^.]+$/, '') + `.tagged.${format}`;
      try {
        await ffmpeg.run(decryptedPath, tmpOut, { ...ffmpegOpts, copyAudio: true, coverPath, ...metaKw });
        safeUnlink(decryptedPath);
        return finishEncrypted(tmpOut, false);
      } catch (e) {
        safeUnlink(tmpOut);
        if (e.message === 'aborted') throw e;
        if (metadataFile) {
          // Embed is best-effort: retry the remux without the lyrics file.
          try {
            await ffmpeg.run(decryptedPath, tmpOut, { ...ffmpegOpts, copyAudio: true, coverPath, metadata: tags });
            safeUnlink(decryptedPath);
            return finishEncrypted(tmpOut, false);
          } catch (e2) {
            safeUnlink(tmpOut);
            if (e2.message === 'aborted') throw e2;
            // Tagging is best-effort: keep the untagged decrypted file.
          }
        }
        // Tagging is best-effort: keep the untagged decrypted file.
      }
      return finishEncrypted(decryptedPath, false);
    }

    // ffmpeg refuses to read and write the same path, and stripping the
    // extension could collide with the decrypted intermediate — use a
    // distinct suffix when that happens.
    let ffmpegOut = decryptedPath.replace(/\.[^.]+$/, '') + `.${format}`;
    if (ffmpegOut === decryptedPath) ffmpegOut = decryptedPath.replace(/\.[^.]+$/, '') + `.converted.${format}`;
    try {
      await ffmpeg.run(decryptedPath, ffmpegOut, { ...ffmpegOpts, coverPath, ...metaKw });
    } catch (e) {
      if (e.message === 'aborted') throw e;
      if (!metadataFile) throw e;
      // Embed is best-effort: retry the transcode without the lyrics file.
      safeUnlink(ffmpegOut);
      await ffmpeg.run(decryptedPath, ffmpegOut, { ...ffmpegOpts, coverPath, metadata: tags });
    }
    safeUnlink(decryptedPath);
    return finishEncrypted(ffmpegOut, true);
  } catch (e) {
    if (e.message === 'aborted') safeUnlink(decryptedPath);
    throw e;
  } finally {
    safeUnlink(coverPath);
    if (fetchedCoverPath && fetchedCoverPath !== coverPath) safeUnlink(fetchedCoverPath);
    safeUnlink(metadataFile);
  }
}

/**
 * Run `tasks` (functions returning promises) with at most `limit` in flight.
 * Resolves with the results in input order.
 */
async function parallelLimit(limit, tasks) {
  const executing = new Set();
  const results = [];
  for (const task of tasks) {
    const p = Promise.resolve().then(() => task());
    results.push(p);
    // Swallow rejections here so Promise.race never throws; Promise.all(results) still surfaces them.
    const e = p.then(() => executing.delete(e), () => executing.delete(e));
    executing.add(e);
    if (executing.size >= limit) await Promise.race(executing);
  }
  return Promise.all(results);
}

module.exports = { convertOne, parallelLimit, PLAIN_AUDIO_EXTS };
