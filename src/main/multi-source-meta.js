'use strict';

/**
 * Multi-source online lyrics + album cover resolver (NetEase -> KuGou -> QQ).
 *
 * Uses only live-verified public endpoints with conservative fuzzy matching
 * (`lyric-matcher.js`, default threshold 0.72) so mismatches are rejected
 * rather than writing wrong lyrics/artwork into user files.
 *
 * Compliance boundary: queries use only song title/artist/duration metadata
 * directly against the corresponding platform; no audio is uploaded and no
 * user credentials are sent.
 */

const fs = require('node:fs');
const http = require('node:http');
const https = require('node:https');
const { URL } = require('node:url');
const { getNeteaseLyricJson, defaultFetchImpl } = require('./netease-lyric-http');
const { toLrc } = require('./netease-lyric-parser');
const kugou = require('./kugou-lyric-http');
const qq = require('./qq-lyric-http');
const { DEFAULT_THRESHOLD, parseFilenameQuery, pickBestCandidate } = require('./lyric-matcher');

const MAX_COVER_BYTES = 5 * 1024 * 1024;
const NCM_HEADERS = { 'User-Agent': 'Mozilla/5.0', Referer: 'https://music.163.com/' };

async function searchNeteaseSongs(keyword, opts = {}) {
  const kw = String(keyword || '').trim();
  if (!kw) return [];
  const fetchImpl = opts.fetchImpl || defaultFetchImpl;
  const url = `https://music.163.com/api/search/get?s=${encodeURIComponent(kw)}&type=1&limit=5`;
  try {
    const res = await fetchImpl(url, { headers: NCM_HEADERS, timeoutMs: opts.timeoutMs || 15000, signal: opts.signal });
    if (!res || res.status < 200 || res.status > 299 || !res.body) return [];
    const data = JSON.parse(res.body);
    const songs = data?.result?.songs;
    if (!Array.isArray(songs)) return [];
    return songs.map((s) => ({
      id: String(s.id || ''),
      title: String(s.name || ''),
      artist: Array.isArray(s.artists) ? s.artists.map((a) => a.name).filter(Boolean).join('/') : '',
      durationSec: Number(s.duration) > 0 ? Number(s.duration) / 1000 : null,
    })).filter((x) => x.id);
  } catch (err) {
    if (opts.signal?.aborted) throw new Error('aborted');
    return [];
  }
}

async function fetchNeteaseCoverUrl(musicId, opts = {}) {
  const id = String(musicId || '').trim();
  if (!id) return null;
  const fetchImpl = opts.fetchImpl || defaultFetchImpl;
  const url = `https://music.163.com/api/song/detail/?id=${encodeURIComponent(id)}&ids=%5B${encodeURIComponent(id)}%5D`;
  try {
    const res = await fetchImpl(url, { headers: NCM_HEADERS, timeoutMs: opts.timeoutMs || 15000, signal: opts.signal });
    if (!res || res.status < 200 || res.status > 299 || !res.body) return null;
    const data = JSON.parse(res.body);
    const picUrl = data?.songs?.[0]?.album?.picUrl;
    if (!picUrl) return null;
    return `${String(picUrl).replace(/^http:\/\//i, 'https://')}?param=500y500`;
  } catch (err) {
    if (opts.signal?.aborted) throw new Error('aborted');
    return null;
  }
}

function defaultDownloadImage(url, { headers, timeoutMs = 15000, signal } = {}) {
  return new Promise((resolve, reject) => {
    const u = new URL(url);
    const lib = u.protocol === 'https:' ? https : http;
    const req = lib.request(u, { method: 'GET', headers, signal }, (res) => {
      if ((res.statusCode || 0) < 200 || (res.statusCode || 0) > 299) {
        res.resume();
        resolve(null);
        return;
      }
      const chunks = [];
      let total = 0;
      res.on('data', (c) => {
        total += c.length;
        if (total > MAX_COVER_BYTES) { req.destroy(new Error('cover_too_large')); return; }
        chunks.push(c);
      });
      res.on('end', () => resolve(Buffer.concat(chunks)));
    });
    req.setTimeout(timeoutMs, () => req.destroy(new Error('timeout')));
    req.on('error', reject);
    req.end();
  });
}

function sniffImageExt(buf) {
  if (!Buffer.isBuffer(buf) || buf.length < 4) return null;
  if (buf[0] === 0xff && buf[1] === 0xd8 && buf[2] === 0xff) return 'jpg';
  if (buf[0] === 0x89 && buf[1] === 0x50 && buf[2] === 0x4e && buf[3] === 0x47) return 'png';
  return null;
}

function buildQuery({ title, artist, filename, durationSec }) {
  const fromName = (!title || !artist) ? parseFilenameQuery(filename) : { title: '', artist: '' };
  return {
    title: String(title || fromName.title || '').trim(),
    artist: String(artist || fromName.artist || '').trim(),
    durationSec: Number.isFinite(Number(durationSec)) && Number(durationSec) > 0 ? Number(durationSec) : null,
  };
}

/**
 * Resolve lyrics from NetEase -> KuGou (song_search_v2 + hash) -> QQ (smartbox).
 * Returns `{ lrc, source }` or `null`.
 */
