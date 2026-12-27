import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import ts from 'typescript';

test('a pinned selection reaches the popup without resetting the overlay conversation', async () => {
  const subscriptions = [];
  const events = [];
  const listen = target => async (name, handler) => {
    subscriptions.push({ target, name, handler });
    return () => {};
  };
  const mount = (label, path) => {
    const source = readFileSync(new URL('../src/' + path, import.meta.url), 'utf8');
    const js = ts.transpileModule(source, { compilerOptions: {
      target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX,
    } }).outputText;
    const modules = {
      react: {
        useRef: current => ({ current }),
        useEffect: effect => effect(),
        useState: initial => [initial, value => events.push([label, value?.text])],
      },
      'react/jsx-runtime': {},
      '@tauri-apps/api/core': {},
      '@/components/overlay/BubbleBar': {},
      '@tauri-apps/api/event': { listen: listen('*') },
      '@tauri-apps/api/webviewWindow': { getCurrentWebviewWindow: () => ({ listen: listen(label) }) },
    };
    const exports = {};
    vm.runInNewContext(js, { exports, require: name => modules[name] });
    return exports;
  };
  mount('overlay', 'hooks/useSelectionEvents.ts').useSelectionEvents({
    onSelectionTriggered: text => events.push(['overlay', text]),
    cancelCloseTimer() {}, updateWindowSize() {},
  });
  mount('bubble', 'components/overlay/BubblePopup.tsx').BubblePopup({ config: {} });
  for (const target of ['overlay', 'bubble']) {
    for (const sub of subscriptions) {
      if (sub.name === 'selection-triggered' && (sub.target === '*' || sub.target === target)) {
        sub.handler({ payload: { text: target + ' selection' } });
      }
    }
  }
  assert.deepEqual(events, [['overlay', 'overlay selection'], ['bubble', 'bubble selection']]);
});
