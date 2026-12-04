/**
 * Реестр цветовых тем оформления и акцентных пресетов Melcora.
 * Все темы спроектированы с учётом цветовой теории и APCA:
 * ощутимая иерархия холст -> панель -> заглушка -> карточка -> наведение,
 * согласованная цветовая температура текста и чистые пары под Светлый / Тёмный режимы.
 */

import { contrastRatio, mixColor, type ThemeModePalette } from "./colorMath";

export type AppThemeId =
  | "graphite"
  | "oled"
  | "discord"
  | "flexoki"
  | "nord"
  | "tokyo"
  | "catppuccin"
  | "rosepine"
  | "gruvbox"
  | "everforest"
  | "abyss"
  | "emerald";

export interface AppThemeConfig {
  id: AppThemeId;
  name: string;
  desc: string;
  badge?: string;
  dark: ThemeModePalette;
  light: ThemeModePalette;
  recommendedAccents: string[];
}

/** Сопоставление прежних идентификаторов тем с обновлёнными палитрами для совместимости настроек. */
export const LEGACY_THEME_MAP: Record<string, AppThemeId> = {
  sapphire: "tokyo",
  amethyst: "catppuccin",
  indigo: "catppuccin",
  pine: "everforest",
  mint: "emerald",
  ruby: "gruvbox",
  coffee: "gruvbox",
  bordeaux: "rosepine",
  slate: "flexoki",
};

/** 16 мягких пастельных акцентов по цветовому кругу без дублей (первый — коралловый в тон логотипа). */
export const PASTEL_PRESETS: readonly string[] = [
  "#ff9a80", "#f4a8b8", "#dba4ec", "#b3a4f5",
  "#8fa8e8", "#80bfff", "#78d2e3", "#7cd9c4",
  "#8ee0a8", "#b6db8a", "#e5cf7e", "#f5b07c",
  "#d8c5b4", "#9eb0c7", "#7e98c7", "#b0b8c9",
];

/** 16 чистых стандартных акцентов (первый — фирменный оранжевый Melcora `#ff5126` по умолчанию). */
export const STANDARD_PRESETS: readonly string[] = [
  "#ff5126", "#ef4444", "#ec4899", "#d946ef",
  "#8b5cf6", "#5e6ad2", "#3b82f6", "#0ea5e9",
  "#06b6d4", "#14b8a6", "#10b981", "#22c55e",
  "#84cc16", "#eab308", "#f59e0b", "#f97316",
];

const PAIRINGS: Record<AppThemeId, string[]> = {
  graphite: ["#ff5126", "#ff9a80", "#80bfff", "#b3a4f5", "#7cd9c4", "#3b82f6", "#5e6ad2", "#10b981"],
  oled: ["#ff5126", "#ff9a80", "#80bfff", "#dba4ec", "#7cd9c4", "#0ea5e9", "#8b5cf6", "#22c55e"],
  discord: ["#ff5126", "#ff9a80", "#8fa8e8", "#7cd9c4", "#e5cf7e", "#5e6ad2", "#10b981", "#f59e0b"],
  flexoki: ["#ff5126", "#ff9a80", "#d8c5b4", "#e5cf7e", "#7cd9c4", "#f97316", "#14b8a6", "#7e98c7"],
  nord: ["#80bfff", "#78d2e3", "#7cd9c4", "#8fa8e8", "#0ea5e9", "#3b82f6", "#14b8a6", "#ff5126"],
  tokyo: ["#80bfff", "#8fa8e8", "#b3a4f5", "#78d2e3", "#5e6ad2", "#8b5cf6", "#0ea5e9", "#ff5126"],
  catppuccin: ["#b3a4f5", "#dba4ec", "#f4a8b8", "#7cd9c4", "#80bfff", "#8b5cf6", "#ec4899", "#ff5126"],
  rosepine: ["#f4a8b8", "#dba4ec", "#ff9a80", "#f5b07c", "#ec4899", "#8b5cf6", "#ff5126", "#f59e0b"],
  gruvbox: ["#ff5126", "#f5b07c", "#e5cf7e", "#b6db8a", "#d8c5b4", "#f97316", "#f59e0b", "#84cc16"],
  everforest: ["#8ee0a8", "#b6db8a", "#7cd9c4", "#e5cf7e", "#10b981", "#22c55e", "#eab308", "#f5b07c"],
  abyss: ["#78d2e3", "#7cd9c4", "#80bfff", "#ff9a80", "#06b6d4", "#0ea5e9", "#14b8a6", "#ff5126"],
  emerald: ["#8ee0a8", "#7cd9c4", "#e5cf7e", "#d8c5b4", "#10b981", "#14b8a6", "#22c55e", "#f59e0b"],
};

