import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import ts from 'typescript';

const configSource = readFileSync(new URL('../src/types/config.ts', import.meta.url), 'utf8')
  .replace("from 'zod'", `from '${import.meta.resolve('zod')}'`);
const configModule = await import(`data:text/javascript;base64,${Buffer.from(ts.transpileModule(configSource, {
  compilerOptions: { module: ts.ModuleKind.ESNext },
}).outputText).toString('base64')}`);
const fixture = JSON.parse(readFileSync(new URL('./fixtures/config/default-config.zh.json', import.meta.url), 'utf8'));
const hookJs = ts.transpileModule(readFileSync(new URL('../src/hooks/useConfig.ts', import.meta.url), 'utf8'), {
  compilerOptions: { module: ts.ModuleKind.CommonJS },
}).outputText;
const deferred = () => {
  let resolve, reject;
  const promise = new Promise((done, fail) => { resolve = done; reject = fail; });
  return { promise, resolve, reject };
};
const flush = () => new Promise(setImmediate);
const config = (delay) => ({ ...fixture, general: { ...fixture.general, webDragHoldDelayMs: delay } });

function setup({ main = false, storage, visibilityState = 'visible' } = {}) {
  const registration = deferred();
  const reads = [];
  const writes = [];
  const values = [];
  const effects = [];
  const exports = {};
  const listeners = new Map();
  let emit;
  let unlistened = 0;
  let cursor = 0, timer, reloads = 0;
  const doc = {
    visibilityState,
    addEventListener: (name, fn) => listeners.set(name, fn),
    removeEventListener: (name, fn) => { if (listeners.get(name) === fn) listeners.delete(name); },
  };
  vm.runInNewContext(hookJs, { exports, console, sessionStorage: storage, document: doc,
    window: { location: { reload: () => reloads++ } },
    setTimeout: callback => { timer = callback; return 1; },
    clearTimeout: () => { timer = undefined; },
    require: (name) => {
    if (name === 'react') return {
      useState: (initial) => {
        const index = cursor++;
        if (index === values.length) values.push(initial);
        return [values[index], (value) => { values[index] = value; }];
      },
      useRef: (current) => ({ current }), useCallback: (fn) => fn,
      useEffect: (effect) => effects.push(effect),
    };
    if (name === '@/types/config') return configModule;
    if (name === '@tauri-apps/api/core') return { invoke: (command, args) => {
      if (command !== 'get_config') { writes.push({ command, args }); return Promise.resolve(null); }
      const read = deferred(); reads.push(read); return read.promise;
    } };
    if (name === '@tauri-apps/api/event') return { listen: (_event, handler) => { emit = handler; return registration.promise; } };
    throw new Error(`Unexpected import ${name}`);
  } });
  const hook = exports.useConfig(main);
  const unsubscribe = effects[0]();
  let clearTimer = effects[1]();
  function render() {
    cursor = effects.length = 0;
    const current = exports.useConfig(main);
    clearTimer?.();
    clearTimer = effects[1]();
    return current;
  }
  function setVisibility(next) {
    doc.visibilityState = next;
    listeners.get('visibilitychange')?.();
  }
  function cleanup() { unsubscribe(); clearTimer?.(); }
  return { hook, values, reads, writes, cleanup, emit: (payload) => emit({ payload }),
    render, timeout: () => timer?.(), reloads: () => reloads, setVisibility,
    hasTimer: () => timer !== undefined,
    subscribe: () => registration.resolve(() => { unlistened++; }), unlistened: () => unlistened };
}

test('a rejected first read leaves an actionable retry without waiting for the timeout', async () => {
  const h = setup({ main: true });
  h.subscribe();
  await flush();
  h.reads[0].reject(new Error('unavailable'));
  await flush();
  assert.equal(h.render().bootStuck, true);
  h.emit(config(300));
  assert.equal(h.render().bootStuck, false);
  h.cleanup();
});

test('only the settings window can auto-reload and it must persist the budget first', () => {
  let count = 0;
  const storage = { getItem: () => String(count), setItem: (_key, value) => { count = Number(value); } };
  for (const [main, expected] of [[false, 0], [true, 1], [true, 1], [true, 0]]) {
    const h = setup({ main, storage });
    h.timeout();
    assert.equal(h.reloads(), expected);
    assert.equal(h.render().bootStuck, true);
    h.cleanup();
  }
  assert.equal(count, 2);
  const blocked = setup({ main: true, storage: { getItem: () => null, setItem: () => { throw Error(); } } });
  blocked.timeout();
  assert.equal(blocked.reloads(), 0);
  assert.equal(blocked.render().bootStuck, true);
  blocked.cleanup();
});

test('config subscribes before reading and a late read cannot undo a saved drag delay', async () => {
  const h = setup();
  assert.equal(h.reads.length, 0);
  h.subscribe();
  await flush();
  assert.equal(h.reads.length, 1);
  h.emit(config(125));
  h.reads[0].resolve(config(300));
  await flush();
  assert.equal(h.values[0].general.webDragHoldDelayMs, 125);
  assert.equal(h.values[1], false);
  h.cleanup();
  assert.equal(h.unlistened(), 1);
});

test('late listener registration is cleaned up without fetching after unmount', async () => {
  const h = setup();
  h.cleanup();
  h.subscribe();
  await flush();
  assert.equal(h.reads.length, 0);
  assert.equal(h.unlistened(), 1);
});

test('hidden windows defer the reload budget until visible and clear it once config loads', async () => {
  const store = new Map();
  const storage = {
    getItem: (key) => store.get(key) ?? null,
    setItem: (key, value) => store.set(key, String(value)),
    removeItem: (key) => store.delete(key),
  };
  const h = setup({ main: true, storage, visibilityState: 'hidden' });
  h.subscribe();
  await flush();
  assert.equal(h.hasTimer(), false);
  h.timeout();
  assert.equal(h.reloads(), 0);
  assert.equal(store.size, 0);

  h.setVisibility('visible');
  assert.equal(h.hasTimer(), true);
  h.timeout();
  assert.equal(h.reloads(), 1);
  assert.equal(store.get('iox_config_boot_reloads'), '1');

  h.reads[0].resolve(config(300));
  await flush();
  assert.equal(store.has('iox_config_boot_reloads'), false);
  h.cleanup();
});

test('a read rejected while hidden retries automatically when the window becomes visible', async () => {
  const h = setup({ main: true, visibilityState: 'hidden' });
  h.subscribe();
  await flush();
  h.reads[0].reject(new Error('hidden failure'));
  await flush();
  h.render();
  assert.equal(h.reads.length, 1);
  h.setVisibility('visible');
  await flush();
  assert.equal(h.reads.length, 2);
  h.reads[1].resolve(config(300));
  await flush();
  assert.equal(h.render().bootStuck, false);
  h.cleanup();
});

test('ordinary config saves preserve toolbar-owned pins inside the native commit', async () => {
  const h = setup();
  assert.equal(await h.hook.updateConfig(config(125)), true);
  assert.equal(h.writes[0].command, 'save_config');
  assert.equal(h.writes[0].args.preserveWebMenuPins, true);
  assert.equal(h.writes[0].args.newConfig.general.webDragHoldDelayMs, 125);
  h.cleanup();
  h.subscribe();
  await flush();
});
