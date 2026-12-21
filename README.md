<div align="center">

<p align="center">
  <img src="build/icons/icon.png" alt="OpenConverter" width="96">
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand-wordmark.png">
    <img src="assets/brand-wordmark-light.png" alt="OpenConverter" width="360">
  </picture>
</p>

<p align="center">
  基于 Rust 核心与 Tauri 2 的本地无损音频转换工具（Windows x64 预览版 <code>v0.4.0</code>）
</p>

<p align="center">
  <a href="https://github.com/nailong-hub/OpenConverter/releases/tag/v0.4.0"><img src="https://img.shields.io/badge/release-v0.4.0-1db954?style=flat-square" alt="Release v0.4.0"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078d4?style=flat-square" alt="Windows x64">
  <img src="https://img.shields.io/badge/core-Rust%20%2B%20Tauri%202-24292e?style=flat-square" alt="Rust + Tauri 2">
  <a href="./LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-555555?style=flat-square" alt="License Apache-2.0"></a>
</p>

<p align="center">
  <a href="#下载与校验-v040">下载 v0.4.0</a> ·
  <a href="#已验证支持范围">支持范围</a> ·
  <a href="#源码构建与测试">构建与测试</a> ·
  <a href="#english-summary">English Summary</a>
</p>

</div>

---

OpenConverter 将用户有权访问的加密音频在本地解密并封装为无损 FLAC，保留元数据、封面与歌词。

`v0.4.0` 以 Rust 核心（[`crates/openconverter-core`](crates/openconverter-core)）与 Tauri 2 桌面外壳（[`src-tauri`](src-tauri)）构建，1:1 复用现有 React 渲染层。安装包与 Portable 单文件约 **63 MB**（较 Electron `v0.3.12` 的 ~137 MB 缩减约 54%），随包附带 `ffmpeg.exe`、`ffprobe.exe` 与 `WebView2Loader.dll`，运行时不依赖系统 `PATH`。

