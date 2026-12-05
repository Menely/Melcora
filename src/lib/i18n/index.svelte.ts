import { en } from "./en";
import { ru, type TranslationKey } from "./ru";

export type AppLocale = "ru" | "en";
export type { TranslationKey };

export const LANGUAGE_STORAGE_KEY = "melcora-language";
const DICTIONARIES: Record<AppLocale, Record<TranslationKey, string>> = { ru, en };

/** Normalize arbitrary persisted or user-supplied language strings to `"ru"` or `"en"`. */
export function normalizeLocale(value?: string | null): AppLocale {
  return value?.trim().toLowerCase() === "en" ? "en" : "ru";
}

function loadInitialLocale(): AppLocale {
  if (typeof window === "undefined") return "ru";
  try {
    const saved = window.localStorage.getItem(LANGUAGE_STORAGE_KEY);
    if (saved) return normalizeLocale(saved);
  } catch {
    // Ignore storage access errors in restricted sandbox environments.
  }
  return "ru";
}

const initialLocale: AppLocale = loadInitialLocale();
let currentLocale = $state<AppLocale>(initialLocale);

if (typeof document !== "undefined") {
  document.documentElement.lang = initialLocale;
}

/** Return the active reactive locale (`"ru"` or `"en"`). */
export function getLocale(): AppLocale {
  return currentLocale;
}

/** Switch the active UI locale and persist it for fast startup on next launch. */
export function setLocale(next: AppLocale | string | undefined | null): AppLocale {
  const normalized = normalizeLocale(next);
  currentLocale = normalized;
  if (typeof document !== "undefined") {
    document.documentElement.lang = normalized;
  }
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(LANGUAGE_STORAGE_KEY, normalized);
    } catch {
      // Ignore storage access errors in restricted sandbox environments.
    }
  }
  return normalized;
}

/** Translate a dictionary key reactively with optional `{placeholder}` interpolation. */
export function t(key: TranslationKey, vars?: Record<string, string | number>): string {
  const dict = DICTIONARIES[currentLocale] ?? ru;
  let text = dict[key] ?? ru[key] ?? key;
  if (!vars) return text;
  for (const [varKey, value] of Object.entries(vars)) {
    text = text.replaceAll(`{${varKey}}`, String(value));
  }
  return text;
}

/** Return a localized tool title for a known registry tag. */
export function localizeToolTitle(tag: string, fallback?: string): string {
  const key = `tool.${tag}.title` as TranslationKey;
  if (key in ru) return t(key);
  return fallback ?? tag;
}

/** Return a localized tool description for a known registry tag. */
export function localizeToolDescription(tag: string, fallback?: string): string {
  const key = `tool.${tag}.desc` as TranslationKey;
  if (key in ru) return t(key);
  return fallback ?? "";
}

/** Return a localized category title for a known category tag. */
export function localizeCategoryTitle(tag: string, fallback?: string): string {
  const key = `category.${tag}` as TranslationKey;
  if (key in ru) return t(key);
  return fallback ?? tag;
}

/** Return a localized planned engine label for stub tools. */
export function localizePlannedEngine(tag: string): string {
  const key = `engine.${tag}` as TranslationKey;
  if (key in ru) return t(key);
  return t("stub.defaultEngine");
}

/** Return localized theme name, description, and badge if defined. */
export function localizeThemeName(id: string, fallback: string): string {
  const key = `theme.${id}.name` as TranslationKey;
  return key in ru ? t(key) : fallback;
}

export function localizeThemeDesc(id: string, fallback: string): string {
  const key = `theme.${id}.desc` as TranslationKey;
  return key in ru ? t(key) : fallback;
}

export function localizeThemeBadge(id: string, fallback?: string): string | undefined {
  const key = `theme.${id}.badge` as TranslationKey;
  return key in ru ? t(key) : fallback;
}

