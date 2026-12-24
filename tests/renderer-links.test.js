'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const source = fs.readFileSync(path.join(__dirname, '../src/renderer/main.js'), 'utf8');
const html = fs.readFileSync(path.join(__dirname, '../src/renderer/index.html'), 'utf8');

function part(start, end) {
  const a = source.indexOf(start);
  const b = source.indexOf(end, a);
  assert.ok(a >= 0 && b > a, `missing renderer section: ${start}`);
  return source.slice(a, b);
}

function makeClassList() {
  const set = new Set();
  return {
    add: (...c) => c.forEach((x) => set.add(x)),
    remove: (...c) => c.forEach((x) => set.delete(x)),
    toggle: (x, force) => (force === undefined ? (set.has(x) ? set.delete(x) : set.add(x)) : (force ? set.add(x) : set.delete(x))),
    contains: (x) => set.has(x),
  };
}

function makeElement(tag = 'div', attrs = {}, ...children) {
  const listeners = {};
  const node = {
    tag,
    ...attrs,
    children: [],
    dataset: {},
    style: {},
    value: '',
    hidden: false,
    disabled: false,
    textContent: '',
    title: '',
    classList: makeClassList(),
    addEventListener(type, fn) {
      listeners[type] ??= [];
      listeners[type].push(fn);
    },
    async trigger(type, evt = {}) {
      for (const fn of listeners[type] || []) {
        await fn(evt);
      }
    },
    replaceChildren(...items) {
      this.children = items;
    },
    querySelectorAll(sel) {
      const out = [];
      const visit = (n) => {
        if (!n || typeof n !== 'object') return;
        if (sel === 'input:checked' && n.tag === 'input' && n.checked) out.push(n);
        for (const c of n.children || []) visit(c);
      };
      visit(this);
      return out;
    },
    querySelector(sel) {
      const cls = sel.startsWith('.') ? sel.slice(1) : null;
      const visit = (n) => {
        if (!n || typeof n !== 'object') return null;
        if (cls && typeof n.class === 'string' && n.class.split(' ').includes(cls)) return n;
        for (const c of n.children || []) {
          const hit = visit(c);
          if (hit) return hit;
        }
        return null;
      };
      return visit(this);
    },
  };
  for (const c of children) {
    if (c !== undefined && c !== null && c !== false) node.children.push(c);
  }
  return node;
}

