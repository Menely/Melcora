import { formatTicksLocalized, localizeCategoryTitle } from "./i18n/index.svelte";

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
  | "PhotoMaster"
  | "BackgroundRemover"
  | "PdfMaster"
  | "Analytics"
  | "GlobalLogs"
  | "Settings"
  | "Default";

/** Return CSS accent color token for a category, dynamically adapted to theme contrast. */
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

/** Return localized category title by its technical tag. */
export function categoryLabel(category: string): string {
  return localizeCategoryTitle(category, category);
}

/** Format a 100ns tick counter into a compact localized duration string. */
export function formatTicksAsDuration(ticks: number): string {
  return formatTicksLocalized(ticks);
}
