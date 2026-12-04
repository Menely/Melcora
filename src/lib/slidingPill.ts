import type { Action } from "svelte/action";

export interface SlidingPillOptions {
  key: string | number | boolean;
  selector?: string;
  sliderClass?: string;
}

/**
 * Добавляет скользящий акцентный индикатор под активную вкладку внутри контейнера
 * (`segmented` или `tabs-strip`) без лишних обёрток и привязок к внешнему DOM.
 */
export const slidingPill: Action<HTMLElement, string | number | boolean | SlidingPillOptions> = (
  node,
  initialParam,
) => {
  const prefersReduced =
    typeof window !== "undefined" &&
    window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

  const opts = (param: string | number | boolean | SlidingPillOptions): SlidingPillOptions =>
    typeof param === "object" && param !== null ? param : { key: param };

  let current = opts(initialParam);
  const slider = document.createElement("span");
  slider.setAttribute("aria-hidden", "true");
  slider.className = current.sliderClass ?? "seg-slider";

  node.classList.add("has-slider");
  node.prepend(slider);

  let hasMeasured = false;

  const sync = (instant = false) => {
    const activeSelector = current.selector ?? ".seg-btn.active";
    const activeEl = node.querySelector<HTMLElement>(activeSelector);
    if (!activeEl) {
      slider.style.opacity = "0";
      return;
    }

    const hostRect = node.getBoundingClientRect();
    const elRect = activeEl.getBoundingClientRect();
    if (hostRect.width <= 0 || elRect.width <= 0) {
      slider.style.opacity = "0";
      return;
    }

    const borderLeft = Number.parseFloat(getComputedStyle(node).borderLeftWidth) || 0;
    const x = elRect.left - hostRect.left - borderLeft + node.scrollLeft;
    const width = elRect.width;

    if (!hasMeasured || instant || prefersReduced) {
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

  requestAnimationFrame(() => sync(true));
  if (typeof document !== "undefined" && "fonts" in document) {
    document.fonts.ready.then(() => sync(true)).catch(() => {});
  }

  const ro =
    typeof ResizeObserver !== "undefined"
      ? new ResizeObserver(() => sync(true))
      : null;
  ro?.observe(node);

  const mo =
    typeof MutationObserver !== "undefined"
      ? new MutationObserver(() => requestAnimationFrame(() => sync(false)))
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
      requestAnimationFrame(() => sync(false));
    },
    destroy() {
      ro?.disconnect();
      mo?.disconnect();
      slider.remove();
      node.classList.remove("has-slider");
    },
  };
};
