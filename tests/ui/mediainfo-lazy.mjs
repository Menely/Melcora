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
    analyzeMediaInfo: async () => ({ FileName: 'Файл.wav' }),
    analyzeNativeMediaInfo: () => { nativeCalls++; return new Promise(resolve => { resolveNative = resolve; }); },
  };
  const probe = new Function('$state', '$props', 'onMount', 'api', `${js};return {loadNativeReport, snapshot:()=>({loading,details,nativeReport,nativeLoading})}`)
    (value => value, () => ({ filePath: 'Файл.wav' }), callback => { mounted = callback; }, api);
  return { probe, mount: () => mounted(), calls: () => nativeCalls, resolve: value => resolveNative(value) };
}
const runtime = createProbe();
const cleanup = runtime.mount();
await Promise.resolve();
assert.equal(runtime.calls(), 0, 'Открытие окна запускает только ffprobe');
assert.equal(runtime.probe.snapshot().loading, false, 'Сводка готова без нативного анализа');
const first = runtime.probe.loadNativeReport();
await runtime.probe.loadNativeReport();
assert.equal(runtime.calls(), 1, 'Повторный выбор вкладки не создаёт второй анализ');
assert.equal(runtime.probe.snapshot().details.FileName, 'Файл.wav');
runtime.resolve('PCM');
await first;
assert.equal(runtime.probe.snapshot().nativeReport, 'PCM');
await runtime.probe.loadNativeReport();
assert.equal(runtime.calls(), 1, 'Готовый отчёт используется повторно');
cleanup();
const closed = createProbe();
const close = closed.mount();
const pending = closed.probe.loadNativeReport();
close();
closed.resolve('Поздний отчёт');
await pending;
assert.equal(closed.probe.snapshot().nativeReport, '', 'Закрытое окно не принимает поздний результат');
process.stdout.write('MediaInfo: сводка независима, нативная загрузка однократна, поздний результат отброшен.\n');
