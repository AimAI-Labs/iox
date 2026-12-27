import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import ts from 'typescript';

const source = readFileSync(new URL('../src/lib/webApp.ts', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 },
});
const { normalizeCustomWebUrl, inferWebAppMeta, mergeExternalActions } = await import(
  `data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`
);

test('normalizeCustomWebUrl normalizes domains, local hosts, and historical aliases', () => {
  assert.deepEqual(normalizeCustomWebUrl('duck.ai'), {
    ok: true,
    url: 'https://duck.ai/',
    hostname: 'duck.ai',
  });
  assert.deepEqual(normalizeCustomWebUrl('  https://Example.COM/chat  '), {
    ok: true,
    url: 'https://example.com/chat',
    hostname: 'example.com',
  });
  assert.deepEqual(normalizeCustomWebUrl('localhost:3000/app'), {
    ok: true,
    url: 'http://localhost:3000/app',
    hostname: 'localhost',
  });
  assert.deepEqual(normalizeCustomWebUrl('127.0.0.1:8080'), {
    ok: true,
    url: 'http://127.0.0.1:8080/',
    hostname: '127.0.0.1',
  });
  assert.deepEqual(normalizeCustomWebUrl('tongyi.aliyun.com/qianwen/'), {
    ok: true,
    url: 'https://www.qianwen.com/',
    hostname: 'www.qianwen.com',
  });
  assert.deepEqual(normalizeCustomWebUrl('https://duck.ai/?q={text}'), {
    ok: true,
    url: 'https://duck.ai/?q={text}',
    hostname: 'duck.ai',
  });
});

test('normalizeCustomWebUrl rejects empty, dangerous schemes, and invalid hosts', () => {
  assert.deepEqual(normalizeCustomWebUrl('   '), { ok: false, reason: 'empty' });
  for (const raw of [
    'javascript:alert(1)',
    'file:///C:/Windows/System32',
    'data:text/html,hi',
    'mailto:test@example.com',
    'ftp://example.com/file',
  ]) {
    assert.deepEqual(normalizeCustomWebUrl(raw), { ok: false, reason: 'protocol' }, raw);
  }
  assert.deepEqual(normalizeCustomWebUrl('notadomain'), { ok: false, reason: 'invalid' });
});

test('inferWebAppMeta maps known sites and formats unknown domains', () => {
  assert.deepEqual(inferWebAppMeta('duck.ai'), { name: 'Duck.ai', icon: 'DuckAI' });
  assert.deepEqual(inferWebAppMeta('https://www.duckduckgo.com/aichat'), {
    name: 'Duck.ai',
    icon: 'DuckAI',
  });
  assert.deepEqual(inferWebAppMeta('https://chatgpt.com/'), { name: 'ChatGPT', icon: 'OpenAI' });
  assert.deepEqual(inferWebAppMeta('https://notion.so/'), { name: 'Notion', icon: 'Globe' });
  assert.deepEqual(inferWebAppMeta('https://example.ai/'), { name: 'Example.ai', icon: 'Globe' });
  assert.deepEqual(inferWebAppMeta('https://app.open-webui.example.com/'), {
    name: 'Open Webui',
    icon: 'Globe',
  });
  assert.deepEqual(inferWebAppMeta('https://chat.demo.com.cn/'), { name: 'Demo', icon: 'Globe' });
  assert.deepEqual(inferWebAppMeta('localhost:3000'), { name: 'localhost:3000', icon: 'Globe' });
});

const makeAction = (id, overrides = {}) => ({
  id,
  name: id,
  icon: 'Globe',
  actionType: 'web',
  urlTemplate: `https://${id}.example.com/`,
  enabled: true,
  ...overrides,
});

test('mergeExternalActions preserves draft edits, appends additions, and syncs re-enabled actions', () => {
  const prev = [makeAction('a', { enabled: false }), makeAction('b', { name: 'Old B' })];
  const draft = [
    makeAction('a', { enabled: false, name: 'Draft A' }),
    makeAction('b', { name: 'Edited B' }),
  ];
  const next = [
    makeAction('a', { enabled: true }),
    makeAction('b', { name: 'Old B' }),
    makeAction('c', { name: 'Duck.ai', icon: 'DuckAI' }),
  ];

  const merged = mergeExternalActions(prev, next, draft);
  assert.equal(merged.length, 3);
  assert.equal(merged[0].name, 'Draft A');
  assert.equal(merged[0].enabled, true);
  assert.equal(merged[1].name, 'Edited B');
  assert.equal(merged[2].id, 'c');

  // 无外部变化时保持原引用
  assert.equal(mergeExternalActions(next, next, merged), merged);
  // 不重复追加已在草稿中存在的同 ID 动作
  assert.equal(mergeExternalActions(prev, next, merged), merged);
});
