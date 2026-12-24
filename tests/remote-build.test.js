'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const rb = require('../scripts/remote-build');

test('parseArgs handles flags and exec separator', () => {
  assert.deepEqual(rb.parseArgs(['build-win-core', '--pull']), {
    command: 'build-win-core',
    pull: true,
    withWinDeps: false,
    noSync: false,
    execArgs: [],
  });
  assert.deepEqual(rb.parseArgs(['exec', '--no-sync', '--', 'cargo', 'check', '--locked']), {
    command: 'exec',
    pull: false,
    withWinDeps: false,
    noSync: true,
    execArgs: ['cargo', 'check', '--locked'],
  });
});

test('getConfig applies defaults and allows env overrides', () => {
  const def = rb.getConfig({});
  assert.equal(def.host, 'hk-nailong');
  assert.equal(def.user, 'sesley');
  assert.equal(def.remoteDir, '/home/sesley/builds/OpenConverter');
  assert.equal(def.targetDir, '/home/sesley/builds/target-cache');
  assert.equal(def.androidSdkDir, '/home/sesley/builds/android-sdk');
  assert.equal(def.androidNdkDir, '');
  assert.equal(def.jobs, '8');

  const custom = rb.getConfig({
    OC_REMOTE_HOST: 'my-vps',
    OC_REMOTE_USER: 'root',
    OC_REMOTE_ANDROID_SDK: '/opt/android-sdk',
    OC_REMOTE_ANDROID_NDK: '/opt/android-sdk/ndk/27.2.12479018',
    OC_REMOTE_JOBS: '4',
  });
  assert.equal(custom.host, 'my-vps');
  assert.equal(custom.remoteDir, '/root/builds/OpenConverter');
  assert.equal(custom.androidSdkDir, '/opt/android-sdk');
  assert.equal(custom.androidNdkDir, '/opt/android-sdk/ndk/27.2.12479018');
  assert.equal(custom.jobs, '4');
});

test('buildTarArgs excludes heavy build artifacts and local secrets/binaries', () => {
  const args = rb.buildTarArgs('/repo');
  for (const ex of ['.git', 'node_modules', 'src-tauri/target', 'release', 'scripts/win-deps/ffmpeg.exe']) {
    assert.ok(args.includes(`--exclude=${ex}`), `missing exclude ${ex}`);
  }
  assert.deepEqual(args.slice(-3), ['-C', '/repo', '.']);
});

test('buildSyncRemoteScript uses checksum rsync to preserve incremental Cargo mtimes', () => {
  const cfg = rb.getConfig({});
  const script = rb.buildSyncRemoteScript(cfg);
  assert.match(script, /rsync -rc --delete/);
  assert.match(script, /--exclude='node_modules'/);
  assert.match(script, /--exclude='scripts\/win-deps'/);
  assert.match(script, /--exclude='android\/app\/libs\/ffmpeg-kit-full-gpl\.aar'/);
  assert.match(script, /--exclude='android\/app\/src\/main\/jniLibs'/);
  assert.match(script, /chown -R 'sesley:sesley'/);
});

test('wrapRemoteCommand runs as configured user and exports isolated cache dirs', () => {
  const cfg = rb.getConfig({});
  const wrapped = rb.wrapRemoteCommand(cfg, 'cargo test --locked');
  assert.match(wrapped, /^su - 'sesley' -c /);
  assert.match(wrapped, /CARGO_TARGET_DIR/);
  assert.match(wrapped, /XWIN_CACHE_DIR/);
  assert.match(wrapped, /CARGO_BUILD_JOBS/);

  const rootWrapped = rb.wrapRemoteCommand(rb.getConfig({ OC_REMOTE_USER: 'root' }), 'true');
  assert.ok(!rootWrapped.startsWith('su -'));
});

test('buildTaskScript generates expected commands for core, tauri, js, and win cross builds', () => {
  const cfg = rb.getConfig({});
  assert.match(rb.buildTaskScript(rb.parseArgs(['test-core']), cfg, 'h1'), /--no-default-features/);
  assert.match(rb.buildTaskScript(rb.parseArgs(['test-all']), cfg, 'h1'), /check-no-commercial\.sh/);
  assert.match(rb.buildTaskScript(rb.parseArgs(['build-win-core']), cfg, 'h1'), /cargo xwin build --release --locked --target x86_64-pc-windows-msvc/);
  assert.match(rb.buildTaskScript(rb.parseArgs(['build-win-tauri']), cfg, 'h1'), /TAURI_CONFIG=/);
  assert.doesNotMatch(rb.buildTaskScript(rb.parseArgs(['build-win-tauri', '--with-win-deps']), cfg, 'h1'), /TAURI_CONFIG=/);
  assert.match(rb.buildTaskScript(rb.parseArgs(['test-android']), cfg, 'h1'), /fetch-ffmpeg-kit\.sh/);
  assert.match(rb.buildTaskScript(rb.parseArgs(['test-android']), cfg, 'h1'), /testDebugUnitTest --no-daemon/);
  const buildAndroid = rb.buildTaskScript(rb.parseArgs(['build-android', '--pull']), cfg, 'h1');
  assert.match(buildAndroid, /build-rust-android\.sh/);
  assert.match(buildAndroid, /check-android-version\.js --tag/);
  assert.match(buildAndroid, /assembleDebug --no-daemon/);
  assert.match(buildAndroid, /SHA256SUMS\.txt/);
  const customAndroid = rb.buildTaskScript(
    rb.parseArgs(['test-android']),
    rb.getConfig({ OC_REMOTE_ANDROID_SDK: '/opt/sdk', OC_REMOTE_ANDROID_NDK: '/opt/ndk' }),
    'h1'
  );
  assert.match(customAndroid, /ANDROID_HOME='\/opt\/sdk'/);
  assert.match(customAndroid, /ANDROID_NDK_HOME='\/opt\/ndk'/);
  assert.match(rb.buildTaskScript(rb.parseArgs(['exec', '--', 'echo', "a'b"]), cfg, 'h1'), /'echo' 'a'\\''b'/);
});