async function resolveMultiSourceLyric(meta = {}, opts = {}) {
  const threshold = Number.isFinite(opts.threshold) ? opts.threshold : DEFAULT_THRESHOLD;
  const query = buildQuery(meta);
  const keyword = [query.title, query.artist].filter(Boolean).join(' ');
  if (!keyword) return null;

  const neteaseFetch = opts.neteaseFetch;
  const kugouFetch = opts.kugouFetch;
  const qqFetch = opts.qqFetch;

  // 1. NetEase search + lyric
  const ncmSongs = await searchNeteaseSongs(keyword, { fetchImpl: neteaseFetch, signal: opts.signal });
  const ncmHit = pickBestCandidate(query, ncmSongs, threshold);
  if (ncmHit) {
    const json = await getNeteaseLyricJson(ncmHit.candidate.id, { fetchImpl: neteaseFetch, signal: opts.signal });
    const lrc = toLrc(json);
    if (lrc) return { lrc, source: 'netease', score: ncmHit.score, id: ncmHit.candidate.id };
  }

  // 2. KuGou song_search_v2 -> hash -> lyrics.kugou.com
  const kgSongs = await kugou.searchKugouSongsByKeyword(keyword, { fetchImpl: kugouFetch, signal: opts.signal });
  const kgHit = pickBestCandidate(query, kgSongs, threshold);
  if (kgHit && kgHit.candidate.hash) {
    const lrc = await kugou.fetchKugouLyricByHash(kgHit.candidate.hash, { fetchImpl: kugouFetch, signal: opts.signal });
    if (lrc) return { lrc, source: 'kugou', score: kgHit.score, coverUrl: kgHit.candidate.coverUrl };
  }

  // 3. QQ smartbox -> detail (for duration check) -> lyric
  const qqSongs = await qq.searchQqSongs(keyword, { fetchImpl: qqFetch, signal: opts.signal });
  // Enrich top 3 candidates with duration/albumMid for reliable duration gating.
  const enrichedQq = [];
  for (const cand of qqSongs.slice(0, 3)) {
    const detail = await qq.fetchQqSongDetail(cand.mid, { fetchImpl: qqFetch, signal: opts.signal });
    enrichedQq.push({ ...cand, durationSec: detail?.durationSec ?? null, coverUrl: detail?.coverUrl ?? null });
  }
  const qqHit = pickBestCandidate(query, enrichedQq, threshold);
  if (qqHit) {
    const rawLrc = await qq.fetchQqLyricByMid(qqHit.candidate.mid, { fetchImpl: qqFetch, signal: opts.signal });
    const lrc = rawLrc ? (toLrc(rawLrc) || rawLrc) : null;
    if (lrc) return { lrc, source: 'qq', score: qqHit.score, coverUrl: qqHit.candidate.coverUrl };
  }

  return null;
}

/**
 * Resolve & download album cover art (NetEase -> KuGou -> QQ) to `destBase.<ext>`.
 * Returns `{ coverPath, source }` or `null`.
 */
async function resolveMultiSourceCover(meta = {}, destBase, opts = {}) {
  const threshold = Number.isFinite(opts.threshold) ? opts.threshold : DEFAULT_THRESHOLD;
  const query = buildQuery(meta);
  const keyword = [query.title, query.artist].filter(Boolean).join(' ');
  const downloadImg = opts.downloadImage || defaultDownloadImage;

  const trySave = async (url, headers, source) => {
    if (!url) return null;
    try {
      const buf = await downloadImg(url, { headers, signal: opts.signal });
      const ext = sniffImageExt(buf);
      if (!ext) return null;
      const outPath = `${destBase}.${ext}`;
      fs.writeFileSync(outPath, buf);
      return { coverPath: outPath, source };
    } catch (err) {
      if (opts.signal?.aborted) throw new Error('aborted');
      return null;
    }
  };

  if (meta.musicId) {
    const directUrl = await fetchNeteaseCoverUrl(meta.musicId, { fetchImpl: opts.neteaseFetch, signal: opts.signal });
    const saved = await trySave(directUrl, NCM_HEADERS, 'netease');
    if (saved) return saved;
  }

  if (!keyword) return null;

  const ncmSongs = await searchNeteaseSongs(keyword, { fetchImpl: opts.neteaseFetch, signal: opts.signal });
  const ncmHit = pickBestCandidate(query, ncmSongs, threshold);
  if (ncmHit) {
    const picUrl = await fetchNeteaseCoverUrl(ncmHit.candidate.id, { fetchImpl: opts.neteaseFetch, signal: opts.signal });
    const saved = await trySave(picUrl, NCM_HEADERS, 'netease');
    if (saved) return saved;
  }

  const kgSongs = await kugou.searchKugouSongsByKeyword(keyword, { fetchImpl: opts.kugouFetch, signal: opts.signal });
  const kgHit = pickBestCandidate(query, kgSongs, threshold);
  if (kgHit?.candidate?.coverUrl) {
    const saved = await trySave(kgHit.candidate.coverUrl, { 'User-Agent': 'Mozilla/5.0' }, 'kugou');
    if (saved) return saved;
  }

  const qqSongs = await qq.searchQqSongs(keyword, { fetchImpl: opts.qqFetch, signal: opts.signal });
  const enrichedQq = [];
  for (const cand of qqSongs.slice(0, 3)) {
    const detail = await qq.fetchQqSongDetail(cand.mid, { fetchImpl: opts.qqFetch, signal: opts.signal });
    enrichedQq.push({ ...cand, durationSec: detail?.durationSec ?? null, coverUrl: detail?.coverUrl ?? null });
  }
  const qqHit = pickBestCandidate(query, enrichedQq, threshold);
  if (qqHit?.candidate?.coverUrl) {
    const saved = await trySave(qqHit.candidate.coverUrl, qq.QQ_HEADERS, 'qq');
    if (saved) return saved;
  }

  return null;
}

module.exports = {
  searchNeteaseSongs,
  fetchNeteaseCoverUrl,
  sniffImageExt,
  buildQuery,
  resolveMultiSourceLyric,
  resolveMultiSourceCover,
  MAX_COVER_BYTES,
};