function harness({ tauri = true, language = 'zh', handlers = {} } = {}) {
  const state = {
    files: [],
    outputDir: 'D:/Out',
    format: 'mp3',
    quality: '320k',
    language,
    theme: 'dark',
    systemDark: true,
    reduceMotion: true,
    autoClearDone: false,
    decoders: { supported: [], plain: ['.wav', '.mp3'] },
    ffmpeg: { ok: true, version: '9.1' },
    ytdlp: null,
    savedYtdlpPath: '',
    ytdlpCheckSeq: 0,
    converting: false,
    view: 'convert',
    linkResolved: null,
    linkResolvedInput: '',
  };
  const controls = {};
  const $ = (id) => (controls[id] ??= makeElement('div', { id }));
  const notices = [];
  const calls = [];
  const onHandlers = {};
  const api = {
    async invoke(method, data) {
      calls.push([method, data === undefined ? undefined : JSON.parse(JSON.stringify(data))]);
      if (handlers[method]) return handlers[method](data);
      return { ok: true };
    },
    on(ch, fn) {
      onHandlers[ch] = fn;
      return () => {};
    },
  };
  const win = tauri ? { __TAURI__: { core: {} } } : {};
  // The production block closes over this top-level state object; expose the same object to the VM.
  const onlineState = { resolved: null, resolvedInput: '', format: state.format, quality: state.quality, outputDir: state.outputDir };
  const queueNodes = new Map();

  const ctx = vm.createContext({
    window: win,
    navigator: { language: language === 'zh' ? 'zh-CN' : 'en-US' },
    document: {
      documentElement: {},
      createElement: (tag) => makeElement(tag),
      createTextNode: (text) => makeElement('#text', { textContent: String(text) }),
      createElementNS: (ns, tag) => makeElement(tag),
      querySelectorAll: () => [],
      body: makeElement('body'),
    },
    Node: function Node() {},
    state,
    onlineState,
    $,
    api,
    el: makeElement,
    icon: () => makeElement('svg'),
    basename: path.win32.basename,
    motionOK: () => false,
    bindQueueSwipe() {},
    toast: (msg, kind) => notices.push([msg, kind]),
    flashButton() {},
    renderQueue() {
      for (const f of state.files) {
        if (!queueNodes.has(f.id)) queueNodes.set(f.id, ctx.buildQueueItem(f));
        ctx.renderQueueItem(f, queueNodes.get(f.id));
      }
    },
    renderQueueSummary() {},
    renderAbout() {},
    renderFfmpegStatus() {},
    remountAppearanceLabels() {},
    refreshPillLabels() {},
    updateOutputDisplay() {},
    switchView() {},
    clearFinished() {},
    setTimeout,
    clearTimeout,
  });

  vm.runInContext(
    [
      part('const TRANSLATIONS =', 'const VIEW_TITLES'),
      part('const isTauriRuntime =', 'function renderAbout()'),
      part("const online = (id) => $(id);", '// Input picker'),
      part('api.on(\'convert:progress\'', '// Output dir'),
      part('// Link resolver', '// Drag and drop'),
      part('async function withBusy', 'function flashButton'),
      part('let fileSeq =', 'function removeFile'),
      part('async function openOutputLocation', 'function updateOutputDisplay'),
      part('const STATUS_KEYS =', 'function bindQueueSwipe'),
      part('function buildQueueItem', '/** Reconcile'),
      part('async function convert()', 'async function cancelAll()'),
    ].join('\n'),
    ctx,
  );

  // Override queue lookup inside renderQueueItem so convert:progress updates the rendered row.
  $('queue-list').querySelector = (sel) => {
    const m = /\[data-id="(\d+)"\]/.exec(sel);
    return m ? queueNodes.get(Number(m[1])) : null;
  };

  return { ctx, state, $, notices, calls, onHandlers, queueNodes };
}

test('Online view has independent navigation fields, shortcut, and idempotent binding guard', () => {
  assert.match(html, /data-view="online"/);
  assert.match(html, /id="view-online"/);
  assert.match(html, /data-view="online"/);
  assert.match(source, /\['convert', 'history', 'settings', 'about', 'online'\]/);
  assert.match(source, /window\.__ocOnlineBound/);
  assert.match(source, /online-start-btn/);
});

test('HTML includes the single advanced engine override section', () => {
  assert.doesNotMatch(html, /id="ytdlp-cookies-row"/);
  assert.doesNotMatch(html, /id="ytdlp-update-btn"/);
  assert.match(html, /id="ytdlp-advanced-details"/);
  assert.match(html, /id="ytdlp-path-input"/);
  assert.match(html, /id="view-online"/);
  assert.match(html, /id="online-engine-status"/);
  assert.match(html, /id="online-start-btn"/);
});

test('Link engine mode keeps only the advanced local override and public-link guidance', () => {
  const h = harness({ tauri: true });
  h.ctx.applyLinkUiMode();
  assert.equal(h.$('ytdlp-check-row').hidden, true);
  assert.match(h.$('ytdlp-hint').textContent, /https:\/\/github\.com\/yt-dlp\/yt-dlp\/releases/);
  assert.match(h.$('link-compliance-hint').textContent, /完整 HTTPS 公开单视频/);
  assert.match(h.$('link-compliance-hint').textContent, /b23\.tv/);
  assert.match(h.$('link-input').placeholder, /完整 HTTPS 单视频链接/);
});

test('advanced local override status renders configured engine metadata without URL controls', () => {
  const h = harness({ tauri: true });
  h.state.ytdlp = { ok: true, bin: 'D:\\tools\\yt-dlp.exe', source: 'config', version: '2026.12.12' };
  h.ctx.renderYtdlpStatus();
  assert.match(h.$('ytdlp-status-text').textContent, /2026\.12\.12/);
  assert.match(h.$('ytdlp-status-text').textContent, /指定路径/);
  assert.equal(h.$('ytdlp-status-text').title, 'D:\\tools\\yt-dlp.exe');
});

