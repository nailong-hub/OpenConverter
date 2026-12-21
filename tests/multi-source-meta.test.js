'use strict';

const { test } = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const matcher = require('../src/main/lyric-matcher');
const multi = require('../src/main/multi-source-meta');
const neteaseHttp = require('../src/main/netease-lyric-http');

test('netease-lyric-http exports defaultFetchImpl for multi-source and qq clients', () => {
  assert.strictEqual(typeof neteaseHttp.defaultFetchImpl, 'function');
});

test('lyric-matcher: parses filenames, swaps artist/title, rejects unrequested variants', () => {
  assert.deepStrictEqual(matcher.parseFilenameQuery('周杰伦 - 稻香 (HQ).kgg.flac'), {
    artist: '周杰伦',
    title: '稻香',
  });
  assert.deepStrictEqual(matcher.parseFilenameQuery('晴天 [无损].mflac'), {
    artist: '',
    title: '晴天',
  });

  // Live probe regression: NetEase returned 治愈版 / wrong cover before official track.
  const query = { title: '稻香', artist: '周杰伦', durationSec: 223 };
  const badHits = [
    { id: '1', title: '稻香 (治愈版)', artist: '翻唱歌手', durationSec: 220 },
    { id: '2', title: '稻香 Live', artist: '周杰伦', durationSec: 230 },
  ];
  assert.strictEqual(matcher.pickBestCandidate(query, badHits, 0.72), null);

  // Swapped artist/title still matches official track.
  const swapped = matcher.pickBestCandidate(
    { title: '周杰伦', artist: '稻香', durationSec: 223 },
    [
      { id: '1', title: '稻香 (治愈版)', artist: '翻唱歌手', durationSec: 220 },
      { id: '3', title: '稻香', artist: '周杰伦', durationSec: 223 },
    ],
    0.72,
  );
  assert.strictEqual(swapped.candidate.id, '3');

  // Strict threshold rejects duration mismatch.
  assert.strictEqual(
    matcher.pickBestCandidate(query, [{ id: '4', title: '稻香', artist: '周杰伦', durationSec: 120 }], 0.85),
    null,
  );
  // Hard duration gate rejects bare title-only short clip even at default threshold (e.g. "song.qmc0" 2s vs 259s).
  assert.strictEqual(
    matcher.scoreCandidate(
      { title: 'song', artist: '', durationSec: 2 },
      { id: '10000001', title: 'Song', artist: 'Demo Artist', durationSec: 259.693 },
    ),
    0,
  );
  assert.strictEqual(
    matcher.pickBestCandidate(
      { title: 'song', artist: '', durationSec: 2 },
      [{ id: '10000001', title: 'Song', artist: 'Demo Artist', durationSec: 259.693 }],
      0.72,
    ),
    null,
  );
});

