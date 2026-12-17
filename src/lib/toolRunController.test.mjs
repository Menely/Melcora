import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

const stripModuleSyntax = (code) =>
  code.replace(/^\s*import\b[\s\S]*?;\s*$/gm, "").replace(/^\s*export\s*\{[\s\S]*?\};\s*$/gm, "");

const [bpSrc, rcSrc, fmSrc] = await Promise.all([
  readFile(new URL("./batchProgress.ts", import.meta.url), "utf8"),
  readFile(new URL("./toolRunController.ts", import.meta.url), "utf8"),
  readFile(new URL("./floatingMenu.ts", import.meta.url), "utf8"),
]);
const js = ts.transpileModule(
  `${stripModuleSyntax(bpSrc)}\n${stripModuleSyntax(rcSrc)}\n${stripModuleSyntax(fmSrc)}`,
  {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
  },
).outputText;
const {
  BatchRunClock,
  bindToolProgressListener,
  cancelOperationBestEffort,
  clampFloatingPosition,
  computeAnchoredPlacement,
  dispatchOperationControl,
  isOperationCancelledError,
} = await import(`data:text/javascript;base64,${Buffer.from(js).toString("base64")}`);

test("BatchRunClock subtracts pause duration and computes ETA cleanly", () => {
  const clock = new BatchRunClock();
  clock.start(1000);
  clock.pause(3000);
  clock.resume(6000);
  assert.equal(clock.formatElapsedText(11000), "00:00:07");
  assert.equal(clock.estimateEtaText(50, false, 11000), "00:00:07");
});

test("dispatchOperationControl ignores late replies from older operations", async () => {
  const clock = new BatchRunClock();
  clock.start(1000);
  let active = "op-1";
  let paused = false;
  let controlling = false;
  let cancelling = false;

  const pendingPause = dispatchOperationControl({
    action: "pause",
    operationId: "op-1",
    getCurrentOperationId: () => active,
    isDisposed: () => false,
    isControlling: () => controlling,
    isCancelling: () => cancelling,
    setControlling: (v) => {
      controlling = v;
    },
    setCancelling: (v) => {
      cancelling = v;
    },
    setPaused: (v) => {
      paused = v;
    },
    clock,
    pauseOp: async () => {
      active = "op-2";
      return true;
    },
    resumeOp: async () => true,
    cancelOp: async () => true,
    onError: () => {},
  });

  assert.equal(await pendingPause, false);
  assert.equal(paused, false);
});

test("isOperationCancelledError distinguishes cancel vs TLS error containing cancel", () => {
  assert.equal(isOperationCancelledError(new Error("Operation cancelled"), false), true);
  assert.equal(isOperationCancelledError(new Error("TLS handshake cancelled by peer"), false), false);
  assert.equal(isOperationCancelledError(new Error("Anything"), true), true);
});

test("clampFloatingPosition and computeAnchoredPlacement stay inside viewport", () => {
  const pos = clampFloatingPosition({ x: 990, y: 780 }, { width: 200, height: 150 }, { width: 1000, height: 800 }, 8);
  assert.deepEqual(pos, { x: 792, y: 642 });

  const up = computeAnchoredPlacement(
    { left: 20, top: 700, bottom: 730 },
    10,
    { viewport: { width: 1000, height: 800 } },
  );
  assert.equal(up.openUp, true);
  assert.ok(up.bottom !== undefined);
});

test("bindToolProgressListener unsubscribes immediately if already disposed", async () => {
  let unsubscribed = false;
  let disposed = true;
  let ready = false;
  const stop = bindToolProgressListener({
    subscribe: async () => () => {
      unsubscribed = true;
    },
    handler: () => {},
    isDisposed: () => disposed,
    onReady: () => {
      ready = true;
    },
  });
  await Promise.resolve();
  assert.equal(unsubscribed, true);
  assert.equal(ready, false);
  stop();
  cancelOperationBestEffort(async () => true, "test-op");
});
