<div align="center">

<a href="https://openconverter.cv">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/readme-hero-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/readme-hero-light.svg">
    <img src="./assets/readme-hero-dark.svg" alt="OpenConverter — Local lossless audio decryption and public Bilibili extraction" width="100%">
  </picture>
</a>

### Keep Your Music Local

**Local lossless decryption · Tags, covers & lyrics preserved · Public Bilibili extraction · Zero audio upload**

<p>
  <a href="https://openconverter.cv"><strong>openconverter.cv</strong></a>
  &nbsp;·&nbsp;
  <a href="#downloads">Downloads</a>
  &nbsp;·&nbsp;
  <a href="#supported-formats">Formats</a>
  &nbsp;·&nbsp;
  <a href="./README.md">简体中文</a>
</p>

[![Desktop v0.4.1](https://img.shields.io/badge/Desktop-v0.4.1-1db954?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v0.4.1)
[![Android v1.4.9](https://img.shields.io/badge/Android-v1.4.9-3ddc84?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v1.4.9-android)
[![CDN dl.openconverter.cv](https://img.shields.io/badge/CDN-R2%20dl.openconverter.cv-f38020?style=flat-square&logo=cloudflare&logoColor=white)](https://openconverter.cv/#download)
[![MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-24292e?style=flat-square)](./LICENSE)

</div>

---

OpenConverter is a **Rust-powered** cross-platform audio tool for desktop (Tauri 2) and Android that decrypts local encrypted audio into standard FLAC and extracts audio from public single-video Bilibili links.

## Downloads

> Primary links are served via **Cloudflare R2 CDN** (`dl.openconverter.cv`) with GitHub Releases mirrors. **macOS unavailable.**

| Platform | Package | Size | SHA-256 |
| :--- | :--- | ---: | :--- |
| Windows x64 | [setup.exe](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-final-bundled-qa-setup.exe) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-final-bundled-qa-setup.exe) | 86.75 MB | `08dc35dcbb62bb8917dbfa4a93435a1e3e97a57a4e6543d16cf7c0b8ba8a4ce8` |
| Windows x64 | [portable.zip](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-qa-tauri-windows-x64-portable.zip) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-qa-tauri-windows-x64-portable.zip) | 109.82 MB | `3723a463bb3cb9aa253ffb9378343b0a4d5520eeda126f97c24dce8e8f38c3fd` |
| Linux x86_64 | [deb](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.deb) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.deb) | 5.86 MB | `b308d485064927c1a0970d2c88350a8fde89f5d2b2a973850630c654bcb09dc9` |
| Linux x86_64 | [AppImage](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.AppImage) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.AppImage) | 85.83 MB | `b7d24ee6e2e6f57ffad880845376ef2307c7625329a6394e49be94fab677fd85` |
| Android arm64-v8a | [apk](https://dl.openconverter.cv/releases/v1.4.9-android/openconverter-v1.4.9-android-arm64-v8a.apk) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v1.4.9-android/openconverter-v1.4.9-android-arm64-v8a.apk) | 34.76 MB | `1940f366c57ca012c97c7cba0b309e56d65181ee48b79b38af45a1f89149e3b7` |
| Android x86_64 | [apk](https://dl.openconverter.cv/releases/v1.4.9-android/openconverter-v1.4.9-android-x86_64.apk) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v1.4.9-android/openconverter-v1.4.9-android-x86_64.apk) | 42.98 MB | `4339a6ba925fa43e891f3f28ac0a4b7d5c2c6e72cc15cda8ce4ca4001525a0da` |

Checksums: Desktop [v0.4.1 SHA256SUMS.txt](https://dl.openconverter.cv/releases/v0.4.1/SHA256SUMS.txt) · Android [v1.4.9 SHA256SUMS.txt](https://dl.openconverter.cv/releases/v1.4.9-android/SHA256SUMS.txt)

## Supported Formats

| Platform | Formats | Key Source | Status |
| :--- | :--- | :--- | :---: |
| NetEase Cloud Music | `.ncm` | Offline embedded key | v0.4.1 tested 1 / 1 |
| QQ Music | `.mflac` / `.mgg*` / `musicex` | Local logged-in session | v0.4.1 tested 7 / 7 |
| KuGou Music | `.kgg` v5 | Auto-scan `KGMusicV3.db` | v0.4.1 tested 3 / 3 |
| Additional (`main` Rust core) | `.qmc*` / `.bkc*` / `.uc` / `.kwm` / `.kgm` / `.kgma` / `.vpr` / `.kgg.flac` | Offline decode or matching key source | Synthetic tests (pending desktop release) |
| Online extraction | Public single-video Bilibili | Desktop: `yt-dlp` 2026.12.12 · Android: built-in Kotlin client | Win v0.4.1 / Android v1.4.9 verified |

<details>
<summary>Platform notes, compliance, and build</summary>

- **Windows**: Unsigned (check SHA-256 on SmartScreen prompts). Extract the portable ZIP completely; requires WebView2 Runtime — see [docs/windows-portable.md](./docs/windows-portable.md).
- **Linux**: `.deb` depends on `ffmpeg`; `.AppImage` needs system `ffmpeg`; online extraction needs local `yt-dlp`. Verified on Debian 12 (headless Xvfb): install, launch, core tests, and real `.ncm → FLAC`.
- **Android**: `v1.4.9-android` ships Rust UniFFI libs, public Bilibili extraction, Light/Dark UI polish with cover LRU cache, and `dl.openconverter.cv` update fallback; R8 debug-signed with the same cert as `v1.4.7` / `v1.4.8` for in-place upgrade. Verified by 49 suites / 249 JVM tests and on HUAWEI `CDY-AN00` (Android 10).
- **Scope & compliance**: YouTube is not claimed supported (explicitly rejected on Android). No bypass of login walls, CAPTCHAs, paywalls, or DRM. Zero audio uploads.
- **Build**: `crates/openconverter-core` (`cargo test --locked`), `src-tauri` (`npx @tauri-apps/cli@2 build`); Android CI in `.github/workflows/release-android.yml`.

</details>

---

<sub>License: [MIT + NO CLAUDE License (MITNC-1.0)](./LICENSE) (source-available). The bundled `yt-dlp.exe` 2026.12.12 on Windows is an independent third-party component under The Unlicense; see [docs/third-party-yt-dlp-2026.12.12.txt](./docs/third-party-yt-dlp-2026.12.12.txt).</sub>
