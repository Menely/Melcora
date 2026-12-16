import { readFile } from 'node:fs/promises';
import assert from 'node:assert/strict';
import ts from 'typescript';
const source = await readFile(new URL('../../src/lib/donutGeometry.ts', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } });
const { donutSegments } = await import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));
assert.deepEqual(donutSegments([]), []);
assert.deepEqual(donutSegments([0, -1, NaN]), []);
for (const counts of [[97, 3], [40, 30, 20, 7, 3], [999999, 1]]) {
  const arcs = donutSegments(counts);
  assert.equal(arcs.length, counts.length, 'Every positive category remains visible');
  for (const arc of arcs) {
    assert.ok(arc.endAngle > arc.startAngle, 'Tiny slices retain positive visible area');
    assert.ok(!/NaN|Infinity/.test(arc.path));
    assert.ok(arc.path.endsWith('Z'), 'Every slice is a closed filled shape');
  }
  for (let i = 1; i < arcs.length; i++) assert.ok(arcs[i].startAngle > arcs[i - 1].endAngle, 'Neighbouring slices have visible separation');
}
const arcs = donutSegments([97, 3]);
const tiny = arcs[1];
assert.ok((tiny.endAngle - tiny.startAngle) * 52 > 7, 'A 3% slice remains readable after rounding and gaps');
const gap = (arcs[1].startAngle - arcs[0].endAngle) * 52 * 212 / 152;
assert.ok(gap >= 2 && gap <= 4, 'Separation stays between 2 and 4 displayed pixels');
assert.equal((donutSegments([1])[0].path.match(/ A /g) ?? []).length, 4, 'Single-category ring is complete');
process.stdout.write('Donut geometry: tiny slices, separation and full rings verified.\n');