test('startup init does not probe yt-dlp automatically', () => {
  const initBody = part('async function init()', 'function applyTheme()');
  assert.equal(initBody.includes('checkYtdlpStatus'), false);
  assert.equal(initBody.includes('ytdlp:status'), false);
});

test('unsaved local override is detected and represented as a warning status', () => {
  const h = harness({ tauri: true, language: 'zh' });
  h.state.savedYtdlpPath = 'D:\\old\\yt-dlp.exe';
  h.$('ytdlp-path-input').value = 'D:\\new\\yt-dlp.exe';
  h.ctx.invalidateYtdlpStatus();
  assert.equal(h.state.ytdlp, null);
  assert.match(h.$('ytdlp-status-text').textContent, /尚未保存/);
  assert.equal(h.ctx.isYtdlpPathDirty(), true);
});

test('PATH fallback status remains English when the engine is unavailable', () => {
  const h = harness({ tauri: true, language: 'en' });
  h.ctx.applyLinkUiMode();
  assert.match(h.$('ytdlp-hint').textContent, /does not guarantee site availability/);
  h.state.ytdlp = { ok: false, error: '未在 PATH 中找到 yt-dlp' };
  h.ctx.renderYtdlpStatus();
  assert.match(h.$('ytdlp-status-text').textContent, /yt-dlp not found.*https:\/\/github\.com\/yt-dlp\/yt-dlp\/releases/);
  assert.equal(/[\u4e00-\u9fff]/.test(h.$('ytdlp-status-text').textContent), false);
  assert.equal(/[\u4e00-\u9fff]/.test(h.$('ytdlp-status-text').title), false);
});

test('link resolver binds resolved URL, invalidates when input changes, and surfaces backend errors', async () => {
  const h = harness({
    tauri: true,
    handlers: {
      'links:resolve': ({ url }) => {
        if (url.includes('playlist')) throw new Error('暂不支持播放列表，请提供公开单视频链接');
        return {
          platform: 'youtube',
          url: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
          title: '<img src=x onerror=alert(1)> Demo',
          bvid: null,
          pages: [{ page: 1, part: 'Demo', durationSec: 125 }],
        };
      },
    },
  });

  // Backend error surfaces verbatim
  h.$('link-input').value = 'https://www.youtube.com/playlist?list=PL123';
  await h.$('link-resolve-btn').trigger('click');
  assert.equal(h.state.linkResolved, null);
  assert.equal(h.$('link-result').hidden, true);
  assert.deepEqual(h.notices[0], ['暂不支持播放列表，请提供公开单视频链接', 'error']);

  // Resolve succeeds, stores normalized URL safely as textContent (no HTML injection)
  h.$('link-input').value = 'https://youtu.be/dQw4w9WgXcQ?si=abc';
  await h.$('link-resolve-btn').trigger('click');
  assert.equal(h.$('link-result').hidden, false);
  assert.equal(h.$('link-title').textContent, '<img src=x onerror=alert(1)> Demo');
  assert.equal(h.state.linkResolved.url, 'https://www.youtube.com/watch?v=dQw4w9WgXcQ');

  // Modifying input without firing input event still blocks stale add
  h.$('link-input').value = 'https://youtu.be/anotherVideo';
  await h.$('link-add-btn').trigger('click');
  assert.equal(h.state.files.length, 0);
  assert.equal(h.state.linkResolved, null);
  assert.equal(h.$('link-result').hidden, true);
  assert.equal(h.notices[1][1], 'warn');

  // Resolve again, edit via input event clears panel immediately
  h.$('link-input').value = 'https://youtu.be/dQw4w9WgXcQ';
  await h.$('link-resolve-btn').trigger('click');
  assert.equal(h.$('link-result').hidden, false);
  h.$('link-input').value = 'https://youtu.be/changed';
  await h.$('link-input').trigger('input');
  assert.equal(h.$('link-result').hidden, true);
  assert.equal(h.state.linkResolved, null);
});

