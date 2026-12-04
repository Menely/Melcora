import type { Component } from "svelte";
import { categoryAccent } from "./icons";
import type { AppThemeId } from "./theme/palettes";
import type { AppSettings, BootstrapState, LogEntry, ToolDefinition } from "./types";
import AnalyticsView from "../views/AnalyticsView.svelte";
import ConverterView from "../views/ConverterView.svelte";
import DownloaderView from "../views/DownloaderView.svelte";
import ExtractorView from "../views/ExtractorView.svelte";
import HomeView from "../views/HomeView.svelte";
import LogsView from "../views/LogsView.svelte";
import SettingsView from "../views/SettingsView.svelte";

/**
 * Единый контекст рабочего пространства, передаваемый любому модулю при рендере вкладки или окна.
 * Позволяет подключать новые инструменты одной записью в реестре без правки логики маршрутизации.
 */
export interface ToolWorkspaceContext {
  bootstrap: BootstrapState;
  tool: ToolDefinition | undefined;
  logs: LogEntry[];
  incomingPaths: string[];
  isActive: boolean;
  brandReady: boolean;
  backdropActive: boolean;
  appThemeId: AppThemeId;
  accentColor: string;
  onOpenTool: (tag: string) => void;
  onDetachTool: (tool: ToolDefinition) => void;
  onConsumeIncoming: () => void;
  onSettingsChanged: (updated: AppSettings, backdropActive?: boolean) => void;
  onSelectAppTheme: (theme: AppThemeId) => void;
  onSelectAccentColor: (hex: string) => void;
  onRefreshStatistics: () => void;
  onResetStatistics: () => Promise<void>;
  onClearAllLogs: () => void;
}

export interface ResolvedToolView {
  component: Component<Record<string, unknown>>;
  props: Record<string, unknown>;
}

type ToolViewFactory = (ctx: ToolWorkspaceContext) => ResolvedToolView;

function bindToolView<TProps extends Record<string, unknown>>(
  component: Component<TProps>,
  buildProps: (ctx: ToolWorkspaceContext) => TProps,
): ToolViewFactory {
  return (ctx) => ({
    component: component as unknown as Component<Record<string, unknown>>,
    props: buildProps(ctx),
  });
}

/**
 * Реестр готовых интерфейсов инструментов.
 * Чтобы подключить новый инструмент (например, `Transcoder`), достаточно создать его `.svelte`-экран
 * с компонентом `<ToolLogsPanel source="Transcoder" {logs} compact />` и зарегистрировать здесь.
 */
const TOOL_VIEW_REGISTRY = new Map<string, ToolViewFactory>([
  [
    "home",
    bindToolView(HomeView, (ctx) => ({
      appName: ctx.bootstrap.settings.AppName,
      categories: ctx.bootstrap.categories,
      statistics: ctx.bootstrap.statistics,
      brandReady: ctx.brandReady,
      onOpenTool: ctx.onOpenTool,
      onDetachTool: ctx.onDetachTool,
    })),
  ],
  [
    "converter",
    bindToolView(ConverterView, (ctx) => ({
      settings: ctx.bootstrap.settings,
      hasQaac: ctx.bootstrap.hasQaac,
      osFamily: ctx.bootstrap.osFamily,
      logs: ctx.logs,
      incomingPaths: ctx.incomingPaths,
      isActive: ctx.isActive,
      onConsumeIncoming: ctx.onConsumeIncoming,
      onSettingsChanged: (updated) => ctx.onSettingsChanged(updated),
    })),
  ],
  [
    "extractor",
    bindToolView(ExtractorView, (ctx) => ({
      settings: ctx.bootstrap.settings,
      osFamily: ctx.bootstrap.osFamily,
      logs: ctx.logs,
      incomingPaths: ctx.incomingPaths,
      isActive: ctx.isActive,
      onConsumeIncoming: ctx.onConsumeIncoming,
      onSettingsChanged: (updated) => ctx.onSettingsChanged(updated),
    })),
  ],
  [
    "downloader",
    bindToolView(DownloaderView, (ctx) => ({
      settings: ctx.bootstrap.settings,
      osFamily: ctx.bootstrap.osFamily,
      logs: ctx.logs,
      onSettingsChanged: (updated) => ctx.onSettingsChanged(updated),
    })),
  ],
  [
    "analytics",
    bindToolView(AnalyticsView, (ctx) => ({
      statistics: ctx.bootstrap.statistics,
      tools: ctx.bootstrap.tools,
      onRefresh: ctx.onRefreshStatistics,
      onReset: ctx.onResetStatistics,
    })),
  ],
  [
    "globallogs",
    bindToolView(LogsView, (ctx) => ({
      logs: ctx.logs,
      tools: ctx.bootstrap.tools,
      logsDir: ctx.bootstrap.logsDir,
      onClearView: ctx.onClearAllLogs,
    })),
  ],
  [
    "settings",
    bindToolView(SettingsView, (ctx) => ({
      settings: ctx.bootstrap.settings,
      appVersion: ctx.bootstrap.appVersion,
      tempDir: ctx.bootstrap.tempDir,
      osFamily: ctx.bootstrap.osFamily,
      backdropActive: ctx.backdropActive,
      appThemeId: ctx.appThemeId,
      accentColor: ctx.accentColor,
      onSelectAppTheme: ctx.onSelectAppTheme,
      onSelectAccentColor: ctx.onSelectAccentColor,
      onSettingsSaved: (updated, active) => ctx.onSettingsChanged(updated, active),
    })),
  ],
]);

