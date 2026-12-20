'use strict';

const { test } = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const pipeline = require('../src/main/pipeline');
const decoders = require('../src/decoders');
const ffmpeg = require('../src/main/ffmpeg');

test('m4s input: routed as plain audio on both desktop and Android, remuxes via copyAudio', () => {
  assert.ok(pipeline.PLAIN_AUDIO_EXTS.has('.m4s'));
  assert.ok(!decoders.pickDecoder('/tmp/video-audio.m4s'));

  const args = ffmpeg.buildArgs({
    inputPath: 'audio.m4s',
    outputPath: 'audio.m4a',
    format: 'm4a',
    copyAudio: true,
  });
  assert.ok(args.includes('-c:a') && args[args.indexOf('-c:a') + 1] === 'copy');

  const svcPath = path.resolve(__dirname, '../android/app/src/main/kotlin/com/openconverter/app/service/ConversionService.kt');
  const svcSrc = fs.readFileSync(svcPath, 'utf8');
  assert.match(svcSrc, /PLAIN_INPUT_EXTS\s*=\s*setOf\([\s\S]*?"\.m4s"/);
});
