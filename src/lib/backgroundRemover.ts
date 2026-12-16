import {
  computeWeightedBatchProgress,
  elapsedActiveSeconds,
  estimateRemainingSeconds,
  formatDurationClock,
  mergeCategoryQueue,
  progressBelongsToRun,
} from "./batchProgress";
import type { BackgroundRemoverOptions, ScannedFileEntry } from "./types";

export {
  computeWeightedBatchProgress,
  elapsedActiveSeconds,
  estimateRemainingSeconds,
  formatDurationClock,
};

/** Default Background Remover options matching backend defaults. */
export function defaultBackgroundRemoverOptions(): BackgroundRemoverOptions {
  return {
    model: "u2net",
    outputMode: "transparent",
    bgColorHex: "#FFFFFF",
    bgImagePath: "",
    bgBlurSigma: 16,
    format: "png",
    quality: 90,
    pngCompression: 6,
    alphaMatting: false,
    alphaMattingFgThreshold: 240,
    alphaMattingBgThreshold: 10,
    alphaMattingErodeSize: 10,
    postProcessMask: false,
    outputDirectory: "",
    saveAlongsideOriginal: false,
    suffix: "_nobg",
    overwrite: false,
  };
}

/** Merges scanned images into the Background Remover queue with OS-aware deduplication. */
export function mergeBackgroundRemoverQueue(
  current: readonly ScannedFileEntry[],
  incoming: readonly ScannedFileEntry[],
  osFamily: string,
): { files: ScannedFileEntry[]; unsupported: number } {
  return mergeCategoryQueue(current, incoming, "Image", osFamily);
}

/** Verifies that an incoming progress event belongs to the active operation ID. */
export function bgRemovalProgressBelongsToRun(
  operationId: string | null,
  event: { operationId: string },
): boolean {
  return progressBelongsToRun(operationId, event);
}

/** Normalizes a partial hex color input or returns `null` when invalid. */
export function normalizeHexColor(raw: string): string | null {
  const clean = raw.trim().replace(/^#/, "");
  if (/^[0-9a-fA-F]{3}$/.test(clean)) {
    const [r, g, b] = clean.split("");
    return `#${r}${r}${g}${g}${b}${b}`.toUpperCase();
  }
  if (/^[0-9a-fA-F]{6}$/.test(clean)) {
    return `#${clean.toUpperCase()}`;
  }
  return null;
}

/** Builds a compact summary badge displayed on every queue row. */
export function formatBackgroundRemoverBadge(
  options: BackgroundRemoverOptions,
  labels: {
    transparent: string;
    solid: string;
    customImage: string;
    blur: string;
    mask: string;
    matting: string;
  },
): string {
  const formatLabel = options.format === "jpeg" ? "JPG" : options.format.toUpperCase();
  const modeLabel =
    options.outputMode === "solid"
      ? `${labels.solid} ${options.bgColorHex}`
      : options.outputMode === "customImage"
        ? labels.customImage
        : options.outputMode === "blur"
          ? `${labels.blur} ${options.bgBlurSigma}`
          : options.outputMode === "mask"
            ? labels.mask
            : labels.transparent;
  const parts = [formatLabel, options.model, modeLabel];
  if (options.alphaMatting) parts.push(labels.matting);
  return parts.join(" · ");
}

/** Formats download progress percentage clamped to 0..100. */
export function formatModelDownloadPercent(downloaded: number, total: number): number {
  if (!Number.isFinite(downloaded) || !Number.isFinite(total) || total <= 0) return 0;
  return Math.min(100, Math.max(0, Math.round((downloaded / total) * 100)));
}
