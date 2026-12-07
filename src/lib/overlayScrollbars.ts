import { createBar } from "./scrollbars/bar";
import { thumbGeometry } from "./scrollbars/geometry";

type Entry = { element: HTMLElement; bars: ReturnType<typeof createBar>[] };

/** One owner for overlay DOM, observers, frame scheduling and input cleanup. */
export function installOverlayScrollbars(): () => void {
  // Portals (select menus/context menus) also live directly under body.
  const root = document.body;
  const entries = new Map<HTMLElement, Entry>();
  const candidates = new Set<HTMLElement>();
  let frame = 0;
  let disposed = false;
  const resize = new ResizeObserver(schedule);
  function discover(node: Node) {
    if (!(node instanceof HTMLElement) || node.closest(".mel-overlay-scrollbar")) return;
    candidates.add(node);
    node.querySelectorAll("*").forEach(child => { if (child instanceof HTMLElement) candidates.add(child); });
  }
  function schedule() {
    if (!frame && !disposed) frame = requestAnimationFrame(update);
  }
  function measure(entry: Entry) {
    const element = entry.element;
    const rect = element.getBoundingClientRect();
    const style = getComputedStyle(element);
    let top = Math.max(0, rect.top);
    let bottom = Math.min(innerHeight, rect.bottom);
    let left = Math.max(0, rect.left);
    let right = Math.min(innerWidth, rect.right);
    for (let parent = element.parentElement; parent; parent = parent.parentElement) {
      const clipping = getComputedStyle(parent);
      const bounds = parent.getBoundingClientRect();
      if (/auto|scroll|hidden|clip/.test(clipping.overflowY)) {
        top = Math.max(top, bounds.top);
        bottom = Math.min(bottom, bounds.bottom);
      }
      if (/auto|scroll|hidden|clip/.test(clipping.overflowX)) {
        left = Math.max(left, bounds.left);
        right = Math.min(right, bounds.right);
      }
    }
    const visible = element.getClientRects().length > 0 && style.visibility !== "hidden" && bottom > top && right > left;
    return entry.bars.map((bar, axis) => {
      const vertical = axis === 0;
      const content = vertical ? element.scrollHeight : element.scrollWidth;
      const size = vertical ? element.clientHeight : element.clientWidth;
      const length = vertical ? rect.height : rect.width;
      const offset = vertical ? element.scrollTop : Math.abs(element.scrollLeft);
      const geometry = thumbGeometry(length, content, offset);
      return { bar, hidden: element.getAttribute("data-overlay-scrollbar") === "off" || !visible || !/auto|scroll/.test(vertical ? style.overflowY : style.overflowX) || content <= size + 1 || (vertical ? rect.right > right + 1 : rect.bottom > bottom + 1),
        clip: vertical ? `inset(${Math.max(0, top - rect.top)}px 0 ${Math.max(0, rect.bottom - bottom)}px 0)` : `inset(0 ${Math.max(0, rect.right - right)}px 0 ${Math.max(0, left - rect.left)}px)`,
        x: vertical ? rect.right - 8 : rect.left, y: vertical ? rect.top : rect.bottom - 8,
        width: vertical ? 8 : length, height: vertical ? length : 8,
        thumbWidth: vertical ? 4 : geometry.size, thumbHeight: vertical ? geometry.size : 4,
        transform: vertical ? `translateY(${geometry.position}px)` : `translateX(${geometry.position}px)` };
    });
  }
  function update() {
    frame = 0;
    if (disposed) return;
    // Read every layout value before creating, removing or styling any overlay DOM.
    const added = [...candidates].filter(element => element.isConnected && !entries.has(element) && element.getAttribute("data-overlay-scrollbar") !== "off"
      && /auto|scroll/.test(getComputedStyle(element).overflow));
    candidates.clear();
    const removed = [...entries.values()].filter(entry => !entry.element.isConnected);
    const measurements = [...entries.values()].filter(entry => entry.element.isConnected).flatMap(measure);
    for (const entry of removed) {
      resize.unobserve(entry.element);
      entry.bars.forEach(bar => bar.destroy());
      entries.delete(entry.element);
    }
    for (const item of measurements) {
      const { bar, thumb } = item.bar;
      bar.hidden = item.hidden;
      Object.assign(bar.style, { clipPath: item.clip, left: `${item.x}px`, top: `${item.y}px`, width: `${item.width}px`, height: `${item.height}px` });
      Object.assign(thumb.style, { width: `${item.thumbWidth}px`, height: `${item.thumbHeight}px`, transform: item.transform });
    }
    for (const element of added) {
      entries.set(element, { element, bars: [createBar(element, false), createBar(element, true)] });
      resize.observe(element);
    }
    if (added.length) schedule();
  }
  const mutations = new MutationObserver(records => {
    let changed = false;
    for (const record of records) {
      if (record.target instanceof HTMLElement && record.target.closest(".mel-overlay-scrollbar")) continue;
      const nodes = [...record.addedNodes, ...record.removedNodes];
      if (nodes.length && nodes.every(node => node instanceof HTMLElement && node.closest(".mel-overlay-scrollbar"))) continue;
      changed = true;
      if (record.target instanceof HTMLElement) candidates.add(record.target);
      for (const node of record.addedNodes) discover(node);
    }
    if (changed) schedule();
  });
  mutations.observe(root, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["class", "style", "hidden", "data-overlay-scrollbar"] });
  root.addEventListener("load", schedule, true);
  void document.fonts?.ready.then(schedule);
  document.addEventListener("scroll", schedule, true);
  window.addEventListener("resize", schedule);
  discover(root);
  schedule();
  return () => {
    if (disposed) return;
    disposed = true;
    cancelAnimationFrame(frame);
    mutations.disconnect();
    resize.disconnect();
    root.removeEventListener("load", schedule, true);
    document.removeEventListener("scroll", schedule, true);
    window.removeEventListener("resize", schedule);
    entries.forEach(entry => entry.bars.forEach(bar => bar.destroy()));
    entries.clear();
    candidates.clear();
  };
}
