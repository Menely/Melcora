/** Possible per-file execution states displayed in tool queues. */
export type QueueItemState = "pending" | "running" | "success" | "error";

/** Aggregated queue counters whose sum always equals `total`. */
export interface QueueStatusCounts {
  total: number;
  running: number;
  pending: number;
  done: number;
  failed: number;
}

/**
 * Counts files by execution state for the given queue paths.
 * Files without an explicit status entry are counted as `pending`.
 */
export function computeQueueStatusCounts(
  paths: readonly string[],
  statuses: Readonly<Record<string, { state: QueueItemState } | undefined>>,
  normalizeKey: (path: string) => string,
): QueueStatusCounts {
  let running = 0;
  let pending = 0;
  let done = 0;
  let failed = 0;

  for (const path of paths) {
    const state = statuses[normalizeKey(path)]?.state;
    if (state === "running") running += 1;
    else if (state === "success") done += 1;
    else if (state === "error") failed += 1;
    else pending += 1;
  }

  return {
    total: paths.length,
    running,
    pending,
    done,
    failed,
  };
}
