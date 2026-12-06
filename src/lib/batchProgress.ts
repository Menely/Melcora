import type { FileCategory, ScannedFileEntry } from "./types";

/** Merges scanned files of the target category while deduplicating by OS path case rules. */
export function mergeCategoryQueue(
  current: readonly ScannedFileEntry[],
  incoming: readonly ScannedFileEntry[],
  category: FileCategory,
  osFamily: string,
): { files: ScannedFileEntry[]; unsupported: number } {
  const key = (path: string) => (osFamily === "windows" ? path.toLowerCase() : path);
  const present = new Set(current.map((file) => key(file.path)));
  const files = [...current];
  let unsupported = 0;
  for (const file of incoming) {
    if (file.category !== category) {
      unsupported++;
      continue;
    }
    if (present.has(key(file.path))) continue;
    present.add(key(file.path));
    files.push(file);
  }
  return { files, unsupported };
}

/** Verifies an incoming progress event belongs to the active window operation ID. */
export function progressBelongsToRun(
  operationId: string | null,
  event: { operationId: string },
): boolean {
  return operationId !== null && event.operationId === operationId;
}

/** Formats non-negative seconds as `HH:MM:SS` for progress summaries. */
export function formatDurationClock(seconds: number): string {
  const s = Math.max(0, Math.floor(Number.isFinite(seconds) ? seconds : 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  return [h, m, rem].map((v) => String(v).padStart(2, "0")).join(":");
}

/** Computes active elapsed seconds excluding completed and ongoing pause intervals. */
export function elapsedActiveSeconds(
  startedAtMs: number,
  pausedMsAccumulated: number,
  pauseStartedAtMs: number,
  nowMs: number,
): number {
  if (startedAtMs <= 0) return 0;
  const activePauseMs = pauseStartedAtMs > 0 ? Math.max(0, nowMs - pauseStartedAtMs) : 0;
  return Math.max(0, (nowMs - startedAtMs - pausedMsAccumulated - activePauseMs) / 1000);
}

/** Calculates batch completion percentage (0..100) weighted by input file sizes. */
export function computeWeightedBatchProgress(
  runPaths: ReadonlySet<string>,
  runWeights: ReadonlyMap<string, number>,
  statuses: Readonly<Record<string, { state: string; percent?: number }>>,
): number {
  let totalWeight = 0;
  let completedWeight = 0;
  for (const pathKey of runPaths) {
    const rawWeight = runWeights.get(pathKey) ?? 1;
    const weight = Number.isFinite(rawWeight) && rawWeight > 0 ? rawWeight : 1;
    totalWeight += weight;
    const status = statuses[pathKey];
    const pct =
      status?.state === "success" || status?.state === "error"
        ? 100
        : Math.min(100, Math.max(0, status?.percent ?? 0));
    completedWeight += (pct / 100) * weight;
  }
  if (totalWeight <= 0) return 0;
  return Math.min(100, Math.max(0, (completedWeight / totalWeight) * 100));
}

/** Estimates remaining seconds with exponential smoothing once progress is measurable. */
export function estimateRemainingSeconds(
  activeElapsedSec: number,
  progressPercent: number,
  previousEstimateSec: number | null,
): number | null {
  if (
    !Number.isFinite(activeElapsedSec) ||
    !Number.isFinite(progressPercent) ||
    activeElapsedSec < 1 ||
    progressPercent < 0.5
  ) {
    return null;
  }
  if (progressPercent >= 99.9) return 0;
  const raw = Math.max(0, (activeElapsedSec / progressPercent) * (100 - progressPercent));
  if (previousEstimateSec !== null && Number.isFinite(previousEstimateSec)) {
    return Math.max(0, previousEstimateSec * 0.7 + raw * 0.3);
  }
  return raw;
}
