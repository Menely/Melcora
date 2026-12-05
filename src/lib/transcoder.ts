import type { ScannedFileEntry, TranscoderAccelerator, TranscoderOptions } from "./types";

export const VIDEO_PRESETS = [
  "ultrafast",
  "superfast",
  "veryfast",
  "faster",
  "fast",
  "medium",
  "slow",
  "slower",
  "veryslow",
] as const;

export const NVENC_PRESETS = ["p1", "p2", "p3", "p4", "p5", "p6", "p7"] as const;
export const QSV_PRESETS = [
  "veryfast",
  "faster",
  "fast",
  "medium",
  "slow",
  "slower",
  "veryslow",
] as const;
export const QUALITY_TIERS = ["speed", "balanced", "quality"] as const;

/** Each view owns an independent draft; source files are preserved by default. */
export function defaultTranscoderOptions(): TranscoderOptions {
  return {
    container: "mkv",
    accelerator: "cpu",
    codec: "h264",
    rateControl: "crf",
    quality: 23,
    videoBitrateKbps: 4000,
    preset: "medium",
    pixelFormat: "auto",
    resolution: "original",
    fps: "original",
    fpsMode: "vfr",
    encoderProfile: "auto",
    tune: "none",
    deinterlace: "off",
    denoise: "off",
    deblock: "off",
    sharpen: "off",
    grayscale: false,
    cropBlackBars: false,
    audioMode: "copy",
    audioBitrateKbps: 192,
    audioChannels: "original",
    audioNormalizeMode: "off",
    subtitleMode: "copy",
    outputDirectory: "",
    saveAlongsideOriginal: false,
    suffix: "_transcoded",
    overwrite: false,
    preserveMetadata: true,
    maxConcurrent: 1,
  };
}

/** Returns hardware accelerators supported on the active operating system. */
export function availableAccelerators(osFamily: string): TranscoderAccelerator[] {
  if (osFamily === "macos") return ["cpu", "videotoolbox"];
  if (osFamily === "linux") return ["cpu", "nvenc", "qsv", "vaapi"];
  return ["cpu", "nvenc", "amf", "qsv"];
}

export function codecChoices(
  container: TranscoderOptions["container"],
  accelerator: TranscoderAccelerator = "cpu",
): TranscoderOptions["codec"][] {
  const byContainer: TranscoderOptions["codec"][] =
    container === "webm"
      ? ["vp9", "av1"]
      : container === "mp4"
        ? ["h264", "hevc", "av1"]
        : ["h264", "hevc", "av1", "vp9"];
  const byAccel: TranscoderOptions["codec"][] =
    accelerator === "videotoolbox"
      ? ["h264", "hevc"]
      : accelerator === "nvenc" || accelerator === "amf" || accelerator === "qsv"
        ? ["h264", "hevc", "av1"]
        : ["h264", "hevc", "av1", "vp9"];
  const filtered = byContainer.filter((c) => byAccel.includes(c));
  return filtered.length > 0 ? filtered : byAccel;
}

export function presetChoices(
  accelerator: TranscoderAccelerator,
  codec: TranscoderOptions["codec"],
): string[] {
  if (accelerator === "nvenc") return [...NVENC_PRESETS];
  if (accelerator === "amf" || accelerator === "vaapi" || accelerator === "videotoolbox") {
    return [...QUALITY_TIERS];
  }
  if (accelerator === "qsv") return [...QSV_PRESETS];
  if (codec === "av1") return Array.from({ length: 14 }, (_, index) => String(index));
  if (codec === "vp9") return Array.from({ length: 6 }, (_, index) => String(index));
  return [...VIDEO_PRESETS];
}

export function defaultPresetFor(
  accelerator: TranscoderAccelerator,
  codec: TranscoderOptions["codec"],
): string {
  if (accelerator === "nvenc") return "p4";
  if (accelerator === "amf" || accelerator === "vaapi" || accelerator === "videotoolbox") {
    return "balanced";
  }
  if (accelerator === "qsv") return "medium";
  return codec === "av1" ? "6" : codec === "vp9" ? "2" : "medium";
}

