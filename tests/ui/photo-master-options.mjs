import { readFile } from 'node:fs/promises';
import assert from 'node:assert/strict';
import ts from 'typescript';

const stripModuleSyntax = (code) =>
  code
    .replace(/^\s*import\b[\s\S]*?;\s*$/gm, '')
    .replace(/^\s*export\s*\{[\s\S]*?\};\s*$/gm, '');
const batchSource = stripModuleSyntax(await readFile(new URL('../../src/lib/batchProgress.ts', import.meta.url), 'utf8'));
const photoSource = stripModuleSyntax(await readFile(new URL('../../src/lib/photoMaster.ts', import.meta.url), 'utf8'));
const js = ts.transpileModule(`${batchSource}\n${photoSource}`, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
}).outputText;
const {
  defaultPhotoMasterOptions,
  clonePhotoMasterOptions,
  photoMasterOptionsEqual,
  formatPhotoMasterBadge,
  mergeImageQueue,
  photoMasterProgressBelongsToRun,
  formatDurationClock,
  elapsedActiveSeconds,
  computeWeightedBatchProgress,
  estimateRemainingSeconds,
} = await import('data:text/javascript;base64,' + Buffer.from(js).toString('base64'));

const defaults = defaultPhotoMasterOptions();
assert.equal(defaults.compressionMode, 'none');
assert.equal(defaults.resizeMode, 'none');
assert.equal(defaults.cropBlackBars, false);

const cloned = clonePhotoMasterOptions(defaults);
assert.equal(photoMasterOptionsEqual(defaults, cloned), true);
cloned.width = 1280;
assert.equal(photoMasterOptionsEqual(defaults, cloned), false);

const labels = {
  crop: 'Trim',
  noCompression: 'Lossless',
  kbUnit: 'KB',
  mbUnit: 'MB',
  customMark: '★',
};

assert.equal(
  formatPhotoMasterBadge({ ...defaults, resizeMode: 'width', width: 1920 }, 'screen.png', labels, false),
  'PNG · 1920w · Lossless',
);
assert.equal(
  formatPhotoMasterBadge(
    { ...defaults, format: 'webp', cropBlackBars: true, compressionMode: 'targetSize', targetSizeKb: 500 },
    'shot.png',
    labels,
    true,
  ),
  '★ WEBP · Trim · ≤500 KB',
);

const img = (path, category = 'Image') => ({ path, category, name: path, sizeBytes: 100, sizeFormatted: '100 B' });
const merged = mergeImageQueue([img('C:/A.png')], [img('c:/a.png'), img('C:/b.webp'), img('C:/clip.mp4', 'Video')], 'windows');
assert.equal(merged.files.length, 2);
assert.equal(merged.unsupported, 1);
assert.equal(mergeImageQueue([img('/A.png')], [img('/a.png')], 'linux').files.length, 2);

assert.equal(photoMasterProgressBelongsToRun('op-2', { operationId: 'op-1' }), false);
assert.equal(photoMasterProgressBelongsToRun('op-2', { operationId: 'op-2' }), true);
assert.equal(formatDurationClock(125), '00:02:05');
assert.equal(elapsedActiveSeconds(1000, 1000, 0, 7000), 5);
assert.equal(
  computeWeightedBatchProgress(
    new Set(['a.png', 'b.png']),
    new Map([['a.png', 200], ['b.png', 800]]),
    { 'a.png': { state: 'success', percent: 100 }, 'b.png': { state: 'running', percent: 50 } },
  ),
  60,
);
assert.equal(estimateRemainingSeconds(10, 50, null), 10);

process.stdout.write('Photo Master options: defaults, badges, queue deduplication and ETA helpers verified.\n');