/** Format byte sizes using locale-appropriate metric units (`Б/КБ/МБ` vs `B/KB/MB`). */
export function formatBytesLocalized(bytes: number): string {
  const units = currentLocale === "en" ? ["B", "KB", "MB", "GB", "TB"] : ["Б", "КБ", "МБ", "ГБ", "ТБ"];
  if (!Number.isFinite(bytes) || bytes <= 0) return `0 ${units[0]}`;
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return idx === 0 ? `${Math.round(value)} ${units[idx]}` : `${value.toFixed(value >= 100 ? 0 : 1)} ${units[idx]}`;
}

/** Format byte sizes in MiB/GiB for queue totals. */
export function formatQueueMbLocalized(totalBytes: number): string {
  const mbUnit = currentLocale === "en" ? "MB" : "МБ";
  const gbUnit = currentLocale === "en" ? "GB" : "ГБ";
  if (!Number.isFinite(totalBytes) || totalBytes <= 0) return `0 ${mbUnit}`;
  const mb = totalBytes / (1024 * 1024);
  return mb >= 1024 ? `${(mb / 1024).toFixed(2)} ${gbUnit}` : `${mb.toFixed(1)} ${mbUnit}`;
}

/** Format seconds into compact duration (`1 ч 5 мин` / `1 h 5 min`). */
export function formatSecondsLocalized(seconds: number): string {
  const minUnit = t("common.minutesShort");
  const hourUnit = t("common.hoursShort");
  const secUnit = t("common.secondsShort");
  if (!Number.isFinite(seconds) || seconds <= 0) return `0 ${minUnit}`;
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  if (h > 0) return `${h} ${hourUnit} ${m} ${minUnit}`;
  if (m > 0) return `${m} ${minUnit}`;
  return `${Math.floor(seconds)} ${secUnit}`;
}

/** Format .NET/statistics 100ns ticks into compact duration. */
export function formatTicksLocalized(ticks: number): string {
  if (!Number.isFinite(ticks) || ticks <= 0) return formatSecondsLocalized(0);
  return formatSecondsLocalized(Math.floor(ticks / 10_000_000));
}

interface StorageEntryText {
  title: string;
  desc: string;
}

const STORAGE_TEXT_EN: Record<string, StorageEntryText> = {
  "runtime-data": {
    title: "System application data directory",
    desc: "Tauri system hint. Appearing here does not mean Melcora writes files to it; WebKitGTK, WKWebView, and the OS may use their own locations.",
  },
  "runtime-cache": {
    title: "System application cache",
    desc: "Tauri system cache hint. Managed by the platform runtime and WebView engine when applicable.",
  },
  "runtime-config": {
    title: "System configuration directory",
    desc: "Tauri system config hint. Managed by the OS or desktop environment when applicable.",
  },
  data: {
    title: "Application data",
    desc: "Stores settings.json, statistics.json, encrypted auth_data.json presets, auth_data.key, and imported backdrop.* wallpaper. Critical state files are written atomically.",
  },
  logs: {
    title: "Log files (logs/)",
    desc: "app.log and crash.log inside logs/ relative to the active data directory.",
  },
  temp: {
    title: "Temporary files and tool profiles",
    desc: "Isolated LibreOffice profiles, private .netrc files, yt-dlp-shim, and intermediate artifacts. Active operations are protected from general cleanup.",
  },
  process: {
    title: "Child process working directories",
    desc: "Each run receives a unique subdirectory. TMP, TEMP, TMPDIR, and MAGICK_TEMPORARY_PATH point to it only for child CLI tools and are removed on exit.",
  },
  cache: {
    title: "Child utility caches",
    desc: "XDG_CACHE_HOME is set only for child CLI processes. Does not alter Melcora or host user environments; third-party tools may keep their own cache rules.",
  },
  "deno-cache": {
    title: "Deno cache",
    desc: "Child process DENO_DIR for yt-dlp JavaScript runtime modules and internal cache.",
  },
  "ytdlp-cache": {
    title: "yt-dlp cache",
    desc: "Uses explicit --cache-dir during analysis and --no-cache-dir during downloads; host user yt-dlp configs are ignored.",
  },
  staging: {
    title: "Outputs and adjacent staging files",
    desc: "Location depends on the chosen destination. Encoders and extractors write {stem}.tmp-{uuid}.{ext} next to the target for atomic same-volume commit, or stage on target filesystem across volumes.",
  },
  "system-history": {
    title: "System dialogs and recent files",
    desc: "The OS, file manager, and file picker dialogs may retain file selection history, recent items, or thumbnails outside Melcora.",
  },
  "browser-cookies": {
    title: "Selected browser cookies",
    desc: "Read-only external access by yt-dlp when \"Use browser Cookies\" is enabled. Not stored inside Melcora data directories.",
  },
  settings: {
    title: "Settings",
    desc: "Saved application preferences; written atomically via temporary file.",
  },
  statistics: {
    title: "Statistics",
    desc: "Tool usage counters and history; written atomically.",
  },
  "auth-data": {
    title: "Credential presets",
    desc: "Encrypted passwords; private .netrc files for CLI invocations are created separately inside temp/.",
  },
  "auth-key": {
    title: "Credential encryption key",
    desc: "Master key for decrypting presets. Missing or corrupted keys are never silently regenerated on read.",
  },
  backdrop: {
    title: "Imported wallpaper",
    desc: "Imported backdrop.* image stored in this directory. Name and extension match the selected image; the original file stays in place.",
  },
  tools: {
    title: "External tools (tools/)",
    desc: "Active tools/ root or expected tools/ next to the binary. Falls back to system PATH and standard OS directories without copying system binaries.",
  },
  webview: {
    title: "WebView profile",
    desc: "Browser engine profile directory inside temp/webview/ excluded from general temp/ cleanup.",
  },
};

