/**
 * Управление цветовыми темами и акцентными цветами Melcora
 * с гарантированной ступенчатой яркостью карточек поверх Solid, Mica и Acrylic.
 */

import {
  buildThemeSurfaceRoles,
  colorRgb,
  mixColor,
  normalizeHex,
  readableColor,
  resolveAccessibleButtonFill,
} from "./colorMath";
import { APP_THEMES, LEGACY_THEME_MAP, type AppThemeId } from "./palettes";

export const APP_THEME_STORAGE_KEY = "melcora-app-theme";
export const ACCENT_COLOR_STORAGE_KEY = "melcora-accent-color";
export const CUSTOM_COLORS_STORAGE_KEY = "melcora-custom-accent-colors";
export const BACKDROP_KIND_STORAGE_KEY = "melcora-backdrop-kind";
export const BACKDROP_INTENSITY_STORAGE_KEY = "melcora-backdrop-intensity";
export const BACKDROP_ATMOSPHERE_STORAGE_KEY = "melcora-backdrop-atmosphere";
export const BACKDROP_IMG_BLUR_STORAGE_KEY = "melcora-backdrop-img-blur";
export const BACKDROP_IMG_OPACITY_STORAGE_KEY = "melcora-backdrop-img-opacity";

export const DEFAULT_APP_THEME: AppThemeId = "graphite";
export const DEFAULT_ACCENT_COLOR = "#ff5126";
export const DEFAULT_BACKDROP_INTENSITY = 50;
export const DEFAULT_BACKDROP_ATMOSPHERE = 0;
export const DEFAULT_BACKDROP_IMAGE_BLUR = 18;
export const DEFAULT_BACKDROP_IMAGE_OPACITY = 35;
export const MAX_CUSTOM_COLORS = 15;

const LEGACY_ACCENT_KEY = "melcora-accent-theme";
const LEGACY_ACCENT_HEX_MAP: Record<string, string> = {
  denim: "#7e98c7",
  lavender: "#b3a4f5",
  sand: "#e5cf7e",
  sage: "#7cd9c4",
  rose: "#f4a8b8",
  blue: "#3b82f6",
  cyan: "#0ea5e9",
  amber: "#f59e0b",
  emerald: "#10b981",
};

const BASE_CATEGORY_COLORS: Record<string, string> = {
  general: "#79adff",
  video: "#b399ff",
  audio: "#58ded1",
  metadata: "#f497b2",
  images: "#f0bd6c",
  documents: "#70d4a4",
};

