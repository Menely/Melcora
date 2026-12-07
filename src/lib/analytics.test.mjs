import assert from "node:assert/strict";
import { readFile, writeFile, mkdir } from "node:fs/promises";
import ts from "typescript";
import { compile } from "svelte/compiler";
import { render } from "svelte/server";
const componentFile = new URL("../views/AnalyticsView.svelte", import.meta.url);
const scratch = new URL("../../tmp/analytics-review/", import.meta.url);
await mkdir(scratch, { recursive: true });
{
const source = await readFile(componentFile,'utf8');
const from = source.indexOf('  function metricValue(');
const to = source.indexOf('  function formatAxisTick(',from);
const code = ts.transpileModule(source.slice(from,to),{compilerOptions:{target:ts.ScriptTarget.ES2022}}).outputText;
const metricValue = new Function(code+';return metricValue;')();
const day={Date:'2026-12-07',Files:0,Launches:1,Bytes:100,Seconds:1};
assert.ok(metricValue(day,'bytes')>0,'A completed 100-byte result must remain visible as activity');
assert.ok(metricValue(day,'minutes')>0,'One recorded second must not disappear');
console.log('Sub-unit byte/time activity preserved.');
}

{
let source=await readFile(componentFile,'utf8');
source=source.replace(/import SvgIcon[^;]+;/,'const SvgIcon = () => {};')
 .replace(/import \{[\s\S]*?\} from "\.\.\/lib\/i18n\/index\.svelte";/,`const t=(key: string, values?: Record<string, unknown>)=>key+JSON.stringify(values??{}); const getLocale=()=> 'en'; const localizeToolTitle=(tag:string)=>tag; const formatBytesLocalized=(value:number)=>String(value); const formatSecondsLocalized=(value:number)=>String(value); type TranslationKey=string;`)
 .replace(/import \{ categoryAccent[^;]+;/,`const categoryAccent=()=>''; const formatTicksAsDuration=(value:number)=>String(value);`)
 .replace(/import \{ slidingPill[^;]+;/,'const slidingPill = () => {};');
// Keep lifecycle semantics: SSR never starts component timers.
source=source.replace('<script lang="ts">', '<script lang="ts">\nimport { onMount } from "svelte"; const SvgIcon = () => {};');
await writeFile(new URL('compiled.mjs', scratch),compile(source,{filename:'AnalyticsView.svelte',generate:'server'}).js.code);
const {default:Analytics}=await import(new URL('compiled.mjs?test='+Date.now(), scratch).href);
const base={TotalProcessedFiles:0,TotalProcessedBytes:0,TotalToolLaunches:1,TotalTimeInAppTicks:0,TotalConversions:0,TotalExtractions:0,TotalDownloads:0,TotalSuccessJobs:0,TotalFailedJobs:0,SessionCount:1,FirstSeenDate:'2026-12-07',ToolLaunchesByTag:{},FilesByCategory:{},DailyActivity:[]};
const today=new Date().toISOString().slice(0,10);
const empty=render(Analytics,{props:{statistics:base}}).body;
assert.ok(empty.includes('first-use'));assert.ok(!empty.includes('timeline-svg'));
const launches=render(Analytics,{props:{statistics:{...base,DailyActivity:[{Date:today,Launches:2,Files:0,Bytes:0,Seconds:0}]}}}).body;
assert.ok(launches.includes('timeline-svg'),'Launch-only history accessible');assert.ok(launches.includes('first-use'));
const populated=render(Analytics,{props:{statistics:{...base,TotalProcessedFiles:1,TotalProcessedBytes:100,TotalSuccessJobs:1,DailyActivity:[{Date:today,Launches:0,Files:1,Bytes:100,Seconds:1}],ToolLaunchesByTag:Object.fromEntries(Array.from({length:8},(_,i)=>['tool'+i,1]))}}}).body;
assert.ok(populated.includes('100%'));assert.ok(!populated.includes('first-use'));assert.ok(populated.includes('13%'));assert.ok(!populated.includes('14%'));
console.log('Analytics rendering: empty, launch-only, completed jobs and top-seven denominator passed.');
}

{
const source=await readFile(componentFile,'utf8');
const body=source.slice(source.indexOf('  async function handleConfirmReset()'),source.indexOf('</script>'));
const js=ts.transpileModule(body,{compilerOptions:{target:ts.ScriptTarget.ES2022}}).outputText;
const factory=new Function('onReset','t',`let resetting=false,confirmReset=true,resetError='',disposed=false;${js};return {reset:handleConfirmReset,dispose:()=>disposed=true,state:()=>({resetting,confirmReset,resetError})}`);
let finish;let calls=0;
const model=factory(()=>{calls++;return new Promise(resolve=>finish=resolve)},(key)=>key);
const first=model.reset();await model.reset();assert.equal(calls,1,'Duplicate reset does not start twice');
model.dispose();finish();await first;assert.equal(model.state().confirmReset,true,'Late success does not mutate unmounted view');
let reject;
const failing=factory(()=>new Promise((_,no)=>reject=no),key=>key);
const rejected=failing.reset();reject(Error('disk error'));await rejected;
assert.equal(failing.state().confirmReset,true);assert.equal(failing.state().resetError,'analytics.resetFailed');assert.equal(failing.state().resetting,false);
console.log('Analytics reset: duplicate clicks, rejection and late completion passed.');
}