/** Позволяет динамически подключить модуль инструмента в реестр по строковому тегу. */
export function registerToolView<TProps extends Record<string, unknown>>(
  tag: string,
  component: Component<TProps>,
  buildProps: (ctx: ToolWorkspaceContext) => TProps,
): void {
  const key = tag.trim().toLowerCase();
  if (!key) return;
  TOOL_VIEW_REGISTRY.set(key, bindToolView(component, buildProps));
}

/** Возвращает готовый компонент и пропсы для указанного тега или `null` для заглушки. */
export function resolveToolView(tag: string, ctx: ToolWorkspaceContext): ResolvedToolView | null {
  const factory = TOOL_VIEW_REGISTRY.get(tag.trim().toLowerCase());
  return factory ? factory(ctx) : null;
}

/** Целевые движки для ещё не подключённых модулей-заглушек. */
export const PLANNED_TOOL_ENGINES: Record<string, string> = {
  Transcoder: "FFmpeg (libx264, libx265, SVT-AV1, аппаратное ускорение)",
  Muxing: "FFmpeg / mkvmerge (муксинг потоков без перекодирования)",
  Downmix: "FFmpeg (pan / loudnorm фильтры многоканального звука)",
  AudioTrim: "FFmpeg (точная нарезка по таймкодам с копированием или перекодированием)",
  MetadataEditor: "FFmpeg (редактирование ID3, VorbisComments, MP4/MKV тегов)",
  MetadataClear: "FFmpeg (удаление метаданных, обложек и вложений)",
  Deband: "FFmpeg / ImageMagick (фильтрация градиентов и сглаживание)",
  Resize: "ImageMagick (масштабирование, профили сглаживания, WebP/AVIF)",
  PdfMaster: "LibreOffice + инструменты работы со страницами PDF",
};

const SYSTEM_LOG_SOURCES: Record<string, { label: string; color: string }> = {
  system: { label: "Система", color: "var(--text-muted)" },
  mediainfo: { label: "MediaInfo", color: "var(--cat-general, #88a3cc)" },
};

/** Возвращает локализованное название и цвет источника записи журнала. */
export function resolveLogSourceMeta(
  source: string | undefined,
  tools: ToolDefinition[] = [],
): { tag: string; label: string; color: string } {
  const clean = (source ?? "").trim() || "System";
  const lower = clean.toLowerCase();

  const sys = SYSTEM_LOG_SOURCES[lower];
  if (sys) {
    return { tag: clean, label: sys.label, color: sys.color };
  }

  const def = tools.find((item) => item.tag.toLowerCase() === lower);
  if (def) {
    return {
      tag: def.tag,
      label: def.title,
      color: categoryAccent(def.category),
    };
  }

  return { tag: clean, label: clean, color: "var(--accent-ink)" };
}

/** Формирует отсортированный список источников логов для фильтра общего журнала. */
export function collectAvailableLogSources(
  logs: LogEntry[],
  tools: ToolDefinition[] = [],
): Array<{ tag: string; label: string }> {
  const seen = new Map<string, { tag: string; label: string }>();
  seen.set("system", { tag: "System", label: "Система" });

  for (const def of tools) {
    if (def.tag === "Home" || def.tag === "GlobalLogs") continue;
    if (def.isAvailable) {
      seen.set(def.tag.toLowerCase(), { tag: def.tag, label: def.title });
    }
  }

  for (const entry of logs) {
    const meta = resolveLogSourceMeta(entry.Source, tools);
    const key = meta.tag.toLowerCase();
    if (!seen.has(key)) {
      seen.set(key, { tag: meta.tag, label: meta.label });
    }
  }

  return Array.from(seen.values());
}