function rgbaFromHex(hex: string, alpha: number): string {
  const [r, g, b] = colorRgb(hex);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

/** Читает сохранённый идентификатор цветовой темы с миграцией прежних ID. */
export function loadAppTheme(): AppThemeId {
  try {
    const saved = window.localStorage.getItem(APP_THEME_STORAGE_KEY);
    if (saved) {
      if (saved in APP_THEMES) return saved as AppThemeId;
      if (saved in LEGACY_THEME_MAP) return LEGACY_THEME_MAP[saved];
    }
  } catch {
    // Игнорируем ограничения доступа к хранилищу в изолированном окружении.
  }
  return DEFAULT_APP_THEME;
}

/** Сохраняет идентификатор цветовой темы в `localStorage`. */
export function saveAppTheme(themeId: AppThemeId): void {
  const validId = themeId in APP_THEMES ? themeId : DEFAULT_APP_THEME;
  try {
    window.localStorage.setItem(APP_THEME_STORAGE_KEY, validId);
  } catch {
    // Безопасный откат без падения UI.
  }
}

/** Читает сохранённый акцентный цвет с учётом миграции прежних ключей. */
export function loadAccentColor(): string {
  try {
    const saved = window.localStorage.getItem(ACCENT_COLOR_STORAGE_KEY);
    const normalized = saved ? normalizeHex(saved) : null;
    if (normalized) {
      return normalized === "#647a9b" || normalized === "#5c7294" || normalized === "#5b76a8"
        ? DEFAULT_ACCENT_COLOR
        : normalized;
    }

    const legacy = window.localStorage.getItem(LEGACY_ACCENT_KEY);
    if (legacy && legacy in LEGACY_ACCENT_HEX_MAP) {
      return LEGACY_ACCENT_HEX_MAP[legacy];
    }
  } catch {
    // Безопасный откат на стандартный акцент.
  }
  return DEFAULT_ACCENT_COLOR;
}

/** Сохраняет выбранный HEX-цвет акцента в `localStorage`. */
export function saveAccentColor(hex: string): void {
  const normalized = normalizeHex(hex) || DEFAULT_ACCENT_COLOR;
  try {
    window.localStorage.setItem(ACCENT_COLOR_STORAGE_KEY, normalized);
  } catch {
    // Безопасный откат без падения UI.
  }
}

/** Загружает список пользовательских акцентных цветов (до `MAX_CUSTOM_COLORS`). */
export function loadCustomColors(): string[] {
  try {
    const raw = window.localStorage.getItem(CUSTOM_COLORS_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const valid: string[] = [];
    for (const item of parsed) {
      if (typeof item !== "string") continue;
      const norm = normalizeHex(item);
      if (norm && !valid.includes(norm)) {
        valid.push(norm);
      }
      if (valid.length >= MAX_CUSTOM_COLORS) break;
    }
    return valid;
  } catch {
    return [];
  }
}

/** Сохраняет список пользовательских акцентных цветов. */
export function saveCustomColors(colors: string[]): void {
  const unique = colors
    .map((c) => normalizeHex(c))
    .filter((c): c is string => Boolean(c))
    .slice(0, MAX_CUSTOM_COLORS);
  try {
    window.localStorage.setItem(CUSTOM_COLORS_STORAGE_KEY, JSON.stringify(unique));
  } catch {
    // Безопасный откат без падения UI.
  }
}

export function loadBackdropPreference(
  isLinux = false,
): {
  hasVibrancy: boolean;
  isAcrylic: boolean;
  intensity: number;
  atmosphere: number;
  imageBlur: number;
  imageOpacity: number;
} {
  let intensity = DEFAULT_BACKDROP_INTENSITY;
  let atmosphere = DEFAULT_BACKDROP_ATMOSPHERE;
  let imageBlur = DEFAULT_BACKDROP_IMAGE_BLUR;
  let imageOpacity = DEFAULT_BACKDROP_IMAGE_OPACITY;
  try {
    const rawIntensity = Number(window.localStorage.getItem(BACKDROP_INTENSITY_STORAGE_KEY));
    if (Number.isFinite(rawIntensity) && rawIntensity >= 10 && rawIntensity <= 95) {
      intensity = Math.round(rawIntensity);
    }
    const rawAtm = Number(window.localStorage.getItem(BACKDROP_ATMOSPHERE_STORAGE_KEY));
    if (Number.isFinite(rawAtm) && rawAtm >= 0 && rawAtm <= 3) {
      atmosphere = Math.round(rawAtm);
    }
    const rawBlur = Number(window.localStorage.getItem(BACKDROP_IMG_BLUR_STORAGE_KEY));
    if (Number.isFinite(rawBlur) && rawBlur >= 0 && rawBlur <= 64) {
      imageBlur = Math.round(rawBlur);
    }
    const rawOpacity = Number(window.localStorage.getItem(BACKDROP_IMG_OPACITY_STORAGE_KEY));
    if (Number.isFinite(rawOpacity) && rawOpacity >= 5 && rawOpacity <= 100) {
      imageOpacity = Math.round(rawOpacity);
    }
    const saved = window.localStorage.getItem(BACKDROP_KIND_STORAGE_KEY);
    if (saved === "solid") {
      return { hasVibrancy: false, isAcrylic: false, intensity, atmosphere, imageBlur, imageOpacity };
    }
    if (saved === "acrylic") {
      return { hasVibrancy: true, isAcrylic: true, intensity, atmosphere, imageBlur, imageOpacity };
    }
    if (saved === "vibrancy" && !isLinux) {
      return { hasVibrancy: true, isAcrylic: false, intensity, atmosphere, imageBlur, imageOpacity };
    }
  } catch {
    // Безопасный откат по умолчанию.
  }
  return isLinux
    ? { hasVibrancy: false, isAcrylic: false, intensity, atmosphere, imageBlur, imageOpacity }
    : { hasVibrancy: true, isAcrylic: true, intensity, atmosphere, imageBlur, imageOpacity };
}

export function saveBackdropPreference(
  hasVibrancy: boolean,
  isAcrylic: boolean,
  intensity = DEFAULT_BACKDROP_INTENSITY,
  atmosphere = DEFAULT_BACKDROP_ATMOSPHERE,
  imageBlur = DEFAULT_BACKDROP_IMAGE_BLUR,
  imageOpacity = DEFAULT_BACKDROP_IMAGE_OPACITY,
): void {
  const mode = !hasVibrancy ? "solid" : isAcrylic ? "acrylic" : "vibrancy";
  const clampedIntensity = Math.min(95, Math.max(10, Math.round(intensity)));
  const clampedAtmosphere = Math.min(3, Math.max(0, Math.round(atmosphere)));
  const clampedBlur = Math.min(64, Math.max(0, Math.round(imageBlur)));
  const clampedOpacity = Math.min(100, Math.max(5, Math.round(imageOpacity)));
  try {
    window.localStorage.setItem(BACKDROP_KIND_STORAGE_KEY, mode);
    window.localStorage.setItem(BACKDROP_INTENSITY_STORAGE_KEY, String(clampedIntensity));
    window.localStorage.setItem(BACKDROP_ATMOSPHERE_STORAGE_KEY, String(clampedAtmosphere));
    window.localStorage.setItem(BACKDROP_IMG_BLUR_STORAGE_KEY, String(clampedBlur));
    window.localStorage.setItem(BACKDROP_IMG_OPACITY_STORAGE_KEY, String(clampedOpacity));
  } catch {
    // Игнорируем ошибку сохранения в изолированном окружении.
  }
}

export interface ApplyAppearanceOptions {
  isLight: boolean;
  hasVibrancy: boolean;
  isAcrylic?: boolean;
  backdropIntensity?: number;
  backdropAtmosphere?: number;
  hasCustomImage?: boolean;
  backdropImageBlur?: number;
  backdropImageOpacity?: number;
}

let lastAppliedAppearanceKey = "";

/**
 * Применяет CSS-токены выбранной цветовой темы:
 * в режимах прозрачности/Acrylic вложенные карточки формируются как световая вуаль
 * поверх панели, а плотность тонирования масштабируется параметром `backdropIntensity`.
 */
export function applyAppearanceTheme(
  themeId: AppThemeId,
  accentHex: string,
  options: ApplyAppearanceOptions,
): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  const resolvedId = themeId in APP_THEMES ? themeId : (LEGACY_THEME_MAP[themeId] ?? DEFAULT_APP_THEME);
  const theme = APP_THEMES[resolvedId] ?? APP_THEMES[DEFAULT_APP_THEME];

  const isLight = Boolean(options.isLight);
  const hasVibrancy = Boolean(options.hasVibrancy);
  const hasCustomImage = Boolean(options.hasCustomImage);
  const translucentSurfaces = hasVibrancy || hasCustomImage;
  const isAcrylic = Boolean(hasVibrancy && options.isAcrylic);
  const intensity = Math.min(
    95,
    Math.max(10, Math.round(options.backdropIntensity ?? DEFAULT_BACKDROP_INTENSITY)),
  );
  const atmosphere = Math.min(
    3,
    Math.max(0, Math.round(options.backdropAtmosphere ?? DEFAULT_BACKDROP_ATMOSPHERE)),
  );
  const imageBlur = Math.min(
    64,
    Math.max(0, Math.round(options.backdropImageBlur ?? DEFAULT_BACKDROP_IMAGE_BLUR)),
  );
  const imageOpacity = Math.min(
    100,
    Math.max(5, Math.round(options.backdropImageOpacity ?? DEFAULT_BACKDROP_IMAGE_OPACITY)),
  );
  const rawHex = normalizeHex(accentHex) || DEFAULT_ACCENT_COLOR;
  const cacheKey = `${resolvedId}|${rawHex}|${isLight}|${hasVibrancy}|${hasCustomImage}|${isAcrylic}|${intensity}|${atmosphere}|${imageBlur}|${imageOpacity}`;
  if (cacheKey === lastAppliedAppearanceKey) {
    return;
  }
  lastAppliedAppearanceKey = cacheKey;

  const isOled = theme.id === "oled" && !isLight;
  const palette = isLight ? theme.light : theme.dark;
  const { fill: accentFill, text: accentText, hover: accentHover } = resolveAccessibleButtonFill(
    rawHex,
    isLight,
  );

  const roles = buildThemeSurfaceRoles(palette, rawHex, isLight, isOled);
  // Для рамок фокуса, обводок и мягких подложек гарантируем заметный контраст (>= 3.1:1) даже у светлых пастелей в Light-режиме.
  const edgeAccent = readableColor(rawHex, [roles.panelBg, roles.cardBg], 3.1);
  const edgeRgb = colorRgb(edgeAccent).join(", ");

  root.dataset.theme = isLight ? "light" : "dark";
  root.dataset.backdrop = !hasVibrancy ? "none" : isAcrylic ? "acrylic" : "vibrancy";
  root.dataset.appTheme = theme.id;
  root.dataset.atmosphere = String(atmosphere);
  root.dataset.customBackdrop = hasCustomImage ? "1" : "0";

  root.style.setProperty("--backdrop-img-blur", `${imageBlur}px`);
  root.style.setProperty("--backdrop-img-opacity", (imageOpacity / 100).toFixed(3));

  // Базовый слой окна и панели с плавным управлением интенсивностью (`10..95`)
  const t = (intensity - 10) / 85;
  const backdropAlpha = isAcrylic
    ? isOled
      ? 0.22 + t * 0.68
      : isLight
        ? 0.06 + t * 0.54
        : 0.10 + t * 0.68
    : isOled
      ? 0.56 + t * 0.40
      : isLight
        ? 0.30 + t * 0.50
        : 0.44 + t * 0.48;

  const panelAlpha = isAcrylic
    ? (isLight ? 0.56 + t * 0.24 : 0.50 + t * 0.28)
    : hasCustomImage && !hasVibrancy
      ? (isLight ? 0.68 + t * 0.20 : 0.66 + t * 0.22)
      : (isLight ? 0.74 + t * 0.16 : 0.74 + t * 0.16);
  const panelColor = !translucentSurfaces
    ? roles.panelBg
    : isAcrylic && !isLight
      ? mixColor(palette.panel, palette.highlight, isOled ? 0.05 : 0.12)
      : roles.vibrancyPanelBg;

  root.style.setProperty("--canvas-bg", hasVibrancy ? "transparent" : roles.baseBg);
  root.style.setProperty(
    "--backdrop-tint",
    hasVibrancy ? rgbaFromHex(roles.baseBg, backdropAlpha) : "transparent",
  );
  root.style.setProperty(
    "--surface-panel",
    translucentSurfaces ? rgbaFromHex(panelColor, panelAlpha) : roles.panelBg,
  );
  root.style.setProperty(
    "--surface-input",
    translucentSurfaces ? rgbaFromHex(roles.inputBg, isAcrylic ? 0.56 : 0.72) : roles.inputBg,
  );
  root.style.setProperty(
    "--surface-queue-card",
    translucentSurfaces
      ? rgbaFromHex(roles.queueCardBg, isLight ? (isAcrylic ? 0.84 : 0.90) : (isAcrylic ? 0.78 : 0.86))
      : roles.queueCardBg,
  );
  root.style.setProperty(
    "--surface-queue-card-hover",
    translucentSurfaces
      ? rgbaFromHex(roles.queueCardHoverBg, isLight ? (isAcrylic ? 0.88 : 0.94) : (isAcrylic ? 0.86 : 0.92))
      : roles.queueCardHoverBg,
  );
  root.style.setProperty(
    "--surface-overlay",
    isAcrylic ? rgbaFromHex(roles.overlayBg, 0.97) : roles.overlayBg,
  );

  // Вложенные карточки и элементы управления:
  // в тёмной теме под прозрачным окном или пользовательскими обоями используются полупрозрачные
  // осветляющие слои `cardHighlight`, что гарантирует ступеньку Card > Stub > Panel.
  if (translucentSurfaces) {
    if (isLight) {
      root.style.setProperty("--tool-ready-bg", rgbaFromHex(roles.cardBg, isAcrylic ? 0.86 : 0.94));
      root.style.setProperty("--tool-stub-bg", rgbaFromHex(roles.cardBg, isAcrylic ? 0.36 : 0.42));
      root.style.setProperty("--tool-hover-bg", rgbaFromHex(roles.lightHoverTint, isAcrylic ? 0.94 : 0.98));
      root.style.setProperty("--surface-card-muted", rgbaFromHex(roles.cardBg, isAcrylic ? 0.36 : 0.42));
      root.style.setProperty("--surface-elevated", rgbaFromHex(roles.cardBg, isAcrylic ? 0.80 : 0.90));
      root.style.setProperty("--surface-hover", rgbaFromHex(roles.lightHoverTint, isAcrylic ? 0.90 : 0.96));
    } else {
      const stubTint = isOled ? 0.05 : 0.05;
      const readyTint = isOled ? 0.115 : 0.12;
      const hoverTint = isOled ? 0.18 : 0.19;
      const elevatedTint = isOled ? 0.13 : 0.145;

      root.style.setProperty("--tool-ready-bg", rgbaFromHex(roles.cardHighlight, readyTint));
      root.style.setProperty("--tool-stub-bg", rgbaFromHex(roles.cardHighlight, stubTint));
      root.style.setProperty("--tool-hover-bg", rgbaFromHex(roles.cardHighlight, hoverTint));
      root.style.setProperty("--surface-card-muted", rgbaFromHex(roles.cardHighlight, stubTint));
      root.style.setProperty("--surface-elevated", rgbaFromHex(roles.cardHighlight, elevatedTint));
      root.style.setProperty("--surface-hover", rgbaFromHex(roles.cardHighlight, hoverTint));
    }
  } else {
    root.style.setProperty("--tool-ready-bg", roles.cardBg);
    root.style.setProperty("--tool-stub-bg", roles.cardStubBg);
    root.style.setProperty("--tool-hover-bg", roles.hoverBg);
    root.style.setProperty("--surface-card-muted", roles.cardStubBg);
    root.style.setProperty("--surface-elevated", roles.elevatedBg);
    root.style.setProperty("--surface-hover", roles.hoverBg);
  }

  root.style.setProperty(
    "--border-subtle",
    rgbaFromHex(roles.borderBase, isOled ? 0.16 : isLight ? 0.11 : 0.11),
  );
  root.style.setProperty(
    "--border-strong",
    rgbaFromHex(roles.borderBase, isOled ? 0.28 : isLight ? 0.22 : 0.21),
  );

  root.style.setProperty("--text-primary", roles.primary);
  root.style.setProperty("--text-secondary", roles.secondary);
  root.style.setProperty("--text-muted", roles.muted);

  root.style.setProperty("--accent", accentFill);
  root.style.setProperty("--accent-hover", accentHover);
  root.style.setProperty("--accent-ink", roles.accentText);
  root.style.setProperty("--accent-edge", edgeAccent);
  root.style.setProperty("--accent-soft", `rgba(${edgeRgb}, ${isLight ? 0.14 : 0.17})`);
  root.style.setProperty("--accent-border", `rgba(${edgeRgb}, ${isLight ? 0.46 : 0.48})`);
  root.style.setProperty("--accent-text", accentText);

  const dangerBase = isLight ? "#c2414c" : "#df737d";
  const successBase = isLight ? "#2b7a58" : "#62c294";
  const warningBase = isLight ? "#a36a1b" : "#e3b562";

  root.style.setProperty("--danger", dangerBase);
  root.style.setProperty("--danger-ink", readableColor(dangerBase, roles.backgrounds, 5.0));
  root.style.setProperty("--danger-soft", rgbaFromHex(dangerBase, isLight ? 0.13 : 0.16));
  root.style.setProperty("--danger-border", rgbaFromHex(dangerBase, 0.36));

  root.style.setProperty("--success", successBase);
  root.style.setProperty("--success-ink", readableColor(successBase, roles.backgrounds, 5.0));
  root.style.setProperty("--success-soft", rgbaFromHex(successBase, isLight ? 0.13 : 0.16));
  root.style.setProperty("--success-border", rgbaFromHex(successBase, 0.36));

  root.style.setProperty("--warning", warningBase);
  root.style.setProperty("--warning-ink", readableColor(warningBase, roles.backgrounds, 5.0));
  root.style.setProperty("--warning-soft", rgbaFromHex(warningBase, isLight ? 0.14 : 0.16));

  const iconSurfaces = [
    roles.panelBg,
    roles.vibrancyPanelBg,
    roles.cardBg,
    roles.cardStubBg,
    roles.queueCardBg,
    roles.queueCardHoverBg,
    roles.hoverBg,
  ];
  for (const [key, baseCat] of Object.entries(BASE_CATEGORY_COLORS)) {
    const tintedBadge = mixColor(roles.inputBg, baseCat, 0.14);
    root.style.setProperty(
      `--cat-${key}`,
      readableColor(baseCat, [...iconSurfaces, tintedBadge], 5.2),
    );
  }
}
