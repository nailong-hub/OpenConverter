# OpenConverter

在本地将已下载的加密音频还原为无损 FLAC，保留标签、封面与歌词，并支持公开 Bilibili 单视频在线提取。

[![v0.4.1](https://img.shields.io/badge/release-v0.4.1-1db954?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v0.4.1)
[![Android v1.4.8](https://img.shields.io/badge/android-v1.4.8-3ddc84?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v1.4.8-android)
[![Win · Linux · Android](https://img.shields.io/badge/platform-Win%20%C2%B7%20Linux%20%C2%B7%20Android-24292e?style=flat-square)](#下载)
[![MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-d22128?style=flat-square)](LICENSE)

## 下载（桌面 v0.4.1 / Android v1.4.8）

| 平台 | 文件 | 大小 | SHA-256 |
| :--- | :--- | ---: | :--- |
| Windows x64 | [setup.exe](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-final-bundled-qa-setup.exe) | 86.75 MB | `08dc35dcbb62bb8917dbfa4a93435a1e3e97a57a4e6543d16cf7c0b8ba8a4ce8` |
| Windows x64 | [portable.zip](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-qa-tauri-windows-x64-portable.zip) | 109.82 MB | `3723a463bb3cb9aa253ffb9378343b0a4d5520eeda126f97c24dce8e8f38c3fd` |
| Linux x86_64 | [deb](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.deb) | 5.86 MB | `b308d485064927c1a0970d2c88350a8fde89f5d2b2a973850630c654bcb09dc9` |
| Linux x86_64 | [AppImage](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.AppImage) | 85.83 MB | `b7d24ee6e2e6f57ffad880845376ef2307c7625329a6394e49be94fab677fd85` |
| Android arm64-v8a | [apk](https://github.com/nailong-hub/OpenConverter/releases/download/v1.4.8-android/openconverter-v1.4.8-android-arm64-v8a.apk) | 34.67 MB | `65bf91b990c7a952df0f5200591765d0736d3579139cf658baf29bdd6f37c29c` |
| Android x86_64 | [apk](https://github.com/nailong-hub/OpenConverter/releases/download/v1.4.8-android/openconverter-v1.4.8-android-x86_64.apk) | 42.89 MB | `dc53d366763ca3af80058403fded8b84a7a7f42fc73a6d16727b389c0fd4674f` |

桌面校验：[SHA256SUMS.txt](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/SHA256SUMS.txt)（含 Windows 校验值；Linux 校验值见上表） · Android 校验：[SHA256SUMS.txt](https://github.com/nailong-hub/OpenConverter/releases/download/v1.4.8-android/SHA256SUMS.txt) · [官网](https://openconverter.cv) · **macOS 暂无**

## 支持格式

| 平台 | 格式 | 密钥来源 | 状态 |
| :--- | :--- | :--- | :---: |
| 网易云音乐 | `.ncm` | 离线内嵌密钥 | v0.4.1 已测 1 / 1 |
| QQ 音乐 | `.mflac` / `.mgg*` / `musicex` | 本机已登录会话直连取 key | v0.4.1 已测 7 / 7 |
| 酷狗音乐 | `.kgg` v5 | 自动扫描 `KGMusicV3.db` | v0.4.1 已测 3 / 3 |
| 其他（`main` 已迁入 Rust 核心） | `.qmc*` / `.bkc*` / `.uc` / `.kwm` / `.kgm` / `.kgma` / `.vpr` / `.kgg.flac` | 离线解密或沿用对应密钥源 | 合成样本单测（待发版） |
| 在线解析 | Bilibili 公开单视频 | 随包/本机 `yt-dlp` 2026.12.12 | Windows v0.4.1 已测 |

## 许可证

[MIT + NO CLAUDE License (MITNC-1.0)](./LICENSE)（`LicenseRef-MITNC-1.0`，源码可用）。随 Windows 包分发的 `yt-dlp.exe` 2026.12.12 为按 The Unlicense 分发的独立第三方组件，见 [docs/third-party-yt-dlp-2026.12.12.txt](./docs/third-party-yt-dlp-2026.12.12.txt)。

<details>
<summary>限制与构建说明</summary>

- **Windows**：未代码签名（SmartScreen 提示时请核对 SHA-256）。免安装 ZIP 需完整解压后运行并依赖系统 Microsoft Edge WebView2 Runtime，详见 [docs/windows-portable.md](./docs/windows-portable.md)。v0.4.1 已修复子进程黑框、输出文件定位，并优化普通音频批处理并发。
- **Linux**：`.deb` 自动依赖 `ffmpeg`；`.AppImage` 需系统已装 `ffmpeg`；在线解析需本机已装 `yt-dlp`。Debian 12（`bookworm` x86_64，无头 Xvfb）已实测 `.deb` 安装与 `.deb`/`.AppImage` 启动渲染（`1100×720`）、`openconverter-core` 原生 `cargo test` 及真实 `.ncm` 转 FLAC。`.mflac`/`.kgg` 因 Linux 无 Windows QQ 进程会话与 `KGMusicV3.db` 自动扫描，需另行提供密钥；GUI 交互点击/拖拽未测。
- **范围与合规**：YouTube 当前不声明支持；不绕过登录、验证码、付费或 DRM，不上传音频至任何自建服务器。
- **构建**：`crates/openconverter-core`（`cargo test --locked` / `--no-default-features`）、`src-tauri`（`npx @tauri-apps/cli@2 build` + `tauri.linux.conf.json` / `tauri.windows.conf.json`）。Android `v1.4.8-android` 已随包编译 `arm64-v8a` / `x86_64` `libopenconverter_uniffi.so` 并保留 R8 debug 签名（与 `v1.4.7-android` 同证书，可覆盖安装）；CI 另有 `.github/workflows/release-android.yml` 自动构建校验。

</details>