const STORAGE_TEXT_RU: Record<string, StorageEntryText> = {
  "runtime-data": {
    title: "Системный каталог данных приложения",
    desc: "Системный ориентир Tauri. Его наличие в отчёте не означает, что Melcora записывает сюда файлы; WebKitGTK, WKWebView и ОС могут использовать собственные расположения.",
  },
  "runtime-cache": {
    title: "Системный кэш приложения",
    desc: "Системный ориентир Tauri. При необходимости используется средой выполнения и движком WebView.",
  },
  "runtime-config": {
    title: "Системный каталог конфигурации",
    desc: "Системный ориентир Tauri. Управляется ОС или средой рабочего стола при необходимости.",
  },
  data: {
    title: "Данные программы",
    desc: "Настройки settings.json, статистика statistics.json, зашифрованные пресеты auth_data.json, ключ auth_data.key и импортированные обои backdrop.*. Важные файлы состояния записываются атомарно.",
  },
  logs: {
    title: "Журналы",
    desc: "app.log и crash.log; каталог logs/ относительно фактического каталога данных.",
  },
  temp: {
    title: "Временные файлы и профили инструментов",
    desc: "Изолированные профили LibreOffice, приватные .netrc, yt-dlp-shim и промежуточные артефакты операций. Активные операции защищены от общей очистки.",
  },
  process: {
    title: "Рабочие каталоги дочерних процессов",
    desc: "Каждый запуск получает уникальный подкаталог. TMP, TEMP, TMPDIR и MAGICK_TEMPORARY_PATH направляются в него только для дочерней утилиты; после завершения дерева процессов каталог удаляется.",
  },
  cache: {
    title: "Кэши дочерних утилит",
    desc: "XDG_CACHE_HOME задаётся только для дочерних CLI. Эти настройки не меняют окружение Melcora и профиль пользователя; сторонняя утилита может иметь собственные правила хранения.",
  },
  "deno-cache": {
    title: "Кэш Deno",
    desc: "DENO_DIR дочернего процесса: модули и служебный кэш JavaScript-среды yt-dlp.",
  },
  "ytdlp-cache": {
    title: "Кэш yt-dlp",
    desc: "При анализе используется явный --cache-dir. При скачивании кэш отключён через --no-cache-dir; пользовательские конфигурации yt-dlp не подхватываются.",
  },
  staging: {
    title: "Результаты и временные файлы рядом с ними",
    desc: "Путь зависит от выбранного места сохранения. Кодирование и извлечение пишут {stem}.tmp-{uuid}.{ext} рядом с результатом для атомарной публикации на том же диске. При переносе между дисками staging создаётся на целевой файловой системе.",
  },
  "system-history": {
    title: "Системные диалоги и недавние файлы",
    desc: "ОС, файловый менеджер и системные диалоги могут хранить историю выбора файлов, недавние документы, эскизы и служебные данные вне каталога Melcora. Приложение не управляет точными путями и сроками хранения.",
  },
  "browser-cookies": {
    title: "Cookies выбранного браузера",
    desc: "Только при включённом использовании cookies yt-dlp читает профиль выбранного браузера и может обращаться к системному хранилищу ключей. Это внешний источник, а не каталог данных Melcora.",
  },
  settings: {
    title: "Настройки",
    desc: "Сохранённые настройки приложения; атомарная запись через временный файл.",
  },
  statistics: {
    title: "Статистика",
    desc: "Счётчики и история использования инструментов; атомарная запись.",
  },
  "auth-data": {
    title: "Учётные пресеты",
    desc: "Пароли хранятся в зашифрованном виде; приватные .netrc для CLI создаются отдельно во временном каталоге.",
  },
  "auth-key": {
    title: "Ключ учётных пресетов",
    desc: "Ключ расшифровки пресетов. Недоступный или повреждённый ключ не заменяется автоматически при чтении.",
  },
  backdrop: {
    title: "Импортированные обои",
    desc: "Изображение backdrop.* хранится в этом каталоге после импорта. Имя и расширение зависят от выбранного изображения; исходный файл остаётся по выбранному пользователем пути.",
  },
  tools: {
    title: "Сторонние инструменты",
    desc: "Показан обнаруженный корень tools/ либо ожидаемый tools/ рядом с исполняемым файлом. Если нужного бинарника здесь нет, поиск продолжается в системном PATH и стандартных каталогах ОС.",
  },
  webview: {
    title: "Профиль WebView",
    desc: "Каталог профиля WebView внутри temp/webview/, исключённый из общей очистки temp/.",
  },
};