> 原英文文档 [`README_EN.md`](README_EN.md) 保留的是早期 Electron / Android 说明，尚未同步至 `v0.4.0`；当前版本摘要见文末 [English Summary](#english-summary)。

## 界面参考

<p align="center">
  <img src="assets/screenshots/desktop-convert.png" alt="OpenConverter 桌面转换界面参考" width="88%">
</p>

<p align="center">
  <sub>上图为 <code>v0.3.9</code> Linux 桌面端截图。Tauri <code>v0.4.0</code> 1:1 复用同一渲染层；Windows <code>v0.4.0</code> 窗口实机截图尚未采集。</sub>
</p>

## 已验证支持范围

以下 3 个平台已通过 [`crates/openconverter-core`](crates/openconverter-core)（`038d477`）真实样本回归（**11/11** `pcmEqual`、`STREAMINFO_MD5` 匹配、`ffmpeg` 全曲解码 `stderrLines=0`，标签、封面与歌词齐全）：

| 平台与格式 | 样本数 | 密钥来源与处理 | 验证备注 |
| :--- | :---: | :--- | :--- |
| 网易云音乐 `.ncm` | 1 / 1 | 离线解析内嵌 AES / RC4 密钥 | 保留内嵌封面、标题/艺人/专辑标签，生成 `.lrc` 并写入内嵌歌词 |
| QQ 音乐 `.mflac` / `musicex` v1 | 7 / 7 | 自动检测运行且已登录的本机 QQ 音乐会话，直连平台接口获取单曲 ekey 并缓存 | 修复 `0x7fff` 偏移回绕并恢复 FLAC CRC-16 末字节；7 首输出字节数与 Electron 版一致 |
| 酷狗音乐 `.kgg` v5 | 3 / 3 | 自动扫描本机 `KGMusicV3.db`（缺密钥时按需重扫） | TEA 解包 + QMC2（Map / RC4），剥离 15 字节固定尾部标记；3 首输出字节数与 Electron 版一致；遇到 v7 格式提示 Issue #6 |

S3 打包阶段另在剥离 `win-deps` 的 `PATH` 下，用 `openconverter-core.exe` 与随包 `ffmpeg.exe` / `ffprobe.exe` 抽测三平台各 1 首通过（注：`.ncm` 前两次写入 `D:` 测试目录曾偶发 `os error 32` 文件占用，写 `C:` 与重试 `D:` 均通过，未定位瞬时持锁进程）。

**未迁移与不保证范围**：`.kwm`、`.kgm`、`.uc` 以及链接解析 / `yt-dlp` 在 Tauri `v0.4.0` 中暂未迁入 Rust 核心，界面仅提示未迁移，不在本版保障范围内。

## 下载与校验 (`v0.4.0`)

发布页：[GitHub Release `v0.4.0`](https://github.com/nailong-hub/OpenConverter/releases/tag/v0.4.0)

| 资产 | 大小 | SHA-256 |
| :--- | ---: | :--- |
| [`openconverter-v0.4.0-tauri-windows-x64-setup.exe`](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-windows-x64-setup.exe) | 63,175,643 B (60.25 MiB) | `6ceac2372f717196034f30d30a3850485bc16d81e8da4160e402e82ca04904eb` |
| [`openconverter-v0.4.0-tauri-windows-x64-portable.exe`](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/openconverter-v0.4.0-tauri-windows-x64-portable.exe) | 63,136,729 B (60.21 MiB) | `19a710a64370fbb05be7029f288d6dae3b6a965ec8d2f991ea8496561f258da2` |
| [`SHA256SUMS.txt`](https://github.com/nailong-hub/OpenConverter/releases/download/v0.4.0/SHA256SUMS.txt) | 233 B | `eebceafec009422558b7fb00d76d7b543060fd83b0f665f863fb7ff9b1b5b3a9` |

已用 `7z x` 核实安装包与 Portable 包内均包含 `openconverter.exe`、`WebView2Loader.dll`、`ffmpeg.exe` 与 `ffprobe.exe`；`llvm-objdump` 检查主程序无 MinGW 运行时 DLL 依赖。下载后可用 PowerShell 校验：

```powershell
Get-FileHash .\openconverter-v0.4.0-tauri-windows-x64-setup.exe -Algorithm SHA256
```

**当前未验证项与限制**：

- **Windows 未代码签名**：运行前请核对 SHA-256，SmartScreen 可能弹出未知发布者提示。
- **GUI 与安装流程未实测**：尚未在 `v0.4.0` 上启动 GUI 验证原生拖拽、文件选择器、`oc_invoke` IPC、WebView2 实际渲染一致性，也未实测 `setup.exe` 安装/卸载及 `portable.exe` 自解压启动。
- **平台覆盖**：仅发布 Windows x64（`x86_64-pc-windows-gnullvm`）产物，未构建 MSVC、macOS 或 Linux 包。

## Android 端现状

- [`crates/openconverter-uniffi`](crates/openconverter-uniffi)、由 `uniffi-bindgen 0.29.5` 生成的 [`openconverter_uniffi.kt`](android/app/src/main/kotlin/uniffi/openconverter_uniffi/openconverter_uniffi.kt) 及可选适配器（[`RustCoreDecoders.kt`](android/app/src/main/kotlin/com/openconverter/app/decoders/RustCoreDecoders.kt)、`DefaultDecoders.registryWithRustCore`）已接入源码，保留 Jetpack Compose UI 与原默认 `DefaultDecoders.registry(...)`。
- 因当前构建机缺乏 JDK 与 Android NDK，尚未交叉编译 `.so` 动态库、运行 Gradle Kotlin 单测或构建 APK，也未完成真机验证。**`v0.4.0` Release 不附带 Android APK。**
- Android release 签名参数已改为从环境变量（`OC_KEYSTORE_PATH`、`OC_KEYSTORE_PASSWORD`、`OC_KEY_ALIAS`、`OC_KEY_PASSWORD`）或 `android/local.properties` 读取；早期提交曾包含硬编码签名口令，新发版前应按已泄漏评估轮换密钥库。

## 本地处理与合规边界

- 音频解密、标签合并与封装全部在本机完成，不设自建转换服务器，不收集或上传任何音频、Cookie 或密钥。
- 仅在拉取歌词/封面，或为 QQ `musicex` 曲目直连对应平台接口取回单曲 ekey 时发起网络请求；本机登录态与密钥仅在本机内存或本地安全存储中使用。
- 仅限用于处理用户有权访问的音频内容，不绕过付费、会员、地区或 DRM 限制。

## 仓库结构

```text
crates/openconverter-core/     # Rust 解码、本机检测、歌词封面与转换管线（含 CLI）
crates/openconverter-uniffi/   # 面向 Android 的纯离线 UniFFI 绑定（--no-default-features 核心）
src-tauri/                     # Tauri 2 桌面外壳（复用 React 渲染层）
src/                           # 前端渲染层与原 Electron 桌面端实现/测试
android/                       # Jetpack Compose Android 客户端与 UniFFI 可选接入
scripts/                       # 版本校验与构建辅助脚本
```

## 源码构建与测试

### Rust 核心与 UniFFI（本机已通过）

```bash
# 默认桌面 feature（15/15）
cd crates/openconverter-core && cargo test --locked

# 纯离线 Android feature（9/9，无 OpenSSL / C sqlite3 依赖）
cd crates/openconverter-core && cargo test --locked --no-default-features

# UniFFI 绑定测试与 bindgen 构建（4/4）
cd crates/openconverter-uniffi && cargo test --locked && cargo build --locked --features bindgen
```

命令行回归入口（不打印任何凭据或密钥）：

```bash
openconverter-core probe-env
openconverter-core convert --out <DIR> --format flac --ffmpeg <PATH> --ffprobe <PATH> <INPUT>...
```

### 渲染层、桌面端与版本校验

```bash
npm install
npm run build:renderer
npm run check:commercial
npm test
node scripts/check-android-version.js --tag v0.4.0

# Windows x64 Tauri NSIS 打包（gnullvm 工具链需在环境中配置）
cargo-tauri build --bundles nsis --target x86_64-pc-windows-gnullvm
```

### Android UniFFI 交叉编译与单测（需 JDK 17 + Android NDK r27c，本机未执行）

```bash
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ndk --locked
export ANDROID_NDK_HOME=/path/to/android-ndk
bash android/scripts/build-rust-android.sh
bash android/scripts/fetch-ffmpeg-kit.sh
cd android && ./gradlew testDebugUnitTest assembleDebug --no-daemon
```

## 许可证

以仓库根目录现有 [LICENSE](LICENSE) 文件为准（Apache License 2.0）。

---

## English Summary

OpenConverter `v0.4.0` is a Windows x64 preview built on a Rust core (`crates/openconverter-core`) and a Tauri 2 desktop shell (`src-tauri`), reusing the existing React renderer 1:1. Packaged installer and portable binaries are ~63 MB (~54% smaller than Electron `v0.3.12`) and bundle `ffmpeg.exe`, `ffprobe.exe`, and `WebView2Loader.dll`.

- **Verified platforms (11/11 real samples in `openconverter-core` `038d477`, `pcmEqual`, matching `STREAMINFO_MD5`, `ffmpeg` stderr 0)**: NetEase `.ncm` (1/1, offline embedded key), QQ Music `.mflac` / `musicex` v1 (7/7, auto-detects signed-in local QQ Music session), and Kugou `.kgg` v5 (3/3, auto-scans local `KGMusicV3.db`). Outputs FLAC with metadata, cover art, and lyrics.
- **Not migrated / not guaranteed in Tauri `v0.4.0`**: `.kwm`, `.kgm`, `.uc`, and `links:resolve` / `yt-dlp` return an explicit unmigrated notice.
- **Downloads**: [GitHub Release `v0.4.0`](https://github.com/nailong-hub/OpenConverter/releases/tag/v0.4.0) (`setup`: `63,175,643 B`, `portable`: `63,136,729 B`, plus `SHA256SUMS.txt`). Windows binaries are **unsigned** (SmartScreen warning expected). GUI drag-and-drop, file pickers, `oc_invoke` IPC, live WebView2 rendering, `setup.exe` install/uninstall, and `portable.exe` extraction launch are not yet runtime-verified.
- **Android**: UniFFI bindings (`crates/openconverter-uniffi`), generated Kotlin bindings, and optional adapters are checked in while preserving Compose UI and the default registry. No `.so` or APK was built or verified (build host lacked JDK/NDK), so no Android APK ships in `v0.4.0`.
- **Privacy & scope**: Decryption and muxing run locally with no OpenConverter backend server and no credential or audio uploads. Network access is limited to lyrics/cover lookup or direct platform ekey queries for `musicex`. Only for audio content you are authorized to access; does not bypass paid, VIP, region, or DRM restrictions.
- **License**: See [`LICENSE`](LICENSE) (Apache License 2.0). Older Electron/Android documentation remains in [`README_EN.md`](README_EN.md).
