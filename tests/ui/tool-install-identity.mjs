import { readFile } from 'node:fs/promises';
import assert from 'node:assert/strict';
import ts from 'typescript';

const source = await readFile(new URL('../../src/lib/ipc.ts', import.meta.url), 'utf8');
const script = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } }).outputText
  .replace(/^import[\s\S]*?;\s*/gm, '').replace(/^export /gm, '');
const calls = [];
let sequence = 0;
let finish;
const invoke = async (command, args) => {
  calls.push({ command, args });
  if (command === 'install_tool_package_cmd') return new Promise(resolve => { finish = resolve; });
  return true;
};
let receive;
const listen = async (_event, callback) => { receive = callback; return () => {}; };
const api = new Function('invoke', 'crypto', 'listen', `${script};return api;`)(invoke, { randomUUID: () => `run-${++sequence}` }, listen);
const progress = [];
await api.onToolPackageProgress(value => progress.push(value));
assert.equal(await api.cancelToolPackage(), false, 'Без своего запуска окно не отправляет отмену');
assert.equal(calls.length, 0);
const first = api.installToolPackage('ffmpeg');
await assert.rejects(api.installToolPackage('deno'), /установка/, 'Второй запуск не должен подменять идентификатор первого');
await api.cancelToolPackage();
assert.deepEqual(calls.at(-1), { command: 'cancel_tool_package_cmd', args: { operationId: 'run-1' } });
finish(); await first;
assert.equal(await api.cancelToolPackage(), false, 'Завершённый запуск больше не отменяется');
const second = api.installToolPackage('ffmpeg');
receive({ payload: { operation_id: 'run-1', phase: 'complete' } });
assert.equal(progress.length, 0, 'Поздний прогресс предыдущего запуска отбрасывается');
receive({ payload: { operation_id: 'run-2', phase: 'download' } });
assert.equal(progress.length, 1, 'Прогресс собственного текущего запуска принимается');
await api.cancelToolPackage();
assert.deepEqual(calls.at(-1).args, { operationId: 'run-2' }, 'Следующий запуск имеет новый идентификатор');
finish(); await second;
process.stdout.write('Установка: отмена адресована только своему активному запуску.\n');
