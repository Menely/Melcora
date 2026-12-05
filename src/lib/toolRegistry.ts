import type { Component } from "svelte";
import { localizeToolTitle, t } from "./i18n/index.svelte";
import { categoryAccent } from "./icons";
import type { AppThemeId } from "./theme/palettes";
import type { AppSettings, BootstrapState, LogEntry, ToolDefinition } from "./types";
import AnalyticsView from "../views/AnalyticsView.svelte";
import ConverterView from "../views/ConverterView.svelte";
import TranscoderView from "../views/TranscoderView.svelte";
import DownloaderView from "../views/DownloaderView.svelte";
import ExtractorView from "../views/ExtractorView.svelte";
import HomeView from "../views/HomeView.svelte";
import LogsView from "../views/LogsView.svelte";
import SettingsView from "../views/SettingsView.svelte";

/**
 * Shared workspace context passed to any tool view rendered inside a tab or detached window.
 * Allows registering new tools with a single registry entry without editing routing logic.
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
 * Registry of implemented tool views.
 * To connect a new tool, add its `.svelte` view and register a factory here.
 */
const TOOL_VIEW_REGISTRY = new Map<string, ToolViewFactory>([
  ["transcoder", bindToolView(TranscoderView, (ctx) => ({
    osFamily: ctx.bootstrap.osFamily,
    logs: ctx.logs,
    incomingPaths: ctx.incomingPaths,
    isActive: ctx.isActive,
    onConsumeIncoming: ctx.onConsumeIncoming,
  }))],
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
      storage: ctx.bootstrap.storage,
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

/** Dynamically register a tool view in the registry by tag name. */
export function registerToolView<TProps extends Record<string, unknown>>(
  tag: string,
  component: Component<TProps>,
  buildProps: (ctx: ToolWorkspaceContext) => TProps,
): void {
  const key = tag.trim().toLowerCase();
  if (!key) return;
  TOOL_VIEW_REGISTRY.set(key, bindToolView(component, buildProps));
}

/** Resolve view component and props for the given tool tag, or `null` for stub modules. */
export function resolveToolView(tag: string, ctx: ToolWorkspaceContext): ResolvedToolView | null {
  const factory = TOOL_VIEW_REGISTRY.get(tag.trim().toLowerCase());
  return factory ? factory(ctx) : null;
}

const SYSTEM_LOG_SOURCES: Record<string, { color: string }> = {
  system: { color: "var(--text-muted)" },
  mediainfo: { color: "var(--cat-general, #88a3cc)" },
};

/** Return localized display label and accent color for a log source tag. */
export function resolveLogSourceMeta(
  source: string | undefined,
  tools: ToolDefinition[] = [],
): { tag: string; label: string; color: string } {
  const clean = (source ?? "").trim() || "System";
  const lower = clean.toLowerCase();

  if (lower === "system") {
    return { tag: clean, label: t("logs.systemSource"), color: SYSTEM_LOG_SOURCES.system.color };
  }
  if (lower === "mediainfo") {
    return { tag: clean, label: "MediaInfo", color: SYSTEM_LOG_SOURCES.mediainfo.color };
  }

  const def = tools.find((item) => item.tag.toLowerCase() === lower);
  if (def) {
    return {
      tag: def.tag,
      label: localizeToolTitle(def.tag, def.title),
      color: categoryAccent(def.category),
    };
  }

  return { tag: clean, label: clean, color: "var(--accent-ink)" };
}

/** Collect deduplicated log source entries for the global log filter dropdown. */
export function collectAvailableLogSources(
  logs: LogEntry[],
  tools: ToolDefinition[] = [],
): Array<{ tag: string; label: string }> {
  const seen = new Map<string, { tag: string; label: string }>();
  seen.set("system", { tag: "System", label: t("logs.systemSource") });

  for (const def of tools) {
    if (def.tag === "Home" || def.tag === "GlobalLogs") continue;
    if (def.isAvailable) {
      seen.set(def.tag.toLowerCase(), {
        tag: def.tag,
        label: localizeToolTitle(def.tag, def.title),
      });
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
