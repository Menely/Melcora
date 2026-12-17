import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { flushSync } from 'svelte';
import { stripModuleSyntax, withCompiledSvelteModule } from './_helpers.mjs';

const view = await readFile(new URL('../../src/views/PhotoMasterView.svelte', import.meta.url), 'utf8');
const script = view
  .slice(view.indexOf('<script lang="ts">') + 18, view.indexOf('</script>'))
  .replace(/^\s*import\b[\s\S]*?;\s*$/gm, '')
  .replace('$props()', 'props');
const batchHelpers = stripModuleSyntax(
  await readFile(new URL('../../src/lib/batchProgress.ts', import.meta.url), 'utf8'),
);
const sharedHelpers = [
  batchHelpers,
  stripModuleSyntax(await readFile(new URL('../../src/lib/settingsDraft.ts', import.meta.url), 'utf8')),
  stripModuleSyntax(await readFile(new URL('../../src/lib/settingsAutosave.ts', import.meta.url), 'utf8')),
  stripModuleSyntax(await readFile(new URL('../../src/lib/toolQueue.ts', import.meta.url), 'utf8')),
  stripModuleSyntax(await readFile(new URL('../../src/lib/toolRunController.ts', import.meta.url), 'utf8')),
  stripModuleSyntax(await readFile(new URL('../../src/lib/toolStatusSummary.ts', import.meta.url), 'utf8')),
  stripModuleSyntax(await readFile(new URL('../../src/lib/photoMaster.ts', import.meta.url), 'utf8')),
].join('\n');

const source = `
import { untrack } from 'svelte';
${sharedHelpers}
export function createHarness(deps) {
  const { api, events, props } = deps;
  const normalizePathKey = (path, os) => (os === 'windows' ? path.toLowerCase() : path);
  const t = (key) => key;
  const formatBytesLocalized = (b) => b + ' B';
  const pickFilesDialog = async () => [];
  const pickDirectoryDialog = async () => null;
  let unmount = () => {};
  const onMount = (fn) => { unmount = fn(); };
  let controller;
  const stop = $effect.root(() => {
    ${script}
    controller = {
      addPaths,
      removeFiles,
      clearQueue,
      start,
      control,
      receiveProgress,
      setPane: (nextPane) => { pane = nextPane; },
      select: (paths) => { selected = paths; },
      setScope: (scope) => { editingScope = scope; },
      updateActiveOptions,
      applyCurrentToSelected,
      resetSelectedOverrides,
      configureGlobal: (patch) => { options = { ...options, ...patch }; },
      dispose: () => unmount(),
      snapshot: () => ({
        files,
        pane,
        outputDirectory: options.outputDirectory,
        statuses,
        fileOverrides,
        activeOptions,
        effectiveScope,
        activeOperation,
        paused,
        progress,
        queueCounts,
        etaText,
        message,
        errorMessage,
      }),
    };
  });
  return { ...controller, dispose: () => { controller.dispose(); stop(); } };
}
`;

await withCompiledSvelteModule(source, 'photo-master.svelte.js', async ({ createHarness }) => {
  const requests = [];
  const file = (path) => ({ path, name: path, category: 'Image', sizeBytes: 1000, sizeFormatted: '1 KB' });
  const api = {
    scanPathsForFiles: async (paths) => paths.map(file),
    startPhotoMaster: (items, options, id) =>
      new Promise((resolve) => requests.push({ items, options, id, resolve })),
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

  harness.setPane('logs');
  flushSync();
  await harness.addPaths(['D:\\Photos\\A.png', 'D:\\Photos\\B.png']);
  flushSync();
  assert.equal(harness.snapshot().pane, 'files');
  assert.equal(harness.snapshot().outputDirectory, 'D:\\Photos');
  harness.clearQueue();
  flushSync();
  assert.equal(harness.snapshot().outputDirectory, '');

  await harness.addPaths(['A.png', 'B.png']);
  flushSync();
  harness.configureGlobal({ saveAlongsideOriginal: true, resizeMode: 'none', compressionMode: 'none' });
  flushSync();

  harness.select(['A.png']);
  harness.setScope('selected');
  flushSync();
  assert.equal(harness.snapshot().effectiveScope, 'selected');
  harness.updateActiveOptions({ resizeMode: 'width', width: 1280 });
  flushSync();

  assert.equal(harness.snapshot().fileOverrides['a.png'].resizeMode, 'width');
  assert.equal(harness.snapshot().fileOverrides['b.png'], undefined);

  harness.updateActiveOptions({ format: 'webp' });
  harness.select(['A.png', 'B.png']);
  flushSync();
  harness.updateActiveOptions({ cropBlackBars: true });
  flushSync();
  assert.equal(harness.snapshot().fileOverrides['a.png'].format, 'webp');
  assert.equal(harness.snapshot().fileOverrides['a.png'].cropBlackBars, true);
  assert.equal(harness.snapshot().fileOverrides['b.png'].format, 'original');
  assert.equal(harness.snapshot().fileOverrides['b.png'].cropBlackBars, true);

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

  assert.equal(harness.snapshot().queueCounts.done, 2);
  harness.resetSelectedOverrides(['A.png']);
  flushSync();
  assert.equal(harness.snapshot().fileOverrides['a.png'], undefined);
  assert.equal(harness.snapshot().effectiveScope, 'global');

  let rejectSecond;
  const apiWithCancel = {
    ...api,
    startPhotoMaster: (items, options, id) =>
      new Promise((_resolve, reject) => {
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
});

process.stdout.write('Photo Master lifecycle: per-file overrides, mixed batch payload and reset verified.\n');
