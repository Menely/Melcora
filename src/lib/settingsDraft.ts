import type { AppSettings } from "./types";

/** Preserve unsaved local draft fields when a newer server settings snapshot arrives. */
export function mergeSettingsDraft(
  previous: AppSettings | null,
  incoming: AppSettings,
  draft: AppSettings,
): AppSettings {
  if (!previous) return incoming;
  const merged = { ...incoming };
  for (const key of Object.keys(draft) as (keyof AppSettings)[]) {
    if (JSON.stringify(draft[key]) !== JSON.stringify(previous[key])) {
      Object.assign(merged, { [key]: draft[key] });
    }
  }
  return merged;
}
