import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import ts from 'typescript';

const source = readFileSync(new URL('../src/components/web/barTrapezoid.ts', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.ESNext } });
const { BAR_BEVEL, BAR_LONG, BAR_THICKNESS, buildTrapezoidPaths } =
  await import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`);

const parseNumbers = (path) => {
  assert.ok(path.length > 0 && !/NaN|Infinity|undefined/.test(path), `Invalid SVG path: ${path}`);
  return (path.match(/-?\d+(?:\.\d+)?/g) ?? []).map(Number);
};

const parsePoints = (path) => {
  const nums = parseNumbers(path);
  assert.equal(nums.length % 2, 0, `Odd coordinate count in path: ${path}`);
  const points = [];
  for (let i = 0; i < nums.length; i += 2) points.push([nums[i], nums[i + 1]]);
  return points;
};

test('trapezoid paths produce finite bounded geometry on all four edges and tiny sizes', () => {
  assert.deepEqual([BAR_LONG, BAR_THICKNESS, BAR_BEVEL], [128, 20, 16]);
  const cases = [
    ['top', BAR_LONG, BAR_THICKNESS],
    ['bottom', BAR_LONG, BAR_THICKNESS],
    ['left', BAR_THICKNESS, BAR_LONG],
    ['right', BAR_THICKNESS, BAR_LONG],
    ['top', 1, 1],
    ['right', 4, 4],
  ];
  for (const [edge, w, h] of cases) {
    const { fillPath, strokePath } = buildTrapezoidPaths(edge, w, h);
    assert.ok(fillPath.endsWith('Z'), `${edge} fillPath must be closed`);
    assert.ok(!strokePath.endsWith('Z'), `${edge} strokePath must omit the docked edge`);
    for (const [x, y] of [...parsePoints(fillPath), ...parsePoints(strokePath)]) {
      assert.ok(Number.isFinite(x) && Number.isFinite(y));
      assert.ok(x >= -0.01 && x <= w + 0.01, `${edge} x=${x} out of [0, ${w}]`);
      assert.ok(y >= -0.01 && y <= h + 0.01, `${edge} y=${y} out of [0, ${h}]`);
    }
  }
});

test('top/bottom and left/right trapezoid fill paths are exact mirrors', () => {
  const top = parsePoints(buildTrapezoidPaths('top', BAR_LONG, BAR_THICKNESS).fillPath);
  const bottom = parsePoints(buildTrapezoidPaths('bottom', BAR_LONG, BAR_THICKNESS).fillPath);
  assert.equal(top.length, bottom.length);
  top.forEach(([x, y], i) => {
    assert.equal(bottom[i][0], x);
    assert.equal(bottom[i][1], Number((BAR_THICKNESS - y).toFixed(2)));
  });

  const left = parsePoints(buildTrapezoidPaths('left', BAR_THICKNESS, BAR_LONG).fillPath);
  const right = parsePoints(buildTrapezoidPaths('right', BAR_THICKNESS, BAR_LONG).fillPath);
  assert.equal(left.length, right.length);
  left.forEach(([x, y], i) => {
    assert.equal(right[i][0], Number((BAR_THICKNESS - x).toFixed(2)));
    assert.equal(right[i][1], y);
  });
});
