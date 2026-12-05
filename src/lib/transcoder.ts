import type { ScannedFileEntry, TranscoderOptions } from "./types";

export const VIDEO_PRESETS = ["ultrafast", "superfast", "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow"] as const;

/** Each view owns an independent draft; source files are preserved by default. */
export function defaultTranscoderOptions(): TranscoderOptions {
  return { container: "mkv", codec: "h264", quality: 23, preset: "medium", audioMode: "copy", audioBitrateKbps: 192, subtitleMode: "copy", outputDirectory: "", saveAlongsideOriginal: false, suffix: "_transcoded", overwrite: false, maxConcurrent: 1 };
}

export function codecChoices(container: TranscoderOptions["container"]): TranscoderOptions["codec"][] {
  return container === "webm" ? ["vp9", "av1"] : container === "mp4" ? ["h264", "hevc", "av1"] : ["h264", "hevc", "av1", "vp9"];
}

export function changeCodec(options: TranscoderOptions, codec: TranscoderOptions["codec"]): TranscoderOptions {
  return { ...options, codec, preset: codec === "av1" ? "6" : codec === "vp9" ? "2" : "medium", quality: codec === "av1" ? 30 : codec === "vp9" ? 30 : codec === "hevc" ? 26 : 23 };
}

/** Select compatible stream modes explicitly when changing the output container. */
export function changeContainer(options: TranscoderOptions, container: TranscoderOptions["container"]): TranscoderOptions {
  let next = { ...options, container };
  if (!codecChoices(container).includes(next.codec)) next = changeCodec(next, codecChoices(container)[0]);
  if (container !== "mkv") {
    const audio = container === "webm" ? "opus" : "aac";
    next = { ...next, audioMode: next.audioMode === "remove" ? "remove" : audio, subtitleMode: next.subtitleMode === "remove" ? "remove" : "text" };
  }
  return next;
}

export function mergeVideoQueue(current: readonly ScannedFileEntry[], incoming: readonly ScannedFileEntry[], osFamily: string): { files: ScannedFileEntry[]; unsupported: number } {
  const key = (path: string) => osFamily === "windows" ? path.toLowerCase() : path;
  const present = new Set(current.map(file => key(file.path)));
  const files = [...current];
  let unsupported = 0;
  for (const file of incoming) {
    if (file.category !== "Video") { unsupported++; continue; }
    if (present.has(key(file.path))) continue;
    present.add(key(file.path));
    files.push(file);
  }
  return { files, unsupported };
}

export function progressBelongsToRun(operationId: string | null, event: { operationId: string }): boolean {
  return operationId !== null && event.operationId === operationId;
}
