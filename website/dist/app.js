(() => {
  'use strict';

  const I18N = {
    zh: {
      'doc.title': 'OpenConverter — 本地无损音频转换工具',
      'nav.platforms': '支持平台',
      'nav.how': '工作原理',
      'nav.download': '下载',
      'nav.faq': '常见问题',
      'hero.badge': '<span class="dot" aria-hidden="true"></span><span class="mono">v0.4.0</span> · Windows x64 预览版',
      'hero.title': '本地无损还原，<br>回归纯净 FLAC。',
      'hero.sub': '基于 Rust 核心与 Tauri 2 构建，专注三个已实测平台。<br>保留标签、封面与歌词，安装包约 63 MB。',
      'hero.ctaSetup': '下载 Windows 安装包',
      'hero.ctaPortable': 'Portable 单文件 <span aria-hidden="true">→</span>',
      'hero.caption': '界面参考：v0.3.9 桌面端截图（Tauri v0.4.0 1:1 复用同一渲染层；Windows v0.4.0 实机截图尚未采集）。',
      'stats.samples': '三平台真实样本回归，PCM 与 STREAMINFO_MD5 全量匹配',
      'stats.size': 'NSIS 安装包约 60.25 MiB，较 Electron v0.3.12 缩减约 54%',
      'stats.upload': '上传音频、Cookie 或密钥至任何自建转换服务器',
      'platforms.eyebrow': '01 · Verified Formats',
      'platforms.title': '仅保障实测通过的 3 个平台',
      'platforms.desc': '以下格式均已通过 Rust 核心回归与 ffmpeg 全曲解码（stderr 0 报错），输出带标签、封面与歌词的 FLAC。',
      'platforms.ncmTitle': '网易云音乐',
      'platforms.ncmDesc': '离线解析内嵌 AES / RC4 密钥，保留封面与标题/艺人/专辑标签，同步生成外挂 .lrc 并写入内嵌歌词，无需登录。',
      'platforms.ncmCount': '1 / 1 实测',
      'platforms.qqTitle': 'QQ 音乐',
      'platforms.qqDesc': '自动检测运行且已登录的本机会话，直连平台获取单曲 ekey 并缓存；修复 0x7fff 偏移回绕并恢复尾部 FLAC CRC-16 末字节，7 首输出字节数与 Electron 版一致。',
      'platforms.qqCount': '7 / 7 实测',
      'platforms.kgTitle': '酷狗音乐',
      'platforms.kgDesc': '自动扫描本机 KGMusicV3.db（缺密钥时按需重扫），经 TEA 解包与 QMC2 解密并剥离 15 字节尾部标记，3 首输出字节数与 Electron 版一致；v7 格式给出 Issue #6 提示。',
      'platforms.kgCount': '3 / 3 实测',
      'platforms.note': '其他格式（<span class="mono">.kwm</span>、<span class="mono">.kgm</span>、<span class="mono">.uc</span>）以及链接解析 / <span class="mono">yt-dlp</span> 在 Tauri <span class="mono">v0.4.0</span> 中暂未迁移，不在本版保障范围内。',
      'how.eyebrow': '02 · Pipeline',
      'how.title': '解密、校验与封装，全部在本机完成',
      'how.desc': '随包附带 ffmpeg.exe、ffprobe.exe 与 WebView2Loader.dll，运行时不依赖系统环境变量。',
      'how.s1Title': '本地识别与密钥定位',
      'how.s1Desc': '读取文件头尾识别封装结构：内嵌密钥离线解析；酷狗 v5 扫描本机密钥库；QQ musicex 优先读缓存或通过本机会话直连官方接口取单曲 ekey。',
      'how.s2Title': 'Rust 核心解密与校验',
      'how.s2Desc': '统一在 Rust 核心执行 AES / RC4 / TEA / QMC2 解密，正确处理偏移回绕与固定尾部标记，输出后经 ffmpeg 全曲校验。',
      'how.s3Title': '无损封装元数据',
      'how.s3Desc': '经 ffprobe 保留原始标签并与内嵌/在线信息合并，不覆盖原有字段；写入封面与内嵌歌词，并输出同名 .lrc 文件。',
      'dl.eyebrow': '03 · Download',
      'dl.title': 'Windows x64 预览版',
      'dl.desc': '直连 GitHub Release <span class="mono">v0.4.0</span> 官方资产，字节数与 SHA-256 均已实下核对。',
      'dl.setupKind': 'NSIS 安装包',
      'dl.btnSetup': '下载安装包',
      'dl.portableKind': 'Portable 单文件',
      'dl.btnPortable': '下载 Portable',
      'dl.copy': '复制',
      'dl.releaseLink': 'Release v0.4.0 说明',
      'dl.caveatBody': '验证边界：Windows 二进制未代码签名；GUI 拖拽、文件选择器、窗口 IPC、WebView2 实时渲染、安装/卸载与自解压启动尚未实测。本版仅提供 Windows x64（gnullvm），不含 Android APK、macOS 或 Linux 包。三平台转换数据基于 openconverter-core CLI 与随包 ffmpeg / ffprobe。',
      'faq.title': '常见问题',
      'faq.q1': 'Windows 弹出 SmartScreen 未知发布者提示怎么办？',
      'faq.a1': 'v0.4.0 可执行文件尚未代码签名，因此可能触发 SmartScreen 提示。下载后请先核对上方 SHA-256 或官方 Release 中的 SHA256SUMS.txt，确认来源无误后再决定是否运行。',
      'faq.q2': '会上传我的音频、Cookie 或密钥吗？',
      'faq.a2': '不会。解密与转码全部在本机完成，无自建转换服务器，不收集或上传凭据与音频。仅在补全歌词/封面或为 QQ musicex 曲目直连对应平台取单曲 ekey 时才会发起网络请求。',
      'faq.q3': '为什么本版本没有附带 Android APK？',
      'faq.a3': '仓库已接入面向 .ncm、.mflac / musicex 与 .kgg v5 的 Rust UniFFI 绑定与可选 Kotlin 适配器，但构建机缺乏 JDK 与 Android NDK，尚未编译动态库或 APK，因此 v0.4.0 不附带 Android APK。',
      'faq.q4': '其他加密格式和链接解析可用吗？',
      'faq.a4': '在 Tauri v0.4.0 中暂不保证。.kwm、.kgm、.uc 与链接解析 / yt-dlp 尚未迁入 Rust 核心，界面仅提示未迁移。本版仅保障网易云 .ncm、QQ 音乐 .mflac / musicex 与酷狗 .kgg v5。',
      'footer.compliance': '仅限处理用户有权访问的音频内容，不绕过付费、会员、地区或 DRM 限制。',
      'toast.copied': '已复制到剪贴板',
      'toast.copyFailed': '复制失败，请手动复制',
    },
    en: {
      'doc.title': 'OpenConverter — Local Lossless Audio Converter',
      'nav.platforms': 'Formats',
      'nav.how': 'Pipeline',
      'nav.download': 'Download',
      'nav.faq': 'FAQ',
      'hero.badge': '<span class="dot" aria-hidden="true"></span><span class="mono">v0.4.0</span> · Windows x64 Preview',
      'hero.title': 'Lossless audio,<br>restored locally.',
      'hero.sub': 'Built with a Rust core and Tauri 2. Verified across three platforms with tags, cover art, and lyrics preserved in a ~63 MB package.',
      'hero.ctaSetup': 'Download Installer',
      'hero.ctaPortable': 'Portable EXE <span aria-hidden="true">→</span>',
      'hero.caption': 'UI reference: v0.3.9 desktop screenshot (Tauri v0.4.0 reuses the same renderer 1:1; Windows v0.4.0 GUI screenshots are not yet captured).',
      'stats.samples': 'Real samples verified with exact PCM and STREAMINFO_MD5 match',
      'stats.size': 'NSIS installer (60.25 MiB), ~54% smaller than Electron v0.3.12',
      'stats.upload': 'Audio, cookies, or keys uploaded to any OpenConverter server',
      'platforms.eyebrow': '01 · Verified Formats',
      'platforms.title': 'Three verified platforms only',
      'platforms.desc': 'Every format below passed Rust core regression and full ffmpeg decode (0 stderr lines), outputting FLAC with metadata, cover art, and lyrics.',
      'platforms.ncmTitle': 'NetEase Cloud Music',
      'platforms.ncmDesc': 'Offline AES / RC4 decryption with embedded cover and title/artist/album tags, writing sidecar .lrc and embedded lyrics with no login required.',
      'platforms.ncmCount': '1 / 1 verified',
      'platforms.qqTitle': 'QQ Music',
      'platforms.qqDesc': 'Detects a signed-in local QQ Music session to fetch per-track ekeys directly and cache them; fixes the 0x7fff wrap and restores the final FLAC CRC-16 byte, matching Electron byte sizes 7/7.',
      'platforms.qqCount': '7 / 7 verified',
      'platforms.kgTitle': 'Kugou Music',
      'platforms.kgDesc': 'Auto-scans local KGMusicV3.db on demand, unwraps TEA keys, decrypts QMC2, and strips the 15-byte trailing marker, matching Electron byte sizes 3/3. Reports Issue #6 on v7 files.',
      'platforms.kgCount': '3 / 3 verified',
      'platforms.note': 'Other formats (<span class="mono">.kwm</span>, <span class="mono">.kgm</span>, <span class="mono">.uc</span>) and link downloads / <span class="mono">yt-dlp</span> are not yet migrated in Tauri <span class="mono">v0.4.0</span> and are not guaranteed.',
      'how.eyebrow': '02 · Pipeline',
      'how.title': 'Decrypt, verify, and mux on your machine',
      'how.desc': 'Bundles ffmpeg.exe, ffprobe.exe, and WebView2Loader.dll with no system PATH dependency.',
      'how.s1Title': 'Local detection & key lookup',
      'how.s1Desc': 'Reads headers and footers locally: inline keys decrypt offline; Kugou v5 scans the local key DB; QQ musicex uses cache or a signed-in local session directly against the platform API.',
      'how.s2Title': 'Rust core decrypt & verify',
      'how.s2Desc': 'Runs AES / RC4 / TEA / QMC2 inside openconverter-core, handles wrap boundaries and trailing markers, and verifies the full FLAC decode via ffmpeg.',
      'how.s3Title': 'Lossless metadata mux',
      'how.s3Desc': 'Preserves original tags via ffprobe without wiping existing fields, embeds cover art and lyrics where supported, and writes a sidecar .lrc file.',
      'dl.eyebrow': '03 · Download',
      'dl.title': 'Windows x64 Preview',
      'dl.desc': 'Direct links to official GitHub Release <span class="mono">v0.4.0</span> assets, verified by download size and SHA-256.',
      'dl.setupKind': 'NSIS Installer',
      'dl.btnSetup': 'Download Installer',
      'dl.portableKind': 'Portable Single EXE',
      'dl.btnPortable': 'Download Portable',
      'dl.copy': 'Copy',
      'dl.releaseLink': 'Release v0.4.0 Notes',
      'dl.caveatBody': 'Verification scope: Windows binaries are unsigned. GUI drag-and-drop, file pickers, IPC, live WebView2 rendering, install/uninstall, and portable extraction launch are not yet runtime-verified. Ships Windows x64 (gnullvm) only — no Android APK, macOS, or Linux builds. Conversion figures come from openconverter-core CLI + bundled ffmpeg / ffprobe.',
      'faq.title': 'FAQ',
      'faq.q1': 'Why does Windows SmartScreen warn about an unknown publisher?',
      'faq.a1': 'The v0.4.0 Windows executables are not code-signed, which may trigger SmartScreen. Compare the file against the SHA-256 values above or SHA256SUMS.txt on GitHub before running.',
      'faq.q2': 'Does it upload my audio, cookies, or keys?',
      'faq.a2': 'No. Decryption and transcoding run locally with no OpenConverter backend server and no credential collection. Network requests occur only for lyrics/cover lookup or direct platform ekey queries on musicex tracks.',
      'faq.q3': 'Why is there no Android APK in this release?',
      'faq.a3': 'Rust UniFFI bindings and optional Kotlin adapters for .ncm, .mflac / musicex, and .kgg v5 are checked into the repo, but the build host lacked JDK and Android NDK. No native libraries or APK have been built yet.',
      'faq.q4': 'Are other encrypted formats or link downloads supported?',
      'faq.a4': 'Not guaranteed in Tauri v0.4.0. .kwm, .kgm, .uc, and link resolution / yt-dlp are not migrated to the Rust core yet and display an explicit notice. Only NetEase .ncm, QQ Music .mflac / musicex, and Kugou .kgg v5 are verified here.',
      'footer.compliance': 'Only for audio content you are authorized to access. Does not bypass paid, VIP, region, or DRM restrictions.',
      'toast.copied': 'Copied to clipboard',
      'toast.copyFailed': 'Copy failed — select manually',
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
