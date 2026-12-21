<div align="center">

<img src="build/icons/icon.png" alt="OpenConverter" width="76">

# OpenConverter

将已下载的加密音频在本地还原为无损 FLAC，保留标签、封面与歌词。

[![Release](https://img.shields.io/badge/release-v0.4.0-1db954?style=flat-square)](https://github.com/nailong-hub/OpenConverter/releases/tag/v0.4.0)
[![Platform](https://img.shields.io/badge/platform-Windows%20x64-0078d4?style=flat-square)](#下载-v040)
[![Core](https://img.shields.io/badge/core-Rust%20%2B%20Tauri%202-24292e?style=flat-square)](#构建与测试)
[![License: MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-d22128?style=flat-square)](LICENSE)

[下载 v0.4.0](#下载-v040) · [支持平台](#支持平台) · [官网](https://openconverter.cv) · [English](#english)

</div>

## 下载 `v0.4.0`

Windows x64 预览版（Rust + Tauri 2，约 63 MB，随包附带 `ffmpeg`）：

| 资产 | 大小 | SHA-256 |
| :--- | ---: | :--- |
| [setup.exe](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-windows-x64-setup.exe) | 60.25 MiB (`63,175,643 B`) | `6ceac2372f717196034f30d30a3850485bc16d81e8da4160e402e82ca04904eb` |
| [portable.exe](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-windows-x64-portable.exe) | 60.21 MiB (`63,136,729 B`) | `19a710a64370fbb05be7029f288d6dae3b6a965ec8d2f991ea8496561f258da2` |
| [SHA256SUMS.txt](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/SHA256SUMS.txt) | 233 B | `eebceafec009422558b7fb00d76d7b543060fd83b0f665f863fb7ff9b1b5b3a9` |

## 支持平台

| 平台 | 格式 | 密钥来源 | 实测 |
| :--- | :--- | :--- | :---: |
| 网易云音乐 | `.ncm` | 离线内嵌密钥 | 1 / 1 |
| QQ 音乐 | `.mflac` / `musicex` | 本机已登录会话直连取 key | 7 / 7 |
| 酷狗音乐 | `.kgg` v5 | 自动扫描 `KGMusicV3.db` | 3 / 3 |

<sub>11/11 样本通过 `openconverter-core` 回归与 `ffmpeg` 全曲解码；`.kwm`、`.kgm`、`.uc` 与 `yt-dlp` 暂未迁入 Tauri `v0.4.0`。</sub>

<details>
<summary>验证边界、合规说明与限制</summary>

- **未代码签名**：Windows 可执行文件可能触发 SmartScreen 提示，运行前请核对上方 SHA-256。
- **未实测项**：仅发布 Windows x64（`gnullvm`），不含 macOS / Linux / Android APK；原生文件拖拽、系统选择器、`setup.exe` 安装卸载与 `portable.exe` 自解压启动尚未实测。
- **隐私与合规**：解密与封装均在本机完成，不上传音频、Cookie 或密钥至任何自建服务器。仅在补全歌词/封面或为 QQ `musicex` 获取单曲 ekey 时直连对应平台。仅限用户有权访问的音频内容，不绕过付费、会员、地区或 DRM 限制。
- **回归说明**：`.ncm` 写入 `D:` 测试目录曾偶发 `os error 32` 文件占用，写 `C:` 与重试通过。

</details>

<details id="构建与测试">
<summary>构建、测试与 Android 现状</summary>

```bash
# Rust 核心（默认桌面 feature 15/15；纯离线 --no-default-features 9/9）
cd crates/openconverter-core && cargo test --locked && cargo test --locked --no-default-features

# UniFFI 绑定（4/4）
cd crates/openconverter-uniffi && cargo test --locked && cargo build --locked --features bindgen

# 渲染层与桌面检查
npm install && npm run build:renderer && npm run check:commercial && npm test
node scripts/check-android-version.js --tag v0.4.0

# Tauri Windows x64 安装包（需 gnullvm 工具链）
cargo-tauri build --bundles nsis --target x86_64-pc-windows-gnullvm
```

Android 端已接入 `crates/openconverter-uniffi` 与可选 Kotlin 适配器（保留 Compose UI 与原默认注册表），但构建机缺乏 JDK 与 Android NDK，尚未编译 `.so` 或 APK。签名参数改为读取环境变量（`OC_KEYSTORE_PATH` / `OC_KEYSTORE_PASSWORD` / `OC_KEY_ALIAS` / `OC_KEY_PASSWORD`）或 `android/local.properties`（早期提交含旧口令，发版前需轮换密钥库）。

</details>

## 许可证

采用 [MIT + NO CLAUDE License (MITNC-1.0)](./LICENSE)（`LicenseRef-MITNC-1.0`，源码可用 / source-available）。除 Anthropic, PBC 及其关联方与相关系统外，其余用户享有类 MIT 许可条款；全文见 [LICENSE](./LICENSE)。

<a id="english"></a>

> **English**: OpenConverter `v0.4.0` restores authorized `.ncm` (1/1), QQ `.mflac` / `musicex` (7/7), and Kugou `.kgg` v5 (3/3) tracks to lossless FLAC locally with tags, cover art, and lyrics (~63 MB Windows x64 Tauri 2 preview, unsigned, no Android APK yet). Licensed under [MITNC-1.0](./LICENSE) (`LicenseRef-MITNC-1.0`, source-available). Legacy Electron docs remain in [`README_EN.md`](README_EN.md).
