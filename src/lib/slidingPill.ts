import { prefersReducedMotion } from "./motion";
import type { Action } from "svelte/action";

export interface SlidingPillOptions {
  key: string | number | boolean;
  selector?: string;
  sliderClass?: string;
}

/**
 * Добавляет скользящий акцентный индикатор под активную вкладку внутри контейнера
 * (`segmented` или `tabs-strip`) без лишних обёрток и искажений от CSS transform.
 */
export const slidingPill: Action<HTMLElement, string | number | boolean | SlidingPillOptions> = (
  node,
  initialParam,
) => {
  const opts = (param: string | number | boolean | SlidingPillOptions): SlidingPillOptions =>
    typeof param === "object" && param !== null ? param : { key: param };

  let current = opts(initialParam);
  const slider = document.createElement("span");
  slider.setAttribute("aria-hidden", "true");
  slider.className = current.sliderClass ?? "seg-slider";

  node.classList.add("has-slider");
  node.prepend(slider);

  let hasMeasured = false;
  let observedActiveEl: HTMLElement | null = null;
  let rafId = 0;

  const ro =
    typeof ResizeObserver !== "undefined"
      ? new ResizeObserver(() => sync(true))
      : null;
  ro?.observe(node);

  const sync = (instant = false) => {
    const activeSelector = current.selector ?? ".seg-btn.active";
    const activeEl = node.querySelector<HTMLElement>(activeSelector);
    if (!activeEl) {
      if (observedActiveEl) {
        ro?.unobserve(observedActiveEl);
        observedActiveEl = null;
      }
      slider.style.opacity = "0";
      return;
    }

    if (observedActiveEl !== activeEl) {
      if (observedActiveEl) ro?.unobserve(observedActiveEl);
      observedActiveEl = activeEl;
      ro?.observe(activeEl);
    }

    // offsetLeft/offsetWidth игнорируют CSS transform (scale/fly), поэтому позиция слайдера не сбивается.
    let x: number;
    let width: number;
    if (activeEl.offsetParent === node) {
      x = activeEl.offsetLeft - node.clientLeft;
      width = activeEl.offsetWidth;
    } else {
      const hostRect = node.getBoundingClientRect();
      const elRect = activeEl.getBoundingClientRect();
      if (hostRect.width <= 0 || elRect.width <= 0) {
        slider.style.opacity = "0";
        return;
      }
      const borderLeft = Number.parseFloat(getComputedStyle(node).borderLeftWidth) || 0;
      x = elRect.left - hostRect.left - borderLeft + node.scrollLeft;
      width = elRect.width;
    }

    if (width <= 0) {
      slider.style.opacity = "0";
      return;
    }

    if (!hasMeasured || instant || prefersReducedMotion()) {
      slider.style.transition = "none";
    } else {
      slider.style.transition = "";
    }

    slider.style.opacity = "1";
    slider.style.width = `${width}px`;
    slider.style.transform = `translateX(${x}px)`;

    if (!hasMeasured) {
      hasMeasured = true;
      requestAnimationFrame(() => {
        slider.style.transition = "";
      });
    }
  };

  const scheduleSync = (instant = false) => {
    if (rafId) cancelAnimationFrame(rafId);
    rafId = requestAnimationFrame(() => {
      rafId = 0;
      sync(instant);
    });
  };

  scheduleSync(true);
  if (typeof document !== "undefined" && "fonts" in document) {
    document.fonts.ready.then(() => sync(true)).catch(() => {});
  }

  const mo =
    typeof MutationObserver !== "undefined"
      ? new MutationObserver(() => scheduleSync(false))
      : null;
  mo?.observe(node, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: ["class"],
  });

  return {
    update(nextParam) {
      current = opts(nextParam);
      scheduleSync(false);
    },
    destroy() {
      if (rafId) cancelAnimationFrame(rafId);
      ro?.disconnect();
      mo?.disconnect();
      slider.remove();
      node.classList.remove("has-slider");
    },
  };
};
