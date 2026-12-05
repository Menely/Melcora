import { readFile } from 'node:fs/promises';
import ts from 'typescript';
import assert from 'node:assert/strict';

const source = await readFile(new URL('../../src/lib/toolPackages.ts', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } });
const { packageAction, formatPackageSize } = await import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));
const installed = { installed: true, available: true, installed_version: '1.0', available_version: '1.0' };
assert.equal(packageAction(installed), 'reinstall');
assert.equal(packageAction({ ...installed, available_version: '2.0' }), 'update');
assert.equal(packageAction({ ...installed, installed_version: null }), 'reinstall');
assert.equal(packageAction({ ...installed, installed: false }), 'install');
assert.equal(packageAction({ ...installed, available: false }), 'unavailable');
assert.equal(formatPackageSize(null, 'ru'), 'Размер не указан');
assert.equal(formatPackageSize(1048576, 'ru'), '1 МиБ');
assert.equal(formatPackageSize(null, 'en'), 'Size unavailable');
assert.equal(formatPackageSize(1048576, 'en'), '1 MiB');
process.stdout.write('Tool packages: platform availability, unknown version, and localized size formatting verified.\n');