test('multi-source-meta: falls back NetEase -> KuGou (song_search_v2+hash) -> QQ (smartbox+detail)', async () => {
  const meta = { title: '晴天', artist: '周杰伦', durationSec: 269 };

  // 1. NetEase rejects bad hit -> KuGou succeeds via song_search_v2 + hash
  const kgB64 = Buffer.from('[00:00.00]故事的小黄花', 'utf8').toString('base64');
  const viaKugou = await multi.resolveMultiSourceLyric(meta, {
    neteaseFetch: async () => ({
      status: 200,
      body: JSON.stringify({ result: { songs: [{ id: 1, name: '晴天 (DJ版)', artists: [{ name: 'Remix' }], duration: 269000 }] } }),
    }),
    kugouFetch: async (url) => {
      if (url.includes('song_search_v2')) {
        return {
          status: 200,
          body: JSON.stringify({
            status: 1,
            data: { lists: [{ FileHash: 'ABC123', SongName: '晴天', SingerName: '周杰伦', Duration: 269, Image: 'http://imge.kugou.com/{size}/a.jpg' }] },
          }),
        };
      }
      if (url.includes('lyrics.kugou.com/search') && url.includes('hash=ABC123')) {
        return { status: 200, body: JSON.stringify({ status: 200, candidates: [{ id: '99', accesskey: 'ak' }] }) };
      }
      if (url.includes('lyrics.kugou.com/download')) {
        return { status: 200, body: JSON.stringify({ status: 200, content: kgB64 }) };
      }
      return { status: 404, body: '' };
    },
    qqFetch: async () => { throw new Error('should not hit QQ when KuGou matched'); },
  });
  assert.strictEqual(viaKugou.source, 'kugou');
  assert.match(viaKugou.lrc, /故事的小黄花/);
  assert.strictEqual(viaKugou.coverUrl, 'https://imge.kugou.com/400/a.jpg');

  // 2. NetEase empty & KuGou empty -> QQ smartbox + detail + lyric succeeds
  const viaQq = await multi.resolveMultiSourceLyric(meta, {
    neteaseFetch: async () => ({ status: 200, body: JSON.stringify({ result: { songs: [] } }) }),
    kugouFetch: async () => ({ status: 200, body: JSON.stringify({ status: 1, data: { lists: [] } }) }),
    qqFetch: async (url) => {
      if (url.includes('smartbox_new.fcg')) {
        return {
          status: 200,
          body: JSON.stringify({ code: 0, data: { song: { itemlist: [{ id: 1, mid: '0039MnYb0qxYhV', name: '晴天', singer: '周杰伦' }] } } }),
        };
      }
      if (url.includes('fcg_play_single_song.fcg')) {
        return {
          status: 200,
          body: JSON.stringify({ data: [{ name: '晴天', singer: [{ name: '周杰伦' }], interval: 269, album: { mid: '000MkMni19ClKG' } }] }),
        };
      }
      if (url.includes('fcg_query_lyric_new.fcg')) {
        return {
          status: 200,
          body: JSON.stringify({ retcode: 0, lyric: '[00:00.00]QQ歌词内容' }),
        };
      }
      return { status: 404, body: '' };
    },
  });
  assert.strictEqual(viaQq.source, 'qq');
  assert.match(viaQq.lrc, /QQ歌词内容/);
  assert.strictEqual(viaQq.coverUrl, 'https://y.gtimg.cn/music/photo_new/T002R500x500M000000MkMni19ClKG.jpg');
});

test('multi-source-meta: cover download checks image magic and rejects invalid bytes', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'oc-cover-'));
  try {
    const pngMagic = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    const saved = await multi.resolveMultiSourceCover(
      { musicId: '123', title: '晴天', artist: '周杰伦', durationSec: 269 },
      path.join(dir, 'cover'),
      {
        neteaseFetch: async (url) => {
          if (url.includes('/api/song/detail/')) {
            return { status: 200, body: JSON.stringify({ songs: [{ album: { picUrl: 'http://p1.music.126.net/x.png' } }] }) };
          }
          return { status: 200, body: JSON.stringify({ result: { songs: [] } }) };
        },
        kugouFetch: async () => ({ status: 200, body: JSON.stringify({ status: 1, data: { lists: [] } }) }),
        qqFetch: async () => ({ status: 200, body: JSON.stringify({ code: 0, data: { song: { itemlist: [] } } }) }),
        downloadImage: async (url) => {
          assert.match(url, /^https:\/\/p1\.music\.126\.net\/x\.png\?param=500y500$/);
          return pngMagic;
        },
      },
    );
    assert.strictEqual(saved.source, 'netease');
    assert.ok(saved.coverPath.endsWith('.png'));

    const rejected = await multi.resolveMultiSourceCover(
      { musicId: '123' },
      path.join(dir, 'bad-cover'),
      {
        neteaseFetch: async () => ({ status: 200, body: JSON.stringify({ songs: [{ album: { picUrl: 'http://p1.music.126.net/x.jpg' } }] }) }),
        downloadImage: async () => Buffer.from('<html>404</html>'),
      },
    );
    assert.strictEqual(rejected, null);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