test('stale links:resolve response is discarded if input changes while resolve is in flight', async () => {
  let finishResolve;
  const h = harness({
    tauri: true,
    language: 'en',
    handlers: {
      'links:resolve': () => new Promise((r) => { finishResolve = r; }),
    },
  });
  h.$('link-input').value = 'https://youtu.be/oldVideo1234';
  const pending = h.$('link-resolve-btn').trigger('click');
  h.$('link-input').value = 'https://youtu.be/newVideo5678';
  await h.$('link-input').trigger('input');
  finishResolve({
    platform: 'youtube',
    url: 'https://www.youtube.com/watch?v=oldVideo1234',
    title: 'Old Video',
    bvid: null,
    pages: [{ page: 1, part: 'Old Video', durationSec: 10 }],
  });
  await pending;
  assert.equal(h.state.linkResolved, null);
  assert.equal(h.$('link-result').hidden, true);
});

test('queued link item sends bound URL, tracks download->encode->done progress, and reveals final output', async () => {
  const finalOut = 'D:\\Out\\Demo.mp3';
  let h;
  h = harness({
    tauri: true,
    handlers: {
      'links:resolve': () => ({
        platform: 'youtube',
        url: 'https://www.youtube.com/watch?v=abc12345678',
        title: 'Demo Song',
        bvid: null,
        pages: [{ page: 1, part: 'Demo Song', durationSec: 5 }],
      }),
      'convert:start': async (payload) => {
        const item = payload.files[0];
        h.onHandlers['convert:progress']({ jobId: 'job-1', filePath: item.displayPath, stage: 'queued', percent: 0 });
        h.onHandlers['convert:progress']({ jobId: 'job-1', filePath: item.displayPath, stage: 'download', percent: 50 });
        assert.equal(h.state.files[0].status, 'download');
        assert.equal(h.state.files[0].progress, 50);
        h.onHandlers['convert:progress']({ jobId: 'job-1', filePath: item.displayPath, stage: 'encode', percent: 80 });
        assert.equal(h.state.files[0].status, 'encode');
        h.onHandlers['convert:progress']({ jobId: 'job-1', filePath: item.displayPath, stage: 'done', percent: 100, outputPath: finalOut, durationMs: 1200 });
        return { results: [{ jobId: 'job-1', inputPath: item.displayPath, outputPath: finalOut, durationMs: 1200 }] };
      },
      'file:showInFolder': () => ({ ok: true }),
    },
  });

  h.$('link-input').value = 'https://youtu.be/abc12345678?t=3';
  await h.$('link-resolve-btn').trigger('click');
  await h.$('link-add-btn').trigger('click');
  assert.equal(h.state.files.length, 1);
  assert.equal(h.state.files[0].link.url, 'https://www.youtube.com/watch?v=abc12345678');

  await h.ctx.convert();
  const convertCall = h.calls.find(([m]) => m === 'convert:start');
  assert.equal(convertCall[1].files[0].url, 'https://www.youtube.com/watch?v=abc12345678');
  assert.equal(convertCall[1].files[0].kind, 'link');
  assert.equal(h.state.files[0].status, 'done');
  assert.equal(h.state.files[0].outputPath, finalOut);

  const row = h.queueNodes.get(h.state.files[0].id);
  const showBtn = row.querySelector('.act-show');
  assert.equal(showBtn.hidden, false);
  assert.ok(showBtn.title.endsWith(finalOut));
  await showBtn.onclick();
  assert.deepEqual(h.calls.at(-1), ['file:showInFolder', { path: finalOut }]);
});