export function tuneChoices(
  accelerator: TranscoderAccelerator,
  codec: TranscoderOptions["codec"],
): TranscoderOptions["tune"][] {
  if (accelerator !== "cpu") return ["none"];
  if (codec === "h264") return ["none", "film", "animation", "grain", "fastdecode"];
  if (codec === "hevc") return ["none", "animation", "grain", "fastdecode"];
  return ["none"];
}

export function maxQualityFor(
  accelerator: TranscoderAccelerator,
  codec: TranscoderOptions["codec"],
): number {
  return accelerator === "cpu" && (codec === "av1" || codec === "vp9") ? 63 : 51;
}

export function pixelFormatChoices(
  accelerator: TranscoderAccelerator,
  codec: TranscoderOptions["codec"],
): TranscoderOptions["pixelFormat"][] {
  if (accelerator !== "cpu" && codec === "h264") {
    return ["auto", "yuv420p"];
  }
  return ["auto", "yuv420p", "yuv420p10le"];
}

export function supportsLossless(
  accelerator: TranscoderAccelerator,
  codec: TranscoderOptions["codec"],
): boolean {
  if (accelerator === "nvenc") return codec === "h264" || codec === "hevc" || codec === "av1";
  if (accelerator === "cpu") return codec === "h264" || codec === "hevc" || codec === "vp9";
  return false;
}

export function profileChoices(
  codec: TranscoderOptions["codec"],
  pixelFormat: TranscoderOptions["pixelFormat"] = "auto",
  rateControl: TranscoderOptions["rateControl"] = "crf",
): TranscoderOptions["encoderProfile"][] {
  if (codec === "h264") {
    return rateControl === "lossless" || pixelFormat === "yuv420p10le"
      ? ["auto"]
      : ["auto", "baseline", "main", "high"];
  }
  if (codec === "hevc") {
    return pixelFormat === "yuv420p" ? ["auto", "main"] : ["auto", "main", "main10"];
  }
  return ["auto"];
}

export function changeRateControl(
  options: TranscoderOptions,
  rateControl: TranscoderOptions["rateControl"],
): TranscoderOptions {
  const effectiveRate =
    rateControl === "lossless" && !supportsLossless(options.accelerator, options.codec)
      ? "crf"
      : rateControl;
  const allowedProfiles = profileChoices(options.codec, options.pixelFormat, effectiveRate);
  return {
    ...options,
    rateControl: effectiveRate,
    encoderProfile: allowedProfiles.includes(options.encoderProfile)
      ? options.encoderProfile
      : "auto",
  };
}

export function changePixelFormat(
  options: TranscoderOptions,
  pixelFormat: TranscoderOptions["pixelFormat"],
): TranscoderOptions {
  const allowedProfiles = profileChoices(options.codec, pixelFormat, options.rateControl);
  return {
    ...options,
    pixelFormat,
    encoderProfile: allowedProfiles.includes(options.encoderProfile)
      ? options.encoderProfile
      : "auto",
  };
}

export function countActiveFilters(options: TranscoderOptions): number {
  let count = 0;
  if (options.deinterlace !== "off") count++;
  if (options.denoise !== "off") count++;
  if (options.deblock !== "off") count++;
  if (options.sharpen !== "off") count++;
  if (options.grayscale) count++;
  if (options.cropBlackBars) count++;
  return count;
}

