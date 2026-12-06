import { readFile } from 'node:fs/promises';
import assert from 'node:assert/strict';
import ts from 'typescript';
const stripModuleSyntax = (code) =>
  code
    .replace(/^\s*import\b[\s\S]*?;\s*$/gm, '')
    .replace(/^\s*export\s*\{[\s\S]*?\};\s*$/gm, '');
const batchSource = stripModuleSyntax(await readFile(new URL('../../src/lib/batchProgress.ts', import.meta.url), 'utf8'));
const transcoderSource = stripModuleSyntax(await readFile(new URL('../../src/lib/transcoder.ts', import.meta.url), 'utf8'));
const js = ts.transpileModule(`${batchSource}\n${transcoderSource}`, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } }).outputText;
const {
  defaultTranscoderOptions,
  availableAccelerators,
  changeAccelerator,
  changeContainer,
  changeCodec,
  changePixelFormat,
  changeRateControl,
  profileChoices,
  supportsLossless,
  countActiveFilters,
  presetChoices,
  mergeVideoQueue,
  progressBelongsToRun,
} = await import('data:text/javascript;base64,' + Buffer.from(js).toString('base64'));
const original = defaultTranscoderOptions();
assert.deepEqual(availableAccelerators('windows'), ['cpu', 'nvenc', 'amf', 'qsv']);
assert.deepEqual(availableAccelerators('linux'), ['cpu', 'nvenc', 'qsv', 'vaapi']);
assert.deepEqual(availableAccelerators('macos'), ['cpu', 'videotoolbox']);
const nvenc = changeAccelerator(original, 'nvenc');
assert.equal(nvenc.preset, 'p4');
assert.deepEqual(presetChoices('nvenc', 'h264'), ['p1', 'p2', 'p3', 'p4', 'p5', 'p6', 'p7']);
assert.deepEqual(profileChoices('hevc', 'auto'), ['auto', 'main', 'main10']);
assert.deepEqual(profileChoices('hevc', 'yuv420p'), ['auto', 'main']);
const hevcMain10 = { ...changeCodec(original, 'hevc'), encoderProfile: 'main10' };
assert.equal(changePixelFormat(hevcMain10, 'yuv420p').encoderProfile, 'auto');
assert.equal(changeCodec(hevcMain10, 'av1').encoderProfile, 'auto');
assert.equal(supportsLossless('cpu', 'h264'), true);
assert.equal(supportsLossless('cpu', 'av1'), false);
assert.equal(supportsLossless('nvenc', 'av1'), true);
assert.equal(supportsLossless('amf', 'h264'), false);
const losslessX264 = changeRateControl(original, 'lossless');
assert.equal(losslessX264.rateControl, 'lossless');
assert.deepEqual(profileChoices('h264', 'auto', 'lossless'), ['auto']);
assert.equal(changeCodec(losslessX264, 'av1').rateControl, 'crf');
assert.equal(changeAccelerator(losslessX264, 'amf').rateControl, 'crf');
assert.equal(countActiveFilters({ ...original, deinterlace: 'yadif', grayscale: true, cropBlackBars: true }), 3);
const originalContainer = changeContainer(nvenc, 'original');
assert.equal(originalContainer.container, 'original');
const webm = changeContainer(original, 'webm');
assert.equal(webm.codec, 'vp9');
assert.equal(webm.audioMode, 'opus');
assert.equal(webm.subtitleMode, 'text');
assert.equal(original.container, 'mkv', 'Changing a container must not mutate the source draft');
const mp4 = changeContainer(webm, 'mp4');
assert.equal(mp4.codec, 'h264');
assert.equal(mp4.audioMode, 'aac');
assert.equal(changeCodec(mp4, 'av1').preset, '6');
assert.equal(changeCodec(webm, 'vp9').quality, 30);
const file = (path, category = 'Video') => ({ path, category, name: path, sizeBytes: 10, sizeFormatted: '10 B' });
const merged = mergeVideoQueue([file('C:/A.mp4')], [file('c:/a.mp4'), file('C:/b.mp4'), file('C:/sound.wav', 'Audio')], 'windows');
assert.equal(merged.files.length, 2);
assert.equal(merged.unsupported, 1);
assert.equal(mergeVideoQueue([file('/A.mp4')], [file('/a.mp4')], 'linux').files.length, 2);
assert.equal(progressBelongsToRun('new-run', { operationId: 'old-run' }), false);
assert.equal(progressBelongsToRun(null, { operationId: 'old-run' }), false);
assert.equal(progressBelongsToRun('new-run', { operationId: 'new-run' }), true);
process.stdout.write('Transcoder options: compatible containers, immutable drafts, queue deduplication and stale progress verified.\n');
