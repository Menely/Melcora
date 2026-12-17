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

export type QueueSummaryKind = "idle" | "ready" | "running" | "paused" | "success" | "error";

/**
 * Derives high-level tool status badge kind from runtime state and per-file queue counters.
 * Returns `"success"` only when every queued file is finished without failures, so adding
 * new files after a finished batch transitions back to `"ready"`.
 */
export function resolveQueueSummaryKind(params: {
  running: boolean;
  paused: boolean;
  hasErrors: boolean;
  counts: QueueStatusCounts;
  readyCheck?: boolean;
}): QueueSummaryKind {
  if (params.running && params.paused) return "paused";
  if (params.running) return "running";
  if (params.hasErrors) return "error";
  if (
    params.counts.total > 0 &&
    params.counts.done === params.counts.total &&
    params.counts.failed === 0
  ) {
    return "success";
  }
  if (params.counts.total > 0 && (params.readyCheck ?? true)) return "ready";
  return "idle";
}