const RAW_THEMES: Omit<AppThemeConfig, "recommendedAccents">[] = [
  {
    id: "graphite",
    name: "Графит",
    desc: "Нейтральный архитектурный графит с выразительными объёмными карточками",
    badge: "Стандарт",
    dark: {
      canvas: "#14161b",
      panel: "#20232b",
      highlight: "#e8edf5",
      input: "#16181e",
      overlay: "#2d313c",
      textPrimary: "#f4f6fa",
      textSecondary: "#cdd4e0",
      textMuted: "#a4adbd",
    },
    light: {
      canvas: "#dfe3ea",
      panel: "#edf0f5",
      highlight: "#ffffff",
      input: "#d5dae3",
      overlay: "#ffffff",
      textPrimary: "#12151c",
      textSecondary: "#3d4454",
      textMuted: "#586073",
    },
  },
  {
    id: "oled",
    name: "Глубокий OLED",
    desc: "Максимально чёрный фон с чёткими графитовыми карточками без провалов",
    dark: {
      canvas: "#000000",
      panel: "#111318",
      highlight: "#e9edf7",
      input: "#090a0d",
      overlay: "#222530",
      textPrimary: "#f7f8fc",
      textSecondary: "#d4d9e4",
      textMuted: "#a8b0bf",
    },
    light: {
      canvas: "#e6e8ed",
      panel: "#f3f4f7",
      highlight: "#ffffff",
      input: "#dce0e7",
      overlay: "#ffffff",
      textPrimary: "#0d1016",
      textSecondary: "#383f4d",
      textMuted: "#535b6b",
    },
  },
  {
    id: "discord",
    name: "Эш Студия",
    desc: "Более мягкий матовый серо-дымчатый тон с высоким комфортом чтения",
    dark: {
      canvas: "#1b1d22",
      panel: "#252830",
      highlight: "#edf0f7",
      input: "#1d1f25",
      overlay: "#333742",
      textPrimary: "#f5f6f9",
      textSecondary: "#d2d6e0",
      textMuted: "#aab1bf",
    },
    light: {
      canvas: "#dcdfe6",
      panel: "#eaecf0",
      highlight: "#ffffff",
      input: "#d1d5de",
      overlay: "#ffffff",
      textPrimary: "#15171d",
      textSecondary: "#3f4452",
      textMuted: "#585f6e",
    },
  },
  {
    id: "flexoki",
    name: "Flexoki Бумага",
    desc: "Тёплые глубокие чернила и бумага с естественной типографикой без синевы",
    dark: {
      canvas: "#121110",
      panel: "#211f1d",
      highlight: "#ebe6da",
      input: "#161513",
      overlay: "#312e2a",
      textPrimary: "#f0ede4",
      textSecondary: "#d1ccc0",
      textMuted: "#a8a397",
    },
    light: {
      canvas: "#e4e0d2",
      panel: "#f0ede1",
      highlight: "#fdfbf4",
      input: "#dad5c5",
      overlay: "#fdfbf4",
      textPrimary: "#100f0f",
      textSecondary: "#45443f",
      textMuted: "#605f59",
    },
  },
  {
    id: "nord",
    name: "Nord Арктика",
    desc: "Арктический стальной сине-серый с прохладным контрастом панелей",
    dark: {
      canvas: "#181e27",
      panel: "#232b38",
      highlight: "#dce7f7",
      input: "#1b222c",
      overlay: "#303a4b",
      textPrimary: "#f1f5fa",
      textSecondary: "#ced7e6",
      textMuted: "#a5b3c8",
    },
    light: {
      canvas: "#d6dfeb",
      panel: "#e6edf5",
      highlight: "#fafcff",
      input: "#ccd6e4",
      overlay: "#ffffff",
      textPrimary: "#1b222e",
      textSecondary: "#394659",
      textMuted: "#516075",
    },
  },
  {
    id: "tokyo",
    name: "Tokyo Night",
    desc: "Глубокий полночный синий индиго с чётко различимыми модулями",
    dark: {
      canvas: "#121524",
      panel: "#1c2238",
      highlight: "#d3dfff",
      input: "#15192b",
      overlay: "#28304d",
      textPrimary: "#edf1ff",
      textSecondary: "#c6d0f2",
      textMuted: "#9da9d6",
    },
    light: {
      canvas: "#d6ddf0",
      panel: "#e6ebf7",
      highlight: "#f9fbff",
      input: "#ccd5ea",
      overlay: "#ffffff",
      textPrimary: "#181e33",
      textSecondary: "#3a4566",
      textMuted: "#515e82",
    },
  },
  {
    id: "catppuccin",
    name: "Catppuccin",
    desc: "Бархатная палитра Mocha / Latte с мягким фиолетовым подтоном",
    dark: {
      canvas: "#161524",
      panel: "#222136",
      highlight: "#dadfff",
      input: "#191829",
      overlay: "#302f4b",
      textPrimary: "#eff2ff",
      textSecondary: "#cdd3f2",
      textMuted: "#a4accf",
    },
    light: {
      canvas: "#dce0ec",
      panel: "#eaedf5",
      highlight: "#fcfdff",
      input: "#d1d6e5",
      overlay: "#ffffff",
      textPrimary: "#21243b",
      textSecondary: "#404563",
      textMuted: "#585d7a",
    },
  },
  {
    id: "rosepine",
    name: "Rosé Pine",
    desc: "Приглушённый лилово-сливовый бархат и тёплая кремовая заря",
    dark: {
      canvas: "#161321",
      panel: "#241f35",
      highlight: "#e5dcf8",
      input: "#191626",
      overlay: "#322b49",
      textPrimary: "#f2effb",
      textSecondary: "#d0cae6",
      textMuted: "#a8a1c4",
    },
    light: {
      canvas: "#eadfd6",
      panel: "#f6eee7",
      highlight: "#fffcf8",
      input: "#e0d3c8",
      overlay: "#fffcf8",
      textPrimary: "#29253d",
      textSecondary: "#4b4569",
      textMuted: "#666085",
    },
  },
  {
    id: "gruvbox",
    name: "Gruvbox Тёплый",
    desc: "Тёплый уголь и мягкий песочно-кремовый текст для глаз",
    dark: {
      canvas: "#1b1917",
      panel: "#282421",
      highlight: "#f2e1c4",
      input: "#1e1c1a",
      overlay: "#38322d",
      textPrimary: "#f6ecd6",
      textSecondary: "#dacdb2",
      textMuted: "#b3a58c",
    },
    light: {
      canvas: "#e5d7b3",
      panel: "#f2e7ca",
      highlight: "#fdf8e6",
      input: "#d8c89f",
      overlay: "#fdf8e6",
      textPrimary: "#22201e",
      textSecondary: "#47413d",
      textMuted: "#5e5650",
    },
  },
  {
    id: "everforest",
    name: "Everforest",
    desc: "Спокойный хвойно-шалфейный с тёплым кремовым шрифтом",
    dark: {
      canvas: "#171f1d",
      panel: "#212c29",
      highlight: "#dee6d2",
      input: "#192220",
      overlay: "#2e3d39",
      textPrimary: "#f3efe2",
      textSecondary: "#cdd2bf",
      textMuted: "#a4ae9d",
    },
    light: {
      canvas: "#e1ddca",
      panel: "#efecdc",
      highlight: "#fdfbf2",
      input: "#d5d0bc",
      overlay: "#fdfbf2",
      textPrimary: "#21292e",
      textSecondary: "#42504c",
      textMuted: "#596963",
    },
  },
  {
    id: "abyss",
    name: "Морская глубина",
    desc: "Выразительный морской петроль и чистый ледяной светлый режим",
    dark: {
      canvas: "#0d1a21",
      panel: "#172b36",
      highlight: "#cde8f4",
      input: "#102029",
      overlay: "#213c4b",
      textPrimary: "#ecf6fa",
      textSecondary: "#c4d9e3",
      textMuted: "#97b4c2",
    },
    light: {
      canvas: "#d5e5e9",
      panel: "#e7f1f4",
      highlight: "#f9fdfe",
      input: "#c9dce1",
      overlay: "#ffffff",
      textPrimary: "#0e2228",
      textSecondary: "#324d55",
      textMuted: "#4c6870",
    },
  },
  {
    id: "emerald",
    name: "Изумруд",
    desc: "Глубокий тёмный нефрит и нежный мятный фарфор",
    dark: {
      canvas: "#0e1c18",
      panel: "#172d26",
      highlight: "#ceebe0",
      input: "#11221d",
      overlay: "#213f35",
      textPrimary: "#ecf6f1",
      textSecondary: "#c4dad0",
      textMuted: "#98b5a9",
    },
    light: {
      canvas: "#d6e6e0",
      panel: "#e8f2ee",
      highlight: "#fafdfc",
      input: "#cadfd7",
      overlay: "#ffffff",
      textPrimary: "#0e221a",
      textSecondary: "#324f43",
      textMuted: "#4b695d",
    },
  },
];

export const APP_THEMES: Record<AppThemeId, AppThemeConfig> = Object.fromEntries(
  RAW_THEMES.map((theme) => [
    theme.id,
    {
      ...theme,
      recommendedAccents: PAIRINGS[theme.id].filter(
        (hex) => contrastRatio(hex, mixColor(theme.dark.panel, theme.dark.highlight, 0.115)) >= 2.5,
      ),
    },
  ]),
) as Record<AppThemeId, AppThemeConfig>;

export const APP_THEME_LIST: AppThemeConfig[] = RAW_THEMES.map((t) => APP_THEMES[t.id]);
