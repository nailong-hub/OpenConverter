#!/usr/bin/env node
'use strict';

/**
 * Release version/tag consistency checker.
 *
 * Usage:
 *   node scripts/check-android-version.js                  # checks HEAD tags (if any) + prints current versions
 *   node scripts/check-android-version.js --tag v1.4.7-android
 *   node scripts/check-android-version.js --tag v0.3.12
 */

const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const ROOT = path.resolve(__dirname, '..');

function readAndroidVersion() {
  const gradlePath = path.join(ROOT, 'android', 'app', 'build.gradle.kts');
  const text = fs.readFileSync(gradlePath, 'utf8');
  const nameMatch = /injectedVersionName[\s\S]*?\?:\s*"([^"]+)"/.exec(text)
    || /versionName\s*=\s*"([^"]+)"/.exec(text);
  const codeMatch = /injectedVersionCode[\s\S]*?\?:\s*(\d+)/.exec(text)
    || /versionCode\s*=\s*(\d+)/.exec(text);
  if (!nameMatch || !codeMatch) {
    throw new Error('Could not parse versionName / versionCode from android/app/build.gradle.kts');
  }
  return { versionName: nameMatch[1], versionCode: Number(codeMatch[1]) };
}

function readDesktopVersion() {
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));
  return pkg.version;
}

function headTags() {
  try {
    const out = execFileSync('git', ['tag', '--points-at', 'HEAD'], { cwd: ROOT, encoding: 'utf8' });
    return out.split(/\r?\n/).map((s) => s.trim()).filter(Boolean);
  } catch {
    return [];
  }
}

function checkTag(tag, android, desktop) {
  const androidMatch = /^v?(\d+\.\d+\.\d+)-android$/i.exec(tag);
  if (androidMatch) {
    const expected = androidMatch[1];
    if (android.versionName !== expected) {
      throw new Error(`Android tag mismatch: tag=${tag} expects versionName=${expected}, got ${android.versionName}`);
    }
    console.log(`OK android tag ${tag} matches versionName=${android.versionName} (versionCode=${android.versionCode})`);
    return true;
  }
  const desktopMatch = /^v?(\d+\.\d+\.\d+)$/i.exec(tag);
  if (desktopMatch) {
    const expected = desktopMatch[1];
    if (desktop !== expected) {
      throw new Error(`Desktop tag mismatch: tag=${tag} expects package.json version=${expected}, got ${desktop}`);
    }
    console.log(`OK desktop tag ${tag} matches package.json version=${desktop}`);
    return true;
  }
  return false;
}

function main() {
  const args = process.argv.slice(2);
  const tagIdx = args.indexOf('--tag');
  const explicitTag = tagIdx >= 0 ? args[tagIdx + 1] : null;
  if (tagIdx >= 0 && !explicitTag) {
    throw new Error('--tag requires a tag value');
  }

  const android = readAndroidVersion();
  const desktop = readDesktopVersion();
  console.log(`Versions: desktop=${desktop}, android=${android.versionName} (code=${android.versionCode})`);

  const tags = explicitTag ? [explicitTag] : headTags();
  if (tags.length === 0) {
    console.log('No release tag at HEAD; syntax parse OK.');
    return;
  }
  let checked = 0;
  for (const tag of tags) {
    if (checkTag(tag, android, desktop)) checked++;
  }
  if (explicitTag && checked === 0) {
    throw new Error(`Unrecognized release tag format: ${explicitTag}`);
  }
}

if (require.main === module) {
  try {
    main();
  } catch (err) {
    console.error(`FAIL: ${err.message}`);
    process.exit(1);
  }
}

module.exports = { readAndroidVersion, readDesktopVersion, checkTag };
