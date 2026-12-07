import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import ts from 'typescript';
import { offsetFromPointer } from './geometry.ts';
class Element extends EventTarget {
  style = {}; children = []; capture = null; removed = false;
  append(node) { this.children.push(node); }
  setAttribute() {}
  remove() { this.removed = true; }
  setPointerCapture(id) { this.capture = id; }
  hasPointerCapture(id) { return this.capture === id; }
  releasePointerCapture() { this.capture = null; }
  getBoundingClientRect() { return { left: 10, top: 20, width: 8, height: this.children.length ? 120 : 24 }; }
}
const body = new Element();
globalThis.document = { body, createElement: () => new Element() };
globalThis.getComputedStyle = () => ({ direction: 'ltr' });
let source = readFileSync(new URL('./bar.ts', import.meta.url), 'utf8').replace(/^import .*;\r?\n/gm,'').replace('export function','function');
source = ts.transpileModule(source,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022}}).outputText.replace(/export \{\};?/g,'');
const createBar = new Function('offsetFromPointer',source+';return createBar;')(offsetFromPointer);
const scroller = { scrollHeight: 600, scrollWidth: 100, clientHeight: 120, scrollTop: 0, scrollLeft: 0, scrollBy(value) { this.lastWheel = value; } };
const {bar, thumb, destroy} = createBar(scroller, false);
assert.equal(body.children[0],bar); assert.equal(bar.children[0],thumb);
function pointer(type,y,button=0) { const event = new Event(type,{cancelable:true}); Object.assign(event,{clientX:10,clientY:y,pointerId:1,button}); bar.dispatchEvent(event); return event; }
pointer('pointerdown',80,2); assert.equal(scroller.scrollTop,0,'Ignore right click');
assert.equal(pointer('pointerdown',80).defaultPrevented,true);
assert.equal(scroller.scrollTop,240,'Track click centers thumb at pointer');
pointer('pointermove',500); assert.equal(scroller.scrollTop,480,'Dragging clamps to end');
pointer('pointerup',500); pointer('pointermove',20); assert.equal(scroller.scrollTop,480,'Released pointer cannot drag');
const wheel = new Event('wheel',{cancelable:true}); Object.assign(wheel,{deltaX:0,deltaY:2,deltaMode:1}); bar.dispatchEvent(wheel);
assert.deepEqual(scroller.lastWheel,{left:0,top:32}); assert.equal(wheel.defaultPrevented,true);
destroy(); assert.equal(bar.removed,true); pointer('pointerdown',20); assert.equal(scroller.scrollTop,480,'Destroy aborts every input handler');
console.log('Scrollbar input: jump, drag clamping, release, wheel units and handler cleanup passed.');
