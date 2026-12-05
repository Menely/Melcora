import type { ToolPackageStatus } from "./types";

/** Неизвестная локальная версия требует переустановки, а не сравнения версий. */
export function packageAction(item: Pick<ToolPackageStatus, "installed" | "available" | "installed_version" | "available_version">): "unavailable" | "install" | "update" | "reinstall" {
  if (!item.available) return "unavailable";
  if (!item.installed) return "install";
  return item.installed_version && item.installed_version !== item.available_version ? "update" : "reinstall";
}

/** Показывает объём скачивания в двоичных единицах. */
export function formatPackageSize(size: number | null): string {
  if (size === null || !Number.isFinite(size) || size < 0) return "Размер не указан";
  if (size >= 1024 ** 3) return `${(size / 1024 ** 3).toLocaleString("ru-RU", { maximumFractionDigits: 1 })} ГиБ`;
  if (size >= 1024 ** 2) return `${(size / 1024 ** 2).toLocaleString("ru-RU", { maximumFractionDigits: 1 })} МиБ`;
  return `${Math.ceil(size / 1024).toLocaleString("ru-RU")} КиБ`;
}
