import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { withCompiledSvelteModule } from './_helpers.mjs';

const app = await readFile(new URL('../../src/App.svelte', import.meta.url), 'utf8');
const functions = app.slice(
  app.indexOf('  async function refreshStatistics()'),
  app.indexOf('  const bootstrapReady'),
);
const effect = app.slice(
  app.indexOf('  const bootstrapReady'),
  app.indexOf('  function openTool('),
);
assert.ok(functions && effect, 'Testing real application effect');

const source = `
let bootstrap = $state({ statistics: 0 });
let activeTab = $state({ tag: 'Home' });
let actionError = null;
let calls = 0;
const api = {
  getStatistics: async () => {
    if (++calls > 8) throw new Error('Loop guard triggered');
    return calls;
  },
  resetStatistics: async () => 0,
};
${functions}
const stop = $effect.root(() => {
  ${effect}
});
export const count = () => calls;
export const dispose = stop;
`;

await withCompiledSvelteModule(source, 'statistics.svelte.js', async (probe) => {
  await new Promise((resolve) => setTimeout(resolve, 40));
  probe.dispose();
  assert.equal(probe.count(), 1, 'Opening Home must refresh statistics exactly once');
});

process.stdout.write('App.svelte effect: single statistics request, no reactive loop.\n');
