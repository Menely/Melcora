import { offsetFromPointer } from "./geometry";

/** Owns the DOM and input lifetime of one overlay thumb. */
export function createBar(element: HTMLElement, horizontal: boolean) {
  const bar = document.createElement("div");
  const thumb = document.createElement("div");
  const events = new AbortController();
  bar.className = "mel-overlay-scrollbar";
  bar.setAttribute("aria-hidden", "true");
  bar.hidden = true;
  thumb.style.margin = horizontal ? "2px 0" : "0 2px";
  bar.append(thumb);
  document.body.append(bar);
  let grab: number | null = null;
  const writeOffset = (event: PointerEvent) => {
    const rect = bar.getBoundingClientRect();
    const length = horizontal ? rect.width : rect.height;
    const content = horizontal ? element.scrollWidth : element.scrollHeight;
    const pointer = horizontal ? event.clientX - rect.left : event.clientY - rect.top;
    const offset = offsetFromPointer(pointer, grab ?? 0, length, content);
    if (horizontal) element.scrollLeft = getComputedStyle(element).direction === "rtl" ? -offset : offset;
    else element.scrollTop = offset;
  };
  bar.addEventListener("wheel", (event) => {
    event.preventDefault();
    const factor = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? element.clientHeight : 1;
    element.scrollBy({ left: event.deltaX * factor, top: event.deltaY * factor });
  }, { passive: false, signal: events.signal });
  bar.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const rect = thumb.getBoundingClientRect();
    grab = event.target === thumb
      ? (horizontal ? event.clientX - rect.left : event.clientY - rect.top)
      : (horizontal ? rect.width : rect.height) / 2;
    bar.setPointerCapture(event.pointerId);
    writeOffset(event);
  }, { signal: events.signal });
  bar.addEventListener("pointermove", event => {
    if (grab !== null) writeOffset(event);
  }, { signal: events.signal });
  bar.addEventListener("pointerup", event => {
    if (bar.hasPointerCapture(event.pointerId)) bar.releasePointerCapture(event.pointerId);
    grab = null;
  }, { signal: events.signal });
  bar.addEventListener("lostpointercapture", () => { grab = null; }, { signal: events.signal });
  bar.addEventListener("pointercancel", () => { grab = null; }, { signal: events.signal });
  return {
    bar,
    thumb,
    destroy() {
      events.abort();
      grab = null;
      bar.remove();
    },
  };
}
