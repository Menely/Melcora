import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import ts from "typescript";

const source = await readFile(new URL("./toolStatusSummary.ts", import.meta.url), "utf8");
const js = ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
}).outputText;
const { computeQueueStatusCounts, resolveQueueSummaryKind } = await import(
  `data:text/javascript;base64,${Buffer.from(js).toString("base64")}`
);

const lower = (p) => p.toLowerCase();

assert.deepEqual(computeQueueStatusCounts([], {}, lower), {
  total: 0,
  running: 0,
  pending: 0,
  done: 0,
  failed: 0,
});

assert.deepEqual(
  computeQueueStatusCounts(["A.png", "B.png", "C.png"], {}, lower),
  { total: 3, running: 0, pending: 3, done: 0, failed: 0 },
);

const mixed = computeQueueStatusCounts(
  ["A.png", "B.png", "C.png", "D.png", "E.png", "F.png"],
  {
    "a.png": { state: "success" },
    "b.png": { state: "success" },
    "c.png": { state: "running" },
    "d.png": { state: "error" },
    "e.png": { state: "pending" },
    "stale.png": { state: "error" },
  },
  lower,
);
assert.deepEqual(mixed, { total: 6, running: 1, pending: 2, done: 2, failed: 1 });
assert.equal(mixed.running + mixed.pending + mixed.done + mixed.failed, mixed.total);

assert.equal(
  resolveQueueSummaryKind({
    running: false,
    paused: false,
    hasErrors: false,
    counts: { total: 2, running: 0, pending: 0, done: 2, failed: 0 },
  }),
  "success",
);
assert.equal(
  resolveQueueSummaryKind({
    running: false,
    paused: false,
    hasErrors: false,
    counts: { total: 3, running: 0, pending: 1, done: 2, failed: 0 },
  }),
  "ready",
);
assert.equal(
  resolveQueueSummaryKind({
    running: false,
    paused: false,
    hasErrors: false,
    counts: { total: 1, running: 0, pending: 1, done: 0, failed: 0 },
    readyCheck: false,
  }),
  "idle",
);

process.stdout.write("Tool status summary: empty, idle, mixed states and stale-entry exclusion verified.\n");
