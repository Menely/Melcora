import { readFile, writeFile, mkdir } from 'node:fs/promises';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';
import { flushSync } from 'svelte';
import assert from 'node:assert/strict';
const view = await readFile(new URL('../../src/views/TranscoderView.svelte', import.meta.url), 'utf8');
const script = view.slice(view.indexOf('<script lang="ts">') + 18, view.indexOf('</script>')).replace(/^\s*import .+;\s*$/gm, '').replace('$props()', 'props');
const stripHelpers = (code) =>
  code
    .replace(/^\s*import\b[\s\S]*?;\s*$/gm, '')
    .replace(/^\s*export\s*\{[\s\S]*?\};\s*$/gm, '')
    .replaceAll('export ', '');
const batchHelpers = stripHelpers(await readFile(new URL('../../src/lib/batchProgress.ts', import.meta.url), 'utf8'));
const helpers = `${batchHelpers}\n${stripHelpers(await readFile(new URL('../../src/lib/transcoder.ts', import.meta.url), 'utf8'))}`;
const source = `import {untrack} from 'svelte';
${helpers}
export function createHarness(deps){
const {api,events,props}=deps;const normalizePathKey=(path,os)=>os==='windows'?path.toLowerCase():path;
const t=(key)=>key;const mergeSettingsDraft=(_p,incoming,draft)=>incoming??draft;const pickFilesDialog=async()=>[];const pickDirectoryDialog=async()=>null;
let unmount=()=>{};const onMount=fn=>{unmount=fn()};
let controller;const stop=$effect.root(()=>{${script}
controller={addPaths,start,control,receiveProgress,configure:patch=>{options={...options,...patch}},dispose:()=>unmount(),snapshot:()=>({files,statuses,activeOperation,paused,controlling,message,progress,completed,total})};});return {...controller,dispose:()=>{controller.dispose();stop()}};}
`;
const plain = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } }).outputText;
await mkdir(new URL('../../tmp/remediation/', import.meta.url), { recursive: true });
const output = new URL('../../tmp/remediation/transcoder-lifecycle.mjs', import.meta.url);
await writeFile(output, compileModule(plain, {filename: 'transcoder.svelte.js', generate: 'client'}).js.code);
const { createHarness } = await import(output.href + '?run=' + Date.now());
const requests=[];let resolvePause;let cancelCalls=0;
const file=path=>({path,name:path,category:'Video',sizeBytes:10,sizeFormatted:'10 B'});
const api={scanPathsForFiles:async paths=>paths.map(file),startTranscoding:(paths,options,id)=>new Promise(resolve=>requests.push({paths,id,resolve})),pauseOperation:()=>new Promise(resolve=>{resolvePause=resolve}),resumeOperation:async()=>true,cancelOperation:async()=>{cancelCalls++;return true}};
const harness=createHarness({api,events:{onTranscodingProgress:async()=>()=>{}},props:{}});
await Promise.resolve();flushSync();
await harness.addPaths(['A.mp4','B.mp4']);flushSync();
assert.equal(harness.snapshot().files.length,2);
harness.configure({saveAlongsideOriginal:true});const ready=harness;
const first=ready.start();await Promise.resolve();flushSync();
assert.equal(requests.length,1);
const old=requests[0];
ready.receiveProgress({operationId:'obsolete',progress:{InputFilePath:'A.mp4',PercentComplete:90,OverallPercent:90,CompletedJobs:0,FileName:'A.mp4'}});
assert.equal(ready.snapshot().progress,0,'Stale progress must not update a new run');
const pause=ready.control('pause');
old.resolve([{InputFilePath:'A.mp4',IsSuccess:true,OutputFilePath:'A_transcoded.mkv',ErrorMessage:null},{InputFilePath:'B.mp4',IsSuccess:true,OutputFilePath:'B_transcoded.mkv',ErrorMessage:null}]);await first;flushSync();
const second=ready.start();await Promise.resolve();flushSync();
resolvePause(true);await pause;flushSync();
assert.equal(ready.snapshot().paused,false,'Late pause response must not pause the next run');
await ready.control('cancel');requests[1].resolve([{InputFilePath:'A.mp4',IsSuccess:true,OutputFilePath:'A_transcoded_1.mkv',ErrorMessage:null}]);await second;flushSync();
assert.equal(ready.snapshot().statuses['a.mp4'].state,'success','Published results survive cancellation');
assert.equal(ready.snapshot().statuses['b.mp4'].state,'error','Unfinished jobs are not reported as successful');
assert.equal(ready.snapshot().message,'transcoder.cancelled');
assert.equal(cancelCalls,1);
ready.dispose();
process.stdout.write('Transcoder lifecycle: stale progress/control replies and partial cancellation results verified.\n');
