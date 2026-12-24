<div align="center">

<a href="https://openconverter.cv">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/readme-hero-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/readme-hero-light.svg">
    <img src="./assets/readme-hero-dark.svg" alt="OpenConverter — 本地无损音频转换与 Bilibili 单视频提取" width="100%">
  </picture>
</a>

### 把你的音乐留在本机

**本地解密无损音频 · 保留标签/封面/歌词 · 公开 Bilibili 单视频提取 · 零音频上传**

<p>
  <a href="https://openconverter.cv"><strong>官网 openconverter.cv</strong></a>
  &nbsp;·&nbsp;
  <a href="#下载">立即下载</a>
  &nbsp;·&nbsp;
  <a href="#支持格式">支持格式</a>
  &nbsp;·&nbsp;
  <a href="./README_EN.md">English</a>
</p>

[![Desktop v0.4.1](https://img.shields.io/badge/Desktop-v0.4.1-1db954?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v0.4.1)
[![Android v1.4.9](https://img.shields.io/badge/Android-v1.4.9-3ddc84?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v1.4.9-android)
[![CDN dl.openconverter.cv](https://img.shields.io/badge/CDN-R2%20dl.openconverter.cv-f38020?style=flat-square&logo=cloudflare&logoColor=white)](https://openconverter.cv/#download)
[![MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-24292e?style=flat-square)](./LICENSE)

</div>

---

OpenConverter 是一款基于 **Rust 核心**的跨平台音频工具：在桌面端（Tauri 2）与 Android 端本地将加密音频还原为 FLAC 等标准格式，并支持公开 Bilibili 单视频音频提取。

## 下载

> 主链接由 **Cloudflare R2 CDN**（`dl.openconverter.cv`）加速提供，GitHub Releases 同步保留镜像。**macOS 暂无。**

| 平台 | 安装包 | 大小 | SHA-256 |
| :--- | :--- | ---: | :--- |
| Windows x64 | [setup.exe](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-final-bundled-qa-setup.exe) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-final-bundled-qa-setup.exe) | 86.75 MB | `08dc35dcbb62bb8917dbfa4a93435a1e3e97a57a4e6543d16cf7c0b8ba8a4ce8` |
| Windows x64 | [portable.zip](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-qa-tauri-windows-x64-portable.zip) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-qa-tauri-windows-x64-portable.zip) | 109.82 MB | `3723a463bb3cb9aa253ffb9378343b0a4d5520eeda126f97c24dce8e8f38c3fd` |
| Linux x86_64 | [deb](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.deb) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.deb) | 5.86 MB | `b308d485064927c1a0970d2c88350a8fde89f5d2b2a973850630c654bcb09dc9` |
| Linux x86_64 | [AppImage](https://dl.openconverter.cv/releases/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.AppImage) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.1/openconverter-v0.4.1-tauri-linux-x64.AppImage) | 85.83 MB | `b7d24ee6e2e6f57ffad880845376ef2307c7625329a6394e49be94fab677fd85` |
| Android arm64-v8a | [apk](https://dl.openconverter.cv/releases/v1.4.9-android/openconverter-v1.4.9-android-arm64-v8a.apk) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v1.4.9-android/openconverter-v1.4.9-android-arm64-v8a.apk) | 34.76 MB | `1940f366c57ca012c97c7cba0b309e56d65181ee48b79b38af45a1f89149e3b7` |
| Android x86_64 | [apk](https://dl.openconverter.cv/releases/v1.4.9-android/openconverter-v1.4.9-android-x86_64.apk) · [GitHub](https://github.com/nailong-hub/OpenConverter/releases/download/v1.4.9-android/openconverter-v1.4.9-android-x86_64.apk) | 42.98 MB | `4339a6ba925fa43e891f3f28ac0a4b7d5c2c6e72cc15cda8ce4ca4001525a0da` |

校验清单：桌面 [v0.4.1 SHA256SUMS.txt](https://dl.openconverter.cv/releases/v0.4.1/SHA256SUMS.txt) · Android [v1.4.9 SHA256SUMS.txt](https://dl.openconverter.cv/releases/v1.4.9-android/SHA256SUMS.txt)

## 支持格式

| 平台 | 格式 | 密钥来源 | 验证状态 |
| :--- | :--- | :--- | :---: |
| 网易云音乐 | `.ncm` | 离线内嵌密钥 | v0.4.1 实测 1 / 1 |
| QQ 音乐 | `.mflac` / `.mgg*` / `musicex` | 本机已登录会话直连取 key | v0.4.1 实测 7 / 7 |
| 酷狗音乐 | `.kgg` v5 | 自动扫描 `KGMusicV3.db` | v0.4.1 实测 3 / 3 |
| 其他（`main` Rust 核心） | `.qmc*` / `.bkc*` / `.uc` / `.kwm` / `.kgm` / `.kgma` / `.vpr` / `.kgg.flac` | 离线解密或对应密钥源 | 合成单测（待桌面发版） |
| 在线提取 | Bilibili 公开单视频 | 桌面：`yt-dlp` 2026.12.12 · Android：内置纯 Kotlin 客户端 | Win v0.4.1 / Android v1.4.9 已测 |

<details>
<summary>平台说明、合规边界与构建方式</summary>

- **Windows**：未代码签名（SmartScreen 提示请核对 SHA-256）；免安装 ZIP 需完整解压并依赖 WebView2 Runtime，见 [docs/windows-portable.md](./docs/windows-portable.md)。
- **Linux**：`.deb` 自动依赖 `ffmpeg`；`.AppImage` 需系统 `ffmpeg`；在线提取需本机 `yt-dlp`。Debian 12（无头 Xvfb）已测安装、启动、核心单测与真实 `.ncm → FLAC`。
- **Android**：`v1.4.9-android` 内置 Rust UniFFI 库、B 站公开单视频提取、浅/深主题 UI 与封面 LRU 缓存，以及 `dl.openconverter.cv` 优先更新镜像；保留 R8 debug 签名（与 `v1.4.7` / `v1.4.8` 同证书，可覆盖安装）。已过 49 suites / 249 项 JVM 单测与 HUAWEI `CDY-AN00`（Android 10）真机实测。
- **合规边界**：不声明支持 YouTube（Android 端明确拦截）；不绕过登录、验证码、付费或 DRM，不上传音频至任何自建服务器。
- **构建**：`crates/openconverter-core`（`cargo test --locked`）、`src-tauri`（`npx @tauri-apps/cli@2 build`）；Android CI 见 `.github/workflows/release-android.yml`。

</details>

---

<sub>协议：[MIT + NO CLAUDE License (MITNC-1.0)](./LICENSE)（源码可用）。Windows 包内置第三方组件 `yt-dlp.exe` 2026.12.12 遵循 The Unlicense，见 [docs/third-party-yt-dlp-2026.12.12.txt](./docs/third-party-yt-dlp-2026.12.12.txt)。</sub>
