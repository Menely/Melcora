import type { AppSettings } from "./types";

/** Fields owned by the settings editor, rather than other open tool views. */
export const settingsEditorKeys = [
  "AppName", "Language", "SelectedThemeIndex", "SelectedBackdropIndex",
  "BackdropIntensity", "BackdropAtmosphere", "BackdropImagePath",
  "BackdropImageBlur", "BackdropImageOpacity", "RememberWindowSize",
] as const satisfies readonly (keyof AppSettings)[];

/** Preserve local field edits while accepting a server snapshot or an acknowledged save. */
export function mergeSettingsEditor(
  previous: AppSettings | null,
  incoming: AppSettings,
  draft: AppSettings,
): AppSettings {
  const merged = { ...incoming };
  if (previous) {
    for (const key of settingsEditorKeys) {
      if (draft[key] !== previous[key]) Object.assign(merged, { [key]: draft[key] });
    }
  }
  return merged;
}

/** Capture intent even when the user reverts a field while an earlier save is pending. */
export function settingsEditorPatch(
  base: AppSettings,
  next: AppSettings,
  previousSubmission: AppSettings | null,
): Partial<AppSettings> {
  const patch: Partial<AppSettings> = {};
  for (const key of settingsEditorKeys) {
    if (next[key] !== base[key] || (previousSubmission && next[key] !== previousSubmission[key])) {
      Object.assign(patch, { [key]: next[key] });
    }
  }
  return patch;
}

/** Serialize writes without letting a failed write poison subsequent settings updates. */
export function createSettingsWriteQueue() {
  let tail: Promise<unknown> = Promise.resolve();
  return {
    run<T>(task: () => Promise<T>): Promise<T> {
      const result = tail.then(task);
      tail = result.catch(() => undefined);
      return result;
    },
  };
}
