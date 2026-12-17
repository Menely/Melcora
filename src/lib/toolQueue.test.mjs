import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

const stripModuleSyntax = (code) =>
  code.replace(/^\s*import\b[\s\S]*?;\s*$/gm, "").replace(/^\s*export\s*\{[\s\S]*?\};\s*$/gm, "");

const queueSrc = await readFile(new URL("./toolQueue.ts", import.meta.url), "utf8");
const normalizePathKey = (path, osFamily = "windows") =>
  osFamily === "windows" ? path.toLowerCase() : path;
const js = ts.transpileModule(stripModuleSyntax(queueSrc), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
}).outputText;
const {
  computeSelectionClick,
  isTextInputTarget,
  mergeScannedQueue,
  parentDirectoryOf,
  parseClipboardPaths,
  reorderQueueByPath,
  resolveAutoOutputDirectory,
} = await import(
  `data:text/javascript;base64,${Buffer.from(
    `const normalizePathKey = ${normalizePathKey.toString()};\n${js}`,
  ).toString("base64")}`
);

test("parseClipboardPaths handles quotes, blank lines, and CRLF", () => {
  assert.deepEqual(parseClipboardPaths(' "D:\\\\Clips\\\\a.mp4" \r\n\r\n /tmp/b.mkv '), [
    "D:\\\\Clips\\\\a.mp4",
    "/tmp/b.mkv",
  ]);
});

test("parentDirectoryOf extracts directory across Windows and Unix paths", () => {
  assert.equal(parentDirectoryOf("D:\\Media\\clip.mp4"), "D:\\Media");
  assert.equal(parentDirectoryOf("C:\\file.mp4"), "C:\\");
  assert.equal(parentDirectoryOf("/home/user/a.mkv"), "/home/user");
});

test("resolveAutoOutputDirectory matches Converter rule on empty/non-manual queue", () => {
  assert.equal(
    resolveAutoOutputDirectory({
      firstFilePath: "D:\\Movies\\film.mkv",
      currentOutputDir: "",
      manualOutputDir: false,
      wasEmpty: true,
    }),
    "D:\\Movies",
  );
  assert.equal(
    resolveAutoOutputDirectory({
      firstFilePath: "D:\\Movies\\film.mkv",
      currentOutputDir: "E:\\Out",
      manualOutputDir: true,
      wasEmpty: true,
    }),
    null,
  );
});

test("mergeScannedQueue deduplicates by OS case sensitivity and filters categories", () => {
  const entry = (path, category = "Video") => ({
    path,
    name: path,
    sizeBytes: 100,
    sizeFormatted: "100 B",
    category,
  });
  const res = mergeScannedQueue(
    [entry("C:\\a.mp4")],
    [entry("c:\\A.mp4"), entry("C:\\b.png", "Image"), entry("C:\\c.mkv")],
    "windows",
    ["Video"],
  );
  assert.equal(res.files.length, 2);
  assert.equal(res.added.length, 1);
  assert.equal(res.unsupported, 1);
});

test("reorderQueueByPath and isTextInputTarget behave consistently", () => {
  const items = [{ p: "a" }, { p: "b" }, { p: "c" }];
  assert.deepEqual(
    reorderQueueByPath(items, (i) => i.p, "c", "a")?.map((i) => i.p),
    ["c", "a", "b"],
  );
  assert.equal(isTextInputTarget({ tagName: "SELECT", isContentEditable: false }), true);
  assert.equal(isTextInputTarget({ tagName: "DIV", isContentEditable: true }), true);
  assert.equal(isTextInputTarget({ tagName: "DIV", isContentEditable: false }), false);
});

test("computeSelectionClick supports single, Ctrl toggle, and Shift range selection", () => {
  const items = [{ path: "a" }, { path: "b" }, { path: "c" }, { path: "d" }];
  const clickB = computeSelectionClick({
    items,
    getPath: (i) => i.path,
    clickedPath: "b",
    currentSelected: [],
    selectionAnchorKey: null,
    osFamily: "windows",
    shiftKey: false,
    primaryModKey: false,
  });
  assert.deepEqual(clickB, { selectedPaths: ["b"], selectionAnchorKey: "b" });

  const shiftD = computeSelectionClick({
    items,
    getPath: (i) => i.path,
    clickedPath: "d",
    currentSelected: clickB.selectedPaths,
    selectionAnchorKey: clickB.selectionAnchorKey,
    osFamily: "windows",
    shiftKey: true,
    primaryModKey: false,
  });
  assert.deepEqual(shiftD?.selectedPaths, ["b", "c", "d"]);

  const toggleC = computeSelectionClick({
    items,
    getPath: (i) => i.path,
    clickedPath: "c",
    currentSelected: shiftD.selectedPaths,
    selectionAnchorKey: shiftD.selectionAnchorKey,
    osFamily: "windows",
    shiftKey: false,
    primaryModKey: true,
  });
  assert.deepEqual(toggleC, { selectedPaths: ["b", "d"], selectionAnchorKey: "c" });
});
