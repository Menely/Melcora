/**
 * Pure sRGB / OKLab / OKLCH utilities for adapting color themes,
 * computing perceptual surface hierarchy (including over Mica and Acrylic),
 * and ensuring WCAG / APCA text contrast.
 */

export type Rgb = [number, number, number];

export interface ThemeModePalette {
  canvas: string;
  panel: string;
  /** Highlight tint (used to separate cards from panel in dark mode, and as pure card color in light mode). */
  highlight: string;
  hover?: string;
  input: string;
  overlay: string;
  textPrimary: string;
  textSecondary: string;
  textMuted: string;
}

export interface ThemeSurfaceRoles {
  baseBg: string;
  panelBg: string;
  vibrancyPanelBg: string;
  cardBg: string;
  cardStubBg: string;
  elevatedBg: string;
  hoverBg: string;
  inputBg: string;
  queueCardBg: string;
  queueCardHoverBg: string;
  overlayBg: string;
  cardHighlight: string;
  lightHoverTint: string;
  borderBase: string;
  primary: string;
  secondary: string;
  muted: string;
  accentText: string;
  backgrounds: string[];
}

/** Validates and normalizes a HEX color string to lowercase `#rrggbb`. */
export function normalizeHex(value: string): string | null {
  const trimmed = value.trim();
  if (/^#[\da-f]{6}$/i.test(trimmed)) return trimmed.toLowerCase();
  if (/^#[\da-f]{3}$/i.test(trimmed)) {
    return `#${trimmed
      .slice(1)
      .split("")
      .map((c) => c + c)
      .join("")}`.toLowerCase();
  }
  return null;
}

/** Converts a HEX color into an `[r, g, b]` tuple (`0..255`). */
export function colorRgb(hex: string): Rgb {
  const value = normalizeHex(hex) || "#5b76a8";
  return [1, 3, 5].map((i) => parseInt(value.slice(i, i + 2), 16)) as Rgb;
}

/** Formats an RGB tuple as a `#rrggbb` string. */
export function colorHex(rgb: Rgb): string {
  return `#${rgb
    .map((c) => Math.round(Math.max(0, Math.min(255, c))).toString(16).padStart(2, "0"))
    .join("")}`;
}

/** Linearly interpolates two sRGB colors by `amount` (`0..1`). */
export function mixColor(base: string, tint: string, amount: number): string {
  const a = colorRgb(base);
  const b = colorRgb(tint);
  const t = Math.max(0, Math.min(1, amount));
  return colorHex(a.map((v, i) => v + (b[i] - v) * t) as Rgb);
}

const toLinear = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
const toEncoded = (v: number) =>
  v <= 0.0031308 ? v * 12.92 : 1.055 * Math.max(0, v) ** (1 / 2.4) - 0.055;

/** Computes WCAG relative luminance (`0..1`). */
export function relativeLuminance(hex: string): number {
  return colorRgb(hex)
    .map((v) => toLinear(v / 255))
    .reduce((sum, v, idx) => sum + v * [0.2126, 0.7152, 0.0722][idx], 0);
}

/** Returns the WCAG 2.1 contrast ratio between two colors. */
export function contrastRatio(a: string, b: string): number {
  const x = relativeLuminance(a);
  const y = relativeLuminance(b);
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

function toOklch(hex: string): [number, number, number] {
  const [r, g, b] = colorRgb(hex).map((v) => toLinear(v / 255));
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return [L, Math.hypot(A, B), Math.atan2(B, A)];
}

function oklchToLinearRgb(L: number, C: number, h: number): Rgb {
  const a = C * Math.cos(h);
  const b = C * Math.sin(h);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

function maxGamutChroma(lightness: number, h: number): number {
  const L = Math.max(0, Math.min(1, lightness));
  const inGamut = (v: Rgb) => v.every((c) => c >= -0.000001 && c <= 1.000001);
  let low = 0;
  let high = 0.4;
  for (let i = 0; i < 20; i++) {
    const mid = (low + high) / 2;
    if (inGamut(oklchToLinearRgb(L, mid, h))) {
      low = mid;
    } else {
      high = mid;
    }
  }
  return low;
}

function fromOklch(lightness: number, chroma: number, h: number): string {
  const L = Math.max(0, Math.min(1, lightness));
  const C = Math.min(Math.max(0, chroma), maxGamutChroma(L, h));
  return colorHex(oklchToLinearRgb(L, C, h).map((v) => toEncoded(v) * 255) as Rgb);
}

/** Mixes two colors in perceptually uniform OKLab space. */
export function mixOklabHex(base: string, tint: string, amount: number): string {
  const t = Math.max(0, Math.min(1, amount));
  const [l1, c1, h1] = toOklch(base);
  const [l2, c2, h2] = toOklch(tint);
  const a = c1 * Math.cos(h1) * (1 - t) + c2 * Math.cos(h2) * t;
  const b = c1 * Math.sin(h1) * (1 - t) + c2 * Math.sin(h2) * t;
  return fromOklch(l1 + (l2 - l1) * t, Math.hypot(a, b), Math.atan2(b, a));
}

/** Shifts OKLCH lightness while preserving hue, gamut-clipping only when leaving sRGB. */
export function shiftLightness(hex: string, delta: number): string {
  const [oldL, oldC, h] = toOklch(hex);
  return fromOklch(oldL + delta, oldC, h);
}

/** Shifts sRGB brightness by the given percentage (for hover/active states). */
export function adjustBrightness(hex: string, percent: number): string {
  const [r, g, b] = colorRgb(hex);
  const amt = Math.round(2.55 * percent);
  return colorHex([r + amt, g + amt, b + amt]);
}

function shiftReadableTone(hex: string, delta: number): string {
  const [oldL, oldC, h] = toOklch(hex);
  const targetL = Math.max(0, Math.min(1, oldL + delta));
  return fromOklch(targetL, oldC, h);
}

/**
 * Finds a readable shade of the input color over a set of backgrounds (`>= minimum` WCAG).
 * Automatically shifts lightness up for dark backgrounds and down for light backgrounds.
 */
export function readableColor(color: string, backgrounds: string[], minimum = 4.5): string {
  const source = normalizeHex(color) || "#5b76a8";
  const passes = (candidate: string) =>
    backgrounds.every((bg) => contrastRatio(candidate, bg) >= minimum);
  if (passes(source)) return source;

  const [L] = toOklch(source);
  const avgLum =
    backgrounds.reduce((sum, bg) => sum + relativeLuminance(bg), 0) /
    Math.max(1, backgrounds.length);
  const lightSurface = avgLum > 0.42;

  for (let i = 1; i <= 100; i++) {
    const delta = lightSurface ? (-L * i) / 100 : ((1 - L) * i) / 100;
    const candidate = shiftReadableTone(source, delta);
    if (passes(candidate)) return candidate;
  }
  return lightSurface ? "#111318" : "#f5f7fb";
}

/** Returns a high-contrast foreground text color (`#111318` or `#ffffff`) for a background. */
export function onColor(background: string): string {
  return contrastRatio("#111318", background) >= contrastRatio("#ffffff", background)
    ? "#111318"
    : "#ffffff";
}

/**
 * Resolves an accent button fill preserving its true hue (including brand `#ff5126`)
 * while guaranteeing text contrast `>= 4.65:1`.
 * Deep tones (`L <= 0.635`: blue, purple, crimson) use white text `#ffffff`,
 * while light, pastel, and coral `#ff5126` (`L > 0.635`) use dark text `#111318`.
 */
export function resolveAccessibleButtonFill(
  accent: string,
  isLight = false,
): { fill: string; text: string; hover: string } {
  const norm = normalizeHex(accent) || "#ff5126";
  const [rawL, rawC, h] = toOklch(norm);

  // Gently clamp only extreme neon chroma while keeping brand coral `#ff5126` intact.
  const maxC = isLight ? 0.28 : 0.24;
  let tunedL = rawL;
  const tunedC = Math.min(rawC, maxC);
  if (!isLight && rawL > 0.85 && tunedC > 0.14) {
    tunedL = rawL - 0.035;
  }

  let fill = tunedL !== rawL || tunedC !== rawC ? fromOklch(tunedL, tunedC, h) : norm;
  const preferWhite = rawL <= 0.648;
  const text = preferWhite ? "#ffffff" : "#111318";

  if (contrastRatio(text, fill) < 4.65) {
    const [bL, bC, bH] = toOklch(fill);
    const step = preferWhite ? -0.01 : 0.01;
    for (let i = 1; i <= 45; i++) {
      const candidate = fromOklch(bL + step * i, bC, bH);
      if (contrastRatio(text, candidate) >= 4.7) {
        fill = candidate;
        break;
      }
    }
  }

  const hoverDelta = isLight ? -0.045 : preferWhite ? 0.055 : 0.04;
  const hover = shiftLightness(fill, hoverDelta);
  return { fill, text, hover };
}

/**
 * Builds a consistent surface and text hierarchy following WinUI 3 / APCA guidelines:
 * - in dark themes: `canvas < panel < stub < card < hover` via upward mixing (`mixColor` toward `highlight`),
 *   so cards remain visibly brighter than panels even over bright system Mica / Acrylic;
 * - text and icons are verified against worst-case brightened surfaces (including Mica bleed-through).
 */
export function buildThemeSurfaceRoles(
  palette: ThemeModePalette,
  accent: string,
  isLight: boolean,
  isOled = false,
): ThemeSurfaceRoles {
  if (isLight) {
    const cardBg = palette.highlight;
    const cardStubBg = mixColor(palette.panel, cardBg, 0.38);
    const hoverBg = palette.hover ?? mixOklabHex(cardBg, accent, 0.075);
    const elevatedBg = mixColor(palette.panel, cardBg, 0.72);
    const queueCardBg = mixColor(palette.panel, palette.input, 0.42);
    const queueCardHoverBg = mixOklabHex(mixColor(palette.panel, palette.input, 0.16), accent, 0.085);
    const overlayBg = palette.overlay;
    const borderBase = mixOklabHex(palette.textPrimary, accent, 0.10);
    const lightHoverTint = mixOklabHex(cardBg, accent, 0.09);

    const restingBgs = [palette.canvas, palette.panel, cardBg, cardStubBg, queueCardBg, palette.input];
    const backgrounds = [...restingBgs, elevatedBg, hoverBg, queueCardHoverBg];

    return {
      baseBg: palette.canvas,
      panelBg: palette.panel,
      vibrancyPanelBg: palette.panel,
      cardBg,
      cardStubBg,
      elevatedBg,
      hoverBg,
      inputBg: palette.input,
      queueCardBg,
      queueCardHoverBg,
      overlayBg,
      cardHighlight: cardBg,
      lightHoverTint,
      borderBase,
      primary: readableColor(palette.textPrimary, backgrounds, 10.2),
      secondary: readableColor(palette.textSecondary, [...restingBgs, elevatedBg], 7.0),
      muted: readableColor(palette.textMuted, restingBgs, 5.2),
      accentText: readableColor(accent, backgrounds, 4.9),
      backgrounds,
    };
  }

  // Dark themes: build luminance steps from panel upward toward highlight,
  // slightly lifting the panel under translucent Mica so it never sinks below the window backdrop.
  const vibrancyPanelBg = mixColor(palette.panel, palette.highlight, isOled ? 0.03 : 0.075);
  const cardStubBg = mixColor(palette.panel, palette.highlight, isOled ? 0.05 : 0.05);
  const cardBg = mixColor(palette.panel, palette.highlight, isOled ? 0.115 : 0.12);
  const hoverBg = mixColor(palette.panel, palette.highlight, isOled ? 0.18 : 0.19);
  const elevatedBg = mixColor(palette.panel, palette.highlight, isOled ? 0.13 : 0.145);
  const queueCardBg = mixColor(palette.input, palette.panel, isOled ? 0.18 : 0.25);
  const queueCardHoverBg = mixOklabHex(mixColor(palette.panel, palette.input, 0.35), accent, 0.085);
  const borderBase = mixOklabHex(palette.highlight, accent, 0.08);

  // Simulate card brightening over light Mica/Acrylic so text stays crisp in worst-case contrast.
  const worstMicaCard = mixColor(cardBg, palette.highlight, isOled ? 0.05 : 0.14);
  const restingBgs = [
    palette.canvas,
    palette.panel,
    vibrancyPanelBg,
    cardStubBg,
    cardBg,
    worstMicaCard,
    queueCardBg,
    palette.input,
  ];
  const backgrounds = [...restingBgs, elevatedBg, hoverBg, queueCardHoverBg];

  const primary = readableColor(palette.textPrimary, [...restingBgs, elevatedBg], 9.2);
  const secondary = readableColor(palette.textSecondary, restingBgs, 6.4);
  const muted = readableColor(palette.textMuted, restingBgs, 4.8);

  return {
    baseBg: palette.canvas,
    panelBg: palette.panel,
    vibrancyPanelBg,
    cardBg,
    cardStubBg,
    elevatedBg,
    hoverBg,
    inputBg: palette.input,
    queueCardBg,
    queueCardHoverBg,
    overlayBg: palette.overlay,
    cardHighlight: palette.highlight,
    lightHoverTint: hoverBg,
    borderBase,
    primary:
      relativeLuminance(primary) > relativeLuminance(secondary) + 0.08
        ? primary
        : readableColor("#f7f9fc", backgrounds, 9.5),
    secondary,
    muted,
    accentText: readableColor(accent, [...restingBgs, elevatedBg], 4.8),
    backgrounds,
  };
}
