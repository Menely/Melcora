import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { stripModuleSyntax, withCompiledSvelteModule } from './_helpers.mjs';

const view = await readFile(new URL('../../src/views/DownloaderView.svelte', import.meta.url), 'utf8');
const merge = stripModuleSyntax(
  await readFile(new URL('../../src/lib/settingsDraft.ts', import.meta.url), 'utf8'),
);
const autosave = stripModuleSyntax(
  await readFile(new URL('../../src/lib/settingsAutosave.ts', import.meta.url), 'utf8'),
);
const variables = view.slice(
  view.indexOf('  let url = $state'),
  view.indexOf('  function buildDownloaderSettings'),
);
const effects = view.slice(
  view.indexOf('  function buildDownloaderSettings'),
  view.indexOf('  onMount('),
);
assert.ok(variables && effects, 'Expected DownloaderView settings state and effects');

const initial = {
  DownloadTypeIndex: 0,
  DownloadAudioFormatIndex: 0,
  IsAuthEnabled: false,
  UseBrowserCookies: false,
  SelectedBrowserIndex: 0,
  EmbedMetadata: true,
  DownloaderPackSubsIntoMkv: true,
  DownloaderLeftPane: 'formats',
  DownloaderInfoTab: 'info',
  DownloaderOutputDirectory: 'out',
};

const source = `
const t = (k) => k;
const osFamily = 'windows';
const progressBelongsToRun = () => false;
const isOperationCancelledError = () => false;
let settings = $state(${JSON.stringify(initial)});
const requests = [];
const api = {
  saveSettings: async (s) => {
    requests.push(s);
    return [s, false];
  },
};
const onSettingsChanged = (s) => { settings = s; };
${merge}
${autosave}
${variables}
const stop = $effect.root(() => {
  ${effects}
});
export const editType = () => { downloadTypeIndex = 1; };
export const editAudio = () => { audioFormatIndex = 1; };
export const remote = (patch) => { settings = { ...settings, ...patch }; };
export const saved = () => requests;
export const dispose = () => {
  settingsSync.dispose();
  stop();
};
`;

await withCompiledSvelteModule(source, 'settings.svelte.js', async (probe) => {
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  await wait(10);
  probe.editType();
  await wait(10);
  probe.remote({ EmbedMetadata: false });
  await wait(350);
  assert.equal(probe.saved().length, 1, 'Local edit must survive settings synchronization');
  assert.equal(probe.saved()[0].DownloadTypeIndex, 1);
  assert.equal(probe.saved()[0].EmbedMetadata, false);

  probe.editAudio();
  await wait(10);
  probe.remote({ DownloadAudioFormatIndex: 1, EmbedMetadata: true });
  await wait(350);
  assert.equal(probe.saved().length, 1, 'Stale timer must not overwrite newer server snapshot');
  probe.dispose();
});

process.stdout.write('Downloader effects: local draft preserved, stale timer cancelled.\n');
