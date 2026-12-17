import { elapsedActiveSeconds, estimateRemainingSeconds, formatDurationClock } from "./batchProgress";

/** Mutable pause-aware batch timer and smoothed ETA calculator shared across tools. */
export class BatchRunClock {
  private startedAtMs = 0;
  private pausedMsAccumulated = 0;
  private pauseStartedAtMs = 0;
  private lastEtaSeconds: number | null = null;

  start(nowMs = Date.now()): void {
    this.startedAtMs = nowMs;
    this.pausedMsAccumulated = 0;
    this.pauseStartedAtMs = 0;
    this.lastEtaSeconds = null;
  }

  pause(nowMs = Date.now()): void {
    if (this.pauseStartedAtMs === 0) {
      this.pauseStartedAtMs = nowMs;
    }
  }

  resume(nowMs = Date.now()): void {
    if (this.pauseStartedAtMs > 0) {
      this.pausedMsAccumulated += Math.max(0, nowMs - this.pauseStartedAtMs);
      this.pauseStartedAtMs = 0;
    }
  }

  reset(): void {
    this.startedAtMs = 0;
    this.pausedMsAccumulated = 0;
    this.pauseStartedAtMs = 0;
    this.lastEtaSeconds = null;
  }

  isRunning(nowMs = Date.now()): boolean {
    return this.startedAtMs > 0 && nowMs >= this.startedAtMs;
  }

  /** Computes smoothed remaining time (`HH:MM:SS`) or `null` before measurable progress. */
  estimateEtaText(weightedPercent: number, isPaused: boolean, nowMs = Date.now()): string | null {
    if (isPaused || this.startedAtMs <= 0) return null;
    const activeSec = elapsedActiveSeconds(
      this.startedAtMs,
      this.pausedMsAccumulated,
      this.pauseStartedAtMs,
      nowMs,
    );
    const nextEta = estimateRemainingSeconds(activeSec, weightedPercent, this.lastEtaSeconds);
    if (nextEta === null) return null;
    this.lastEtaSeconds = nextEta;
    return formatDurationClock(nextEta);
  }

  /** Formats total active elapsed execution duration (`HH:MM:SS`). */
  formatElapsedText(nowMs = Date.now()): string {
    return formatDurationClock(
      elapsedActiveSeconds(
        this.startedAtMs,
        this.pausedMsAccumulated,
        this.pauseStartedAtMs,
        nowMs,
      ),
    );
  }
}

/** Handles `pause`/`resume`/`cancel` with operation-identity guards so late replies never mutate newer runs. */
export async function dispatchOperationControl(params: {
  action: "pause" | "resume" | "cancel";
  operationId: string | null;
  getCurrentOperationId: () => string | null;
  isDisposed: () => boolean;
  isControlling: () => boolean;
  isCancelling: () => boolean;
  setControlling: (next: boolean) => void;
  setCancelling: (next: boolean) => void;
  setPaused: (next: boolean) => void;
  clock: BatchRunClock;
  pauseOp: () => Promise<boolean>;
  resumeOp: () => Promise<boolean>;
  cancelOp: () => Promise<boolean>;
  onError: (err: unknown) => void;
}): Promise<boolean> {
  if (!params.operationId || params.isControlling() || params.isCancelling()) return false;
  const opId = params.operationId;
  params.setControlling(true);
  try {
    const accepted = await (params.action === "pause"
      ? params.pauseOp()
      : params.action === "resume"
        ? params.resumeOp()
        : params.cancelOp());
    if (params.isDisposed() || params.getCurrentOperationId() !== opId) return false;
    if (!accepted) return false;
    if (params.action === "cancel") {
      params.setCancelling(true);
      params.setPaused(false);
      params.clock.resume();
    } else if (params.action === "pause") {
      params.setPaused(true);
      params.clock.pause();
    } else {
      params.setPaused(false);
      params.clock.resume();
    }
    return true;
  } catch (err) {
    if (!params.isDisposed() && params.getCurrentOperationId() === opId) {
      params.onError(err);
    }
    return false;
  } finally {
    if (!params.isDisposed() && params.getCurrentOperationId() === opId) {
      params.setControlling(false);
    }
  }
}

/** Detects user cancellation errors robustly vs genuine failures whose message happens to contain "cancel". */
export function isOperationCancelledError(err: unknown, cancelRequested: boolean): boolean {
  if (cancelRequested) return true;
  const msg = String(err).toLowerCase();
  return (
    msg === "cancelled" ||
    msg.includes("operation cancelled") ||
    msg.includes("operation canceled") ||
    msg.includes("отменено")
  );
}

/**
 * Cancels a running backend operation with structured warning logging on failure
 * (e.g., during component unmount) instead of silently swallowing errors.
 */
export function cancelOperationBestEffort(
  cancelFn: () => Promise<boolean>,
  context: string,
): void {
  void cancelFn().catch((err) => {
    console.warn(`Failed to cancel ${context}:`, err);
  });
}

/**
 * Safely subscribes to a Tauri event stream, unsubscribing immediately if the component was
 * already disposed before the async listener promise resolved.
 */
export function bindToolProgressListener<E>(params: {
  subscribe: (handler: (event: E) => void) => Promise<() => void>;
  handler: (event: E) => void;
  isDisposed: () => boolean;
  onReady?: () => void;
  onError?: (err: unknown) => void;
}): () => void {
  let stop: (() => void) | undefined;
  void params
    .subscribe(params.handler)
    .then((unlisten) => {
      if (params.isDisposed()) {
        unlisten();
      } else {
        stop = unlisten;
        params.onReady?.();
      }
    })
    .catch((err) => {
      if (!params.isDisposed()) {
        params.onError?.(err);
      }
    });
  return () => {
    stop?.();
    stop = undefined;
  };
}
