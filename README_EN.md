# OpenConverter

Decrypt downloaded encrypted audio locally to lossless FLAC, keeping tags, cover art, and lyrics.

[![v0.4.0](https://img.shields.io/badge/release-v0.4.0-1db954?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v0.4.0)
[![Win · Linux x64](https://img.shields.io/badge/platform-Win%20%C2%B7%20Linux%20x64-24292e?style=flat-square)](#downloads)
[![MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-d22128?style=flat-square)](LICENSE)

English | [简体中文](./README.md)

## Downloads

| Platform | File | Size | SHA-256 |
| :--- | :--- | ---: | :--- |
| Windows x64 | [setup.exe](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-windows-x64-setup.exe) | 63.18 MB | `6ceac2372f717196034f30d30a3850485bc16d81e8da4160e402e82ca04904eb` |
| Windows x64 | [portable.exe](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-windows-x64-portable.exe) | 63.14 MB | `19a710a64370fbb05be7029f288d6dae3b6a965ec8d2f991ea8496561f258da2` |
| Linux x86_64 | [deb](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-linux-x64.deb) | 5.71 MB | `607ba3c72d6ac0a97c7346aaafabcfea6beace4a4c925683944cafc5f915a59a` |
| Linux x86_64 | [AppImage](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-linux-x64.AppImage) | 85.70 MB | `566c85f4f1ed1f9b069d60e9fcf3dbda10055927afcb6e32a5ecb66bd981b5a0` |

[SHA256SUMS.txt](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/SHA256SUMS.txt) · [Website](https://openconverter.cv) · **macOS unavailable** · **Android APK unavailable**

## Verified formats

| Platform | Format | Key source | Tested |
| :--- | :--- | :--- | :---: |
| NetEase Cloud Music | `.ncm` | Offline embedded key | 1 / 1 |
| QQ Music | `.mflac` / `musicex` | Local logged-in session | 7 / 7 |
| KuGou Music | `.kgg` v5 | Auto-scan `KGMusicV3.db` | 3 / 3 |

## License

[MIT + NO CLAUDE License (MITNC-1.0)](./LICENSE) (`LicenseRef-MITNC-1.0`, source-available).

<details>
<summary>Limits and build notes</summary>

- **Windows**: Unsigned (verify SHA-256 if SmartScreen warns); installer/uninstaller, portable self-extraction, and native drag-and-drop are not yet tested.
- **Linux**: `.deb` depends on `ffmpeg`; `.AppImage` requires system `ffmpeg`. Verified on Debian 12 (`bookworm` x86_64, headless Xvfb): `.deb` install and `.deb`/`.AppImage` GUI launch (`1100×720`), native `openconverter-core` `cargo test` (`15/15` default, `9/9` offline), and real `.ncm → FLAC` matching Windows baseline (`36,655,456 B`, `STREAMINFO MD5 = 1b0d3ec9d069a8c55dbadbf3c82a26db`, tags/cover/lyrics kept). Real `.mflac`/`.kgg` auto-detection is Windows-only (no QQ process-memory session or `KGMusicV3.db` on Linux); interactive GUI clicks/drag-and-drop are untested.
- **Scope & compliance**: `.kwm`, `.kgm`, `.uc`, and `yt-dlp` are not yet ported into Tauri `v0.4.0`. Audio is never uploaded to any server of ours; only process content you have rights to access, without bypassing paywalls or DRM.
- **Build**: `crates/openconverter-core` (`cargo test --locked` / `--no-default-features`), `src-tauri` (`npx @tauri-apps/cli@2 build` with `tauri.linux.conf.json` / `tauri.windows.conf.json`). Android UniFFI bindings are checked in; APK builds are run via CI (`android-rust-uniffi`).

</details>
