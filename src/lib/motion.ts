import autoAnimate from "@formkit/auto-animate";
import type { Action } from "svelte/action";

/**
 * Checks the OS reduced-motion preference (`prefers-reduced-motion`).
 */
export function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    Boolean(window.matchMedia?.("(prefers-reduced-motion: reduce)").matches)
  );
}

/**
 * Moves an array item from `fromIndex` to `toIndex` without mutating the source array.
 */
export function moveArrayItem<T>(items: readonly T[], fromIndex: number, toIndex: number): T[] {
  if (
    fromIndex === toIndex ||
    fromIndex < 0 ||
    toIndex < 0 ||
    fromIndex >= items.length ||
    toIndex >= items.length
  ) {
    return [...items];
  }
  const next = [...items];
  const [moved] = next.splice(fromIndex, 1);
  if (moved !== undefined) {
    next.splice(toIndex, 0, moved);
  }
  return next;
}

/**
 * Smoothly animates DOM list and queue changes via `@formkit/auto-animate`
 * while respecting the OS `prefers-reduced-motion` setting.
 */
export const animateList: Action<HTMLElement, { duration?: number; enabled?: boolean } | undefined> = (
  node,
  params,
) => {
  const prefersReduced = prefersReducedMotion();

  const controller = autoAnimate(node, {
    duration: prefersReduced ? 0 : (params?.duration ?? 260),
    easing: "cubic-bezier(0.22, 1, 0.36, 1)",
  });

  const syncState = (next?: { enabled?: boolean }) => {
    if (prefersReduced || next?.enabled === false) {
      controller.disable();
    } else {
      controller.enable();
    }
  };

  syncState(params);

  return {
    update(nextParams) {
      syncState(nextParams);
    },
    destroy() {
      if (controller.destroy) {
        controller.destroy();
      } else {
        controller.disable();
      }
    },
  };
};
