/** Shared positioning and outside-interaction dismissal helpers for floating menus and popovers. */

export interface FloatingPoint {
  x: number;
  y: number;
}

export interface RectSize {
  width: number;
  height: number;
}

export interface ViewportSize {
  width: number;
  height: number;
}

export interface DropdownPlacement {
  openUp: boolean;
  left: number;
  top?: number;
  bottom?: number;
  maxHeight: number;
}

export interface FloatingDismissOptions {
  isOpen: () => boolean;
  getElements: () => readonly (HTMLElement | null | undefined)[];
  onClose: () => void;
  /** Optional menu root where internal scroll events should not close the popup. */
  getScrollContainer?: () => HTMLElement | null | undefined;
}

function defaultViewport(): ViewportSize {
  if (typeof window === "undefined") {
    return { width: 1280, height: 800 };
  }
  return { width: window.innerWidth, height: window.innerHeight };
}

/** Clamps a floating context menu coordinate so it stays inside the viewport with `pad` margin. */
export function clampFloatingPosition(
  anchor: FloatingPoint,
  menuSize: RectSize,
  viewport: ViewportSize = defaultViewport(),
  pad = 8,
): FloatingPoint {
  const maxX = Math.max(pad, viewport.width - menuSize.width - pad);
  const maxY = Math.max(pad, viewport.height - menuSize.height - pad);
  return {
    x: Math.min(Math.max(pad, anchor.x), maxX),
    y: Math.min(Math.max(pad, anchor.y), maxY),
  };
}

/** Computes above/below placement and clamped coordinates for trigger-anchored popovers and selects. */
export function computeAnchoredPlacement(
  triggerRect: Pick<DOMRect, "left" | "top" | "bottom">,
  itemCount: number,
  options: {
    pad?: number;
    gap?: number;
    rowHeight?: number;
    extraHeight?: number;
    minHeight?: number;
    maxHeight?: number;
    estimatedWidth?: number;
    viewport?: ViewportSize;
  } = {},
): DropdownPlacement {
  const pad = options.pad ?? 8;
  const gap = options.gap ?? 4;
  const rowHeight = options.rowHeight ?? 32;
  const extraHeight = options.extraHeight ?? 12;
  const minHeight = options.minHeight ?? 120;
  const capHeight = options.maxHeight ?? 320;
  const estWidth = options.estimatedWidth ?? 180;
  const viewport = options.viewport ?? defaultViewport();

  const spaceBelow = viewport.height - triggerRect.bottom - pad;
  const spaceAbove = triggerRect.top - pad;
  const estHeight = Math.min(capHeight, itemCount * rowHeight + extraHeight);
  const openUp = spaceBelow < estHeight && spaceAbove > spaceBelow;
  const maxHeight = Math.max(minHeight, Math.min(capHeight, (openUp ? spaceAbove : spaceBelow) - gap));
  const left = Math.min(Math.max(pad, triggerRect.left), Math.max(pad, viewport.width - estWidth - pad));

  if (openUp) {
    return {
      openUp: true,
      left,
      bottom: viewport.height - triggerRect.top + gap,
      maxHeight,
    };
  }
  return {
    openUp: false,
    left,
    top: triggerRect.bottom + gap,
    maxHeight,
  };
}

/** Closes floating popups on outside pointerdown, external scroll, resize, blur, or Escape. */
export function bindFloatingDismiss(options: FloatingDismissOptions): () => void {
  if (typeof window === "undefined") {
    return () => {};
  }

  const onPointerDown = (event: PointerEvent) => {
    if (!options.isOpen()) return;
    const target = event.target as Node | null;
    if (!target) return;
    const inside = options.getElements().some((el) => Boolean(el && el.contains(target)));
    if (!inside) options.onClose();
  };

  const onScroll = (event: Event) => {
    if (!options.isOpen()) return;
    const scrollContainer = options.getScrollContainer?.();
    const target = event.target as Node | null;
    if (scrollContainer && target && scrollContainer.contains(target)) return;
    options.onClose();
  };

  const onCloseEvent = () => {
    if (options.isOpen()) options.onClose();
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Escape" && options.isOpen()) {
      event.preventDefault();
      event.stopPropagation();
      options.onClose();
    }
  };

  window.addEventListener("pointerdown", onPointerDown);
  window.addEventListener("scroll", onScroll, true);
  window.addEventListener("resize", onCloseEvent);
  window.addEventListener("blur", onCloseEvent);
  window.addEventListener("keydown", onKeyDown);

  return () => {
    window.removeEventListener("pointerdown", onPointerDown);
    window.removeEventListener("scroll", onScroll, true);
    window.removeEventListener("resize", onCloseEvent);
    window.removeEventListener("blur", onCloseEvent);
    window.removeEventListener("keydown", onKeyDown);
  };
}