export function changeAccelerator(
  options: TranscoderOptions,
  accelerator: TranscoderAccelerator,
): TranscoderOptions {
  let container = options.container;
  const supported = codecChoices(container, accelerator);
  const firstSupported = codecChoices("mkv", accelerator);
  if (container === "webm" && !supported.some((c) => c === "av1" || c === "vp9")) {
    container = "mkv";
  }
  const nextChoices = codecChoices(container, accelerator);
  const codec = nextChoices.includes(options.codec)
    ? options.codec
    : (nextChoices[0] ?? firstSupported[0] ?? "h264");
  const maxQ = maxQualityFor(accelerator, codec);
  const allowedTunes = tuneChoices(accelerator, codec);
  const allowedPix = pixelFormatChoices(accelerator, codec);
  const pixelFormat = allowedPix.includes(options.pixelFormat) ? options.pixelFormat : "auto";
  const rateControl =
    options.rateControl === "lossless" && !supportsLossless(accelerator, codec)
      ? "crf"
      : options.rateControl;
  const allowedProfiles = profileChoices(codec, pixelFormat, rateControl);
  return {
    ...options,
    container,
    accelerator,
    codec,
    rateControl,
    preset: defaultPresetFor(accelerator, codec),
    quality: Math.min(options.quality, maxQ),
    pixelFormat,
    encoderProfile: allowedProfiles.includes(options.encoderProfile)
      ? options.encoderProfile
      : "auto",
    tune: allowedTunes.includes(options.tune) ? options.tune : "none",
  };
}

export function changeCodec(
  options: TranscoderOptions,
  codec: TranscoderOptions["codec"],
): TranscoderOptions {
  const allowedTunes = tuneChoices(options.accelerator, codec);
  const allowedPix = pixelFormatChoices(options.accelerator, codec);
  const pixelFormat = allowedPix.includes(options.pixelFormat) ? options.pixelFormat : "auto";
  const rateControl =
    options.rateControl === "lossless" && !supportsLossless(options.accelerator, codec)
      ? "crf"
      : options.rateControl;
  const allowedProfiles = profileChoices(codec, pixelFormat, rateControl);
  const quality =
    options.accelerator === "cpu"
      ? codec === "av1" || codec === "vp9"
        ? 30
        : codec === "hevc"
          ? 26
          : 23
      : Math.min(options.quality, maxQualityFor(options.accelerator, codec));
  return {
    ...options,
    codec,
    rateControl,
    preset: defaultPresetFor(options.accelerator, codec),
    quality,
    pixelFormat,
    encoderProfile: allowedProfiles.includes(options.encoderProfile)
      ? options.encoderProfile
      : "auto",
    tune: allowedTunes.includes(options.tune) ? options.tune : "none",
  };
}

/** Select compatible stream modes explicitly when changing the output container. */
export function changeContainer(
  options: TranscoderOptions,
  container: TranscoderOptions["container"],
): TranscoderOptions {
  let next = { ...options, container };
  const choices = codecChoices(container, next.accelerator);
  if (!choices.includes(next.codec)) {
    next = changeCodec(next, choices[0] ?? "h264");
  }
  if (container === "mp4" || container === "webm") {
    const audio = container === "webm" ? "opus" : "aac";
    next = {
      ...next,
      audioMode: next.audioMode === "remove" ? "remove" : audio,
      subtitleMode: next.subtitleMode === "remove" ? "remove" : "text",
    };
  }
  return next;
}

export function mergeVideoQueue(
  current: readonly ScannedFileEntry[],
  incoming: readonly ScannedFileEntry[],
  osFamily: string,
): { files: ScannedFileEntry[]; unsupported: number } {
  const key = (path: string) => (osFamily === "windows" ? path.toLowerCase() : path);
  const present = new Set(current.map((file) => key(file.path)));
  const files = [...current];
  let unsupported = 0;
  for (const file of incoming) {
    if (file.category !== "Video") {
      unsupported++;
      continue;
    }
    if (present.has(key(file.path))) continue;
    present.add(key(file.path));
    files.push(file);
  }
  return { files, unsupported };
}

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

/** Estimates remaining encoding seconds with exponential smoothing once progress is measurable. */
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