test('actual Online mount resolves a mocked result, renders pages, and adds the canonical queue item', async () => {
  const h = harness({
    tauri: true,
    handlers: {
      'links:resolve': ({ url }) => ({
        platform: 'bilibili',
        url: 'https://www.bilibili.com/video/BV1TW411P7qC',
        title: 'Fixture',
        bvid: 'BV1TW411P7qC',
        pages: [{ page: 1, part: 'Fixture', durationSec: 30 }],
      }),
    },
  });

  // The harness has mounted the production Online listener block against the minimal DOM mock.
  h.$('online-link-input').value = 'https://www.bilibili.com/video/BV1TW411P7qC/';
  await h.$('online-resolve-btn').trigger('click');
  assert.equal(h.$('online-link-result').hidden, false);
  assert.equal(h.$('online-link-title').textContent, 'Fixture');
  assert.equal(h.$('online-link-pages').children.length, 1);

  await h.$('online-add-btn').trigger('click');
  assert.equal(h.state.files.length, 1);
  assert.equal(h.state.files[0].link.url, 'https://www.bilibili.com/video/BV1TW411P7qC');
  assert.equal(h.state.files[0].link.bvid, 'BV1TW411P7qC');
  assert.equal(h.state.files[0].path, 'Fixture');
  assert.equal(h.calls.filter(([method]) => method === 'links:resolve').length, 1);
});

test('Bilibili page>1 keeps - P{page} suffix and distinct URLs with the same title do not merge or collide', async () => {
  const responses = [
    {
      platform: 'bilibili',
      url: 'https://www.bilibili.com/video/BV1xx411c7mD?p=2',
      title: 'Shared Title',
      bvid: 'BV1xx411c7mD',
      pages: [{ page: 2, part: 'Part 2', durationSec: 60 }],
    },
    {
      platform: 'bilibili',
      url: 'https://www.bilibili.com/video/BV1xx411c7mD',
      title: 'Shared Title',
      bvid: 'BV1xx411c7mD',
      pages: [{ page: 1, part: 'Part 1', durationSec: 60 }],
    },
    {
      platform: 'youtube',
      url: 'https://www.youtube.com/watch?v=firstVideo01',
      title: 'Shared Title',
      bvid: null,
      pages: [{ page: 1, part: 'Shared Title', durationSec: 30 }],
    },
    {
      platform: 'youtube',
      url: 'https://www.youtube.com/watch?v=firstVideo01',
      title: 'Shared Title',
      bvid: null,
      pages: [{ page: 1, part: 'Shared Title', durationSec: 30 }],
    },
  ];
  let idx = 0;
  const h = harness({
    tauri: true,
    language: 'zh',
    handlers: {
      'links:resolve': () => responses[idx++],
    },
  });

  // 1) Bilibili single-video P2 gets " - P2" even when pages.length === 1
  h.$('link-input').value = 'https://www.bilibili.com/video/BV1xx411c7mD?p=2';
  await h.$('link-resolve-btn').trigger('click');
  await h.$('link-add-btn').trigger('click');

  // 2) Bilibili P1 of same BV coexists cleanly
  h.$('link-input').value = 'https://www.bilibili.com/video/BV1xx411c7mD';
  await h.$('link-resolve-btn').trigger('click');
  await h.$('link-add-btn').trigger('click');

  // 3) Different URL (YouTube) with identical title is NOT merged and gets unique queue key
  h.$('link-input').value = 'https://www.youtube.com/watch?v=firstVideo01';
  await h.$('link-resolve-btn').trigger('click');
  await h.$('link-add-btn').trigger('click');

  // 4) Exact same URL + page IS deduplicated
  h.$('link-input').value = 'https://www.youtube.com/watch?v=firstVideo01';
  await h.$('link-resolve-btn').trigger('click');
  await h.$('link-add-btn').trigger('click');

  assert.equal(h.state.files.length, 3);
  assert.deepEqual(
    h.state.files.map((f) => [f.path, f.link.url, f.link.page]),
    [
      ['Shared Title - P2', 'https://www.bilibili.com/video/BV1xx411c7mD?p=2', 2],
      ['Shared Title', 'https://www.bilibili.com/video/BV1xx411c7mD', 1],
      ['Shared Title (2)', 'https://www.youtube.com/watch?v=firstVideo01', 1],
    ],
  );
  // Queue keys are distinct so convert:progress cannot cross-talk
  assert.equal(new Set(h.state.files.map((f) => f.path)).size, 3);
});

