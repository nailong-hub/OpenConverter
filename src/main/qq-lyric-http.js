'use strict';

/**
 * QQ Music public lyrics & cover HTTP client.
 *
 * Verified live on 2026-12-20:
 *   - Search: `https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg?key=<kw>&format=json`
 *     (HTTP 200; returns `data.song.itemlist[{ id, mid, name, singer }]`).
 *   - Detail: `https://c.y.qq.com/v8/fcg-bin/fcg_play_single_song.fcg?songmid=<mid>&format=json`
 *     (HTTP 200; returns `data[0].interval`, `data[0].album.mid` — case-sensitive!).
 *   - Lyric : `https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid=<mid>&format=json&nobase64=1`
 *     (HTTP 200 with `Referer: https://y.qq.com/`; returns `lyric` + optional `trans`).
 *   - Cover : `https://y.gtimg.cn/music/photo_new/T002R500x500M000<albumMid>.jpg` (HTTP 200).
 *
 * Verified DEAD / empty (do NOT use):
 *   - `c.y.qq.com/soso/fcgi-bin/client_search_cp` (HTTP 500)
 *   - anonymous `DoSearchForQQMusicDesktop` on `musicu.fcg` (returns empty `song.list`)
 */

const { defaultFetchImpl } = require('./netease-lyric-http');

const DEFAULT_TIMEOUT = 15000;
const QQ_HEADERS = {
  'User-Agent': 'Mozilla/5.0',
  Referer: 'https://y.qq.com/',
};

function qqCoverUrl(albumMid) {
  const mid = String(albumMid || '').trim();
  if (!mid) return null;
  return `https://y.gtimg.cn/music/photo_new/T002R500x500M000${encodeURIComponent(mid)}.jpg`;
}

async function searchQqSongs(keyword, opts = {}) {
  const kw = String(keyword || '').trim();
  if (!kw) return [];
  const fetchImpl = opts.fetchImpl || defaultFetchImpl;
  const url = `https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg?key=${encodeURIComponent(kw)}&format=json`;
  try {
    const res = await fetchImpl(url, { headers: QQ_HEADERS, timeoutMs: opts.timeoutMs || DEFAULT_TIMEOUT, signal: opts.signal });
    if (!res || res.status < 200 || res.status > 299 || !res.body) return [];
    const data = JSON.parse(res.body);
    const items = data?.data?.song?.itemlist;
    if (data?.code !== 0 || !Array.isArray(items)) return [];
    return items.map((item) => ({
      id: item.id || null,
      mid: item.mid || '',
      title: String(item.name || ''),
      artist: String(item.singer || ''),
      durationSec: null,
      albumMid: null,
    })).filter((x) => x.mid);
  } catch (err) {
    if (opts.signal?.aborted) throw new Error('aborted');
    return [];
  }
}

async function fetchQqSongDetail(songmid, opts = {}) {
  const mid = String(songmid || '').trim();
  if (!mid) return null;
  const fetchImpl = opts.fetchImpl || defaultFetchImpl;
  const url = `https://c.y.qq.com/v8/fcg-bin/fcg_play_single_song.fcg?songmid=${encodeURIComponent(mid)}&format=json`;
  try {
    const res = await fetchImpl(url, { headers: QQ_HEADERS, timeoutMs: opts.timeoutMs || DEFAULT_TIMEOUT, signal: opts.signal });
    if (!res || res.status < 200 || res.status > 299 || !res.body) return null;
    const data = JSON.parse(res.body);
    const item = data?.data?.[0];
    if (!item) return null;
    const albumMid = item.album?.mid || null;
    return {
      mid,
      title: item.name || '',
      artist: Array.isArray(item.singer) ? item.singer.map((s) => s.name).filter(Boolean).join('/') : '',
      durationSec: Number(item.interval) || null,
      albumMid,
      coverUrl: qqCoverUrl(albumMid),
    };
  } catch (err) {
    if (opts.signal?.aborted) throw new Error('aborted');
    return null;
  }
}

async function fetchQqLyricByMid(songmid, opts = {}) {
  const mid = String(songmid || '').trim();
  if (!mid) return null;
  const fetchImpl = opts.fetchImpl || defaultFetchImpl;
  const url = `https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid=${encodeURIComponent(mid)}&format=json&nobase64=1`;
  try {
    const res = await fetchImpl(url, { headers: QQ_HEADERS, timeoutMs: opts.timeoutMs || DEFAULT_TIMEOUT, signal: opts.signal });
    if (!res || res.status < 200 || res.status > 299 || !res.body) return null;
    const data = JSON.parse(res.body);
    if (data?.retcode !== 0 || !data.lyric) return null;
    const lyric = String(data.lyric).trim();
    if (!lyric) return null;
    return lyric;
  } catch (err) {
    if (opts.signal?.aborted) throw new Error('aborted');
    return null;
  }
}

module.exports = {
  QQ_HEADERS,
  qqCoverUrl,
  searchQqSongs,
  fetchQqSongDetail,
  fetchQqLyricByMid,
};
