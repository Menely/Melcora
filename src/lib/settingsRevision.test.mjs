import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import ts from "typescript";

const source = await readFile(new URL("./settingsRevision.ts", import.meta.url), "utf8");
const js = ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
}).outputText;
const { shouldAcceptSettingsRevision } = await import(
  `data:text/javascript;base64,${Buffer.from(js).toString("base64")}`
);

assert.equal(shouldAcceptSettingsRevision(-1, 0), true, "initial revision 0 must be accepted");
assert.equal(shouldAcceptSettingsRevision(0, 0), false, "duplicate revision 0 must be ignored");
assert.equal(shouldAcceptSettingsRevision(2, 1), false, "stale revision must be rejected");
assert.equal(shouldAcceptSettingsRevision(2, 2), false, "equal revision must be ignored");
assert.equal(shouldAcceptSettingsRevision(2, 3), true, "newer revision must be accepted");
assert.equal(shouldAcceptSettingsRevision(2, undefined), true, "unversioned snapshot remains allowed");

process.stdout.write("Settings revision gate: initial, duplicate, stale, newer and unversioned snapshots verified.\n");
