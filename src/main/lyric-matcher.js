'use strict';

/**
 * Pure fuzzy track matcher for online lyrics and album cover lookup.
 *
 * Designed to be conservative ("better missing than wrong"): live probes
 * against NetEase/KuGou showed top keyword hits are frequently covers,
 * remixes, or DJ edits. Scoring combines normalized title similarity,
 * artist similarity, and duration closeness, with penalties for unrequested
 * variant tags (live / remix / cover / dj / 治愈版 / 伴奏).
 */

const DEFAULT_THRESHOLD = 0.72;

const NOISE_BRACKET_RE = /[\(\[（【《](?:hq|sq|hires|hi-res|lossless|flac|mp3|320k|128k|无损|高品质|试听|官方版|原版|正式版|歌词版)[\)\]）】》]/gi;
const VARIANT_TOKENS = ['live', '现场', 'remix', 'dj', '翻唱', '伴奏', 'instrumental', 'karaoke', '治愈版', '变速', '慢摇', '钢琴版', '纯音乐', 'cover', 'demo'];

function normalizeText(value) {
  return String(value || '')
    .toLowerCase()
    .replace(NOISE_BRACKET_RE, ' ')
    .replace(/[\u2018\u2019'`]/g, "'")
    .replace(/[·•.,!?，。！？；;：:\-—–_/\\()\[\]{}（）【】《》"“”]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

/**
 * Best-effort parse of "Artist - Title" or bare "Title" from a filename.
 */
function parseFilenameQuery(filename) {
  const stem = String(filename || '')
    .replace(/^.*[\\/]/, '')
    .replace(/\.(kgg\.flac|[^.]+)$/i, '')
    .replace(NOISE_BRACKET_RE, ' ')
    .replace(/\s+/g, ' ')
    .trim();
  if (!stem) return { title: '', artist: '' };
  const sepMatch = /^(.+?)\s[-–—]\s(.+)$/.exec(stem);
  if (sepMatch) {
    return { artist: sepMatch[1].trim(), title: sepMatch[2].trim() };
  }
  return { title: stem, artist: '' };
}

function diceSimilarity(aRaw, bRaw) {
  const a = normalizeText(aRaw).replace(/\s+/g, '');
  const b = normalizeText(bRaw).replace(/\s+/g, '');
  if (!a || !b) return 0;
  if (a === b) return 1;
  if (a.length === 1 || b.length === 1) return a.includes(b) || b.includes(a) ? 0.5 : 0;

  const bigramsA = new Map();
  for (let i = 0; i < a.length - 1; i++) {
    const bg = a.slice(i, i + 2);
    bigramsA.set(bg, (bigramsA.get(bg) || 0) + 1);
  }
  let overlap = 0;
  for (let i = 0; i < b.length - 1; i++) {
    const bg = b.slice(i, i + 2);
    const count = bigramsA.get(bg) || 0;
    if (count > 0) {
      overlap++;
      bigramsA.set(bg, count - 1);
    }
  }
  return (2 * overlap) / (a.length - 1 + (b.length - 1));
}

function variantPenalty(queryTitle, candTitle) {
  const q = normalizeText(queryTitle);
  const c = normalizeText(candTitle);
  for (const token of VARIANT_TOKENS) {
    if (c.includes(token) && !q.includes(token)) {
      return 0.25;
    }
  }
  return 0;
}

function durationScore(queryDurationSec, candDurationSec) {
  const q = Number(queryDurationSec);
  const c = Number(candDurationSec);
  if (!Number.isFinite(q) || q <= 0 || !Number.isFinite(c) || c <= 0) return null;
  const diff = Math.abs(q - c);
  if (diff <= 2) return 1;
  if (diff <= 5) return 0.9;
  if (diff <= 10) return 0.7;
  if (diff <= 20) return 0.35;
  return 0;
}

/**
 * Score a candidate `{ title, artist, durationSec }` against a query.
 * Also considers swapped `artist - title` when `query.swappedAllowed !== false`.
 */
function scoreCandidate(query, candidate) {
  const qTitle = query.title || '';
  const qArtist = query.artist || '';
  const cTitle = candidate.title || '';
  const cArtist = candidate.artist || '';

  let titleSim = diceSimilarity(qTitle, cTitle);
  let artistSim = qArtist && cArtist ? diceSimilarity(qArtist, cArtist) : null;

  // Handle "Title - Artist" filenames gracefully.
  if (qArtist && query.swappedAllowed !== false) {
    const swapTitleSim = diceSimilarity(qArtist, cTitle);
    const swapArtistSim = cArtist ? diceSimilarity(qTitle, cArtist) : 0;
    if (swapTitleSim * 0.6 + swapArtistSim * 0.4 > titleSim * 0.6 + (artistSim || 0) * 0.4) {
      titleSim = swapTitleSim;
      artistSim = swapArtistSim;
    }
  }

  // When query had only a title like "稻香 周杰伦", allow partial containment bonus against combined string.
  if (!qArtist && cArtist) {
    const combined = normalizeText(`${cTitle} ${cArtist}`);
    const qNorm = normalizeText(qTitle);
    if (qNorm && qNorm.includes(normalizeText(cTitle)) && qNorm.includes(normalizeText(cArtist))) {
      titleSim = Math.max(titleSim, 0.95);
      artistSim = 0.95;
    } else if (combined) {
      const combSim = diceSimilarity(qTitle, `${cTitle} ${cArtist}`);
      titleSim = Math.max(titleSim, combSim);
    }
  }

  const durSim = durationScore(query.durationSec, candidate.durationSec);
  // Hard duration gate: if both durations are known and differ by >20s, never attach mismatched lyrics/covers.
  if (durSim === 0) return 0;
  let weightedSum = titleSim * 0.55;
  let weightTotal = 0.55;
  if (artistSim !== null) {
    weightedSum += artistSim * 0.25;
    weightTotal += 0.25;
  }
  if (durSim !== null) {
    weightedSum += durSim * 0.20;
    weightTotal += 0.20;
  }

  let score = weightTotal > 0 ? weightedSum / weightTotal : 0;
  score -= variantPenalty(qTitle, cTitle);
  return Math.max(0, Math.min(1, score));
}

function pickBestCandidate(query, candidates, threshold = DEFAULT_THRESHOLD) {
  if (!Array.isArray(candidates) || candidates.length === 0) return null;
  let best = null;
  let bestScore = -1;
  for (const cand of candidates) {
    const s = scoreCandidate(query, cand);
    if (s > bestScore) {
      bestScore = s;
      best = cand;
    }
  }
  if (!best || bestScore < threshold) return null;
  return { candidate: best, score: bestScore };
}

module.exports = {
  DEFAULT_THRESHOLD,
  normalizeText,
  parseFilenameQuery,
  diceSimilarity,
  scoreCandidate,
  pickBestCandidate,
};
