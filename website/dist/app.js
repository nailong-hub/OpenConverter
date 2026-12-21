(() => {
  'use strict';

  document.documentElement.classList.add('js');
  const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  const I18N = {
    zh: {
      'doc.title': 'OpenConverter — 本地无损音频转换',
      'nav.platforms': '平台',
      'nav.demo': '演示',
      'nav.how': '流程',
      'nav.download': '下载',
      'nav.faq': 'FAQ',
      'hero.badge': '<span class="dot" aria-hidden="true"></span><span class="mono">v0.4.0</span> · Windows x64',
      'hero.lead': '把',
      'hero.tail': '还原为无损 <span class="accent">FLAC</span>',
      'hero.sub': '离线或本机会话直连，保留标签、封面与歌词。',
      'hero.ctaSetup': '下载安装版',
      'hero.ctaPortable': 'Portable 单文件',
      'hero.caption': 'Tauri v0.4.0 · Windows x64 实拍',
      'stats.samples': '三平台样本实测',
      'stats.size': 'Windows 安装包',
      'stats.upload': '音频上传',
      'platforms.eyebrow': '01 · 支持平台',
      'platforms.title': '三个实测平台',
      'platforms.desc': '输出带标签、封面与歌词的 FLAC。',
      'platforms.ncmTitle': '网易云音乐',
      'platforms.ncmDesc': '离线解析内嵌密钥，无需登录。',
      'platforms.qqTitle': 'QQ 音乐',
      'platforms.qqDesc': '识别本机登录态，直连取单曲 key。',
      'platforms.kgTitle': '酷狗音乐',
      'platforms.kgDesc': '自动扫描本机 KGMusicV3.db。',
      'platforms.note': '其他格式（<span class="mono">.kwm</span>、<span class="mono">.kgm</span>、<span class="mono">.uc</span>）与 <span class="mono">yt-dlp</span> 暂未迁入 <span class="mono">v0.4.0</span>。',
      'demo.eyebrow': '02 · 交互演示',
      'demo.title': '转换与波形预览',
      'demo.desc': '纯前端模拟，不读取或上传任何文件。',
      'demo.badge': 'SIMULATION',
      'demo.prompt': '拖入文件或点选示例',
      'demo.idle': '等待选择示例…',
      'demo.running': '正在模拟解密',
      'demo.donePrefix': '模拟完成 →',
      'demo.play': '播放波形',
      'demo.pause': '暂停波形',
      'demo.waveHint': '划过波形高亮 · 静默演示',
      'how.eyebrow': '03 · 工作原理',
      'how.title': '全程本机完成',
      'how.desc': '随包附带 ffmpeg，零外部依赖。',
      'how.s1Title': '识别与取钥',
      'how.s1Desc': '离线解析密钥，或经本机会话 / 密钥库定位。',
      'how.s2Title': '解密与校验',
      'how.s2Desc': '核心解密后经 ffmpeg 全曲校验。',
      'how.s3Title': '封装元数据',
      'how.s3Desc': '保留标签、封面与同名 .lrc 歌词。',
      'dl.eyebrow': '04 · 下载',
      'dl.title': 'Windows x64 预览版',
      'dl.desc': 'GitHub Release <span class="mono">v0.4.0</span> 官方直链。',
      'dl.setupKind': 'NSIS 安装包',
      'dl.portableKind': 'Portable 单文件',
      'dl.toggleHash': 'SHA-256',
      'dl.copy': '复制',
      'dl.copyCmd': '复制',
      'dl.copiedBtn': '已复制',
      'dl.btnSetup': '下载',
      'dl.btnPortable': '下载',
      'dl.releaseLink': 'Release v0.4.0',
      'faq.eyebrow': '05 · 常见问题',
      'faq.title': 'FAQ',
      'faq.q1': 'SmartScreen 提示未知发布者怎么办？',
      'faq.a1': 'v0.4.0 未代码签名，核对上方 SHA-256 或官方 SHA256SUMS.txt 后再决定运行。',
      'faq.q2': '会上传音频或凭据吗？',
      'faq.a2': '不会。无自建服务器，仅补全歌词/封面或取 QQ 单曲 ekey 时直连对应平台。',
      'faq.q3': '有哪些已知限制或未测项？',
      'faq.a3': '仅含 Windows x64（无 Android APK、macOS 或 Linux）；原生拖拽、安装卸载及 .kwm/.kgm/.uc/yt-dlp 尚未实测或迁入。',
      'faq.q4': '使用什么协议？',
      'faq.a4': 'MIT + NO CLAUDE License（MITNC-1.0，源码可用，非 Apache-2.0），全文见 GitHub 仓库 LICENSE。',
      'footer.compliance': '仅限处理有权访问的内容，不绕过付费或 DRM。',
      'footer.release': 'Release v0.4.0',
      'toast.copied': '已复制',
      'toast.copyFailed': '复制失败，请手动复制',
    },
    en: {
      'doc.title': 'OpenConverter — Local Lossless Audio Converter',
      'nav.platforms': 'Formats',
      'nav.demo': 'Demo',
      'nav.how': 'Pipeline',
      'nav.download': 'Download',
      'nav.faq': 'FAQ',
      'hero.badge': '<span class="dot" aria-hidden="true"></span><span class="mono">v0.4.0</span> · Windows x64',
      'hero.lead': 'Restore',
      'hero.tail': 'to lossless <span class="accent">FLAC</span>',
      'hero.sub': 'Decrypt offline or via local session, keeping tags, cover art, and lyrics.',
      'hero.ctaSetup': 'Download Installer',
      'hero.ctaPortable': 'Portable EXE',
      'hero.caption': 'Live Tauri v0.4.0 · Windows x64 capture',
      'stats.samples': 'Samples verified',
      'stats.size': 'Windows installer',
      'stats.upload': 'Audio uploaded',
      'platforms.eyebrow': '01 · Formats',
      'platforms.title': 'Three verified platforms',
      'platforms.desc': 'Outputs FLAC with tags, cover art, and lyrics.',
      'platforms.ncmTitle': 'NetEase Cloud Music',
      'platforms.ncmDesc': 'Offline embedded key, no login required.',
      'platforms.qqTitle': 'QQ Music',
      'platforms.qqDesc': 'Detects local session to fetch per-track ekey.',
      'platforms.kgTitle': 'Kugou Music',
      'platforms.kgDesc': 'Auto-scans local KGMusicV3.db.',
      'platforms.note': 'Other formats (<span class="mono">.kwm</span>, <span class="mono">.kgm</span>, <span class="mono">.uc</span>) and <span class="mono">yt-dlp</span> are not in <span class="mono">v0.4.0</span>.',
      'demo.eyebrow': '02 · Demo',
      'demo.title': 'Conversion & waveform preview',
      'demo.desc': 'Frontend simulation — no files are read or uploaded.',
      'demo.badge': 'SIMULATION',
      'demo.prompt': 'Drop a file or pick a sample',
      'demo.idle': 'Waiting for a sample…',
      'demo.running': 'Simulating decrypt',
      'demo.donePrefix': 'Simulated →',
      'demo.play': 'Play wave',
      'demo.pause': 'Pause wave',
      'demo.waveHint': 'Hover bars to highlight · silent visual',
      'how.eyebrow': '03 · Pipeline',
      'how.title': 'Local end-to-end',
      'how.desc': 'Bundles ffmpeg with zero PATH setup.',
      'how.s1Title': 'Detect & locate key',
      'how.s1Desc': 'Reads inline keys or local session / DB.',
      'how.s2Title': 'Decrypt & verify',
      'how.s2Desc': 'Decodes locally and checks full stream via ffmpeg.',
      'how.s3Title': 'Mux metadata',
      'how.s3Desc': 'Keeps tags, cover art, and sidecar .lrc.',
      'dl.eyebrow': '04 · Download',
      'dl.title': 'Windows x64 Preview',
      'dl.desc': 'Direct links to GitHub Release <span class="mono">v0.4.0</span>.',
      'dl.setupKind': 'NSIS Installer',
      'dl.portableKind': 'Portable EXE',
      'dl.toggleHash': 'SHA-256',
      'dl.copy': 'Copy',
      'dl.copyCmd': 'Copy',
      'dl.copiedBtn': 'Copied',
      'dl.btnSetup': 'Download',
      'dl.btnPortable': 'Download',
      'dl.releaseLink': 'Release v0.4.0',
      'faq.eyebrow': '05 · FAQ',
      'faq.title': 'FAQ',
      'faq.q1': 'Why does SmartScreen warn about an unknown publisher?',
      'faq.a1': 'v0.4.0 is unsigned. Verify the SHA-256 above or SHA256SUMS.txt before running.',
      'faq.q2': 'Does it upload audio or credentials?',
      'faq.a2': 'No. No OpenConverter server; network calls only hit platforms for lyrics/cover or QQ ekey.',
      'faq.q3': 'What are the known limits or untested items?',
      'faq.a3': 'Windows x64 only (no Android APK, macOS, or Linux); native drag-drop, installer, and .kwm/.kgm/.uc/yt-dlp are unverified or unmigrated.',
      'faq.q4': 'Which license applies?',
      'faq.a4': 'MIT + NO CLAUDE License (MITNC-1.0, source-available, not Apache-2.0). See LICENSE on GitHub.',
      'footer.compliance': 'Authorized audio only. Does not bypass paywalls or DRM.',
      'footer.release': 'Release v0.4.0',
      'toast.copied': 'Copied',
      'toast.copyFailed': 'Copy failed — select manually',
    },
  };

  let lang = 'zh';
  let demoState = 'idle'; // idle | running | done
  let demoOutputName = '';
  let wavePlaying = false;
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

  function updateDemoLabel() {
    const stageEl = document.getElementById('demoStageText');
    if (!stageEl) return;
    const dict = I18N[lang];
    if (demoState === 'done' && demoOutputName) {
      stageEl.textContent = `${dict['demo.donePrefix']} ${demoOutputName}`;
    } else if (demoState === 'running' && demoOutputName) {
      stageEl.textContent = `${dict['demo.running']} ${demoOutputName}…`;
    } else {
      stageEl.textContent = dict['demo.idle'];
    }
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
      if (playLabel) playLabel.textContent = wavePlaying ? dict['demo.pause'] : dict['demo.play'];
      const rot = document.getElementById('formatRotator');
      if (rot) rot.setAttribute('aria-label', lang === 'en' ? 'Click to switch format' : '点击切换格式');
      const toggle = document.getElementById('langToggle');
      if (toggle) toggle.setAttribute('aria-label', lang === 'en' ? 'Switch language' : '切换语言');
      updateDemoLabel();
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

  // h) Scroll progress hairline + nav scroll-spy + sequential pipeline lighting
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
    if (progressBar) progressBar.style.transform = `scaleX(${ratio.toFixed(4)})`;

    const probeY = window.innerHeight * 0.35;
    let activeId = sections[0]?.id || '';
    for (const sec of sections) {
      if (sec.getBoundingClientRect().top <= probeY) activeId = sec.id;
    }
    navLinks.forEach((a) => a.classList.toggle('is-active', a.getAttribute('href') === `#${activeId}`));

    const pipe = document.getElementById('pipelineSteps');
    if (pipe && stepItems.length) {
      const rect = pipe.getBoundingClientRect();
      const progress = Math.min(1, Math.max(0, (window.innerHeight * 0.82 - rect.top) / (rect.height + window.innerHeight * 0.22)));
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

  // a) Inline baseline format rotator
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

  if (rotator) {
    rotator.addEventListener('click', () => {
      setFormat(fmtIdx + 1);
      clearInterval(fmtTimer);
      if (!reducedMotion) fmtTimer = setInterval(() => setFormat(fmtIdx + 1), 2600);
    });
    if (!reducedMotion) fmtTimer = setInterval(() => setFormat(fmtIdx + 1), 2600);
  }

  // f) Reveal observer + metrics count-up
  const reveals = document.querySelectorAll('[data-reveal]');
  if ('IntersectionObserver' in window && !reducedMotion) {
    const revObs = new IntersectionObserver((entries) => {
      entries.forEach((e) => {
        if (e.isIntersecting) {
          e.target.classList.add('is-visible');
          revObs.unobserve(e.target);
        }
      });
    }, { threshold: 0.14 });
    reveals.forEach((el) => revObs.observe(el));
  } else {
    reveals.forEach((el) => el.classList.add('is-visible'));
  }

  const countNums = document.querySelectorAll('.count-num');
  if (countNums.length && 'IntersectionObserver' in window && !reducedMotion) {
    const countObs = new IntersectionObserver((entries) => {
      entries.forEach((e) => {
        if (!e.isIntersecting) return;
        const el = e.target;
        countObs.unobserve(el);
        const target = parseInt(el.getAttribute('data-target') || '0', 10);
        if (target === 0) {
          el.textContent = '0';
          return;
        }
        const start = performance.now();
        const dur = 520;
        const tick = (now) => {
          const t = Math.min(1, (now - start) / dur);
          const eased = 1 - Math.pow(1 - t, 3);
          el.textContent = String(Math.round(target * eased));
          if (t < 1) requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
      });
    }, { threshold: 0.4 });
    countNums.forEach((el) => countObs.observe(el));
  }

  // e) Spotlight pointer tracking on platform rows
  document.querySelectorAll('.spotlight').forEach((row) => {
    row.addEventListener('pointermove', (e) => {
      const r = row.getBoundingClientRect();
      row.style.setProperty('--mx', `${(e.clientX - r.left).toFixed(1)}px`);
      row.style.setProperty('--my', `${(e.clientY - r.top).toFixed(1)}px`);
    });
  });

  // g) Magnetic primary CTA
  const mag = document.getElementById('primaryCta');
  if (mag && !reducedMotion && window.matchMedia('(pointer: fine)').matches) {
    mag.addEventListener('pointermove', (e) => {
      const r = mag.getBoundingClientRect();
      const dx = (e.clientX - (r.left + r.width / 2)) * 0.14;
      const dy = (e.clientY - (r.top + r.height / 2)) * 0.18;
      mag.style.transform = `translate(${dx.toFixed(1)}px, ${dy.toFixed(1)}px)`;
    });
    mag.addEventListener('pointerleave', () => {
      mag.style.transform = '';
    });
  }

  // d) Canvas waveform visualizer (drawn immediately so never empty/black)
  const canvas = document.getElementById('waveCanvas');
  const ctx = canvas ? canvas.getContext('2d') : null;
  const barCount = 56;
  const baseHeights = Array.from({ length: barCount }, (_, i) => {
    const x = i / (barCount - 1);
    const env = Math.sin(Math.PI * x);
    const wave = 0.35 + 0.65 * Math.abs(Math.sin(i * 0.47 + 0.9) * Math.cos(i * 0.19));
    return Math.max(0.14, env * wave);
  });
  let hoverNorm = -1;
  let wavePhase = 0;
  let waveProgress = 0.0;
  let waveRaf = null;
  let lastWaveTs = 0;
  const accentHex = '#1db954';

  function drawWave() {
    if (!canvas || !ctx) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const rect = canvas.getBoundingClientRect();
    const cssW = Math.max(240, rect.width || 960);
    const cssH = Math.max(72, rect.height || 92);
    if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
      canvas.width = Math.round(cssW * dpr);
      canvas.height = Math.round(cssH * dpr);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, cssW, cssH);

    const gap = 4;
    const barW = Math.max(2, (cssW - gap * (barCount - 1)) / barCount);
    const midY = cssH / 2;

    for (let i = 0; i < barCount; i++) {
      const norm = i / (barCount - 1);
      let h = baseHeights[i];
      if (wavePlaying && !reducedMotion) {
        h *= 0.68 + 0.46 * Math.sin(wavePhase * 3.1 + i * 0.42);
      }
      if (hoverNorm >= 0) {
        const dist = Math.abs(norm - hoverNorm);
        const boost = Math.max(0, 1 - dist / 0.16);
        h = Math.min(1, h + boost * 0.34);
      }
      const pxH = Math.max(6, h * (cssH - 12));
      const x = i * (barW + gap);
      const y = midY - pxH / 2;

      const lit = norm <= waveProgress || (hoverNorm >= 0 && Math.abs(norm - hoverNorm) < 0.08);
      if (lit) {
        ctx.fillStyle = accentHex;
        ctx.globalAlpha = hoverNorm >= 0 && Math.abs(norm - hoverNorm) < 0.08 ? 1 : 0.88;
      } else {
        ctx.fillStyle = '#ffffff';
        ctx.globalAlpha = 0.16;
      }
      ctx.beginPath();
      const r = Math.min(2, barW / 2);
      if (ctx.roundRect) {
        ctx.roundRect(x, y, barW, pxH, r);
      } else {
        ctx.rect(x, y, barW, pxH);
      }
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  }

  function stepWave(ts) {
    if (!lastWaveTs) lastWaveTs = ts;
    const dt = Math.min(0.05, (ts - lastWaveTs) / 1000);
    lastWaveTs = ts;
    wavePhase += dt;
    drawWave();
    if (wavePlaying && !reducedMotion) {
      waveRaf = requestAnimationFrame(stepWave);
    } else {
      waveRaf = null;
    }
  }

  function setWavePlaying(next) {
    wavePlaying = Boolean(next);
    const btn = document.getElementById('wavePlayBtn');
    const label = document.getElementById('waveBtnLabel');
    const icon = btn?.querySelector('.wave-btn-icon');
    if (btn) btn.setAttribute('aria-pressed', String(wavePlaying));
    if (label) label.textContent = wavePlaying ? I18N[lang]['demo.pause'] : I18N[lang]['demo.play'];
    if (icon) icon.textContent = wavePlaying ? '❚❚' : '▶';
    if (wavePlaying && !reducedMotion) {
      lastWaveTs = 0;
      if (!waveRaf) waveRaf = requestAnimationFrame(stepWave);
    } else {
      if (waveRaf) cancelAnimationFrame(waveRaf);
      waveRaf = null;
      drawWave();
    }
  }

  document.getElementById('wavePlayBtn')?.addEventListener('click', () => {
    setWavePlaying(!wavePlaying);
  });

  if (canvas) {
    canvas.addEventListener('pointermove', (e) => {
      const r = canvas.getBoundingClientRect();
      hoverNorm = Math.min(1, Math.max(0, (e.clientX - r.left) / Math.max(1, r.width)));
      if (!wavePlaying) drawWave();
    });
    canvas.addEventListener('pointerleave', () => {
      hoverNorm = -1;
      if (!wavePlaying) drawWave();
    });
    window.addEventListener('resize', () => drawWave());
    drawWave();
  }

  // c) Interactive demo (chips + drag-drop -> odometer -> progress -> checkmark -> wave)
  const odoStrips = [...document.querySelectorAll('.odo-strip')];
  const demoOdo = document.getElementById('demoOdometer');
  const demoBar = document.getElementById('demoBar');
  const demoDrop = document.getElementById('demoDrop');
  const chips = [...document.querySelectorAll('.chip[data-platform]')];
  let demoTimer = null;

  function setOdometer(pct) {
    const clamped = Math.min(100, Math.max(0, Math.round(pct)));
    const str = String(clamped).padStart(3, '0');
    if (demoOdo) demoOdo.setAttribute('aria-label', `${clamped}%`);
    odoStrips.forEach((strip, idx) => {
      const d = Number(str[idx]);
      strip.style.transform = `translateY(-${d * 10}%)`;
    });
  }

  function runDemo(platform, sampleName) {
    if (!demoDrop) return;
    clearInterval(demoTimer);
    demoDrop.classList.remove('is-done');
    chips.forEach((c) => c.classList.toggle('is-active', c.getAttribute('data-platform') === platform));

    const stem = (sampleName || `demo.${platform}`).replace(/\.[^.]+$/, '');
    demoState = 'running';
    demoOutputName = `${stem}`;
    updateDemoLabel();

    if (reducedMotion) {
      setOdometer(100);
      if (demoBar) demoBar.style.width = '100%';
      waveProgress = 1;
      demoState = 'done';
      demoOutputName = `${stem}.flac`;
      demoDrop.classList.add('is-done');
      updateDemoLabel();
      drawWave();
      return;
    }

    let pct = 0;
    setOdometer(0);
    if (demoBar) demoBar.style.width = '0%';
    waveProgress = 0;
    drawWave();

    const start = performance.now();
    const dur = 980;
    demoTimer = setInterval(() => {
      const elapsed = performance.now() - start;
      const t = Math.min(1, elapsed / dur);
      pct = Math.round((1 - Math.pow(1 - t, 2)) * 100);
      setOdometer(pct);
      if (demoBar) demoBar.style.width = `${pct}%`;
      waveProgress = pct / 100;
      if (!wavePlaying) drawWave();
      if (t >= 1) {
        clearInterval(demoTimer);
        demoState = 'done';
        demoOutputName = `${stem}.flac`;
        demoDrop.classList.add('is-done');
        updateDemoLabel();
        setWavePlaying(true);
      }
    }, 32);
  }

  chips.forEach((chip) => {
    chip.addEventListener('click', () => {
      runDemo(chip.getAttribute('data-platform') || 'ncm', chip.getAttribute('data-sample') || '');
    });
  });

  if (demoDrop) {
    ['dragenter', 'dragover'].forEach((evt) => {
      demoDrop.addEventListener(evt, (e) => {
        e.preventDefault();
        demoDrop.classList.add('is-drag');
      });
    });
    ['dragleave', 'drop'].forEach((evt) => {
      demoDrop.addEventListener(evt, (e) => {
        e.preventDefault();
        demoDrop.classList.remove('is-drag');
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