/** Return localized title for a storage diagnostic entry when RU/EN mapping is known. */
export function localizeStorageTitle(id: string, fallback: string): string {
  const table = currentLocale === "en" ? STORAGE_TEXT_EN : STORAGE_TEXT_RU;
  return id in table ? table[id].title : fallback;
}

/** Return localized description for a storage diagnostic entry when RU/EN mapping is known. */
export function localizeStorageDescription(id: string, fallback: string): string {
  const table = currentLocale === "en" ? STORAGE_TEXT_EN : STORAGE_TEXT_RU;
  return id in table ? table[id].desc : fallback;
}

const STORAGE_NOTICE_RU: [string, string][] = [
  [
    "Data is stored outside the executable directory",
    "Данные сохраняются вне каталога исполняемого файла: включён откат к доступному пользовательскому каталогу (защищённая папка, AppImage или .app). Фактический путь показан ниже.",
  ],
  [
    "Temporary files are stored outside temp/",
    "Временные файлы сохраняются вне temp/ рядом с программой: используется доступный пользовательский каталог временных данных или кэша.",
  ],
  [
    "Executable directory could not be determined",
    "Каталог исполняемого файла не определён; сравнить фактические пути с переносимым расположением невозможно.",
  ],
];

/** Localize known storage fallback notices emitted by the backend. */
export function localizeStorageNotice(notice: string): string {
  if (currentLocale !== "en") {
    for (const [prefix, ruText] of STORAGE_NOTICE_RU) {
      if (notice.startsWith(prefix)) return ruText;
    }
  }
  return notice;
}
