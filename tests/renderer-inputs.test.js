'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { setImmediate: flush } = require('node:timers/promises');

function renderer() {
  const source = fs.readFileSync(path.join(__dirname, '../src/renderer/main.js'), 'utf8');
  const queue = source.slice(source.indexOf('let fileSeq'), source.indexOf('function clearFinished()'));
  const startup = source.slice(source.indexOf('// Non-blocking:'), source.indexOf("api.invoke('ffmpeg:check')"));
  const clear = source.slice(source.indexOf("$('clear-queue-btn').addEventListener"), source.indexOf("$('clear-done-btn').addEventListener"));
  const requests = [], messages = [], timers = new Map();
  let clearQueue;
  const state = { files: [], decoders: null };
  const context = vm.createContext({
    state, basename: path.basename, renderQueue() {}, renderAbout() {},
    $: () => ({ children: [], querySelector: () => null, addEventListener: (_, fn) => { clearQueue = fn; } }),
    toast: (key) => messages.push(key), t: (key) => key,
    setTimeout(fn, ms) { timers.set(fn, ms); return fn; }, clearTimeout(fn) { timers.delete(fn); },
    api: { invoke(name) {
      assert.equal(name, 'decoders:list');
      return new Promise((resolve, reject) => requests.push({ resolve, reject }));
    } },
  });
  vm.runInContext(queue + '\n' + clear + '\n' + startup, context);
  return { state, requests, messages, timers, add: context.addFiles, remove: context.removeFile, clearQueue };
}

const supported = { supported: [], plain: ['.wav'] };

test('early drops wait for one format list, then filter and deduplicate in order', async () => {
  const { state, requests, messages, timers, add } = renderer();
  add(['a/x.WAV', 'bad.txt']);
  add(['a/x.WAV', 'b/x.wav']);
  assert.equal(state.files.length, 0);
  assert.equal(requests.length, 1);
  requests[0].resolve(supported);
  await flush();
  add(['a/x.WAV', 'z.wav']);
  assert.deepEqual(state.files.map(f => f.path), ['a/x.WAV', 'b/x.wav', 'z.wav']);
  assert.deepEqual(messages, ['toast_skipped_unsupported']);
  assert.equal(timers.size, 0);
});

test('clearing while loading discards early drops, but not files added after clearing', async () => {
  const { state, requests, add, clearQueue } = renderer();
  state.files.push({ path: 'visible', id: 9, status: 'pending' });
  add(['discard.wav']);
  assert.equal(state.files.length, 1);
  clearQueue();
  add(['keep.wav']);
  requests[0].resolve(supported);
  await flush();
  assert.deepEqual(Array.from(state.files, f => f.path), ['keep.wav']);
});

test('removing one visible item while loading does not remove unrelated pending drops', async () => {
  const { state, requests, add, remove } = renderer();
  state.files.push({ path: 'visible', id: 9, status: 'pending' });
  add(['keep.wav']);
  remove(state.files[0]);
  assert.equal(state.files.length, 0);
  requests[0].resolve(supported);
  await flush();
  assert.deepEqual(Array.from(state.files, f => f.path), ['keep.wav']);
});

for (const failure of ['empty', 'invalid', 'reject', 'timeout']) {
  test(`format list ${failure}: warn, discard old drop, allow next drop to retry`, async () => {
    const { state, requests, messages, timers, add } = renderer();
    add(['old.wav']);
    if (failure === 'timeout') {
      const [[expire, ms]] = timers;
      assert.ok(ms > 0 && ms <= 10000);
      expire();
    } else if (failure === 'reject') requests[0].reject(new Error('unavailable'));
    else requests[0].resolve({ supported: [], plain: failure === 'empty' ? [] : [''] });
    await flush();
    assert.equal(state.files.length, 0);
    assert.deepEqual(messages, ['toast_formats_unavailable']);
    assert.equal(timers.size, 0);
    add(['new.wav']);
    requests[0].resolve(supported); // A late response after timeout must not drain the retry.
    await flush();
    assert.equal(state.files.length, 0);
    requests[1].resolve(supported);
    await flush();
    assert.deepEqual(state.files.map(f => f.path), ['new.wav']);
  });
}
