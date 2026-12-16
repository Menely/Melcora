import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { compileModule } from 'svelte/compiler';
import ts from 'typescript';

const TEMP_ROOT = fileURLToPath(new URL('../../temp/ui-tests/', import.meta.url));

/** Remove ES module import/export wrappers so helper modules can be inlined for tests. */
export function stripModuleSyntax(code) {
  return code
    .replace(/^\s*import\b[\s\S]*?;\s*$/gm, '')
    .replace(/^\s*export\s*\{[\s\S]*?\};\s*$/gm, '')
    .replaceAll('export ', '');
}

/**
 * Transpile TypeScript + Svelte 5 runes source into a temporary ES module under
 * `temp/ui-tests/` (so `node_modules/svelte` resolves cleanly), invoke `callback(mod)`,
 * and always remove the temporary directory afterward.
 */
export async function withCompiledSvelteModule(source, filename, callback) {
  await mkdir(TEMP_ROOT, { recursive: true });
  const dir = await mkdtemp(join(TEMP_ROOT, 'run-'));
  try {
    const plain = ts.transpileModule(source, {
      compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
    }).outputText;
    const compiled = compileModule(plain, { filename, generate: 'client' }).js.code;
    const outputPath = join(dir, 'module.mjs');
    await writeFile(outputPath, compiled, 'utf8');
    const mod = await import(`${pathToFileURL(outputPath).href}?run=${Date.now()}`);
    return await callback(mod);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}
