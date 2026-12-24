# Windows x64 免安装 ZIP（QA）

将 ZIP **完整解压**到可写目录，在解压目录运行 `openconverter.exe`。请保留同目录的 FFmpeg、ffprobe、WebView2Loader.dll 和 `yt-dlp.exe`（包含固定版本、SHA-256 侧车文件）。此包不执行安装程序，也不是历史单文件自解压 EXE。系统必须已有 Microsoft Edge WebView2 Runtime；Loader DLL 不包含运行时。

“免安装”仅指分发方式。应用仍使用当前用户的应用数据目录（通常为 `%APPDATA%\com.openconverter.app`）保存配置和历史，可能与安装版共用数据；不会自动将这些数据隔离在解压目录内。

## 从本机 Release 重建

Windows x64、PowerShell 5.1、Python 3.11+ 标准库。在仓库根目录运行。清单和输出目录需位于本地磁盘，不经过符号链接、目录联接等重解析点。已有当前版本的 Tauri Release 时，可跳过下方 Cargo 构建步骤。

从源码构建还需安装 Tauri CLI 2、Rust `stable-x86_64-pc-windows-gnullvm`、Node 和前端依赖，准备好 Cargo 锁文件对应的依赖缓存与 NSIS 工具。将 LLVM-MinGW x64 UCRT 的 `bin` 加入当前 PowerShell 的 PATH，在 `scripts/win-deps/` 放置 `ffmpeg.exe` 和 `ffprobe.exe`。

```powershell
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnullvm'
cargo tauri build --ci --target x86_64-pc-windows-gnullvm --bundles nsis --config src-tauri/tauri.windows.conf.json -- --frozen
if ($LASTEXITCODE) { throw 'Build failed' }
$version = '0.4.1'
$out = New-Item -ItemType Directory -Path "release\qa-zip-$version" -ErrorAction Stop
$manifest = Join-Path $out.FullName 'build-manifest.json'
python -B scripts/package-windows-zip.py --version $version --write-manifest $manifest
if ($LASTEXITCODE) { throw 'Inventory failed' }
python -B scripts/package-windows-zip.py --version $version --manifest $manifest --output-dir $out.FullName
if ($LASTEXITCODE) { throw 'Packaging failed' }
python -B scripts/test-package-windows-zip.py
```

[打包脚本](../scripts/package-windows-zip.py)仅从 `src-tauri/target/x86_64-pc-windows-gnullvm/release/` 读取上述八个文件；目录中其他内容不会打包。传入已有构建清单时跳过 `--write-manifest`。清单记录版本、绝对路径、长度及 SHA-256，留在本机供复核，不加入 ZIP。自行创建清单是记录当前构建，不能独立证明来源可信。ZIP 和清单均拒绝覆盖，复建请选新的本地输出目录。随包 `yt-dlp.exe` 固定为 2026.12.12；它是按 The Unlicense 分发的独立第三方组件，不由 OpenConverter 的 MITNC-1.0 覆盖或再许可；见 `docs/third-party-yt-dlp-2026.12.12.txt`。

脚本核对 `package.json`、`src-tauri/tauri.conf.json` 与主程序版本、AMD64 PE32+ 文件头及清单，固定条目顺序与时间戳，回读验证后再发布 ZIP，输出 JSON 含文件大小及 SHA-256。按相同输入和相同 Python/zlib 版本比较 ZIP 哈希；不保证不同编译或压缩工具版本字节一致。[本地测试](../scripts/test-package-windows-zip.py)不执行应用，打包成功不代表已验证实际启动、拖放或安装。
