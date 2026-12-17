import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { flushSync } from 'svelte';
import { stripModuleSyntax, withCompiledSvelteModule } from './_helpers.mjs';

const view = await readFile(
  new URL('../../src/views/BackgroundRemoverView.svelte', import.meta.url),
  'utf8',
);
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
  stripModuleSyntax(await readFile(new URL('../../src/lib/backgroundRemover.ts', import.meta.url), 'utf8')),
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
      start,
      control,
      receiveRemovalProgress,
      handleDownloadModel,
      handleCancelDownload,
      patchOptions,
      dispose: () => unmount(),
      snapshot: () => ({
        files,
        statuses,
        models,
        settingsTab,
        activeOperation,
        progress,
        queueCounts,
        message,
        errorMessage,
        modelError,
        downloadingModelId,
      }),
    };
  });
  return { ...controller, dispose: () => { controller.dispose(); stop(); } };
}
`;

await withCompiledSvelteModule(source, 'background-remover.svelte.js', async ({ createHarness }) => {
  let installed = false;
  const requests = [];
  let rejectDownload;
  const file = (path) => ({ path, name: path, category: 'Image', sizeBytes: 500, sizeFormatted: '500 B' });
  const api = {
    listBgModels: async () => [
      {
        id: 'u2net',
        fileName: 'u2net.onnx',
        category: 'general',
        estimatedSizeBytes: 175997641,
        downloaded: installed,
        sizeBytes: installed ? 175997641 : null,
        localPath: '/models/background-remover/u2net.onnx',
      },
    ],
    downloadBgModel: () =>
      new Promise((_resolve, reject) => { rejectDownload = reject; }),
    deleteBgModel: async () => { installed = false; },
    scanPathsForFiles: async (paths) => paths.map(file),
    startBackgroundRemoval: (paths, options, id) =>
      new Promise((resolve) => requests.push({ paths, options, id, resolve })),
    pauseOperation: async () => true,
    resumeOperation: async () => true,
    cancelOperation: async () => true,
    saveSettings: async (s) => [s, false],
  };

  const harness = createHarness({
    api,
    events: {
      onBgRemovalProgress: async () => () => {},
      onBgModelProgress: async () => () => {},
    },
    props: { osFamily: 'windows' },
  });
  await Promise.resolve();
  await Promise.resolve();
  flushSync();

  await harness.addPaths(['A.png', 'B.png']);
  harness.patchOptions({ saveAlongsideOriginal: true, model: 'u2net' });
  flushSync();

  // Missing model must block start and direct user to the Model tab.
  await harness.start();
  flushSync();
  assert.equal(requests.length, 0);
  assert.equal(harness.snapshot().settingsTab, 'model');
  assert.equal(harness.snapshot().errorMessage, 'bgRemover.modelRequired');

  // Cancelling a model download suppresses modelError.
  const dlCancel = harness.handleDownloadModel('u2net');
  await Promise.resolve();
  const cancelCall = harness.handleCancelDownload();
  rejectDownload(new Error('Operation cancelled'));
  await Promise.all([dlCancel, cancelCall]);
  flushSync();
  assert.equal(harness.snapshot().modelError, '');

  // A real download failure whose message mentions "cancel" must still surface modelError.
  const dlFail = harness.handleDownloadModel('u2net');
  await Promise.resolve();
  rejectDownload(new Error('TLS handshake cancelled by peer'));
  await dlFail;
  flushSync();
  assert.equal(harness.snapshot().modelError, 'bgRemover.modelDownloadError');

  // Mark model installed, start run, verify stale progress ignored and no premature green state.
  installed = true;
  harness.dispose();

  const readyHarness = createHarness({
    api,
    events: {
      onBgRemovalProgress: async () => () => {},
      onBgModelProgress: async () => () => {},
    },
    props: { osFamily: 'windows' },
  });
  await Promise.resolve();
  await Promise.resolve();
  flushSync();

  await readyHarness.addPaths(['A.png', 'B.png']);
  readyHarness.patchOptions({ saveAlongsideOriginal: true, model: 'u2net' });
  flushSync();

  const run = readyHarness.start();
  await Promise.resolve();
  flushSync();
  assert.equal(requests.length, 1);

  readyHarness.receiveRemovalProgress({
    operationId: 'stale-op',
    progress: {
      InputFilePath: 'A.png',
      PercentComplete: 100,
      OverallPercent: 80,
      CompletedJobs: 1,
      FileName: 'A.png',
    },
  });
  assert.equal(readyHarness.snapshot().progress, 0, 'Stale progress must be ignored');

  readyHarness.receiveRemovalProgress({
    operationId: requests[0].id,
    progress: {
      InputFilePath: 'A.png',
      PercentComplete: 100,
      OverallPercent: 85,
      CompletedJobs: 1,
      FileName: 'A.png',
    },
  });
  assert.equal(
    readyHarness.snapshot().statuses['a.png'].state,
    'running',
    'Rows must remain running until atomic commit results arrive',
  );
  assert.equal(readyHarness.snapshot().statuses['a.png'].percent, 99);

  // Cancel mid-batch preserves published result and marks unfinished file as error.
  await readyHarness.control('cancel');
  requests[0].resolve([
    { InputFilePath: 'A.png', IsSuccess: true, OutputFilePath: 'A_nobg.png', ErrorMessage: null },
  ]);
  await run;
  flushSync();
  assert.equal(readyHarness.snapshot().statuses['a.png'].state, 'success');
  assert.equal(readyHarness.snapshot().statuses['b.png'].state, 'error');
  assert.equal(readyHarness.snapshot().message, 'bgRemover.cancelled');
  readyHarness.dispose();
});

process.stdout.write(
  'Background Remover lifecycle: missing model gate, download cancel flag, monotonic running state, and partial cancel verified.\n',
);
