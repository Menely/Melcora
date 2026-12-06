import { readFile } from 'node:fs/promises';
import assert from 'node:assert/strict';
import ts from 'typescript';

const source = await readFile(new URL('../../src/views/MediaInfoWindowView.svelte', import.meta.url), 'utf8');
const script = source.slice(source.indexOf('<script lang="ts">') + 18, source.indexOf('</script>'))
  .replace(/^\s*import .+;\s*$/gm, '');
const js = ts.transpileModule(script, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None } }).outputText;
function createProbe() {
  let mounted;
  let resolveNative;
  let nativeCalls = 0;
  const api = {
    analyzeMediaInfo: async () => ({ FileName: 'Sample.wav' }),
    analyzeNativeMediaInfo: () => { nativeCalls++; return new Promise(resolve => { resolveNative = resolve; }); },
  };
  const probe = new Function('$state', '$props', 'onMount', 'api', 't', `${js};return {loadNativeReport, snapshot:()=>({loading,details,nativeReport,nativeLoading})}`)
    (value => value, () => ({ filePath: 'Sample.wav' }), callback => { mounted = callback; }, api, key => key);
  return { probe, mount: () => mounted(), calls: () => nativeCalls, resolve: value => resolveNative(value) };
}
const runtime = createProbe();
const cleanup = runtime.mount();
await Promise.resolve();
assert.equal(runtime.calls(), 0, 'Opening the window runs only ffprobe');
assert.equal(runtime.probe.snapshot().loading, false, 'Summary is ready without native analysis');
const first = runtime.probe.loadNativeReport();
await runtime.probe.loadNativeReport();
assert.equal(runtime.calls(), 1, 'Re-selecting the tab does not trigger a second analysis');
assert.equal(runtime.probe.snapshot().details.FileName, 'Sample.wav');
runtime.resolve('PCM');
await first;
assert.equal(runtime.probe.snapshot().nativeReport, 'PCM');
await runtime.probe.loadNativeReport();
assert.equal(runtime.calls(), 1, 'Cached native report is reused');
cleanup();
const closed = createProbe();
const close = closed.mount();
const pending = closed.probe.loadNativeReport();
close();
closed.resolve('Late report');
await pending;
assert.equal(closed.probe.snapshot().nativeReport, '', 'Closed window discards late result');
process.stdout.write('MediaInfo: summary is independent, native probe runs once, late result discarded.\n');
