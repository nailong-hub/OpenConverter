'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

// Run the actual click handlers with synthetic paths and a recording bridge. Never open a shell.
const source = fs.readFileSync(path.join(__dirname, '../src/renderer/main.js'), 'utf8');
function part(start, end) {
  const a = source.indexOf(start);
  const b = source.indexOf(end, a);
  assert.ok(a >= 0 && b > a, `missing renderer section: ${start}`);
  return source.slice(a, b);
}
function renderer(language = 'en') {
  const output = 'D:\\导出, 文件夹\\混音 01, final.mp3';
  const state = { outputDir: 'E:/new destination', language };
  const calls = [], notices = [], controls = {};
  const $ = id => controls[id] ??= {
    addEventListener(type, fn) { this[type] = fn; },
    replaceChildren(...items) { this.items = items; },
  };
  const el = (tag, attrs, ...children) => ({
    tag, ...attrs, children, style: {}, classList: { contains: () => false, toggle() {} },
    addEventListener() {},
  });
  const records = [
    { status: 'success', inputName: 'source.wav', outputPath: output },
    { status: 'error', outputPath: 'ignored.mp3' },
    { status: 'success' },
  ];
  const api = { reply: { ok: true }, async invoke(method, data) {
    if (method === 'history:get') return records;
    calls.push([method, data.path]);
    if (api.reply instanceof Error) throw api.reply;
    return api.reply;
  } };
  const ctx = vm.createContext({ window: {}, state, $, api: { ...api, on() {} }, el, toast: (...args) => notices.push(args),
    icon() {}, bindQueueSwipe() {}, motionOK: () => false, isTauriRuntime: () => true, switchView() {}, basename: path.win32.basename });
  vm.runInContext([
    part('const TRANSLATIONS =', 'const VIEW_TITLES'),
    part("$('open-output-btn').addEventListener", "const pick = async () =>"),
    part('async function openOutputLocation', 'function bindQueueSwipe'),
    part('function buildQueueItem', '/** Reconcile'),
    part('async function loadHistory()', 'init().catch'),
  ].join('\n'), ctx);
  return { ctx, $, state, api, notices, calls, output };
}

function find(node, predicate) {
  if (!node?.children) return undefined;
  if (predicate(node)) return node;
  return node.children.map(child => find(child, predicate)).find(Boolean);
}

test('a queue button created before completion reveals the final path, not input or current folder', async () => {
  const { ctx, calls, notices, output } = renderer();
  const item = { path: 'C:/source.wav', name: 'source.wav', status: 'pending' };
  const row = ctx.buildQueueItem(item);
  row.querySelector = selector => find(row, node => node.class.split(' ').includes(selector.slice(1)));
  const button = row.querySelector('.act-show');
  ctx.renderQueueItem(item, row);
  assert.equal(button.hidden, true);
  Object.assign(item, { status: 'done', outputPath: output });
  ctx.renderQueueItem(item, row);
  assert.equal(button.hidden, false);
  assert.ok(button.title.endsWith(output));
  await button.onclick();
  assert.deepEqual(calls, [['file:showInFolder', output]]);
  assert.deepEqual(notices, []);
});

test('history uses stored output and warns when only the containing folder opened', async () => {
  const { ctx, $, calls, api, output, notices } = renderer('zh');
  await ctx.loadHistory();
  const [button, error, missing] = $('history-list').items.map(row => find(row, n => n.tag === 'button'));
  assert.equal(error, undefined);
  assert.equal(missing, undefined);
  assert.ok(button.title.endsWith(output));
  api.reply = { ok: true, fallback: true };
  await button.onclick();
  assert.deepEqual(calls, [['file:showInFolder', output]]);
  assert.deepEqual(notices, [['未能选中输出文件，已打开其所在文件夹。', 'warn']]);
});

test('the directory control opens the selected folder and reports a failed shell request', async () => {
  const { ctx, $, calls, api, state, notices } = renderer();
  state.outputDir = 'D:\\中文 空格, 路径/Music/OpenConverter';
  ctx.updateOutputDisplay();
  const button = $('open-output-btn');
  assert.ok(button.title.endsWith(state.outputDir));
  api.reply = { ok: false, error: 'internal error' };
  await button.click();
  assert.deepEqual(calls, [['file:openPath', state.outputDir]]);
  assert.equal(notices[0][1], 'error');
  assert.match(notices[0][0], /Could not open/);
});

test('rejection, missing response and empty path show errors without guessing another location', async () => {
  const { ctx, calls, api, output, notices } = renderer('zh');
  for (const reply of [new Error('shell rejected'), null, { ok: false, fallback: true }]) {
    api.reply = reply;
    await ctx.openOutputLocation(output);
  }
  await ctx.openOutputLocation('  ');
  assert.equal(calls.length, 3);
  assert.ok(calls.every(([method, p]) => method === 'file:showInFolder' && p === output));
  assert.equal(notices.length, 4);
  assert.ok(notices.every(([text, kind]) => text.startsWith('无法打开') && kind === 'error'));
});

test('tauri bridge wraps string and non-Error rejections into Error instances', async () => {
  const bridge = fs.readFileSync(path.join(__dirname, '../src/renderer/tauri-bridge.js'), 'utf8');
  let next;
  const calls = [];
  const win = {
    addEventListener() {},
    __TAURI__: {
      core: {
        invoke(cmd, args) {
          calls.push([cmd, args]);
          return next();
        },
      },
      event: { listen: async () => () => {} },
    },
  };
  const ctx = vm.createContext({ window: win });
  const VmError = vm.runInContext('Error', ctx);
  vm.runInContext(bridge, ctx);

  next = () => Promise.reject('Rust 中文错误提示');
  await assert.rejects(
    () => win.api.invoke('links:resolve', { url: 'https://example.invalid' }),
    (err) => err instanceof VmError && err.message === 'Rust 中文错误提示',
  );

  next = () => Promise.reject(404);
  await assert.rejects(
    () => win.api.invoke('ytdlp:checkUpdate'),
    (err) => err instanceof VmError && err.message === '404',
  );

  const original = new VmError('already error');
  next = () => Promise.reject(original);
  await assert.rejects(
    () => win.api.invoke('file:openPath', { path: 'D:/out' }),
    (err) => err === original,
  );

  next = () => Promise.resolve({ ok: true });
  assert.deepEqual(await win.api.invoke('os:info'), { ok: true });
  assert.deepEqual(JSON.parse(JSON.stringify(calls[0])), ['oc_invoke', { method: 'links:resolve', data: { url: 'https://example.invalid' } }]);
  assert.deepEqual(JSON.parse(JSON.stringify(calls[1])), ['oc_invoke', { method: 'ytdlp:checkUpdate', data: null }]);
});
