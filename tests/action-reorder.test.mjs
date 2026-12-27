import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import ts from 'typescript';

const source = readFileSync(new URL('../src/lib/actionReorder.ts', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.ESNext } });
const { reorderItemsById } = await import(
  `data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`
);

const list = () => [{ id: 'a' }, { id: 'b' }, { id: 'c' }, { id: 'd' }];
const ids = (items) => items?.map((item) => item.id) ?? null;

test('reorders downward above and below target', () => {
  assert.deepEqual(ids(reorderItemsById(list(), 'a', 'c', 'top')), ['b', 'a', 'c', 'd']);
  assert.deepEqual(ids(reorderItemsById(list(), 'a', 'c', 'bottom')), ['b', 'c', 'a', 'd']);
  assert.deepEqual(ids(reorderItemsById(list(), 'a', 'd', 'bottom')), ['b', 'c', 'd', 'a']);
});

test('reorders upward above and below target', () => {
  assert.deepEqual(ids(reorderItemsById(list(), 'd', 'b', 'top')), ['a', 'd', 'b', 'c']);
  assert.deepEqual(ids(reorderItemsById(list(), 'd', 'b', 'bottom')), ['a', 'b', 'd', 'c']);
  assert.deepEqual(ids(reorderItemsById(list(), 'd', 'a', 'top')), ['d', 'a', 'b', 'c']);
});

test('returns null when drop produces no order change or ids are invalid', () => {
  assert.equal(reorderItemsById(list(), 'a', 'a', 'top'), null);
  assert.equal(reorderItemsById(list(), 'a', 'b', 'top'), null);
  assert.equal(reorderItemsById(list(), 'd', 'c', 'bottom'), null);
  assert.equal(reorderItemsById(list(), 'missing', 'b', 'top'), null);
  assert.equal(reorderItemsById(list(), 'a', 'missing', 'bottom'), null);
});
