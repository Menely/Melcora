import {
  computeWeightedBatchProgress,
  elapsedActiveSeconds,
  estimateRemainingSeconds,
  formatDurationClock,
  mergeCategoryQueue,
  progressBelongsToRun,
} from "./batchProgress";
import type { PhotoMasterOptions, ScannedFileEntry } from "./types";

export {
  computeWeightedBatchProgress,
  elapsedActiveSeconds,
  estimateRemainingSeconds,
  formatDurationClock,
};

/** Default Photo Master options keep compression off unless the user enables it. */
export function defaultPhotoMasterOptions(): PhotoMasterOptions {
  return {
    format: "original",
    compressionMode: "none",
    quality: 85,
    pngCompression: 6,
    targetSizeKb: 500,
    minQuality: 25,
    cropBlackBars: false,
    resizeMode: "none",
    width: 1920,
    height: 1080,
    scalePercent: 50,
    withoutEnlargement: true,
    resizeFilter: "auto",
    stripMetadata: false,
    preserveIcc: true,
    outputDirectory: "",
    saveAlongsideOriginal: false,
    suffix: "_photo",
    overwrite: false,
    maxConcurrent: 2,
  };
}

export function clonePhotoMasterOptions(opts: PhotoMasterOptions): PhotoMasterOptions {
  return { ...opts };
}

export function photoMasterOptionsEqual(a: PhotoMasterOptions, b: PhotoMasterOptions): boolean {
  return (
    a.format === b.format &&
    a.compressionMode === b.compressionMode &&
    a.quality === b.quality &&
    a.pngCompression === b.pngCompression &&
    a.targetSizeKb === b.targetSizeKb &&
    a.minQuality === b.minQuality &&
    a.cropBlackBars === b.cropBlackBars &&
    a.resizeMode === b.resizeMode &&
    a.width === b.width &&
    a.height === b.height &&
    a.scalePercent === b.scalePercent &&
    a.withoutEnlargement === b.withoutEnlargement &&
    a.resizeFilter === b.resizeFilter &&
    a.stripMetadata === b.stripMetadata &&
    a.preserveIcc === b.preserveIcc &&
    a.outputDirectory === b.outputDirectory &&
    a.saveAlongsideOriginal === b.saveAlongsideOriginal &&
    a.suffix === b.suffix &&
    a.overwrite === b.overwrite &&
    a.maxConcurrent === b.maxConcurrent
  );
}

export function resolvePhotoMasterExtension(
  format: PhotoMasterOptions["format"],
  fileName: string,
): string {
  if (format !== "original") {
    return format === "jpeg" ? "JPG" : format.toUpperCase();
  }
  const dot = fileName.lastIndexOf(".");
  return dot > 0 && dot < fileName.length - 1 ? fileName.slice(dot + 1).toUpperCase() : "PNG";
}

export function formatTargetSizeCompact(sizeKb: number, kbUnit: string, mbUnit: string): string {
  if (sizeKb >= 1024 && sizeKb % 1024 === 0) {
    return `${sizeKb / 1024} ${mbUnit}`;
  }
  return `${sizeKb} ${kbUnit}`;
}

/** Summarizes the active pipeline for a single queued file (e.g. `WEBP · 1080p · ≤500 КБ`). */
export function formatPhotoMasterBadge(
  options: PhotoMasterOptions,
  fileName: string,
  labels: {
    crop: string;
    noCompression: string;
    kbUnit: string;
    mbUnit: string;
    customMark: string;
  },
  isCustom: boolean,
): string {
  const parts: string[] = [resolvePhotoMasterExtension(options.format, fileName)];
  if (options.cropBlackBars) parts.push(labels.crop);
  if (options.resizeMode === "width") parts.push(`${options.width}w`);
  else if (options.resizeMode === "height") parts.push(`${options.height}h`);
  else if (options.resizeMode === "fit") parts.push(`${options.width}×${options.height}`);
  else if (options.resizeMode === "cover") parts.push(`${options.width}×${options.height}c`);
  else if (options.resizeMode === "percent") parts.push(`${options.scalePercent}%`);

  if (options.compressionMode === "targetSize") {
    parts.push(`≤${formatTargetSizeCompact(options.targetSizeKb, labels.kbUnit, labels.mbUnit)}`);
  } else if (options.compressionMode === "quality") {
    parts.push(
      parts[0] === "PNG" ? `Z${options.pngCompression}` : `${options.quality}%`,
    );
  } else {
    parts.push(labels.noCompression);
  }

  const text = parts.join(" · ");
  return isCustom ? `${labels.customMark} ${text}` : text;
}

export function mergeImageQueue(
  current: readonly ScannedFileEntry[],
  incoming: readonly ScannedFileEntry[],
  osFamily: string,
): { files: ScannedFileEntry[]; unsupported: number } {
  return mergeCategoryQueue(current, incoming, "Image", osFamily);
}

export function photoMasterProgressBelongsToRun(
  operationId: string | null,
  event: { operationId: string },
): boolean {
  return progressBelongsToRun(operationId, event);
}
