import type { ToolPackageStatus } from "./types";

/** Unknown local versions require reinstalling rather than version comparison. */
export function packageAction(
  item: Pick<ToolPackageStatus, "installed" | "available" | "installed_version" | "available_version">,
): "unavailable" | "install" | "update" | "reinstall" {
  if (!item.available) return "unavailable";
  if (!item.installed) return "install";
  return item.installed_version && item.installed_version !== item.available_version ? "update" : "reinstall";
}

/** Format download size in localized binary IEC units. */
export function formatPackageSize(size: number | null, locale: "ru" | "en" = "ru"): string {
  const isEn = locale === "en";
  if (size === null || !Number.isFinite(size) || size < 0) {
    return isEn ? "Size unavailable" : "Размер не указан";
  }
  const intlLocale = isEn ? "en-US" : "ru-RU";
  const gib = isEn ? "GiB" : "ГиБ";
  const mib = isEn ? "MiB" : "МиБ";
  const kib = isEn ? "KiB" : "КиБ";
  if (size >= 1024 ** 3) return `${(size / 1024 ** 3).toLocaleString(intlLocale, { maximumFractionDigits: 1 })} ${gib}`;
  if (size >= 1024 ** 2) return `${(size / 1024 ** 2).toLocaleString(intlLocale, { maximumFractionDigits: 1 })} ${mib}`;
  return `${Math.ceil(size / 1024).toLocaleString(intlLocale)} ${kib}`;
}
