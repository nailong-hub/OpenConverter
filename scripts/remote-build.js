#!/usr/bin/env node
'use strict';

/**
 * Remote Rust/Tauri/JS build & test runner targeting a Linux VPS (default: hk-nailong).
 * Zero external dependencies — runs cleanly with system `tar`, `ssh`, and `scp`.
 *
 * Usage:
 *   node scripts/remote-build.js sync
 *   node scripts/remote-build.js test-core
 *   node scripts/remote-build.js test-tauri
 *   node scripts/remote-build.js test-js
 *   node scripts/remote-build.js test-android
 *   node scripts/remote-build.js test-all
 *   node scripts/remote-build.js build-linux [--pull]
 *   node scripts/remote-build.js build-win-core [--pull]
 *   node scripts/remote-build.js build-win-tauri [--pull] [--with-win-deps]
 *   node scripts/remote-build.js build-android [--pull]
 *   node scripts/remote-build.js exec -- <command...>
 */

const { spawn, spawnSync } = require('node:child_process');
const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');

const TAR_EXCLUDES = [
  '.git',
  'node_modules',
  'target',
  'crates/openconverter-core/target',
  'crates/openconverter-uniffi/target',
  'src-tauri/target',
  'dist-renderer',
  'dist-linux',
  'dist-android',
  'release',
  'scripts/win-deps/ffmpeg.exe',
  'scripts/win-deps/ffprobe.exe',
  'scripts/win-deps/yt-dlp.exe',
  'android/app/build',
  'android/.gradle',
  'android/local.properties',
  'android/app/libs/ffmpeg-kit-full-gpl.aar',
  'android/app/src/main/jniLibs',
  'tests/output',
];

const RSYNC_EXCLUDES = [
  '.git',
  'node_modules',
  'target',
  'crates/openconverter-core/target',
  'crates/openconverter-uniffi/target',
  'src-tauri/target',
  'dist-renderer',
  'dist-linux',
  'dist-android',
  'release',
  'scripts/win-deps',
  'android/app/build',
  'android/.gradle',
  'android/local.properties',
  'android/app/libs/ffmpeg-kit-full-gpl.aar',
  'android/app/src/main/jniLibs',
  'tests/output',
];

function getConfig(env = process.env) {
  const remoteUser = env.OC_REMOTE_USER || 'sesley';
  const defaultBase = remoteUser === 'root' ? '/root/builds' : `/home/${remoteUser}/builds`;
  return {
    host: env.OC_REMOTE_HOST || 'hk-nailong',
    user: remoteUser,
    remoteDir: env.OC_REMOTE_DIR || `${defaultBase}/OpenConverter`,
    targetDir: env.OC_REMOTE_TARGET_DIR || `${defaultBase}/target-cache`,
    xwinCacheDir: env.OC_REMOTE_XWIN_CACHE || `${defaultBase}/xwin-cache`,
    androidSdkDir: env.OC_REMOTE_ANDROID_SDK || `${defaultBase}/android-sdk`,
    androidNdkDir: env.OC_REMOTE_ANDROID_NDK || '',
    jobs: env.OC_REMOTE_JOBS || '8',
  };
}

