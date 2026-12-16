import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

const stripModuleSyntax = (code) =>
  code
    .replace(/^\s*import\b[\s\S]*?;\s*$/gm, "")
    .replace(/^\s*export\s*\{[\s\S]*?\};\s*$/gm, "");

const batchSource = stripModuleSyntax(
  await readFile(new URL("./batchProgress.ts", import.meta.url), "utf8"),
);
const bgSource = stripModuleSyntax(
  await readFile(new URL("./backgroundRemover.ts", import.meta.url), "utf8"),
);
const js = ts.transpileModule(`${batchSource}\n${bgSource}`, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
}).outputText;

const {
  defaultBackgroundRemoverOptions,
  formatBackgroundRemoverBadge,
  formatModelDownloadPercent,
  mergeBackgroundRemoverQueue,
  normalizeHexColor,
} = await import(`data:text/javascript;base64,${Buffer.from(js).toString("base64")}`);

test("defaultBackgroundRemoverOptions matches portable transparent PNG defaults", () => {
  const opts = defaultBackgroundRemoverOptions();
  assert.equal(opts.model, "u2net");
  assert.equal(opts.outputMode, "transparent");
  assert.equal(opts.format, "png");
  assert.equal(opts.alphaMatting, false);
  assert.equal(opts.alphaMattingFgThreshold, 240);
  assert.equal(opts.alphaMattingBgThreshold, 10);
  assert.equal(opts.alphaMattingErodeSize, 10);
  assert.equal(opts.suffix, "_nobg");
});

test("normalizeHexColor expands short hex and rejects invalid strings", () => {
  assert.equal(normalizeHexColor("#abc"), "#AABBCC");
  assert.equal(normalizeHexColor("0f1e2d"), "#0F1E2D");
  assert.equal(normalizeHexColor("#12345"), null);
  assert.equal(normalizeHexColor("not-a-color"), null);
});

test("formatBackgroundRemoverBadge summarizes format, model, mode, and alpha matting", () => {
  const badge = formatBackgroundRemoverBadge(
    {
      ...defaultBackgroundRemoverOptions(),
      model: "isnet-anime",
      outputMode: "solid",
      bgColorHex: "#112233",
      format: "webp",
      alphaMatting: true,
    },
    {
      transparent: "PNG alpha",
      solid: "Solid",
      customImage: "Image",
      blur: "Blur",
      mask: "Mask",
      matting: "Matting",
    },
  );
  assert.equal(badge, "WEBP · isnet-anime · Solid #112233 · Matting");
});

test("mergeBackgroundRemoverQueue respects OS filename casing rules", () => {
  const img = (path, category = "Image") => ({
    path,
    category,
    name: path,
    sizeBytes: 100,
    sizeFormatted: "100 B",
  });
  const winMerged = mergeBackgroundRemoverQueue(
    [img("C:/A.png")],
    [img("c:/a.png"), img("C:/b.webp"), img("C:/clip.mp4", "Video")],
    "windows",
  );
  assert.equal(winMerged.files.length, 2);
  assert.equal(winMerged.unsupported, 1);
  assert.equal(
    mergeBackgroundRemoverQueue([img("/A.png")], [img("/a.png")], "linux").files.length,
    2,
  );
});

test("formatModelDownloadPercent clamps safely", () => {
  assert.equal(formatModelDownloadPercent(0, 0), 0);
  assert.equal(formatModelDownloadPercent(50, 100), 50);
  assert.equal(formatModelDownloadPercent(250, 100), 100);
});
