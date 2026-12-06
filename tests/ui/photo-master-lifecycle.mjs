import { readFile, writeFile, mkdir } from 'node:fs/promises';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';
import { flushSync } from 'svelte';
import assert from 'node:assert/strict';

const view = await readFile(new URL('../../src/views/PhotoMasterView.svelte', import.meta.url), 'utf8');
const script = view
  .slice(view.indexOf('<script lang="ts">') + 18, view.indexOf('</script>'))
  .replace(/^\s*import\b[\s\S]*?;\s*$/gm, '')
  .replace('$props()', 'props');
const stripHelpers = (code) =>
  code
    .replace(/^\s*import\b[\s\S]*?;\s*$/gm, '')
    .replace(/^\s*export\s*\{[\s\S]*?\};\s*$/gm, '')
    .replaceAll('export ', '');
const batchHelpers = stripHelpers(await readFile(new URL('../../src/lib/batchProgress.ts', import.meta.url), 'utf8'));
const helpers = `${batchHelpers}\n${stripHelpers(await readFile(new URL('../../src/lib/photoMaster.ts', import.meta.url), 'utf8'))}`;

const source = `import { untrack } from 'svelte';
${helpers}
export function createHarness(deps) {
  const { api, events, props } = deps;
  const normalizePathKey = (path, os) => os === 'windows' ? path.toLowerCase() : path;
  const t = (key) => key;
  const formatBytesLocalized = (b) => b + ' B';
  const mergeSettingsDraft = (_p, incoming, draft) => incoming ?? draft;
  const pickFilesDialog = async () => [];
  const pickDirectoryDialog = async () => null;
  let unmount = () => {};
  const onMount = (fn) => { unmount = fn(); };
  let controller;
  const stop = $effect.root(() => {
    ${script}
    controller = {
      addPaths,
      start,
      control,
      receiveProgress,
      select: (paths) => { selected = paths; },
      setScope: (scope) => { editingScope = scope; },
      updateActiveOptions,
      applyCurrentToSelected,
      resetSelectedOverrides,
      configureGlobal: (patch) => { options = { ...options, ...patch }; },
      dispose: () => unmount(),
      snapshot: () => ({ files, statuses, fileOverrides, activeOptions, effectiveScope, activeOperation, paused, progress, completed, total, etaText, message, errorMessage }),
    };
  });
  return { ...controller, dispose: () => { controller.dispose(); stop(); } };
}
`;

const plain = ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
}).outputText;
await mkdir(new URL('../../tmp/remediation/', import.meta.url), { recursive: true });
const output = new URL('../../tmp/remediation/photo-master-lifecycle.mjs', import.meta.url);
await writeFile(output, compileModule(plain, { filename: 'photo-master.svelte.js', generate: 'client' }).js.code);
const { createHarness } = await import(output.href + '?run=' + Date.now());

const requests = [];
const file = (path) => ({ path, name: path, category: 'Image', sizeBytes: 1000, sizeFormatted: '1 KB' });
const api = {
  scanPathsForFiles: async (paths) => paths.map(file),
  startPhotoMaster: (items, options, id) => new Promise((resolve) => requests.push({ items, options, id, resolve })),
  pauseOperation: async () => true,
  resumeOperation: async () => true,
  cancelOperation: async () => true,
};

const harness = createHarness({
  api,
  events: { onPhotoMasterProgress: async () => () => {} },
  props: { osFamily: 'windows' },
});
await Promise.resolve();
flushSync();

await harness.addPaths(['A.png', 'B.png']);
flushSync();
harness.configureGlobal({ saveAlongsideOriginal: true, resizeMode: 'none', compressionMode: 'none' });
flushSync();

// Customize only A.png while keeping B.png on global settings.
harness.select(['A.png']);
harness.setScope('selected');
flushSync();
assert.equal(harness.snapshot().effectiveScope, 'selected');
harness.updateActiveOptions({ resizeMode: 'width', width: 1280 });
flushSync();

assert.equal(harness.snapshot().fileOverrides['a.png'].resizeMode, 'width');
assert.equal(harness.snapshot().fileOverrides['b.png'], undefined);

// Partial patch across multi-selection preserves distinct format on A.png vs global on B.png.
harness.updateActiveOptions({ format: 'webp' });
harness.select(['A.png', 'B.png']);
flushSync();
harness.updateActiveOptions({ cropBlackBars: true });
flushSync();
assert.equal(harness.snapshot().fileOverrides['a.png'].format, 'webp');
assert.equal(harness.snapshot().fileOverrides['a.png'].cropBlackBars, true);
assert.equal(harness.snapshot().fileOverrides['b.png'].format, 'original');
assert.equal(harness.snapshot().fileOverrides['b.png'].cropBlackBars, true);

// Reset B.png back to global before batch run so payload has 1 custom + 1 global.
harness.resetSelectedOverrides(['B.png']);
harness.select(['A.png']);
flushSync();

const run = harness.start();
await Promise.resolve();
flushSync();
assert.equal(requests.length, 1);
assert.equal(requests[0].items[0].options.resizeMode, 'width');
assert.equal(requests[0].items[0].options.compressionMode, 'none');
assert.equal(requests[0].items[1].options, null);

requests[0].resolve([
  { InputFilePath: 'A.png', IsSuccess: true, OutputFilePath: 'A_photo.png', ErrorMessage: null },
  { InputFilePath: 'B.png', IsSuccess: true, OutputFilePath: 'B_photo.png', ErrorMessage: null },
]);
await run;
flushSync();

assert.equal(harness.snapshot().completed, 2);
harness.resetSelectedOverrides(['A.png']);
flushSync();
assert.equal(harness.snapshot().fileOverrides['a.png'], undefined);
assert.equal(harness.snapshot().effectiveScope, 'global');

// Verify early cancel rejection sets cancellation message without error badge.
let rejectSecond;
const apiWithCancel = {
  ...api,
  startPhotoMaster: (items, options, id) => new Promise((_resolve, reject) => {
    rejectSecond = reject;
    requests.push({ items, options, id });
  }),
};
const cancelHarness = createHarness({
  api: apiWithCancel,
  events: { onPhotoMasterProgress: async () => () => {} },
  props: { osFamily: 'windows' },
});
await Promise.resolve();
flushSync();
await cancelHarness.addPaths(['A.png']);
cancelHarness.configureGlobal({ saveAlongsideOriginal: true });
flushSync();
const cancelRun = cancelHarness.start();
await Promise.resolve();
flushSync();
const cancelReq = cancelHarness.control('cancel');
rejectSecond(new Error('Operation cancelled'));
await Promise.all([cancelReq, cancelRun]);
flushSync();
assert.equal(cancelHarness.snapshot().errorMessage, '');
assert.equal(cancelHarness.snapshot().message, 'photoMaster.cancelled');
cancelHarness.dispose();

harness.dispose();
process.stdout.write('Photo Master lifecycle: per-file overrides, mixed batch payload and reset verified.\n');
