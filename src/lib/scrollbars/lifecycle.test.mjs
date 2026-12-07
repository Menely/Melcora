import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import ts from 'typescript';
import { thumbGeometry } from './geometry.ts';
// Exercise the real controller against a small deterministic DOM adapter.
// This verifies lifetime and scheduling; native layout is a separate manual check.
let phases = [], frames = new Map(), frameId = 0;
const writeStyle = () => new Proxy({}, { set(target, key, value) { phases.push('write'); target[key] = value; return true; } });
class Element extends EventTarget {
  isConnected = true; children = []; parentElement = null; className = '';
  overflowX = 'visible'; overflowY = 'visible'; scrollTop = 0; scrollLeft = 0;
  clientHeight = 120; clientWidth = 100; scrollHeight = 600; scrollWidth = 100;
  getAttribute(name) { return name === "data-overlay-scrollbar" && this.excluded ? "off" : null; }
  closest() { return this.className === 'mel-overlay-scrollbar' ? this : null; }
  querySelectorAll() { return this.children.flatMap(child => [child, ...child.querySelectorAll()]); }
  getBoundingClientRect() { phases.push('read'); return {top: 0,left: 0,bottom: 120,right: 100,height: 120,width: 100}; }
  getClientRects() { phases.push('read'); return [{}]; }
}
const root = new Element(), app = new Element(), content = new Element();
root.children = [app]; app.parentElement = root; app.children = [content]; content.parentElement = app; content.overflowY = 'auto';
globalThis.HTMLElement = Element;
globalThis.innerHeight = 800; globalThis.innerWidth = 1200;
globalThis.document = Object.assign(new EventTarget(), { getElementById: () => app, body: root });
globalThis.window = new EventTarget();
globalThis.getComputedStyle = element => { phases.push('read'); return { overflow: `${element.overflowX} ${element.overflowY}`, overflowX: element.overflowX, overflowY: element.overflowY, visibility: 'visible' }; };
globalThis.requestAnimationFrame = callback => { frames.set(++frameId, callback); return frameId; };
globalThis.cancelAnimationFrame = id => frames.delete(id);
let resize, mutations;
globalThis.ResizeObserver = class { observed = new Set(); constructor(callback) { resize = this; this.callback = callback; } observe(node) { this.observed.add(node); } unobserve(node) { this.observed.delete(node); } disconnect() { this.observed.clear(); this.closed = true; } };
globalThis.MutationObserver = class { constructor(callback) { mutations = this; this.callback = callback; } observe(node) { this.observed = node; } disconnect() { this.closed = true; } };
let created = 0, destroyed = 0;
const bars = [];
const createBar = () => {
  created++;
  const bar = { style: writeStyle(), set hidden(value) { phases.push('write'); this.isHidden = value; } };
  const item = { bar, thumb: { style: writeStyle() }, destroy() { destroyed++; } };
  bars.push(item); return item;
};
let source = readFileSync(new URL('../overlayScrollbars.ts', import.meta.url), 'utf8').replace(/^import .*;\r?\n/gm, '').replace('export function', 'function');
source = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } }).outputText.replace(/export \{\};?/g, '');
const install = new Function('createBar', 'thumbGeometry', source+';return installOverlayScrollbars;')(createBar, thumbGeometry);
function flush() {
  const pending = [...frames.values()]; frames.clear(); phases = [];
  pending.forEach(callback => callback());
  const firstWrite = phases.indexOf('write');
  assert.ok(firstWrite < 0 || !phases.slice(firstWrite).includes('read'), 'All layout reads precede overlay writes');
}
const tabs = new Element(); tabs.overflowX = 'auto'; tabs.excluded = true; root.children.push(tabs);
const dispose = install(); assert.equal(frames.size, 1);
assert.equal(mutations.observed, document.body, 'Observe body, including portal hosts outside #app');
flush(); assert.equal(created, 2); assert.equal(resize.observed.size, 1);
flush(); assert.equal(frames.size, 0, 'No frame loop while idle'); assert.equal(bars[0].bar.isHidden, false); assert.equal(bars[1].bar.isHidden, true);
for (let i=0; i<100; i++) mutations.callback([{ target: content, removedNodes: [], addedNodes: [] }]);
assert.equal(frames.size, 1, 'Mutation bursts coalesce'); flush();
content.overflowY = 'hidden'; mutations.callback([{target: content, removedNodes: [], addedNodes: []}]); flush();
assert.equal(bars[0].bar.isHidden, true, 'An element that stops scrolling loses its overlay');
content.isConnected = false; mutations.callback([{target: root, removedNodes: [], addedNodes: []}]); flush();
assert.equal(destroyed, 2); assert.equal(resize.observed.size, 0);
content.isConnected = true; content.overflowY = 'auto'; mutations.callback([{target: root, removedNodes: [], addedNodes: [content]}]); flush(); flush();
assert.equal(created, 4);
const ownOverlay = new Element(); ownOverlay.className = 'mel-overlay-scrollbar';
mutations.callback([{target: root, addedNodes: [ownOverlay], removedNodes: []}]);
mutations.callback([{target: ownOverlay, addedNodes: [], removedNodes: []}]);
assert.equal(frames.size, 0, 'Own overlay DOM mutations cannot create a frame loop');
// A portalled menu is a direct child of body, outside the app subtree.
const menu = new Element(); menu.parentElement = root; menu.overflowY = 'auto';
mutations.callback([{target: root, addedNodes: [menu], removedNodes: []}]); flush(); flush();
assert.equal(created, 6, 'Portalled scroll containers receive overlays');
root.dispatchEvent(new Event('load')); assert.equal(frames.size, 1, 'Loaded media refreshes overflow');
dispose(); dispose(); assert.equal(destroyed, 6); assert.equal(resize.closed, true); assert.equal(mutations.closed, true); assert.equal(frames.size, 0);
document.dispatchEvent(new Event('scroll')); window.dispatchEvent(new Event('resize')); root.dispatchEvent(new Event('load'));
mutations.callback([]); resize.callback(); assert.equal(frames.size, 0, 'Disposal prevents late work');
console.log('Scrollbar controller: batched layout, idle scheduling, mutation coalescing, media load, removal and disposal passed.');
