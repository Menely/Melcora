import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import ts from 'typescript';
import {createSettingsWriteQueue} from './settingsEditor.ts';
const source=await readFile(new URL('../views/SettingsView.svelte',import.meta.url),'utf8');
function method(name) {const start=source.indexOf(`  async function ${name}(`);if(start<0)return '';const end=source.indexOf('\n  }',start)+4;return source.slice(start,end);}
function editor(api) {
 const code=`let disposed=false,authRevision=0,authLoaded=false,authLoading=false,authLoadError='';let authPresets=[],selectedPresetIdx=-1,newName='New',newUrl='https://example.com',newLogin='new',newPassword='secret',deletedBackup=null;const authWrites=queue;const t=(key,values)=>key;const setStatus=()=>{};${['loadAuth','persistAuth','addPreset','removePreset','undoRemovePreset'].map(method).join('\n')}
return {addPreset,persistAuth,removePreset,undoRemovePreset,loadAuth:typeof loadAuth==='function'?loadAuth:null,dispose:()=>disposed=true,state:()=>({authLoaded,authLoading,authLoadError,authPresets,selectedPresetIdx,newName})};`;
 return new Function('api','queue',ts.transpileModule(code,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.None}}).outputText)(api,createSettingsWriteQueue());
}
const writes=[];let resolveRead;
const model=editor({getAuthState:()=>new Promise(r=>resolveRead=r),saveAuthState:async value=>writes.push(value)});
await model.addPreset();await model.removePreset(0);await model.undoRemovePreset();await model.persistAuth();assert.equal(writes.length,0,'Auth mutations before a successful initial read must never overwrite stored presets');assert.equal(model.state().newName,'New');
const loading=model.loadAuth();assert.equal(model.state().authLoading,true);await model.addPreset();assert.equal(writes.length,0);resolveRead({presets:[{Name:'Existing',Url:'https://existing.example',Login:'old',Password:'encrypted'}],selectedIndex:0});await loading;assert.equal(model.state().authLoaded,true);await model.addPreset();assert.equal(writes[0].presets.length,2);assert.equal(writes[0].presets[0].Name,'Existing');
let attempt=0;const failedWrites=[];const retry=editor({getAuthState:async()=>{if(++attempt===1)throw Error('read failed');return {presets:[],selectedIndex:-1};},saveAuthState:async value=>failedWrites.push(value)});
await retry.loadAuth();assert.equal(retry.state().authLoaded,false);assert.ok(retry.state().authLoadError);await retry.addPreset();assert.equal(failedWrites.length,0);await retry.loadAuth();assert.equal(retry.state().authLoaded,true);await retry.addPreset();assert.equal(failedWrites.length,1);
let finishRead;const closedWrites=[];const closed=editor({getAuthState:()=>new Promise(resolve=>finishRead=resolve),saveAuthState:async value=>closedWrites.push(value)});
const pendingRead=closed.loadAuth();closed.dispose();finishRead({presets:[{Name:'Late'}],selectedIndex:0});await pendingRead;assert.equal(closed.state().authLoaded,false);assert.equal(closed.state().authPresets.length,0);await closed.addPreset();assert.equal(closedWrites.length,0);
process.stdout.write('Settings auth: initial reads gate all writes; existing presets survive; failures stay read-only and retry enables editing.\n');
