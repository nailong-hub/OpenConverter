(() => {
  'use strict';
  const $ = selector => document.querySelector(selector);
  const all = selector => [...document.querySelectorAll(selector)];
  const motion = matchMedia('(prefers-reduced-motion: reduce)');
  const green = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim();
  const tracks = [
    { title: 'Undertow', ext: '.ncm', id: 'undertow' },
    { title: 'Altitude', ext: '.mflac', id: 'altitude' },
    { title: 'Afterglow', ext: '.kgg', id: 'afterglow' },
  ];
  const icon = (button, name) => button.querySelector('use').setAttribute('href', '#' + name);
  let english = false;
  const tr = (zh, en) => english ? en : zh;
  let toastTimeout;
  function toast(text) {
    const box = $('#toast');
    clearTimeout(toastTimeout);
    box.textContent = text;
    box.hidden = false;
    toastTimeout = setTimeout(() => { box.hidden = true; }, 2100);
  }

  // Localize the original DOM in place. Never replace live controls or user file names.
  const messages = all('[data-en]').map(el => [el, el.innerHTML, el.dataset.en]);
  const labels = all('[data-label]').map(el => [el, el.ariaLabel, el.dataset.label]);
  const lang = $('#langToggle');
  const menu = $('#menu');
  function closeMenu() {
    menu.setAttribute('aria-expanded', 'false');
    $('#nav').classList.remove('open');
  }
  menu.addEventListener('click', () => {
    const open = $('#nav').classList.toggle('open');
    menu.setAttribute('aria-expanded', String(open));
  });
  document.addEventListener('click', e => { if (!menu.contains(e.target)) closeMenu(); });
  document.addEventListener('keydown', e => {
    if (e.key === 'Escape' && $('#nav').classList.contains('open')) { closeMenu(); menu.focus(); }
  });
  document.addEventListener('focusin', e => { if (!e.target.closest('.site-header')) closeMenu(); });
  lang.addEventListener('click', () => {
    english = !english;
    document.documentElement.lang = tr('zh-CN', 'en');
    document.title = 'OpenConverter — ' + tr('本地无损音乐转换', 'Local lossless audio converter');
    lang.querySelector('span').textContent = tr('EN', '中文');
    lang.ariaLabel = tr('Switch to English', '切换到中文');
    for (const [el, zh, en] of messages) el.innerHTML = tr(zh, en);
    for (const [el, zh, en] of labels) el.ariaLabel = tr(zh, en);
    $('#toast').hidden = true;
    updatePlayer(); renderDemo(); updateWaveButton();
    if (!motion.matches) $('main').animate([{ opacity: .55 }, { opacity: 1 }], { duration: 230, easing: 'ease-out' });
    scheduleScroll();
  });

  // Scroll markers are separate from the reveal animation: content never depends on JS to be visible.
  const nav = all('nav a').map(link => [link, $(link.hash)]);
  const steps = all('.step-item');
  let scrollFrame = 0;
  function updateScroll() {
    scrollFrame = 0;
    const max = Math.max(1, document.documentElement.scrollHeight - innerHeight);
    const ratio = Math.min(1, Math.max(0, scrollY / max));
    $('#scrollProgress').style.transform = `scaleX(${ratio})`;
    let current = null;
    for (const [link, section] of nav) if (section.getBoundingClientRect().top <= innerHeight * .35) current = link;
    if (ratio > .996) current = nav.at(-1)[0];
    for (const [link] of nav) {
      if (link === current) link.setAttribute('aria-current', 'location');
      else link.removeAttribute('aria-current');
    }
    steps.forEach(el => el.classList.toggle('is-lit', motion.matches || el.getBoundingClientRect().top < innerHeight * .72));
  }
  function scheduleScroll() { if (!scrollFrame) scrollFrame = requestAnimationFrame(updateScroll); }
  addEventListener('scroll', scheduleScroll, { passive: true });
  addEventListener('resize', scheduleScroll);
  scheduleScroll();
  if ('IntersectionObserver' in window) {
    const once = new IntersectionObserver(entries => {
      for (const { target, isIntersecting } of entries) {
        if (!isIntersecting) continue;
        once.unobserve(target);
        if (motion.matches) continue;
        if (!target.dataset.count) { target.classList.add('enter'); continue; }
        const start = performance.now();
        const count = now => {
          const t = Math.min(1, Math.max(0, (now - start) / 510));
          target.textContent = Math.round(+target.dataset.count * (1 - (1 - t) ** 3));
          if (t < 1) requestAnimationFrame(count);
        };
        requestAnimationFrame(count);
      }
    }, { rootMargin: '0px 0px 36px' });
    all('[data-reveal], [data-count]').forEach(node => once.observe(node));
  }
  all('.ledger-row').forEach(row => row.addEventListener('pointermove', e => {
    const rect = row.getBoundingClientRect();
    row.style.setProperty('--x', `${e.clientX - rect.left}px`);
    row.style.setProperty('--y', `${e.clientY - rect.top}px`);
  }));
  const cta = $('#primaryCta');
  cta.addEventListener('pointermove', e => {
    if (e.pointerType !== 'mouse' || motion.matches) return;
    const rect = cta.getBoundingClientRect();
    cta.style.transform = `translate(${(e.clientX - rect.left - rect.width / 2) * .065}px,${(e.clientY - rect.top - rect.height / 2) * .13}px)`;
  });
  cta.addEventListener('pointerleave', () => { cta.style.transform = ''; });

  const audio = $('#audio');
  // The format flips quietly; changing a format never starts audio.
  const rotator = $('#formatRotator');
  let formatIndex = 0, flipTimer, rotateTimer, heroVisible = true;
  function showFormat(index) {
    clearTimeout(flipTimer);
    formatIndex = index;
    const swap = () => { rotator.textContent = tracks[formatIndex].ext; rotator.classList.remove('is-flipping'); };
    if (motion.matches) return swap();
    rotator.classList.add('is-flipping');
    flipTimer = setTimeout(swap, 165);
  }
  function rotate() {
    clearInterval(rotateTimer);
    if (motion.matches || document.hidden || !heroVisible || !audio.paused || rotator.matches(':focus-visible')) return;
    rotateTimer = setInterval(() => showFormat((formatIndex + 1) % tracks.length), 4000);
  }
  rotator.addEventListener('click', () => { showFormat((formatIndex + 1) % tracks.length); rotate(); });
  rotator.addEventListener('focus', rotate); rotator.addEventListener('blur', rotate);
  rotate();

  // Draw only on state changes or while a visible animation is playing.
  function spectrum(canvas, track, progress, time, hover, live, compact) {
    const width = canvas.clientWidth, height = canvas.clientHeight;
    if (!width || !height) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const scale = Math.min(2, devicePixelRatio || 1);
    const w = Math.round(width * scale), h = Math.round(height * scale);
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    ctx.clearRect(0, 0, width, height);
    const n = Math.floor(width / (compact ? 4 : 5));
    for (let i = 0; i < n; i++) {
      const x = (i + .5) / n;
      const phase = x * 23 + track * 1.5;
      const envelope = .16 + .76 * Math.abs(Math.sin(phase) * Math.cos(phase * .39));
      const detail = .23 + .77 * Math.abs(Math.sin(phase * 1.62 + Math.cos(i * 1.63) * 1.3));
      const boost = Math.max(0, 1 - Math.abs(hover - x) * 15);
      const swing = live && !motion.matches ? .82 + .18 * Math.sin(i * .23 + time * .004) : 1;
      const bar = Math.max(3, Math.min(1, (.055 + envelope * detail) * swing + boost * .25) * height * .95);
      ctx.fillStyle = boost > .2 || x < progress ? green : compact ? '#929d97' : '#626e67';
      const bw = compact ? 2 : 2.65;
      ctx.fillRect(Math.round(x * width - bw / 2), (height - bar) / 2, bw, bar);
    }
  }
  const trackWave = $('#trackWave'), wave = $('#waveCanvas');
  const slider = $('#seek'), play = $('#playTrack'), deck = $('#deck');
  let trackIndex = 0, playerHover = -1, playerFrame = 0, playerVersion = 0;
  audio.volume = .58;
  function drawTrack(now = 0) {
    cancelAnimationFrame(playerFrame);
    const duration = audio.duration || 24;
    const pos = audio.currentTime || 0;
    slider.value = pos;
    const seconds = Math.max(0, Math.ceil(duration - pos));
    $('#playTime').textContent = `0:${String(seconds).padStart(2, '0')}`;
    spectrum(trackWave, trackIndex, pos / duration, now, playerHover, !audio.paused, true);
    if (!audio.paused && heroVisible && !document.hidden && !motion.matches) playerFrame = requestAnimationFrame(drawTrack);
  }
  function updatePlayer() {
    const playing = !audio.paused;
    const label = (playing ? tr('暂停', 'Pause') : tr('播放', 'Play')) + ' ' + tracks[trackIndex].title;
    for (const button of [play, $('#platter')]) { button.ariaLabel = label; button.setAttribute('aria-pressed', String(playing)); }
    deck.classList.toggle('is-playing', playing);
    icon(play, playing ? 'pause' : 'play');
    rotate();
    drawTrack();
  }
  async function startTrack() {
    const version = ++playerVersion;
    try { await audio.play(); }
    catch (error) {
      if (version === playerVersion && error.name !== 'AbortError') toast(tr('暂时无法试听，请重试。', 'Preview unavailable. Try again.'));
      updatePlayer();
    }
  }
  function toggleAudio() { if (audio.paused) startTrack(); else audio.pause(); }
  function changeTrack(delta) {
    const resume = !audio.paused;
    playerVersion++;
    audio.pause();
    trackIndex = (trackIndex + delta + tracks.length) % tracks.length;
    const track = tracks[trackIndex];
    const cover = $('#jacket');
    cover.src = `./assets/${track.id}.webp`;
    cover.alt = track.title;
    $('#side').textContent = `0${trackIndex + 1}`;
    if (!motion.matches) cover.animate([{opacity:.36, transform:'scale(1.06)'},{opacity:1,transform:'none'}], {duration:390,easing:'ease-out'});
    audio.src = `./assets/${track.id}.mp3`;
    showFormat(trackIndex); rotate(); updatePlayer();
    if (resume) startTrack();
  }
  $('#prev').onclick = () => changeTrack(-1); $('#next').onclick = () => changeTrack(1);
  play.onclick = $('#platter').onclick = toggleAudio;
  for (const event of ['play','pause','loadedmetadata','seeked','ended']) audio.addEventListener(event, updatePlayer);
  audio.addEventListener('timeupdate', () => { if (motion.matches || audio.paused) drawTrack(); });
  slider.addEventListener('input', () => {
    const t = +slider.value;
    if (!audio.readyState) audio.preload = 'metadata';
    audio.currentTime = t;
    drawTrack();
  });
  function scrub(element, callback) {
    element.addEventListener('pointermove', e => {
      const rect = element.getBoundingClientRect();
      callback((e.clientX - rect.left) / rect.width);
    });
    element.addEventListener('pointerleave', () => callback(-1));
  }
  scrub(slider, pos => { playerHover = pos; drawTrack(); });
  updatePlayer();

  // The simulator uses file names only. It never opens a dropped file or sends a request.
  const drop = $('#demoDrop'), waveButton = $('#wavePlayBtn'), meter = $('#demoOdometer');
  let demoIndex = 0, filename = '', phase = 'idle', progress = 0, waveHover = -1;
  let animating = false, inView = false, waveFrame = 0, demoFrame = 0, demoStart = 0;
  const strips = Array.from({ length: 3 }, () => {
    const slot = document.createElement('span'), strip = document.createElement('i');
    strip.textContent = '0123456789'.split('').join('\n'); slot.append(strip); return slot;
  });
  $('#digits').replaceChildren(...strips);
  function setProgress(value) {
    progress = value;
    meter.setAttribute('aria-valuenow', String(value));
    const digits = String(value).padStart(3, ' ');
    strips.forEach((slot, i) => {
      slot.hidden = digits[i] === ' ';
      slot.firstChild.style.transform = `translateY(-${Number(digits[i]) * 10}%)`;
    });
    $('#demoBar').style.width = value + '%';
  }
  function renderDemo() {
    const message = phase === 'idle' ? tr('点击示例，或拖入文件','Pick a sample or drop a file')
      : phase === 'running' ? tr('模拟转换中 · ', 'Simulating · ') + filename
      : tr('模拟完成 · ', 'Simulation complete · ') + filename.replace(/\.[^.]+$/, '') + '.flac';
    $('#demoStageText').textContent = message;
  }
  function updateWaveButton() {
    waveButton.setAttribute('aria-pressed',String(animating));
    waveButton.title = waveButton.ariaLabel = animating ? tr('暂停波形动画','Pause waveform') : tr('播放波形动画','Play waveform');
    icon(waveButton, animating ? 'pause' : 'play');
  }
  function drawDemo(now = 0) {
    cancelAnimationFrame(waveFrame);
    const manual = motion.matches && animating;
    spectrum(wave, demoIndex, phase === 'idle' ? 0 : progress / 100, now, manual ? .5 : waveHover, animating, false);
    if (animating && !motion.matches && inView && !document.hidden) waveFrame = requestAnimationFrame(drawDemo);
  }
  function tick(now) {
    const pct = motion.matches ? 1 : Math.min(1, Math.max(0,(now - demoStart) / 1700));
    setProgress(pct === 1 ? 100 : Math.floor(100 * (1 - (1 - pct) ** 1.4)));
    if (pct < 1) demoFrame = requestAnimationFrame(tick);
    else {
      phase = 'done'; drop.classList.add('is-done'); animating = !motion.matches;
      renderDemo(); updateWaveButton();
    }
    drawDemo(now);
  }
  function simulate(index, name, fromList = false) {
    cancelAnimationFrame(demoFrame);
    demoIndex = index;
    filename = name || tracks[index].title + tracks[index].ext;
    phase = 'running'; animating = false;
    drop.classList.remove('is-done');
    all('.chip').forEach(chip => chip.setAttribute('aria-pressed', String(!name && +chip.dataset.track === index)));
    showFormat(index);
    rotate();
    setProgress(0); renderDemo(); updateWaveButton(); drawDemo();
    demoStart = performance.now() + (fromList && !motion.matches ? 380 : 0);
    demoFrame = requestAnimationFrame(tick);
  }
  all('[data-track]').forEach(el => el.addEventListener('click', event => {
    if (!event.metaKey && !event.ctrlKey) simulate(+el.dataset.track, '', el.matches('a'));
  }));
  for (const event of ['dragenter','dragover']) drop.addEventListener(event, e => { e.preventDefault(); drop.classList.add('is-drag'); });
  drop.addEventListener('dragleave', e => { if (!drop.contains(e.relatedTarget)) drop.classList.remove('is-drag'); });
  drop.addEventListener('drop', e => {
    e.preventDefault(); drop.classList.remove('is-drag');
    const name = e.dataTransfer?.files?.[0]?.name;
    if (!name) return;
    const which = tracks.findIndex(t => name.toLowerCase().endsWith(t.ext));
    simulate(Math.max(0, which), name);
  });
  waveButton.onclick = () => { animating = !animating; updateWaveButton(); drawDemo(); };
  scrub(wave, pos => { waveHover = pos; drawDemo(); });
  setProgress(0); drawDemo();
  if ('IntersectionObserver' in window) {
    const visible = new IntersectionObserver(entries => {
      for (const entry of entries) {
        if (entry.target === deck) { heroVisible = entry.isIntersecting; rotate(); drawTrack(); }
        else { inView = entry.isIntersecting; drawDemo(); }
      }
    });
    visible.observe(deck); visible.observe(drop);
  } else inView = true;
  function refresh() { drawTrack(); drawDemo(); rotate(); scheduleScroll(); }
  addEventListener('resize', refresh);
  document.addEventListener('visibilitychange', refresh);
  motion.addEventListener('change', refresh);

  const preview = $('#preview');
  $('#showApp').onclick = $('#screenshot').onclick = () => {
    preview.showModal();
    const viewport = preview.querySelector('div');
    viewport.scrollLeft = (viewport.scrollWidth - viewport.clientWidth) * .75;
  };
  preview.addEventListener('click', e => { if (e.target === preview) preview.close(); });
  all('.copy-btn').forEach(button => {
    let reset;
    button.onclick = async () => {
      const code = button.previousElementSibling;
      try {
        await navigator.clipboard.writeText(code.textContent);
        clearTimeout(reset); button.classList.add('is-copied'); icon(button,'check'); toast(tr('已复制 SHA-256','SHA-256 copied'));
        reset = setTimeout(() => { button.classList.remove('is-copied'); icon(button,'copy'); }, 1800);
      } catch {
        const range = document.createRange(); range.selectNodeContents(code);
        const selection = getSelection(); selection.removeAllRanges(); selection.addRange(range);
        toast(tr('已选中校验值，请手动复制。','Checksum selected. Copy it manually.'));
      }
    };
  });
  all('.faq-item').forEach(item => {
    const summary = item.querySelector('summary');
    let animation;
    summary.addEventListener('click', e => {
      if (motion.matches || !item.animate) return;
      e.preventDefault();
      const opening = !item.open || item.classList.contains('closing');
      const start = item.offsetHeight;
      animation?.cancel();
      item.classList.toggle('closing', !opening);
      item.open = true;
      item.style.overflow = 'hidden';
      const end = opening ? item.offsetHeight : summary.offsetHeight + 1;
      animation = item.animate([{height:start+'px'}, {height:end+'px'}], {duration:260, easing:'cubic-bezier(.22,.78,.25,1)'});
      animation.onfinish = () => { item.open = opening; item.classList.remove('closing'); item.style.overflow = ''; scheduleScroll(); };
    });
  });
})();
