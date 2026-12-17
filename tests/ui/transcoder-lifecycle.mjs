import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { flushSync } from 'svelte';
import { stripModuleSyntax, withCompiledSvelteModule } from './_helpers.mjs';

const view = await readFile(new URL('../../src/views/TranscoderView.svelte', import.meta.url), 'utf8');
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
  stripModuleSyntax(await readFile(new URL('../../src/lib/transcoder.ts', import.meta.url), 'utf8')),
].join('\n');

const source = `
import { untrack } from 'svelte';
${sharedHelpers}
export function createHarness(deps) {
  const { api, events, props } = deps;
  const normalizePathKey = (path, os) => (os === 'windows' ? path.toLowerCase() : path);
  const t = (key) => key;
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
      configure: (patch) => { options = { ...options, ...patch }; },
      dispose: () => unmount(),
      snapshot: () => ({
        files,
        pane,
        outputDirectory: options.outputDirectory,
        statuses,
        activeOperation,
        paused,
        controlling,
        message,
        progress,
        queueCounts,
      }),
    };
  });
  return { ...controller, dispose: () => { controller.dispose(); stop(); } };
}
`;

await withCompiledSvelteModule(source, 'transcoder.svelte.js', async ({ createHarness }) => {
  const requests = [];
  let resolvePause;
  let cancelCalls = 0;
  const file = (path) => ({ path, name: path, category: 'Video', sizeBytes: 10, sizeFormatted: '10 B' });
  const api = {
    scanPathsForFiles: async (paths) => paths.map(file),
    startTranscoding: (paths, _options, id) =>
      new Promise((resolve) => requests.push({ paths, id, resolve })),
    pauseOperation: () => new Promise((resolve) => { resolvePause = resolve; }),
    resumeOperation: async () => true,
    cancelOperation: async () => { cancelCalls++; return true; },
  };

  const harness = createHarness({
    api,
    events: { onTranscodingProgress: async () => () => {} },
    props: {},
  });
  await Promise.resolve();
  flushSync();
  harness.setPane('guide');
  flushSync();
  await harness.addPaths(['D:\\Videos\\A.mp4', 'D:\\Videos\\B.mp4']);
  flushSync();
  assert.equal(harness.snapshot().files.length, 2);
  assert.equal(harness.snapshot().pane, 'files', 'Adding files must return left pane to files');
  assert.equal(harness.snapshot().outputDirectory, 'D:\\Videos', 'Output directory must auto-fill from first added file');

  harness.removeFiles(['D:\\Videos\\A.mp4', 'D:\\Videos\\B.mp4']);
  flushSync();
  assert.equal(harness.snapshot().files.length, 0);
  assert.equal(harness.snapshot().outputDirectory, '', 'Removing last file must clear auto-filled output directory');

  await harness.addPaths(['A.mp4', 'B.mp4']);
  flushSync();
  assert.equal(harness.snapshot().files.length, 2);

  harness.configure({ saveAlongsideOriginal: true });
  const first = harness.start();
  await Promise.resolve();
  flushSync();
  assert.equal(requests.length, 1);
  const old = requests[0];

  harness.receiveProgress({
    operationId: 'obsolete',
    progress: { InputFilePath: 'A.mp4', PercentComplete: 90, OverallPercent: 90, CompletedJobs: 0, FileName: 'A.mp4' },
  });
  assert.equal(harness.snapshot().progress, 0, 'Stale progress must not update a new run');

  const pause = harness.control('pause');
  old.resolve([
    { InputFilePath: 'A.mp4', IsSuccess: true, OutputFilePath: 'A_transcoded.mkv', ErrorMessage: null },
    { InputFilePath: 'B.mp4', IsSuccess: true, OutputFilePath: 'B_transcoded.mkv', ErrorMessage: null },
  ]);
  await first;
  flushSync();

  const second = harness.start();
  await Promise.resolve();
  flushSync();
  resolvePause(true);
  await pause;
  flushSync();
  assert.equal(harness.snapshot().paused, false, 'Late pause response must not pause the next run');

  await harness.control('cancel');
  requests[1].resolve([
    { InputFilePath: 'A.mp4', IsSuccess: true, OutputFilePath: 'A_transcoded_1.mkv', ErrorMessage: null },
  ]);
  await second;
  flushSync();
  assert.equal(harness.snapshot().statuses['a.mp4'].state, 'success', 'Published results survive cancellation');
  assert.equal(harness.snapshot().statuses['b.mp4'].state, 'error', 'Unfinished jobs are not reported as successful');
  assert.equal(harness.snapshot().message, 'transcoder.cancelled');
  assert.equal(cancelCalls, 1);
  harness.dispose();
});

process.stdout.write('Transcoder lifecycle: stale progress/control replies and partial cancellation results verified.\n');
