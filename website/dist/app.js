(() => {
  'use strict';

  const I18N = {
    zh: {
      'doc.title': 'OpenConverter — 本地无损音频转换工具',
      'nav.platforms': '支持平台',
      'nav.how': '工作原理',
      'nav.download': '下载',
      'nav.faq': '常见问题',
      'hero.badge': 'v0.4.0 · Windows x64 预览版',
      'hero.title': '把你已获取的加密音频，在本地无损还原为 FLAC。',
      'hero.sub': '基于 Rust 核心（<code>openconverter-core</code>）与 Tauri 2 桌面外壳重构。当前保障网易云 <code>.ncm</code>、QQ 音乐 <code>.mflac</code> / <code>musicex</code> 与酷狗 <code>.kgg</code> v5 三个已验证平台，输出保留元数据、封面与歌词；安装包约 63 MB。',
      'hero.ctaSetup': '下载安装包 (60.25 MiB)',
      'hero.ctaPortable': 'Portable 单文件 (60.21 MiB)',
      'hero.ctaNotes': 'Release 说明',
      'metrics.samples': '真实样本回归通过',
      'metrics.size': '较 v0.3.12 缩减约 54%',
      'metrics.platforms': '已验证保障平台',
      'metrics.upload': '上传音频或凭据',
      'hero.caption': '界面参考：v0.3.9 Linux 桌面端截图（Tauri v0.4.0 1:1 复用同一渲染层；Windows v0.4.0 GUI 尚未完成实机截图验收）。',
      'platforms.eyebrow': '已验证支持范围',
      'platforms.title': '仅列实测通过的 3 个平台',
      'platforms.desc': '以下格式均已通过 <code>openconverter-core</code>（<code>038d477</code>）真实样本回归：11/11 <code>pcmEqual</code>、<code>STREAMINFO_MD5</code> 匹配、<code>ffmpeg</code> 全曲解码 <code>stderr=0</code>，输出为含标签、封面与歌词的 FLAC。',
      'platforms.ncmCount': '1 / 1 实测',
      'platforms.ncmTitle': '网易云音乐',
      'platforms.ncmDesc': '解析内嵌 AES/RC4 密钥、元数据与封面图片，还原无损 FLAC，并支持匹配本地/在线歌词与内嵌标签。',
      'platforms.ncmLi1': '离线解码，无需账号登录',
      'platforms.ncmLi2': '保留内嵌封面与标题/艺人/专辑标签',
      'platforms.ncmLi3': '同步生成外挂 .lrc 并写入内嵌歌词',
      'platforms.qqCount': '7 / 7 实测',
      'platforms.qqTitle': 'QQ 音乐',
      'platforms.qqDesc': '支持 <code>musicex</code> v1 及内嵌 QMCv2 密钥。在本机 QQ 音乐运行且已登录时自动检测会话取回单曲 ekey，修复 <code>0x7fff</code> 回绕并恢复尾部 FLAC CRC-16 末字节。',
      'platforms.qqLi1': '自动检测本机会话，仅直连平台接口',
      'platforms.qqLi2': '7 首输出字节数与 Electron 版完全一致',
      'platforms.qqLi3': '补全封面、元信息与内嵌/外挂歌词',
      'platforms.kgCount': '3 / 3 实测',
      'platforms.kgTitle': '酷狗音乐',
      'platforms.kgDesc': '自动扫描本机 <code>KGMusicV3.db</code> 读取密钥并执行 TEA 解包与 QMC2（Map / RC4）解密，自动剥离 15 字节尾部标记使 FLAC 全曲无报错解码。',
      'platforms.kgLi1': '缺密钥时支持按需重扫本地数据库',
      'platforms.kgLi2': '3 首输出字节数与 Electron 版完全一致',
      'platforms.kgLi3': '检测 v7 格式时给出 Issue #6 明确提示',
      'platforms.note': '范围说明：<code>.kwm</code>、<code>.kgm</code>、<code>.uc</code> 以及链接解析 / <code>yt-dlp</code> 在 Tauri v0.4.0 中暂未迁移，仅返回未迁移提示，不在本版保障范围内。',
      'how.eyebrow': '转换流程',
      'how.title': '工作原理',
      'how.desc': '音频解密与容器封装全部在你的电脑上完成，随包附带 <code>ffmpeg.exe</code>、<code>ffprobe.exe</code> 与 <code>WebView2Loader.dll</code>，不依赖系统环境变量。',
      'how.s1Title': '本机识别与密钥定位',
      'how.s1Desc': '按文件头/尾结构识别格式：<code>.ncm</code> 直接读取内嵌密钥；<code>.kgg</code> v5 自动扫描本机 <code>KGMusicV3.db</code>；<code>musicex</code> 优先读取本地缓存或检测本机已登录的 QQ 音乐会话直连官方接口取回单曲 ekey。',
      'how.s2Title': 'Rust 核心流式解密与校验',
      'how.s2Desc': '<code>openconverter-core</code> 在本地执行 AES/RC4/TEA/QMC2 解密，正确处理 <code>0x7fff</code> 偏移回绕与 15 字节固定尾部标记，保证输出音频流完整并通过 <code>ffmpeg</code> 全曲校验。',
      'how.s3Title': '无损封装标签、封面与歌词',
      'how.s3Desc': '通过随包 <code>ffprobe</code> 保留原始标签并与内嵌/在线元数据合并（避免覆盖原有标签），按需写入封面图与内嵌歌词，并同时输出同名 <code>.lrc</code> 文件。',
      'dl.eyebrow': '下载 v0.4.0',
      'dl.title': 'Windows x64（Tauri + Rust 核心预览版）',
      'dl.desc': '以下链接直连 GitHub Release <code>v0.4.0</code> 官方资产，均已通过字节数与 SHA-256 实下核对。',
      'dl.setupKind': 'NSIS 安装包（currentUser）',
      'dl.setupDesc': '标准用户级安装程序，已通过 <code>7z x</code> 核实内含 <code>openconverter.exe</code>、<code>WebView2Loader.dll</code>、<code>ffmpeg.exe</code> 与 <code>ffprobe.exe</code>。',
      'dl.btnSetup': '下载安装包',
      'dl.portableKind': 'Portable 单文件',
      'dl.portableDesc': '免安装单文件，启动时静默解压到 <code>%LOCALAPPDATA%\\OpenConverter-Portable\\v0.4.0</code> 后运行；4 个运行文件与 <code>tauri-win-unpacked</code> 哈希一致。',
      'dl.btnPortable': '下载 Portable 版',
      'dl.copy': '复制',
      'dl.sumsTitle': '校验文件：',
      'dl.caveatTitle': '发布前验证边界（如实披露）',
      'dl.caveatBody': 'Windows 程序当前未代码签名；GUI 窗口拖拽、文件选择器、<code>oc_invoke</code> IPC、WebView2 实际渲染、<code>setup.exe</code> 安装/卸载及 <code>portable.exe</code> 自解压启动均尚未实测。本版仅提供 Windows x64（<code>gnullvm</code>）产物，不包含 Android APK、macOS 或 Linux 包。三平台转换结论基于 <code>openconverter-core</code> CLI 与随包 <code>ffmpeg/ffprobe</code> 实测。',
      'faq.title': '常见问题',
      'faq.q1': 'Windows 弹出 SmartScreen「未知发布者」警告怎么办？',
      'faq.a1': '<code>v0.4.0</code> 的 Windows 可执行文件尚未进行代码签名，因此 Windows Defender SmartScreen 会提示未知发布者。下载后请先对比上方 <code>SHA-256</code> 或 <code>SHA256SUMS.txt</code>，确认来自 <code>github.com/nailong-hub/OpenConverter</code> 的官方 Release 后再决定是否继续运行。',
      'faq.q2': '会不会上传我的音频、Cookie 或密钥？',
      'faq.a2': '不会。音频解密与转码全部在本机完成，OpenConverter 不设自建转换服务器，也不收集或上传任何音频与账号凭据。仅在自动补全歌词/封面，或为 <code>musicex</code> 曲目直连对应音乐平台获取单曲 ekey 时才会发起对应网络请求；本机登录态与密钥仅在本机内存或安全存储中使用。',
      'faq.q3': '为什么这个版本没有附带 Android APK？',
      'faq.a3': '仓库中已接入面向 <code>.ncm</code>、<code>.mflac</code> / <code>musicex</code> 和 <code>.kgg</code> v5 的 Rust UniFFI 绑定（<code>crates/openconverter-uniffi</code>）与可选 Kotlin 适配器，但因当前构建机缺乏 JDK 与 Android NDK，尚未编译 <code>.so</code> 动态库与 APK，也未完成真机验证，因此 <code>v0.4.0</code> Release 不附带 Android APK。',
      'faq.q4': '其他加密格式（如 .kwm / .kgm / .uc）和链接解析可用吗？',
      'faq.a4': '在 Tauri <code>v0.4.0</code> 中暂不保证。<code>.kwm</code>、<code>.kgm</code>、<code>.uc</code> 与 <code>links:resolve</code> / <code>yt-dlp</code> 尚未迁入 Rust 核心，界面仅保留提示并明确说明未迁移。当前版本仅承诺网易云 <code>.ncm</code>、QQ 音乐 <code>.mflac</code> / <code>musicex</code> 与酷狗 <code>.kgg</code> v5 的转换验证。',
      'footer.compliance': '仅限处理用户有权访问的音频内容，不绕过付费、会员、地区或 DRM 限制。',
      'toast.copied': '已复制到剪贴板',
      'toast.copyFailed': '复制失败，请手动选中复制',
    },
    en: {
      'doc.title': 'OpenConverter — Local Lossless Audio Converter',
      'nav.platforms': 'Platforms',
      'nav.how': 'How it works',
      'nav.download': 'Download',
      'nav.faq': 'FAQ',
      'hero.badge': 'v0.4.0 · Windows x64 Preview',
      'hero.title': 'Restore encrypted audio you own into lossless FLAC, locally.',
      'hero.sub': 'Rebuilt on a Rust core (<code>openconverter-core</code>) with a Tauri 2 desktop shell. This release guarantees 3 verified platforms — NetEase <code>.ncm</code>, QQ Music <code>.mflac</code> / <code>musicex</code>, and Kugou <code>.kgg</code> v5 — preserving tags, cover art, and lyrics in a ~63 MB package.',
      'hero.ctaSetup': 'Download Setup (60.25 MiB)',
      'hero.ctaPortable': 'Portable EXE (60.21 MiB)',
      'hero.ctaNotes': 'Release Notes',
      'metrics.samples': 'Real samples verified',
      'metrics.size': '~54% smaller vs v0.3.12',
      'metrics.platforms': 'Verified platforms',
      'metrics.upload': 'Audio or credential uploads',
      'hero.caption': 'UI reference: v0.3.9 Linux desktop screenshot (Tauri v0.4.0 reuses the same renderer 1:1; Windows v0.4.0 GUI screenshots are not yet captured).',
      'platforms.eyebrow': 'Verified Scope',
      'platforms.title': 'Only the 3 tested platforms',
      'platforms.desc': 'Every format below passed real-sample regression in <code>openconverter-core</code> (<code>038d477</code>): 11/11 <code>pcmEqual</code>, matching <code>STREAMINFO_MD5</code>, and <code>ffmpeg</code> full-decode <code>stderr=0</code> with tags, cover art, and lyrics.',
      'platforms.ncmCount': '1 / 1 verified',
      'platforms.ncmTitle': 'NetEase Cloud Music',
      'platforms.ncmDesc': 'Extracts embedded AES/RC4 keys, metadata, and cover art to restore lossless FLAC with local/online lyrics and embedded tags.',
      'platforms.ncmLi1': 'Offline decode, no login required',
      'platforms.ncmLi2': 'Preserves embedded cover and title/artist/album tags',
      'platforms.ncmLi3': 'Writes sidecar .lrc and embedded lyrics',
      'platforms.qqCount': '7 / 7 verified',
      'platforms.qqTitle': 'QQ Music',
      'platforms.qqDesc': 'Supports <code>musicex</code> v1 and embedded QMCv2 keys. Detects a running, signed-in local QQ Music session to fetch per-track ekeys directly, fixes the <code>0x7fff</code> wrap, and restores the final FLAC CRC-16 byte.',
      'platforms.qqLi1': 'Local session detection, direct platform API only',
      'platforms.qqLi2': '7/7 exact byte-size match with Electron build',
      'platforms.qqLi3': 'Restores cover art, tags, and embedded/sidecar lyrics',
      'platforms.kgCount': '3 / 3 verified',
      'platforms.kgTitle': 'Kugou Music',
      'platforms.kgDesc': 'Auto-scans local <code>KGMusicV3.db</code> for track keys, performs TEA unwrap and QMC2 (Map / RC4) decryption, and strips the 15-byte trailing marker for clean FLAC decode.',
      'platforms.kgLi1': 'Re-scans local DB on demand when keys are missing',
      'platforms.kgLi2': '3/3 exact byte-size match with Electron build',
      'platforms.kgLi3': 'Reports Issue #6 clearly on KGG crypto v7 files',
      'platforms.note': 'Scope boundary: <code>.kwm</code>, <code>.kgm</code>, <code>.uc</code>, and link resolution / <code>yt-dlp</code> are not yet migrated in Tauri v0.4.0 and are not guaranteed in this release.',
      'how.eyebrow': 'Pipeline',
      'how.title': 'How it works',
      'how.desc': 'Decryption and muxing run strictly on your machine using bundled <code>ffmpeg.exe</code>, <code>ffprobe.exe</code>, and <code>WebView2Loader.dll</code> with no system PATH dependency.',
      'how.s1Title': 'Local Detection & Key Lookup',
      'how.s1Desc': 'Inspects file headers/footers: <code>.ncm</code> carries its key inline; <code>.kgg</code> v5 scans local <code>KGMusicV3.db</code>; <code>musicex</code> uses cached ekeys or detects a signed-in local QQ Music session to query the platform API directly.',
      'how.s2Title': 'Rust Core Decrypt & Verify',
      'how.s2Desc': '<code>openconverter-core</code> performs AES/RC4/TEA/QMC2 decryption locally, handles the <code>0x7fff</code> offset wrap and 15-byte trailing marker, and verifies the full FLAC decode via <code>ffmpeg</code>.',
      'how.s3Title': 'Lossless Tag, Cover & Lyric Mux',
      'how.s3Desc': 'Merges probed original tags via bundled <code>ffprobe</code> so existing metadata is never wiped, embeds cover art and lyrics where supported, and writes a sidecar <code>.lrc</code> file.',
      'dl.eyebrow': 'Download v0.4.0',
      'dl.title': 'Windows x64 (Tauri + Rust Core Preview)',
      'dl.desc': 'Direct links to verified GitHub Release <code>v0.4.0</code> assets. Sizes and SHA-256 checksums were verified by downloading each asset back.',
      'dl.setupKind': 'NSIS Installer (currentUser)',
      'dl.setupDesc': 'Per-user installer. Verified via <code>7z x</code> to contain <code>openconverter.exe</code>, <code>WebView2Loader.dll</code>, <code>ffmpeg.exe</code>, and <code>ffprobe.exe</code>.',
      'dl.btnSetup': 'Download Installer',
      'dl.portableKind': 'Portable Single EXE',
      'dl.portableDesc': 'Self-extracting launcher that unpacks silently to <code>%LOCALAPPDATA%\\OpenConverter-Portable\\v0.4.0</code>. All 4 runtime files match <code>tauri-win-unpacked</code>.',
      'dl.btnPortable': 'Download Portable',
      'dl.copy': 'Copy',
      'dl.sumsTitle': 'Checksums:',
      'dl.caveatTitle': 'Verification Boundaries',
      'dl.caveatBody': 'Windows binaries are unsigned. GUI drag-and-drop, file pickers, <code>oc_invoke</code> IPC, live WebView2 rendering, <code>setup.exe</code> install/uninstall, and <code>portable.exe</code> extraction launch are not yet runtime-verified. Only Windows x64 (<code>gnullvm</code>) artifacts ship in v0.4.0 — no Android APK, macOS, or Linux builds. Conversion results come from <code>openconverter-core</code> CLI + bundled <code>ffmpeg/ffprobe</code>.',
      'faq.title': 'FAQ',
      'faq.q1': 'Why does Windows SmartScreen warn about an unknown publisher?',
      'faq.a1': 'The <code>v0.4.0</code> Windows binaries are not code-signed, so SmartScreen will show an unknown publisher prompt. Compare the downloaded file against the <code>SHA-256</code> values above or <code>SHA256SUMS.txt</code> from <code>github.com/nailong-hub/OpenConverter</code> before running.',
      'faq.q2': 'Does OpenConverter upload my audio, cookies, or keys?',
      'faq.a2': 'No. Decryption and transcoding run locally with no OpenConverter backend server and no credential collection. Network access only happens when fetching lyrics/covers or querying the corresponding music platform directly for a <code>musicex</code> track ekey. Local session data and keys remain in local memory or storage.',
      'faq.q3': 'Why is there no Android APK in this release?',
      'faq.a3': 'UniFFI Rust bindings (<code>crates/openconverter-uniffi</code>) and optional Kotlin adapters for <code>.ncm</code>, <code>.mflac</code> / <code>musicex</code>, and <code>.kgg</code> v5 are checked into the repo, but the build host lacked JDK and Android NDK. No <code>.so</code> or APK has been compiled or tested on-device yet, so v0.4.0 does not attach an APK.',
      'faq.q4': 'Are other formats (.kwm / .kgm / .uc) or link downloads supported?',
      'faq.a4': 'Not guaranteed in Tauri <code>v0.4.0</code>. <code>.kwm</code>, <code>.kgm</code>, <code>.uc</code>, and <code>links:resolve</code> / <code>yt-dlp</code> have not been migrated to the Rust core yet and display an explicit unmigrated notice. Only NetEase <code>.ncm</code>, QQ Music <code>.mflac</code> / <code>musicex</code>, and Kugou <code>.kgg</code> v5 are verified here.',
      'footer.compliance': 'Only for audio content you are authorized to access. Does not bypass paid, VIP, region, or DRM restrictions.',
      'toast.copied': 'Copied to clipboard',
      'toast.copyFailed': 'Copy failed — select and copy manually',
    },
  };

  let lang = 'zh';
  const toastEl = document.getElementById('toast');
  const previewImg = document.getElementById('appPreviewImg');
  let toastTimer = null;

  function showToast(msg) {
    if (!toastEl) return;
    toastEl.textContent = msg;
    toastEl.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastEl.hidden = true;
    }, 1800);
  }

  function applyLang(next) {
    lang = next === 'en' ? 'en' : 'zh';
    document.documentElement.lang = lang === 'en' ? 'en' : 'zh-CN';
    const dict = I18N[lang];
    document.title = dict['doc.title'];
    document.querySelectorAll('[data-i18n]').forEach((el) => {
      const key = el.getAttribute('data-i18n');
      if (dict[key] !== undefined) {
        el.innerHTML = dict[key];
      }
    });
    document.querySelectorAll('[data-lang-opt]').forEach((el) => {
      el.classList.toggle('active', el.getAttribute('data-lang-opt') === lang);
    });
    if (previewImg) {
      const nextSrc = lang === 'en'
        ? previewImg.getAttribute('data-src-en')
        : previewImg.getAttribute('data-src-zh');
      if (nextSrc && previewImg.getAttribute('src') !== nextSrc) {
        previewImg.setAttribute('src', nextSrc);
      }
    }
  }

  const toggleBtn = document.getElementById('langToggle');
  if (toggleBtn) {
    toggleBtn.addEventListener('click', () => {
      applyLang(lang === 'zh' ? 'en' : 'zh');
    });
  }

  document.querySelectorAll('.copy-btn').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const value = btn.getAttribute('data-copy') || '';
      const dict = I18N[lang];
      try {
        await navigator.clipboard.writeText(value);
        showToast(dict['toast.copied']);
      } catch {
        const ta = document.createElement('textarea');
        ta.value = value;
        ta.style.position = 'fixed';
        ta.style.opacity = '0';
        document.body.appendChild(ta);
        ta.select();
        try {
          document.execCommand('copy');
          showToast(dict['toast.copied']);
        } catch {
          showToast(dict['toast.copyFailed']);
        }
        document.body.removeChild(ta);
      }
    });
  });
})();