function shQuote(str) {
  return `'${String(str).replace(/'/g, `'\\''`)}'`;
}

function parseArgs(argv) {
  const dashDash = argv.indexOf('--');
  const mainArgs = dashDash >= 0 ? argv.slice(0, dashDash) : argv;
  const execArgs = dashDash >= 0 ? argv.slice(dashDash + 1) : [];
  const command = mainArgs[0] || '';
  const flags = new Set(mainArgs.slice(1));
  return {
    command,
    pull: flags.has('--pull'),
    withWinDeps: flags.has('--with-win-deps'),
    noSync: flags.has('--no-sync'),
    execArgs,
  };
}

function buildTarArgs(rootDir = ROOT) {
  const args = ['-cf', '-'];
  for (const ex of TAR_EXCLUDES) {
    args.push(`--exclude=${ex}`);
  }
  args.push('-C', rootDir, '.');
  return args;
}

function buildSyncRemoteScript(cfg) {
  const parent = path.posix.dirname(cfg.remoteDir);
  const excludes = RSYNC_EXCLUDES.map((ex) => `--exclude=${shQuote(ex)}`).join(' ');
  const chownLine = cfg.user === 'root'
    ? ''
    : `chown -R ${shQuote(`${cfg.user}:${cfg.user}`)} ${shQuote(cfg.remoteDir)};`;
  return [
    'set -euo pipefail',
    `STAGE=${shQuote(`${parent}/.OpenConverter-stage-$$`)}`,
    'trap \'rm -rf "$STAGE"\' EXIT',
    `mkdir -p "$STAGE" ${shQuote(cfg.remoteDir)} ${shQuote(cfg.targetDir)} ${shQuote(cfg.xwinCacheDir)}`,
    'tar -xf - -C "$STAGE"',
    // --checksum preserves remote mtimes for unchanged files so Cargo keeps incremental cache hits.
    `rsync -rc --delete ${excludes} "$STAGE/" ${shQuote(`${cfg.remoteDir}/`)}`,
    chownLine,
  ].filter(Boolean).join('\n');
}

function buildRemoteEnvPrefix(cfg) {
  return [
    'export PATH="$HOME/.cargo/bin:$PATH"',
    `export CARGO_TARGET_DIR=${shQuote(cfg.targetDir)}`,
    `export XWIN_CACHE_DIR=${shQuote(cfg.xwinCacheDir)}`,
    `export CARGO_BUILD_JOBS=${shQuote(cfg.jobs)}`,
    `cd ${shQuote(cfg.remoteDir)}`,
  ].join(' && ');
}

function wrapRemoteCommand(cfg, innerScript) {
  const full = `set -euo pipefail\n${buildRemoteEnvPrefix(cfg)}\n${innerScript}`;
  if (cfg.user === 'root') return full;
  return `su - ${shQuote(cfg.user)} -c ${shQuote(full)}`;
}

function npmEnsureSnippet(pkgHash) {
  return [
    'NEED_NPM=0',
    'if [ ! -d node_modules ] || [ ! -f .oc-pkg-hash ] || [ "$(cat .oc-pkg-hash)" != ' + shQuote(pkgHash) + ' ]; then NEED_NPM=1; fi',
    'if [ "$NEED_NPM" -eq 1 ]; then',
    '  npm install --ignore-scripts --no-audit --no-fund',
    `  printf '%s' ${shQuote(pkgHash)} > .oc-pkg-hash`,
    'fi',
  ].join('\n');
}

function androidEnvSnippet(cfg) {
  const ndkLine = cfg.androidNdkDir
    ? `export ANDROID_NDK_HOME=${shQuote(cfg.androidNdkDir)}`
    : 'export ANDROID_NDK_HOME="$(ls -1d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -n 1)"';
  return [
    'if [ -d /usr/lib/jvm/default-java ]; then export JAVA_HOME=/usr/lib/jvm/default-java; export PATH="$JAVA_HOME/bin:$PATH"; fi',
    `export ANDROID_HOME=${shQuote(cfg.androidSdkDir)}`,
    'export ANDROID_SDK_ROOT="$ANDROID_HOME"',
    ndkLine,
    'test -n "$ANDROID_NDK_HOME" && test -d "$ANDROID_NDK_HOME"',
    'chmod +x android/gradlew android/scripts/*.sh',
    'printf \'sdk.dir=%s\\n\' "$ANDROID_HOME" > android/local.properties',
  ].join('\n');
}

function buildTaskScript(opts, cfg, pkgHash = '') {
  const testCore = [
    'echo "=== REMOTE CORE TESTS (default) ==="',
    'cargo test --locked --manifest-path crates/openconverter-core/Cargo.toml',
    'echo "=== REMOTE CORE TESTS (--no-default-features) ==="',
    'cargo test --locked --no-default-features --manifest-path crates/openconverter-core/Cargo.toml',
    'echo "=== REMOTE UNIFFI TESTS ==="',
    'cargo test --locked --manifest-path crates/openconverter-uniffi/Cargo.toml',
  ].join('\n');

  const ensureRenderer = [
    npmEnsureSnippet(pkgHash),
    'npm run build:renderer',
  ].join('\n');

  const testTauri = [
    'echo "=== REMOTE TAURI RUST TESTS ==="',
    'cargo test --locked --manifest-path src-tauri/Cargo.toml',
  ].join('\n');

  const testJs = [
    'echo "=== REMOTE JS TESTS + COMMERCIAL CHECK ==="',
    'npm test',
    'bash tests/check-no-commercial.sh dist-renderer',
  ].join('\n');

  switch (opts.command) {
    case 'test-core':
      return testCore;
    case 'test-tauri':
      return `${ensureRenderer}\n${testTauri}`;
    case 'test-js':
      return `${ensureRenderer}\n${testJs}`;
    case 'test-android':
      return [
        androidEnvSnippet(cfg),
        'echo "=== REMOTE ANDROID JVM TESTS ==="',
        'bash android/scripts/fetch-ffmpeg-kit.sh',
        '(cd android && ./gradlew testDebugUnitTest --no-daemon)',
      ].join('\n');
    case 'test-all':
      return `${testCore}\n${ensureRenderer}\n${testTauri}\n${testJs}`;
    case 'build-android':
      return [
        androidEnvSnippet(cfg),
        'echo "=== REMOTE ANDROID UNIFFI + APK BUILD ==="',
        'bash android/scripts/build-rust-android.sh',
        'bash android/scripts/fetch-ffmpeg-kit.sh',
        'VER="$(node -e "console.log(require(\'./scripts/check-android-version.js\').readAndroidVersion().versionName)")"',
        'node scripts/check-android-version.js --tag "v${VER}-android"',
        '(cd android && ./gradlew testDebugUnitTest assembleDebug --no-daemon)',
        'mkdir -p dist-android',
        'rm -f dist-android/*',
        'cp android/app/build/outputs/apk/debug/app-arm64-v8a-debug.apk "dist-android/openconverter-v${VER}-android-arm64-v8a.apk"',
        'cp android/app/build/outputs/apk/debug/app-x86_64-debug.apk "dist-android/openconverter-v${VER}-android-x86_64.apk"',
        '(cd dist-android && sha256sum "openconverter-v${VER}-android-arm64-v8a.apk" "openconverter-v${VER}-android-x86_64.apk" > SHA256SUMS.txt && ls -lh --block-size=1)',
      ].join('\n');
    case 'build-linux':
      return [
        ensureRenderer,
        'echo "=== REMOTE LINUX TAURI BUILD ==="',
        'npx --yes @tauri-apps/cli@2 build --ci --config src-tauri/tauri.linux.conf.json --bundles deb,appimage -- --locked',
        'mkdir -p dist-linux',
        'rm -f dist-linux/*',
        `cp ${shQuote(cfg.targetDir)}/release/bundle/deb/*.deb dist-linux/`,
        `cp ${shQuote(cfg.targetDir)}/release/bundle/appimage/*.AppImage dist-linux/`,
        '(cd dist-linux && sha256sum * > SHA256SUMS-linux.txt && ls -lh)',
      ].join('\n');
    case 'build-win-core':
      return [
        'echo "=== REMOTE WINDOWS CORE CLI CROSS-BUILD ==="',
        'cargo xwin build --release --locked --target x86_64-pc-windows-msvc --manifest-path crates/openconverter-core/Cargo.toml --bin openconverter-core',
        `ls -lh ${shQuote(cfg.targetDir)}/x86_64-pc-windows-msvc/release/openconverter-core.exe`,
      ].join('\n');
    case 'build-win-tauri': {
      const tauriCfgEnv = opts.withWinDeps
        ? ''
        : `TAURI_CONFIG=${shQuote('{"bundle":{"resources":[]}}')} `;
      return [
        ensureRenderer,
        'echo "=== REMOTE WINDOWS TAURI CROSS-BUILD ==="',
        `${tauriCfgEnv}cargo xwin build --release --locked --target x86_64-pc-windows-msvc --manifest-path src-tauri/Cargo.toml`,
        `ls -lh ${shQuote(cfg.targetDir)}/x86_64-pc-windows-msvc/release/openconverter.exe`,
      ].join('\n');
    }
    case 'exec':
      if (!opts.execArgs.length) throw new Error('exec requires a command after --');
      return opts.execArgs.map(shQuote).join(' ');
    default:
      throw new Error(`Unknown command: ${opts.command || '(empty)'}`);
  }
}

function packageJsonHash(rootDir = ROOT) {
  const content = fs.readFileSync(path.join(rootDir, 'package.json'));
  return crypto.createHash('sha256').update(content).digest('hex');
}

function runRemote(cfg, script) {
  const wrapped = wrapRemoteCommand(cfg, script);
  const res = spawnSync('ssh', ['-o', 'BatchMode=yes', cfg.host, wrapped], {
    stdio: 'inherit',
  });
  if (res.error) throw res.error;
  if (res.status !== 0) process.exit(res.status || 1);
}

function syncSources(cfg, rootDir = ROOT) {
  return new Promise((resolve, reject) => {
    const tar = spawn('tar', buildTarArgs(rootDir), { stdio: ['ignore', 'pipe', 'inherit'] });
    const ssh = spawn('ssh', ['-o', 'BatchMode=yes', cfg.host, buildSyncRemoteScript(cfg)], {
      stdio: ['pipe', 'inherit', 'inherit'],
    });
    let tarErr = null;
    let sshErr = null;
    let tarCode = null;
    let sshCode = null;

    const finish = () => {
      if (tarCode === null || sshCode === null) return;
      if (tarErr) return reject(tarErr);
      if (sshErr) return reject(sshErr);
      if (tarCode !== 0) return reject(new Error(`tar exited with code ${tarCode}`));
      if (sshCode !== 0) return reject(new Error(`ssh sync exited with code ${sshCode}`));
      resolve();
    };

    tar.stdout.pipe(ssh.stdin);
    tar.on('error', (e) => { tarErr = e; ssh.stdin.end(); });
    ssh.on('error', (e) => { sshErr = e; });
    tar.on('close', (code) => { tarCode = code; finish(); });
    ssh.on('close', (code) => { sshCode = code; finish(); });
  });
}

function syncWinDeps(cfg, rootDir = ROOT) {
  const depsDir = path.join(rootDir, 'scripts', 'win-deps');
  const needed = ['ffmpeg.exe', 'ffprobe.exe', 'yt-dlp.exe'];
  const existing = needed.filter((f) => fs.existsSync(path.join(depsDir, f))).map((f) => path.join(depsDir, f));
  if (existing.length < needed.length) {
    throw new Error(`Missing scripts/win-deps binaries: ${needed.filter((f) => !fs.existsSync(path.join(depsDir, f))).join(', ')}`);
  }
  const mkdir = spawnSync('ssh', ['-o', 'BatchMode=yes', cfg.host, `mkdir -p ${shQuote(`${cfg.remoteDir}/scripts/win-deps`)}`], { stdio: 'inherit' });
  if (mkdir.status !== 0) process.exit(mkdir.status || 1);
  const scp = spawnSync('scp', ['-o', 'BatchMode=yes', ...existing, `${cfg.host}:${cfg.remoteDir}/scripts/win-deps/`], { stdio: 'inherit' });
  if (scp.status !== 0) process.exit(scp.status || 1);
  if (cfg.user !== 'root') {
    const ch = spawnSync('ssh', ['-o', 'BatchMode=yes', cfg.host, `chown -R ${shQuote(`${cfg.user}:${cfg.user}`)} ${shQuote(`${cfg.remoteDir}/scripts/win-deps`)}`], { stdio: 'inherit' });
    if (ch.status !== 0) process.exit(ch.status || 1);
  }
}

function pullArtifacts(opts, cfg, rootDir = ROOT) {
  if (opts.command === 'build-win-core') {
    const outDir = path.join(rootDir, 'release', 'remote-win');
    fs.mkdirSync(outDir, { recursive: true });
    const src = `${cfg.host}:${cfg.targetDir}/x86_64-pc-windows-msvc/release/openconverter-core.exe`;
    const res = spawnSync('scp', ['-o', 'BatchMode=yes', src, outDir], { stdio: 'inherit' });
    if (res.status !== 0) process.exit(res.status || 1);
    console.log(`Pulled -> ${path.join(outDir, 'openconverter-core.exe')}`);
    return;
  }
  if (opts.command === 'build-win-tauri') {
    const outDir = path.join(rootDir, 'release', 'remote-win');
    fs.mkdirSync(outDir, { recursive: true });
    const src = `${cfg.host}:${cfg.targetDir}/x86_64-pc-windows-msvc/release/openconverter.exe`;
    const res = spawnSync('scp', ['-o', 'BatchMode=yes', src, outDir], { stdio: 'inherit' });
    if (res.status !== 0) process.exit(res.status || 1);
    console.log(`Pulled -> ${path.join(outDir, 'openconverter.exe')}`);
    return;
  }
  if (opts.command === 'build-linux') {
    const outDir = path.join(rootDir, 'release', 'remote-linux');
    fs.mkdirSync(outDir, { recursive: true });
    const src = `${cfg.host}:${cfg.remoteDir}/dist-linux/*`;
    const res = spawnSync('scp', ['-o', 'BatchMode=yes', src, outDir], { stdio: 'inherit' });
    if (res.status !== 0) process.exit(res.status || 1);
    console.log(`Pulled -> ${outDir}`);
    return;
  }
  if (opts.command === 'build-android') {
    const outDir = path.join(rootDir, 'release', 'remote-android');
    fs.mkdirSync(outDir, { recursive: true });
    const src = `${cfg.host}:${cfg.remoteDir}/dist-android/*`;
    const res = spawnSync('scp', ['-o', 'BatchMode=yes', src, outDir], { stdio: 'inherit' });
    if (res.status !== 0) process.exit(res.status || 1);
    console.log(`Pulled -> ${outDir}`);
  }
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (!opts.command || opts.command === '--help' || opts.command === '-h') {
    console.log('Usage: node scripts/remote-build.js <sync|test-core|test-tauri|test-js|test-android|test-all|build-linux|build-win-core|build-win-tauri|build-android|exec -- cmd> [--pull] [--with-win-deps] [--no-sync]');
    process.exit(opts.command ? 0 : 1);
  }
  const cfg = getConfig();
  if (!opts.noSync) {
    console.log(`[remote-build] Syncing ${ROOT} -> ${cfg.host}:${cfg.remoteDir} (user=${cfg.user}, jobs=${cfg.jobs})`);
    await syncSources(cfg, ROOT);
  }
  if (opts.command === 'sync') {
    console.log('[remote-build] Sync complete.');
    return;
  }
  if (opts.command === 'build-win-tauri' && opts.withWinDeps) {
    console.log('[remote-build] Uploading scripts/win-deps binaries...');
    syncWinDeps(cfg, ROOT);
  }
  const script = buildTaskScript(opts, cfg, packageJsonHash(ROOT));
  runRemote(cfg, script);
  if (opts.pull) pullArtifacts(opts, cfg, ROOT);
}

if (require.main === module) {
  main().catch((err) => {
    console.error(`[remote-build] ERROR: ${err.message}`);
    process.exit(1);
  });
}

module.exports = {
  TAR_EXCLUDES,
  RSYNC_EXCLUDES,
  getConfig,
  shQuote,
  parseArgs,
  buildTarArgs,
  buildSyncRemoteScript,
  buildRemoteEnvPrefix,
  wrapRemoteCommand,
  buildTaskScript,
};
