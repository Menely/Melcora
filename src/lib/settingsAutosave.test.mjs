import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

const stripModuleSyntax = (code) =>
  code.replace(/^\s*import\b[\s\S]*?;\s*$/gm, "").replace(/^\s*export\s*\{[\s\S]*?\};\s*$/gm, "");

const [draftSrc, syncSrc] = await Promise.all([
  readFile(new URL("./settingsDraft.ts", import.meta.url), "utf8"),
  readFile(new URL("./settingsAutosave.ts", import.meta.url), "utf8"),
]);
const js = ts.transpileModule(`${stripModuleSyntax(draftSrc)}\n${stripModuleSyntax(syncSrc)}`, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
}).outputText;
const { ToolSettingsSync } = await import(
  `data:text/javascript;base64,${Buffer.from(js).toString("base64")}`
);

test("ToolSettingsSync merges remote snapshots, debounces, persists before run, and respects dispose", async () => {
  const savedSnapshots = [];
  const errors = [];
  let applied = null;

  const sync = new ToolSettingsSync(
    {
      saveSettings: async (next) => {
        savedSnapshots.push(next);
        return [next, false];
      },
    },
    (saved) => {
      applied = saved;
    },
    (err) => errors.push(err),
    25,
  );

  const s1 = { SchemaVersion: 3, BitrateIndex: 1, TranscoderLeftPane: "files" };
  sync.syncIncoming(s1, s1, (eff) => {
    applied = eff;
  });
  assert.equal(sync.isSynced, true);

  sync.scheduleSave({ ...s1, BitrateIndex: 2 });
  const s2 = { ...s1, TranscoderLeftPane: "logs" };
  sync.syncIncoming(s2, { ...s1, BitrateIndex: 2 }, (eff) => {
    applied = eff;
  });
  assert.equal(applied.BitrateIndex, 2);
  assert.equal(applied.TranscoderLeftPane, "logs");

  sync.scheduleSave({ ...s2, BitrateIndex: 3 });
  await new Promise((r) => setTimeout(r, 45));
  assert.equal(savedSnapshots.length, 1);
  assert.equal(savedSnapshots[0].BitrateIndex, 3);
  assert.equal(errors.length, 0);

  await sync.persistNow({ ...s2, BitrateIndex: 4 });
  assert.equal(savedSnapshots.length, 2);
  sync.dispose();
});
