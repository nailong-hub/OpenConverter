'use strict';

const { test } = require('node:test');
const assert = require('node:assert');
const { classifyError } = require('../src/main/error-classifier');
const { LinkError } = require('../src/main/link-resolver');

test('classifyError maps all primary failure categories to Chinese without stack traces', () => {
  const cases = [
    ['aborted', 'cancelled'],
    ['检测到 KGG crypto version 7，当前版本暂不支持', 'variant_unsupported'],
    ['This file contains an STag but no embedded key.', 'variant_unsupported'],
    ['QQ 逐字歌词 QRC 格式暂不支持解密', 'variant_unsupported'],
    ['This file was encrypted with a newer QQ Music client (musicex) without an embedded key.', 'auth_required'],
    ['QQ Music VIP Cookie required (or cookie expired).', 'auth_required'],
    ['Missing KGG key for abcdef0123456789; play the track once', 'key_missing'],
    ['No KGG keys imported; import a kgg.key file', 'key_missing'],
    ['No embedded key found in this QMCv2 file.', 'missing_embedded_key'],
    ['No decoder for file: demo.xyz (unsupported format: .xyz)', 'unsupported_format'],
    ['KWM: bad magic, expected "yeelion-kuwo" at offset 0', 'corrupt_file'],
    ['QMCv1 解密失败：解密结果不是可识别的音频流', 'corrupt_file'],
    ['ffmpeg exited 1: Invalid data found\n    at ChildProcess.emit (events.js:1:1)', 'corrupt_file'],
    ['ffmpeg not found (ffmpeg)', 'ffmpeg_error'],
    ['fetch failed ETIMEDOUT', 'network_error'],
    [new LinkError('forbidden', '需要登录或年龄验证'), 'auth_required'],
    [new LinkError('network', '网络失败'), 'network_error'],
  ];

  for (const [input, expectedCode] of cases) {
    const res = classifyError(input);
    assert.strictEqual(res.code, expectedCode, `expected ${expectedCode} for "${input}", got ${res.code}`);
    assert.match(res.message, /[\u4e00-\u9fff]/, `message must be Chinese: ${res.message}`);
    assert.ok(!res.message.includes('\n    at '), `message must not leak stack trace: ${res.message}`);
  }
});

test('classifyError key_missing guides user to play track in KuGou first', () => {
  const res = classifyError('Missing KGG key for 1234abcd');
  assert.strictEqual(res.code, 'key_missing');
  assert.match(res.message, /1234abcd/);
  assert.match(res.message, /播放一次/);
});