test('Online view markup includes #i-link symbol, 5 formats, 4 bitrates, folder icon, and data-i18n', () => {
  assert.match(html, /<symbol id="i-link"/);
  assert.match(html, /id="nav-badge-online"/);
  assert.match(html, /id="link-compliance-hint"/);
  const onlineStart = html.indexOf('id="view-online"');
  const onlineEnd = html.indexOf('id="view-history"');
  assert.ok(onlineStart > 0 && onlineEnd > onlineStart);
  const onlineHtml = html.slice(onlineStart, onlineEnd);
  for (const fmt of ['mp3', 'flac', 'wav', 'm4a', 'ogg']) {
    assert.match(onlineHtml, new RegExp(`<option value="${fmt}">`));
  }
  for (const q of ['320k', '256k', '192k', '128k']) {
    assert.match(onlineHtml, new RegExp(`<option value="${q}">`));
  }
  assert.match(onlineHtml, /<use href="#i-folder"\/>/);
  for (const key of ['link_resolve', 'online_options_title', 'label_format', 'label_quality', 'btn_choose_folder', 'link_add_selected', 'online_start']) {
    assert.match(onlineHtml, new RegExp(`data-i18n="${key}"`));
  }
});

test('formatYtdlpStatus maps bundled source and history helper tolerates ts and timestamp', () => {
  const hZh = harness({ tauri: true, language: 'zh' });
  hZh.state.ytdlp = { ok: true, bin: 'C:\\app\\yt-dlp.exe', source: 'bundled', version: '2026.12.12' };
  hZh.ctx.renderYtdlpStatus();
  assert.match(hZh.$('ytdlp-status-text').textContent, /内置引擎/);

  const hEn = harness({ tauri: true, language: 'en' });
  hEn.state.ytdlp = { ok: true, bin: 'C:\\app\\yt-dlp.exe', source: 'bundled', version: '2026.12.12' };
  hEn.ctx.renderYtdlpStatus();
  assert.match(hEn.$('ytdlp-status-text').textContent, /bundled/);

  const fnCtx = vm.createContext({
    t: (k, r = {}) => (r.mins != null ? `${r.mins}m` : k),
    Date,
  });
  vm.runInContext(part('function formatRelativeTime(', 'init().catch('), fnCtx);
  assert.equal(fnCtx.formatRelativeTime(undefined), '');
  assert.equal(fnCtx.formatRelativeTime(NaN), '');
  assert.equal(fnCtx.formatRelativeTime(Date.now() - 120_000), '2m');
});

test('Online view hides convert-view link-panel in Tauri and saves Settings yt-dlp override', async () => {
  const h = harness({
    tauri: true,
    language: 'zh',
    handlers: {
      'config:set': () => ({ ok: true }),
      'ytdlp:status': () => ({ ok: true, bin: 'D:\\bin\\yt-dlp.exe', source: 'config', version: '2026.12.12' }),
    },
  });
  h.ctx.applyLinkUiMode();
  assert.equal(h.$('link-panel').hidden, true);
  assert.match(h.$('online-link-compliance').textContent, /完整 HTTPS 公开单视频/);

  vm.runInContext(part("  const ytdlpInput = $('ytdlp-path-input');", '  // ekey (QQ Music)'), h.ctx);
  h.$('ytdlp-path-input').value = 'D:\\bin\\yt-dlp.exe';
  await h.$('ytdlp-path-input').trigger('input');
  assert.equal(h.$('ytdlp-check-row').hidden, false);
  await h.$('ytdlp-save-btn').trigger('click');
  assert.equal(h.state.savedYtdlpPath, 'D:\\bin\\yt-dlp.exe');
  assert.deepEqual(h.calls[0], ['config:set', { patch: { ytdlpPath: 'D:\\bin\\yt-dlp.exe' } }]);
  assert.deepEqual(h.calls[1], ['ytdlp:status', { ytdlpPath: 'D:\\bin\\yt-dlp.exe' }]);
});
