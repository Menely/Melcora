import type { AppSettings } from "./types";

/** Сохраняет локальные несохранённые поля при получении нового серверного снимка. */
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
