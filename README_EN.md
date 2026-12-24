# OpenConverter

Decrypt downloaded encrypted audio locally to lossless FLAC, keeping tags, cover art, and lyrics, with public single-video Bilibili audio extraction.

[![v0.4.1](https://img.shields.io/badge/release-v0.4.1-1db954?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v0.4.1)
[![Android v1.4.9](https://img.shields.io/badge/android-v1.4.9-3ddc84?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v1.4.9-android)
[![Win · Linux · Android](https://img.shields.io/badge/platform-Win%20%C2%B7%20Linux%20%C2%B7%20Android-24292e?style=flat-square)](#downloads)
[![MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-d22128?style=flat-square)](LICENSE)

English | [简体中文](./README.md)

## Downloads (Desktop v0.4.1 / Android v1.4.9)

| Platform | File | Size | SHA-256 |
| :--- | :--- | ---: | :--- |
| Windows x64 | [setup.exe](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-final-bundled-qa-setup.exe) ([GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-final-bundled-qa-setup.exe)) | 86.75 MB | `08dc35dcbb62bb8917dbfa4a93435a1e3e97a57a4e6543d16cf7c0b8ba8a4ce8` |
| Windows x64 | [portable.zip](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-qa-tauri-windows-x64-portable.zip) ([GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-qa-tauri-windows-x64-portable.zip)) | 109.82 MB | `3723a463bb3cb9aa253ffb9378343b0a4d5520eeda126f97c24dce8e8f38c3fd` |
| Linux x86_64 | [deb](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.deb) ([GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.deb)) | 5.86 MB | `b308d485064927c1a0970d2c88350a8fde89f5d2b2a973850630c654bcb09dc9` |
| Linux x86_64 | [AppImage](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.AppImage) ([GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.AppImage)) | 85.83 MB | `b7d24ee6e2e6f57ffad880845376ef2307c7625329a6394e49be94fab677fd85` |
| Android arm64-v8a | [apk](https://dl.openconverter.cv/releases/v1.4.9-android/openconverter-v1.4.9-android-arm64-v8a.apk) ([GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v1.4.9-android/openconverter-v1.4.9-android-arm64-v8a.apk)) | 34.76 MB | `1940f366c57ca012c97c7cba0b309e56d65181ee48b79b38af45a1f89149e3b7` |
| Android x86_64 | [apk](https://dl.openconverter.cv/releases/v1.4.9-android/openconverter-v1.4.9-android-x86_64.apk) ([GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v1.4.9-android/openconverter-v1.4.9-android-x86_64.apk)) | 42.98 MB | `4339a6ba925fa43e891f3f28ac0a4b7d5c2c6e72cc15cda8ce4ca4001525a0da` |

Primary links are served from Cloudflare R2 CDN (`dl.openconverter.cv`), with GitHub Releases mirrors alongside. Desktop checksums: [SHA256SUMS.txt](https://dl.openconverter.cv/releases/v0.4.1/SHA256SUMS.txt) (Windows; Linux listed above) · Android checksums: [SHA256SUMS.txt](https://dl.openconverter.cv/releases/v1.4.9-android/SHA256SUMS.txt) · [Website](https://openconverter.cv) · **macOS unavailable**

## Supported formats

| Platform | Format | Key source | Status |
| :--- | :--- | :--- | :---: |
| NetEase Cloud Music | `.ncm` | Offline embedded key | v0.4.1 tested 1 / 1 |
| QQ Music | `.mflac` / `.mgg*` / `musicex` | Local logged-in session | v0.4.1 tested 7 / 7 |
| KuGou Music | `.kgg` v5 | Auto-scan `KGMusicV3.db` | v0.4.1 tested 3 / 3 |
| Additional (`main` Rust core) | `.qmc*` / `.bkc*` / `.uc` / `.kwm` / `.kgm` / `.kgma` / `.vpr` / `.kgg.flac` | Offline decode or matching key source | Synthetic unit tests (unreleased) |
| Online parsing | Public single-video Bilibili | Desktop: `yt-dlp` 2026.12.12; Android: built-in pure Kotlin client | Windows v0.4.1 / Android v1.4.9 device-verified |

## License

[MIT + NO CLAUDE License (MITNC-1.0)](./LICENSE) (`LicenseRef-MITNC-1.0`, source-available). The bundled `yt-dlp.exe` 2026.12.12 in Windows packages is an independent third-party component under The Unlicense; see [docs/third-party-yt-dlp-2026.12.12.txt](./docs/third-party-yt-dlp-2026.12.12.txt).

<details>
<summary>Limits and build notes</summary>

- **Windows**: Unsigned (verify SHA-256 if SmartScreen warns). The portable ZIP must be fully extracted before running and requires Microsoft Edge WebView2 Runtime; see [docs/windows-portable.md](./docs/windows-portable.md). v0.4.1 fixes console flashes and output reveal, and optimizes parallel plain-audio batching.
- **Linux**: `.deb` depends on `ffmpeg`; `.AppImage` requires system `ffmpeg`; online parsing requires local `yt-dlp`. Verified on Debian 12 (`bookworm` x86_64, headless Xvfb): `.deb` install and `.deb`/`.AppImage` GUI launch (`1100×720`), native `openconverter-core` `cargo test`, and real `.ncm → FLAC`. Real `.mflac`/`.kgg` auto-detection is Windows-only; interactive GUI clicks/drag-and-drop are untested.
- **Android**: `v1.4.9-android` bundles `arm64-v8a` / `x86_64` `libopenconverter_uniffi.so`, adds public single-video Bilibili audio extraction, Light/Dark Compose UI polish with cover LRU caching, and `dl.openconverter.cv` R2 CDN primary update fallback. Retains R8 debug signing matching `v1.4.7` / `v1.4.8` for in-place upgrades. Verified by JVM unit tests (49 suites / 249 tests) and on a HUAWEI `CDY-AN00` (Android 10) device (local decryption, cover art, Bilibili resolve/download/FLAC transcode + `ffprobe`).
- **Scope & compliance**: YouTube is not claimed supported (explicitly rejected on Android). Login walls, CAPTCHAs, paywalls, and DRM are not bypassed. Audio is never uploaded to any server of ours.
- **Build**: `crates/openconverter-core` (`cargo test --locked` / `--no-default-features`), `src-tauri` (`npx @tauri-apps/cli@2 build` with `tauri.linux.conf.json` / `tauri.windows.conf.json`); `.github/workflows/release-android.yml` builds and verifies APKs in CI.

</details>
