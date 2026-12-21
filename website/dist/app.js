(() => {
  'use strict';

  document.documentElement.classList.add('js');
  const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  const I18N = {
    zh: {
      'doc.title': 'OpenConverter — 本地无损音频转换工具',
      'nav.platforms': '支持平台',
      'nav.demo': '交互演示',
      'nav.how': '工作原理',
      'nav.download': '下载',
      'nav.faq': '常见问题',
      'hero.badge': '<span class="dot" aria-hidden="true"></span><span class="mono">v0.4.0</span> · Windows x64 预览版',
      'hero.srTitle': '本地无损还原 .ncm、.mflac、.kgg 为 FLAC',
      'hero.title': '把已下载音频<br>还原为纯净无损。',
      'hero.sub': '保留标签、封面与歌词，离线与本机会话直连处理、不上传音频。<br>由 Rust 核心与 Tauri 2 驱动，Windows 包体约 63&nbsp;MB。',
      'hero.ctaSetup': '下载 Windows 安装包',
      'hero.ctaPortable': 'Portable 单文件',
      'hero.caption': '本机 Tauri v0.4.0（win32/x64）实拍：FLAC 选中，.ncm 与 .kgg 两首实转完成（QQ 音乐未运行时 .mflac 按设计提示登录；输出路径用户名已脱敏）。',
      'stats.samples': '三平台真实样本回归，PCM 与 STREAMINFO_MD5 全量匹配',
      'stats.size': 'NSIS 安装包 60.25 MiB，较 Electron v0.3.12 缩减约 54%',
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
      'demo.eyebrow': '02 · Interactive Demo',
      'demo.title': '预览转换与波形反馈',
      'demo.desc': '拖入任意文件或点选下方示例格式体验流程动画。纯前端状态模拟，不读取、不上传、不处理真实音频。',
      'demo.badge': 'SIMULATION · 前端演示模拟',
      'demo.prompt': '拖入任意文件，或点击示例文件开始模拟转换',
      'demo.idle': '等待选择示例文件…',
      'demo.play': '播放波形演示',
      'demo.pause': '暂停波形演示',
      'demo.waveHint': '移动指针划过波形可实时起伏高亮 · 静默视觉动画',
      'how.eyebrow': '03 · Pipeline',
      'how.title': '解密、校验与封装，全部在本机完成',
      'how.desc': '随包附带 ffmpeg.exe、ffprobe.exe 与 WebView2Loader.dll，运行时不依赖系统环境变量。',
      'how.s1Title': '本地识别与密钥定位',
      'how.s1Desc': '读取文件头尾识别封装结构：内嵌密钥离线解析；酷狗 v5 扫描本机密钥库；QQ musicex 优先读缓存或通过本机会话直连官方接口取单曲 ekey。',
      'how.s2Title': 'Rust 核心解密与校验',
      'how.s2Desc': '统一在 Rust 核心执行 AES / RC4 / TEA / QMC2 解密，正确处理偏移回绕与固定尾部标记，输出后经 ffmpeg 全曲校验。',
      'how.s3Title': '无损封装元数据',
      'how.s3Desc': '经 ffprobe 保留原始标签并与内嵌/在线信息合并，不覆盖原有字段；写入封面与内嵌歌词，并输出同名 .lrc 文件。',
      'dl.eyebrow': '04 · Download',
      'dl.title': 'Windows x64 预览版',
      'dl.desc': '直连 GitHub Release <span class="mono">v0.4.0</span> 官方资产，字节数与 SHA-256 均已实下核对。',
      'dl.setupKind': 'NSIS 安装包',
      'dl.portableKind': 'Portable 单文件',
      'dl.toggleHash': '查看 SHA-256 校验值',
      'dl.copy': '复制 SHA-256',
      'dl.copyCmd': '复制命令',
      'dl.copiedBtn': '✓ 已复制',
      'dl.btnSetup': '下载安装包',
      'dl.btnPortable': '下载 Portable',
      'dl.releaseLink': 'Release v0.4.0 说明',
      'dl.caveatBody': '验证边界：Windows 二进制未代码签名；原生文件拖拽、系统文件选择器、setup.exe 安装/卸载与 portable.exe 自解压启动尚未实测。本版仅提供 Windows x64（gnullvm），不含 Android APK、macOS 或 Linux 包。三平台转换数据基于 openconverter-core CLI 与随包 ffmpeg / ffprobe。',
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
      'nav.demo': 'Demo',
      'nav.how': 'Pipeline',
      'nav.download': 'Download',
      'nav.faq': 'FAQ',
      'hero.badge': '<span class="dot" aria-hidden="true"></span><span class="mono">v0.4.0</span> · Windows x64 Preview',
      'hero.srTitle': 'Restore .ncm, .mflac, and .kgg to lossless FLAC locally',
      'hero.title': 'Restore your downloaded audio to pure FLAC.',
      'hero.sub': 'Preserves tags, cover art, and lyrics locally with zero audio uploads.<br>Powered by a Rust core and Tauri 2 in a ~63 MB Windows build.',
      'hero.ctaSetup': 'Download Installer',
      'hero.ctaPortable': 'Portable EXE',
      'hero.caption': 'Live Tauri v0.4.0 (win32/x64) capture: FLAC selected with .ncm and .kgg converted (QQ Music closed, so .mflac prompts to sign in; username masked).',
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
      'demo.eyebrow': '02 · Interactive Demo',
      'demo.title': 'Try the conversion & waveform flow',
      'demo.desc': 'Drop any file or click a sample chip below. Pure frontend state simulation — no real files are read, uploaded, or processed.',
      'demo.badge': 'SIMULATION · FRONTEND ONLY',
      'demo.prompt': 'Drop any file or pick a sample chip to run the simulation',
      'demo.idle': 'Waiting for a sample chip…',
      'demo.play': 'Play waveform demo',
      'demo.pause': 'Pause waveform demo',
      'demo.waveHint': 'Move pointer across bars to react & highlight · silent visual only',
      'how.eyebrow': '03 · Pipeline',
      'how.title': 'Decrypt, verify, and mux on your machine',
      'how.desc': 'Bundles ffmpeg.exe, ffprobe.exe, and WebView2Loader.dll with no system PATH dependency.',
      'how.s1Title': 'Local detection & key lookup',
      'how.s1Desc': 'Reads headers and footers locally: inline keys decrypt offline; Kugou v5 scans the local key DB; QQ musicex uses cache or a signed-in local session directly against the platform API.',
      'how.s2Title': 'Rust core decrypt & verify',
      'how.s2Desc': 'Runs AES / RC4 / TEA / QMC2 inside openconverter-core, handles wrap boundaries and trailing markers, and verifies the full FLAC decode via ffmpeg.',
      'how.s3Title': 'Lossless metadata mux',
      'how.s3Desc': 'Preserves original tags via ffprobe without wiping existing fields, embeds cover art and lyrics where supported, and writes a sidecar .lrc file.',
      'dl.eyebrow': '04 · Download',
      'dl.title': 'Windows x64 Preview',
      'dl.desc': 'Direct links to official GitHub Release <span class="mono">v0.4.0</span> assets, verified by download size and SHA-256.',
      'dl.setupKind': 'NSIS Installer',
      'dl.portableKind': 'Portable Single EXE',
      'dl.toggleHash': 'Show SHA-256 checksum',
      'dl.copy': 'Copy SHA-256',
      'dl.copyCmd': 'Copy command',
      'dl.copiedBtn': '✓ Copied',
      'dl.btnSetup': 'Download Installer',
      'dl.btnPortable': 'Download Portable',
      'dl.releaseLink': 'Release v0.4.0 Notes',
      'dl.caveatBody': 'Verification scope: Windows binaries are unsigned. Native OS drag-and-drop, file pickers, setup.exe install/uninstall, and portable.exe extraction launch are not yet runtime-verified. Ships Windows x64 (gnullvm) only — no Android APK, macOS, or Linux builds. Conversion figures come from openconverter-core CLI + bundled ffmpeg / ffprobe.',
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
  const mainScope = document.querySelector('.i18n-scope');
  let toastTimer = null;

  function showToast(msg) {
    if (!toastEl) return;
    toastEl.textContent = msg;
    toastEl.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { toastEl.hidden = true; }, 1800);
  }

  function applyLang(next) {
    const target = next === 'en' ? 'en' : 'zh';
    if (target === lang) return;
    lang = target;
    const swap = () => {
      document.documentElement.lang = lang === 'en' ? 'en' : 'zh-CN';
      const dict = I18N[lang];
      document.title = dict['doc.title'];
      document.querySelectorAll('[data-i18n]').forEach((el) => {
        const key = el.getAttribute('data-i18n');
        if (dict[key] !== undefined) el.innerHTML = dict[key];
      });
      document.querySelectorAll('[data-lang-opt]').forEach((el) => {
        el.classList.toggle('active', el.getAttribute('data-lang-opt') === lang);
      });
      const playLabel = document.getElementById('waveBtnLabel');
      if (playLabel) {
        playLabel.textContent = wavePlaying ? dict['demo.pause'] : dict['demo.play'];
      }
      if (mainScope) mainScope.classList.remove('is-switching');
    };
    if (reducedMotion || !mainScope) {
      swap();
      return;
    }
    mainScope.classList.add('is-switching');
    setTimeout(swap, 120);
  }

  document.getElementById('langToggle')?.addEventListener('click', () => {
    applyLang(lang === 'zh' ? 'en' : 'zh');
  });

  // h) Scroll progress hairline + nav scroll-spy + pipeline sequential lighting
  const progressBar = document.getElementById('scrollProgress');
  const navLinks = [...document.querySelectorAll('.nav a[href^="#"]')];
  const sections = navLinks.map((a) => document.querySelector(a.getAttribute('href'))).filter(Boolean);
  const stepItems = [...document.querySelectorAll('.step-item')];
  let scrollRaf = false;

  function onScrollFrame() {
    scrollRaf = false;
    const doc = document.documentElement;
    const max = Math.max(1, doc.scrollHeight - window.innerHeight);
    const ratio = Math.min(1, Math.max(0, window.scrollY / max));
    if (progressBar) {
      progressBar.style.transform = `scaleX(${ratio.toFixed(4)})`;
    }

    const probeY = window.innerHeight * 0.34;
    let activeId = sections[0]?.id || '';
    for (const sec of sections) {
      const rect = sec.getBoundingClientRect();
      if (rect.top <= probeY) activeId = sec.id;
    }
    navLinks.forEach((a) => a.classList.toggle('is-active', a.getAttribute('href') === `#${activeId}`));

    const pipe = document.getElementById('pipelineSteps');
    if (pipe && stepItems.length) {
      const rect = pipe.getBoundingClientRect();
      const progress = Math.min(1, Math.max(0, (window.innerHeight * 0.78 - rect.top) / (rect.height + window.innerHeight * 0.25)));
      const litCount = reducedMotion ? 3 : Math.min(3, Math.floor(progress * 3.4));
      stepItems.forEach((el, idx) => el.classList.toggle('is-lit', idx < Math.max(1, litCount)));
    }
  }

  window.addEventListener('scroll', () => {
    if (!scrollRaf) {
      scrollRaf = true;
      requestAnimationFrame(onScrollFrame);
    }
  }, { passive: true });
  onScrollFrame();

  // a) Hero format rotator (decode/flip style)
  const formats = ['.ncm', '.mflac', '.kgg'];
  const rotator = document.getElementById('formatRotator');
  let fmtIdx = 0;
  let fmtTimer = null;

  function setFormat(nextIdx) {
    if (!rotator) return;
    fmtIdx = nextIdx % formats.length;
    const target = formats[fmtIdx];
    if (reducedMotion) {
      rotator.textContent = target;
      return;
    }
    rotator.classList.add('is-flipping');
    setTimeout(() => {
      rotator.textContent = target;
      rotator.classList.remove('is-flipping');
    }, 150);
  }

  function startRotator() {
    if (reducedMotion || !rotator) return;
    clearInterval(fmtTimer);
    fmtTimer = setInterval(() => setFormat(fmtIdx + 1), 2800);
  }

  if (rotator) {
    rotator.addEventListener('click', () => {
      setFormat(fmtIdx + 1);
      startRotator();
    });
    rotator.addEventListener('mouseenter', () => clearInterval(fmtTimer));
    rotator.addEventListener('mouseleave', startRotator);
    startRotator();
  }

  // g) Magnetic primary CTA
  const magBtn = document.getElementById('primaryCta');
  if (magBtn && !reducedMotion && window.matchMedia('(pointer: fine)').matches) {
    magBtn.addEventListener('pointermove', (e) => {
      const r = magBtn.getBoundingClientRect();
      const dx = (e.clientX - (r.left + r.width / 2)) / (r.width / 2);
      const dy = (e.clientY - (r.top + r.height / 2)) / (r.height / 2);
      magBtn.style.transform = `translate(${(dx * 5).toFixed(1)}px, ${(dy * 3).toFixed(1)}px)`;
    });
    magBtn.addEventListener('pointerleave', () => {
      magBtn.style.transform = '';
    });
  }

  // e) Spotlight hover cursor tracking on ledger + download rows
  document.querySelectorAll('.spotlight').forEach((row) => {
    row.addEventListener('pointermove', (e) => {
      const r = row.getBoundingClientRect();
      row.style.setProperty('--mx', `${(e.clientX - r.left).toFixed(0)}px`);
      row.style.setProperty('--my', `${(e.clientY - r.top).toFixed(0)}px`);
    });
  });

  // f) Reveal observer + metrics count-up
  const revealEls = [...document.querySelectorAll('[data-reveal]')];
  let counted = false;

  function runCountUp() {
    if (counted) return;
    counted = true;
    document.querySelectorAll('.count-num').forEach((el) => {
      const target = Number(el.getAttribute('data-target') || 0);
      if (reducedMotion || target === 0) {
        el.textContent = String(target);
        return;
      }
      const start = performance.now();
      const dur = 560;
      const tick = (now) => {
        const p = Math.min(1, (now - start) / dur);
        const eased = 1 - Math.pow(1 - p, 3);
        el.textContent = String(Math.round(target * eased));
        if (p < 1) requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    });
  }

  if (reducedMotion || !('IntersectionObserver' in window)) {
    revealEls.forEach((el) => el.classList.add('is-visible'));
    runCountUp();
  } else {
    const io = new IntersectionObserver((entries) => {
      entries.forEach((entry) => {
        if (!entry.isIntersecting) return;
        entry.target.classList.add('is-visible');
        if (entry.target.closest('.stats-band')) runCountUp();
        io.unobserve(entry.target);
      });
    }, { threshold: 0.14 });
    revealEls.forEach((el) => io.observe(el));
  }

  // c) Odometer digits initialization
  const strips = [...document.querySelectorAll('.odo-strip')];
  strips.forEach((strip) => {
    strip.innerHTML = Array.from({ length: 10 }, (_, d) => `<span>${d}</span>`).join('');
  });

  function setOdometer(value) {
    const clamped = Math.min(100, Math.max(0, Math.round(value)));
    const digits = String(clamped).padStart(3, '0').split('');
    strips.forEach((strip, i) => {
      const d = Number(digits[i]);
      strip.style.transform = `translateY(${-d * 10}%)`;
    });
  }

  // d) Interactive Waveform Canvas
  const canvas = document.getElementById('waveCanvas');
  const ctx = canvas ? canvas.getContext('2d') : null;
  const BARS = 64;
  const baseHeights = Array.from({ length: BARS }, (_, i) => {
    const env = Math.sin((i / (BARS - 1)) * Math.PI);
    return 0.16 + 0.56 * env * (0.55 + 0.45 * Math.abs(Math.sin(i * 0.42 + 0.7)));
  });
  let wavePlaying = false;
  let wavePointerX = -1;
  let wavePhase = 0;
  let waveEnergized = false;

  function drawWave() {
    if (!canvas || !ctx) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const cssW = canvas.clientWidth || 960;
    const cssH = canvas.clientHeight || 96;
    if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
      canvas.width = Math.round(cssW * dpr);
      canvas.height = Math.round(cssH * dpr);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, cssW, cssH);

    const gap = 4;
    const barW = Math.max(2, (cssW - gap * (BARS - 1)) / BARS);
    const midY = cssH / 2;

    for (let i = 0; i < BARS; i++) {
      const x = i * (barW + gap);
      const center = x + barW / 2;
      let amp = baseHeights[i];
      if (wavePlaying || waveEnergized) {
        amp *= 0.72 + 0.36 * Math.sin(wavePhase + i * 0.35);
      }
      let hot = 0;
      if (wavePointerX >= 0) {
        const dist = Math.abs(center - wavePointerX);
        if (dist < 110) {
          hot = 1 - dist / 110;
          amp = Math.min(0.96, amp + hot * 0.28);
        }
      }
      const h = Math.max(6, amp * (cssH - 12));
      ctx.fillStyle = hot > 0.15 || (wavePlaying && (i % 3 === Math.floor(wavePhase * 2) % 3)) || waveEnergized
        ? `rgba(29, 185, 84, ${(0.5 + hot * 0.5).toFixed(2)})`
        : 'rgba(255, 255, 255, 0.22)';
      const r = Math.min(barW / 2, 3);
      ctx.beginPath();
      ctx.roundRect(x, midY - h / 2, barW, h, r);
      ctx.fill();
    }

    if (wavePlaying && !reducedMotion) {
      wavePhase += 0.09;
      requestAnimationFrame(drawWave);
    }
  }

  if (canvas) {
    canvas.addEventListener('pointermove', (e) => {
      const r = canvas.getBoundingClientRect();
      wavePointerX = e.clientX - r.left;
      if (!wavePlaying) drawWave();
    });
    canvas.addEventListener('pointerleave', () => {
      wavePointerX = -1;
      if (!wavePlaying) drawWave();
    });
    window.addEventListener('resize', () => { if (!wavePlaying) drawWave(); }, { passive: true });
    drawWave();
  }

  const waveBtn = document.getElementById('wavePlayBtn');
  const waveIcon = document.getElementById('waveIcon');
  const waveLabel = document.getElementById('waveBtnLabel');
  if (waveBtn) {
    waveBtn.addEventListener('click', () => {
      wavePlaying = !wavePlaying;
      waveBtn.setAttribute('aria-pressed', String(wavePlaying));
      if (waveIcon) waveIcon.textContent = wavePlaying ? '❚❚' : '▶';
      if (waveLabel) waveLabel.textContent = I18N[lang][wavePlaying ? 'demo.pause' : 'demo.play'];
      if (wavePlaying) drawWave();
    });
  }

  // c) Interactive Conversion Demo Simulation
  const demoDrop = document.getElementById('demoDrop');
  const demoBar = document.getElementById('demoBar');
  const demoStageText = document.getElementById('demoStageText');
  const demoChips = [...document.querySelectorAll('.chip')];
  let simRunId = 0;

  const STAGE_COPY = {
    zh: {
      ncm: ['解析 NCM 头部与内嵌密钥…', 'AES / RC4 流式解密音频…', '匹配封面与歌词标签…', '模拟完成 → demo-01.flac（含 .lrc · 演示）'],
      mflac: ['检测本机 QQ 会话并模拟取回 ekey…', 'QMC2 解密（0x7fff 回绕）…', '恢复尾部 CRC-16 末字节…', '模拟完成 → demo-02.flac（演示）'],
      kgg: ['扫描 KGMusicV3.db 并解包 TEA…', 'QMC2 Map / RC4 解密…', '剥离 15 字节尾部标记…', '模拟完成 → demo-03.flac（演示）'],
    },
    en: {
      ncm: ['Parsing NCM header & inline key…', 'AES / RC4 stream decrypt…', 'Merging cover & lyrics tags…', 'Simulated done → demo-01.flac (+ .lrc · demo)'],
      mflac: ['Checking local QQ session for ekey…', 'QMC2 decrypt (0x7fff wrap)…', 'Restoring final FLAC CRC-16 byte…', 'Simulated done → demo-02.flac (demo)'],
      kgg: ['Scanning KGMusicV3.db & TEA unwrap…', 'QMC2 Map / RC4 decrypt…', 'Stripping 15-byte trailing marker…', 'Simulated done → demo-03.flac (demo)'],
    },
  };

  function runDemo(platform, filename) {
    if (!demoDrop || !demoBar || !demoStageText) return;
    const myRun = ++simRunId;
    demoDrop.classList.remove('is-done');
    waveEnergized = false;
    demoChips.forEach((c) => c.classList.toggle('is-selected', c.getAttribute('data-platform') === platform));

    const steps = STAGE_COPY[lang][platform] || STAGE_COPY[lang].ncm;
    const setStep = (pct, text) => {
      if (myRun !== simRunId) return;
      demoBar.style.width = `${pct}%`;
      setOdometer(pct);
      demoStageText.textContent = text;
    };

    if (reducedMotion) {
      setStep(100, filename ? `${steps[3]} (${filename})` : steps[3]);
      demoDrop.classList.add('is-done');
      waveEnergized = true;
      drawWave();
      return;
    }

    setStep(8, steps[0]);
    setTimeout(() => setStep(38, steps[1]), 340);
    setTimeout(() => setStep(76, steps[2]), 760);
    setTimeout(() => {
      if (myRun !== simRunId) return;
      setStep(100, steps[3]);
      demoDrop.classList.add('is-done');
      waveEnergized = true;
      drawWave();
    }, 1180);
  }

  demoChips.forEach((chip) => {
    chip.addEventListener('click', () => {
      runDemo(chip.getAttribute('data-platform') || 'ncm', chip.getAttribute('data-sample') || '');
    });
  });

  if (demoDrop) {
    ['dragenter', 'dragover'].forEach((ev) => {
      demoDrop.addEventListener(ev, (e) => {
        e.preventDefault();
        demoDrop.classList.add('is-dragover');
      });
    });
    ['dragleave', 'drop'].forEach((ev) => {
      demoDrop.addEventListener(ev, (e) => {
        e.preventDefault();
        demoDrop.classList.remove('is-dragover');
      });
    });
    demoDrop.addEventListener('drop', (e) => {
      const f = e.dataTransfer?.files?.[0];
      const name = f?.name?.toLowerCase() || '';
      const plat = name.endsWith('.kgg') ? 'kgg' : (name.includes('mflac') || name.includes('mgg') ? 'mflac' : 'ncm');
      runDemo(plat, f?.name || '');
    });
  }

  // g) Copy button success morph animation
  document.querySelectorAll('.copy-btn').forEach((btn) => {
    const origKey = btn.getAttribute('data-i18n');
    btn.addEventListener('click', async () => {
      const value = btn.getAttribute('data-copy') || '';
      const dict = I18N[lang];
      let ok = false;
      try {
        await navigator.clipboard.writeText(value);
        ok = true;
      } catch {
        const ta = document.createElement('textarea');
        ta.value = value;
        ta.style.position = 'fixed';
        ta.style.opacity = '0';
        document.body.appendChild(ta);
        ta.select();
        try { ok = document.execCommand('copy'); } catch {}
        document.body.removeChild(ta);
      }
      if (ok) {
        btn.classList.add('is-copied');
        btn.textContent = dict['dl.copiedBtn'];
        showToast(dict['toast.copied']);
        setTimeout(() => {
          btn.classList.remove('is-copied');
          if (origKey) btn.textContent = I18N[lang][origKey];
        }, 1600);
      } else {
        showToast(dict['toast.copyFailed']);
      }
    });
  });

  // g) Smooth open/close FAQ accordion (interruptible)
  document.querySelectorAll('.faq-item').forEach((item) => {
    const summary = item.querySelector('summary');
    const panel = item.querySelector('.faq-panel');
    if (!summary || !panel) return;
    if (item.open) panel.style.maxHeight = `${panel.scrollHeight}px`;

    summary.addEventListener('click', (e) => {
      if (reducedMotion) return;
      e.preventDefault();
      if (item.open) {
        panel.style.maxHeight = `${panel.scrollHeight}px`;
        panel.style.opacity = '1';
        requestAnimationFrame(() => {
          panel.style.maxHeight = '0px';
          panel.style.opacity = '0';
        });
        setTimeout(() => {
          if (panel.style.maxHeight === '0px') item.open = false;
        }, 280);
      } else {
        item.open = true;
        panel.style.maxHeight = '0px';
        panel.style.opacity = '0';
        requestAnimationFrame(() => {
          panel.style.maxHeight = `${panel.scrollHeight}px`;
          panel.style.opacity = '1';
        });
      }
    });
  });
})();
