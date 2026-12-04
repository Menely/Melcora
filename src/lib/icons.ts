export type ToolIconName =
  | "Home"
  | "Converter"
  | "Extractor"
  | "Downloader"
  | "Transcoder"
  | "Muxing"
  | "Downmix"
  | "AudioTrim"
  | "MetadataEditor"
  | "MetadataClear"
  | "Deband"
  | "Resize"
  | "PdfMaster"
  | "Analytics"
  | "GlobalLogs"
  | "Settings"
  | "Default";

/** Возвращает CSS-токен цвета категории, динамически адаптируемый к контрасту активной темы. */
export function categoryAccent(category: string): string {
  switch (category) {
    case "General":
      return "var(--cat-general, #88a3cc)";
    case "Video":
      return "var(--cat-video, #aba0d4)";
    case "Audio":
      return "var(--cat-audio, #7fb4b6)";
    case "Metadata":
      return "var(--cat-metadata, #9ba5ca)";
    case "Images":
      return "var(--cat-images, #c9b086)";
    case "Documents":
      return "var(--cat-documents, #7fae98)";
    default:
      return "var(--text-secondary)";
  }
}

/** Возвращает локализованное название категории по её техническому тегу. */
export function categoryLabel(category: string): string {
  switch (category) {
    case "General":
      return "Общее";
    case "Video":
      return "Видео";
    case "Audio":
      return "Аудио";
    case "Metadata":
      return "Метаданные";
    case "Images":
      return "Изображения";
    case "Documents":
      return "Документы";
    default:
      return category;
  }
}

/** Преобразует счётчик тиков (100 нс) в компактную длительность. */
export function formatTicksAsDuration(ticks: number): string {
  if (!ticks || ticks <= 0) return "0 мин";
  const totalSeconds = Math.floor(ticks / 10_000_000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  if (hours > 0) return `${hours} ч ${minutes} мин`;
  if (minutes > 0) return `${minutes} мин`;
  return `${totalSeconds} с`;
}
