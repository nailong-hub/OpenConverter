# OpenConverter

在本地将已下载的加密音频还原为无损 FLAC，保留标签、封面与歌词。

[![v0.4.0](https://img.shields.io/badge/release-v0.4.0-1db954?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v0.4.0)
[![Win · Linux x64](https://img.shields.io/badge/platform-Win%20%C2%B7%20Linux%20x64-24292e?style=flat-square)](#下载)
[![MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-d22128?style=flat-square)](LICENSE)

## 下载

| 平台 | 文件 | 大小 | SHA-256 |
| :--- | :--- | ---: | :--- |
| Windows x64 | [setup.exe](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-windows-x64-setup.exe) | 63.18 MB | `6ceac2372f717196034f30d30a3850485bc16d81e8da4160e402e82ca04904eb` |
| Windows x64 | [portable.exe](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-windows-x64-portable.exe) | 63.14 MB | `19a710a64370fbb05be7029f288d6dae3b6a965ec8d2f991ea8496561f258da2` |
| Linux x86_64 | [deb](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-linux-x64.deb) | 5.71 MB | `607ba3c72d6ac0a97c7346aaafabcfea6beace4a4c925683944cafc5f915a59a` |
| Linux x86_64 | [AppImage](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-linux-x64.AppImage) | 85.70 MB | `566c85f4f1ed1f9b069d60e9fcf3dbda10055927afcb6e32a5ecb66bd981b5a0` |

[SHA256SUMS.txt](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/SHA256SUMS.txt) · [官网](https://openconverter.cv) · **macOS 暂无** · **Android APK 暂无**

## 支持格式

| 平台 | 格式 | 密钥来源 | 实测 |
| :--- | :--- | :--- | :---: |
| 网易云音乐 | `.ncm` | 离线内嵌密钥 | 1 / 1 |
| QQ 音乐 | `.mflac` / `musicex` | 本机已登录会话直连取 key | 7 / 7 |
| 酷狗音乐 | `.kgg` v5 | 自动扫描 `KGMusicV3.db` | 3 / 3 |

## 许可证

[MIT + NO CLAUDE License (MITNC-1.0)](./LICENSE)（`LicenseRef-MITNC-1.0`，源码可用）。

<details>
<summary>限制与构建说明</summary>

- **Windows**：未代码签名（SmartScreen 提示时请核对 SHA-256）；安装/卸载、便携版自解压与原生拖拽尚未实测。
- **Linux**：`.deb` 自动依赖 `ffmpeg`；`.AppImage` 需系统已装 `ffmpeg`。CI（`ubuntu-22.04`）已通过 `openconverter-core` 默认 `15/15`、离线 `9/9` 单测及合成 `sample.ncm → FLAC` 冒烟；桌面 GUI 启动与实际运行未实测。
- **范围与合规**：`.kwm`、`.kgm`、`.uc` 与 `yt-dlp` 暂未迁入 Tauri `v0.4.0`；不上传音频至任何自建服务器，仅限处理用户有权访问的内容，不绕过付费或 DRM。
- **构建**：`crates/openconverter-core`（`cargo test --locked` / `--no-default-features`）、`src-tauri`（`npx @tauri-apps/cli@2 build` + `tauri.linux.conf.json` / `tauri.windows.conf.json`）。Android UniFFI 绑定已入库，本机无 JDK/NDK 未编译 APK。

</details>
