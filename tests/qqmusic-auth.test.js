'use strict';

const { test } = require('node:test');
const assert = require('node:assert');
const { extractUinFromCookie, extractGuidFromCookie, parseExtractedCandidates, parseExtractedPayload } = require('../src/main/qqmusic-auth');

test('qqmusic-auth: extracts uin and guid across common key formats', () => {
  assert.strictEqual(extractUinFromCookie('qqmusic_uin=o00123456; qqmusic_key=abcdefghijkl'), '123456');
  assert.strictEqual(extractUinFromCookie('foo=1; uin=o987654321; qqmusic_guid=abcdef12'), '987654321');
  assert.strictEqual(extractUinFromCookie('p_uin=o000424242; qm_keyst=abcdefghijkl'), '424242');
  assert.strictEqual(extractUinFromCookie('ptui_loginuin=777888999; qqmusic_key=abcdefghijkl'), '777888999');
  assert.strictEqual(extractGuidFromCookie('qqmusic_guid=99887766; a=b'), '99887766');
});

test('qqmusic-auth: parseExtractedPayload handles errors and rejects malformed output', () => {
  assert.strictEqual(parseExtractedPayload('ERROR:not_running').code, 'not_running');
  assert.strictEqual(parseExtractedPayload('ERROR:not_found').code, 'not_found');
  assert.strictEqual(parseExtractedPayload('not json garbage').code, 'scan_error');
  assert.strictEqual(parseExtractedPayload(JSON.stringify({ cookie: 'qqmusic_key=; uin=123' })).code, 'not_found');
  assert.strictEqual(parseExtractedPayload(JSON.stringify({ cookie: 'qqmusic_key=abcdefghijkl' })).code, 'uin_missing');

  const ok = parseExtractedPayload(JSON.stringify({
    cookie: 'qqmusic_uin=o0012345; qqmusic_guid=556677; qqmusic_key=abcdefghijkl',
    guid: '',
    uin: '',
  }));
  assert.strictEqual(ok.ok, true);
  assert.strictEqual(ok.source, 'qqmusic_process_memory');
  assert.strictEqual(ok.uin, '12345');
  assert.strictEqual(ok.guid, '556677');

  const multi = parseExtractedCandidates(JSON.stringify({
    candidates: [
      { key: 'W_X_short_fragment_123456', uin: '12345678901', guid: 'guid1' },
      { key: `W_X_${'A'.repeat(156)}`, uin: '12345678901', guid: 'guid1' },
    ],
    uins: ['12345678901'],
    guids: ['guid1'],
  }));
  assert.strictEqual(multi.ok, true);
  assert.strictEqual(multi.candidates.length, 2);
  assert.ok(multi.candidates[0].cookie.includes('A'.repeat(156)), 'longest key must rank first');
});
