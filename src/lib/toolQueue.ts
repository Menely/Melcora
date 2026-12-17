import { normalizePathKey } from "./ipc";
import type { FileCategory, ScannedFileEntry } from "./types";

/** Extracts the parent directory path across Windows, macOS, and Linux separators. */
export function parentDirectoryOf(filePath: string): string {
  const slash = Math.max(filePath.lastIndexOf("\\"), filePath.lastIndexOf("/"));
  if (slash < 0) return "";
  if (slash === 0) return filePath.slice(0, 1);
  if (slash === 2 && filePath[1] === ":") return filePath.slice(0, 3);
  return filePath.slice(0, slash);
}

/** Returns true when keyboard/clipboard events originate inside an editable element. */
export function isTextInputTarget(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el) return false;
  if (el.isContentEditable) return true;
  return /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName);
}

/** Splits newline-separated clipboard paths and trims optional wrapping quotes. */
export function parseClipboardPaths(text: string | null | undefined): string[] {
  if (!text) return [];
  return text
    .split(/\r?\n/)
    .map((line) => line.trim().replace(/^"(.*)"$/, "$1"))
    .filter(Boolean);
}

/** Deduplicates incoming scanned files and optionally restricts accepted file categories. */
export function mergeScannedQueue(
  current: readonly ScannedFileEntry[],
  incoming: readonly ScannedFileEntry[],
  osFamily: string,
  allowedCategories?: readonly FileCategory[],
): { files: ScannedFileEntry[]; added: ScannedFileEntry[]; unsupported: number } {
  const present = new Set(current.map((file) => normalizePathKey(file.path, osFamily)));
  const files = [...current];
  const added: ScannedFileEntry[] = [];
  let unsupported = 0;

  for (const file of incoming) {
    if (allowedCategories && !allowedCategories.includes(file.category)) {
      unsupported++;
      continue;
    }
    const pathKey = normalizePathKey(file.path, osFamily);
    if (present.has(pathKey)) continue;
    present.add(pathKey);
    files.push(file);
    added.push(file);
  }

  return { files, added, unsupported };
}

/** Moves an item from `fromPath` to `toPath` in an immutable array copy. */
export function reorderQueueByPath<T>(
  items: readonly T[],
  getPath: (item: T) => string,
  fromPath: string,
  toPath: string,
): T[] | null {
  if (fromPath === toPath) return null;
  const next = [...items];
  const from = next.findIndex((item) => getPath(item) === fromPath);
  const to = next.findIndex((item) => getPath(item) === toPath);
  if (from < 0 || to < 0) return null;
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

/**
 * Resolves automatic output directory filling from the first queued file:
 * fills when the queue was previously empty (and not manually edited) or when the field is blank.
 */
export function resolveAutoOutputDirectory(params: {
  firstFilePath?: string;
  currentOutputDir: string;
  manualOutputDir: boolean;
  wasEmpty: boolean;
}): string | null {
  if (!params.firstFilePath) return null;
  if ((params.wasEmpty && !params.manualOutputDir) || !params.currentOutputDir.trim()) {
    const dir = parentDirectoryOf(params.firstFilePath);
    return dir || null;
  }
  return null;
}

/**
 * Computes updated multi-selection state (`selectedPaths`, `selectionAnchorKey`) for a queue or
 * tree row click with Shift range and Ctrl/Cmd toggle modifiers.
 */
export function computeSelectionClick<T>(params: {
  items: readonly T[];
  getPath: (item: T) => string;
  clickedPath: string;
  currentSelected: readonly string[];
  selectionAnchorKey: string | null;
  osFamily: string;
  shiftKey: boolean;
  primaryModKey: boolean;
}): { selectedPaths: string[]; selectionAnchorKey: string | null } | null {
  const key = normalizePathKey(params.clickedPath, params.osFamily);
  const currentIdx = params.items.findIndex((item) => params.getPath(item) === params.clickedPath);
  if (currentIdx < 0) return null;

  const selectedKeys = new Set(
    params.currentSelected.map((path) => normalizePathKey(path, params.osFamily)),
  );

  if (params.shiftKey && params.selectionAnchorKey) {
    const anchorIdx = params.items.findIndex(
      (item) => normalizePathKey(params.getPath(item), params.osFamily) === params.selectionAnchorKey,
    );
    if (anchorIdx >= 0) {
      const from = Math.min(anchorIdx, currentIdx);
      const to = Math.max(anchorIdx, currentIdx);
      const rangePaths = params.items.slice(from, to + 1).map(params.getPath);
      if (params.primaryModKey) {
        const merged = [...params.currentSelected];
        for (const path of rangePaths) {
          const pathKey = normalizePathKey(path, params.osFamily);
          if (!selectedKeys.has(pathKey)) {
            selectedKeys.add(pathKey);
            merged.push(path);
          }
        }
        return { selectedPaths: merged, selectionAnchorKey: params.selectionAnchorKey };
      }
      return { selectedPaths: rangePaths, selectionAnchorKey: params.selectionAnchorKey };
    }
  }

  if (params.primaryModKey) {
    const selectedPaths = selectedKeys.has(key)
      ? params.currentSelected.filter((path) => normalizePathKey(path, params.osFamily) !== key)
      : [...params.currentSelected, params.clickedPath];
    return { selectedPaths, selectionAnchorKey: key };
  }

  if (params.currentSelected.length === 1 && selectedKeys.has(key)) {
    return { selectedPaths: [], selectionAnchorKey: null };
  }
  return { selectedPaths: [params.clickedPath], selectionAnchorKey: key };
}

/** Attaches throttled pointer drag-to-reorder listeners and returns a deterministic cleanup handle. */
export function beginQueuePointerDrag(options: {
  startEvent: PointerEvent;
  itemPath: string;
  canDrag: boolean;
  onDragStart: () => void;
  onSwap: (fromPath: string, overPath: string) => void;
  onClickWithoutDrag: (endEvent: PointerEvent) => void;
  onEndOrCancel: () => void;
}): () => void {
  if (typeof window === "undefined") {
    return () => {};
  }

  const startX = options.startEvent.clientX;
  const startY = options.startEvent.clientY;
  let activated = false;
  let lastSwapAt = 0;

  const cleanup = () => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onEnd);
    window.removeEventListener("pointercancel", onEnd);
    window.removeEventListener("blur", onCancel);
    options.onEndOrCancel();
  };

  const onMove = (moveEvent: PointerEvent) => {
    if ((moveEvent.buttons & 1) === 0) {
      cleanup();
      return;
    }
    if (!activated) {
      if (!options.canDrag) return;
      if (Math.hypot(moveEvent.clientX - startX, moveEvent.clientY - startY) < 6) return;
      activated = true;
      options.onDragStart();
    }

    const now = performance.now();
    if (now - lastSwapAt < 85 || typeof document === "undefined") return;
    const el = document.elementFromPoint(moveEvent.clientX, moveEvent.clientY);
    const overPath = el?.closest<HTMLElement>("[data-file-path]")?.dataset.filePath;
    if (overPath && overPath !== options.itemPath) {
      lastSwapAt = now;
      options.onSwap(options.itemPath, overPath);
    }
  };

  const onEnd = (endEvent: PointerEvent) => {
    const wasDrag = activated;
    cleanup();
    if (!wasDrag && endEvent.type === "pointerup" && endEvent.button === 0) {
      options.onClickWithoutDrag(endEvent);
    }
  };

  const onCancel = () => cleanup();

  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onEnd);
  window.addEventListener("pointercancel", onEnd);
  window.addEventListener("blur", onCancel);
  return cleanup;
}
