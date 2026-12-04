<script lang="ts">
  import { onMount, tick } from "svelte";
  import BrandMark from "./components/BrandMark.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import TitleBar, { type OpenTab } from "./components/TitleBar.svelte";
  import ToolStubView from "./components/ToolStubView.svelte";
  import { api, currentWindowLabel, events, subscribeSafe } from "./lib/ipc";
  import {
    ACCENT_COLOR_STORAGE_KEY,
    APP_THEME_STORAGE_KEY,
    applyAppearanceTheme,
    loadAccentColor,
    loadAppTheme,
    loadBackdropPreference,
    saveAccentColor,
    saveAppTheme,
    saveBackdropPreference,
  } from "./lib/theme/manager";
  import type { AppThemeId } from "./lib/theme/palettes";
  import { resolveToolView, type ToolWorkspaceContext } from "./lib/toolRegistry";
  import type { AppSettings, BootstrapState, LogEntry } from "./lib/types";
  import MediaInfoWindowView from "./views/MediaInfoWindowView.svelte";

  const params = new URLSearchParams(window.location.search);
  const detachedTag = params.get("detached");
  const mediaInfoPath = params.get("mediainfo");
  const winLabel = currentWindowLabel();

  const initialAppTheme = loadAppTheme();
  const initialAccentColor = loadAccentColor();
  let bootstrap = $state<BootstrapState | null>(null);
  let bootError = $state<string | null>(null);
  let actionError = $state<string | null>(null);
  let logs = $state<LogEntry[]>([]);
  let sidebarExpanded = $state(false);
  let appThemeId = $state<AppThemeId>(initialAppTheme);
  let accentColor = $state<string>(initialAccentColor);
  let currentIsLight = $state(false);
  let currentHasVibrancy = $state(true);
  let currentIsAcrylic = $state(false);
  let tabs = $state<OpenTab[]>([
    { id: "Home", tag: "Home", title: "Главная", isClosable: false },
  ]);
  let activeTabId = $state("Home");
  let pendingDropPaths = $state<string[]>([]);

  let activeTab = $derived(tabs.find((t) => t.id === activeTabId) ?? tabs[0]);
  let windowRevealed = $state(false);
  let tabMotionEnabled = $state(false);
  let windowShownOnce = false;

  function activateTab(nextId: string) {
    if (nextId === activeTabId) return;
    tabMotionEnabled = true;
    activeTabId = nextId;
  }

  async function revealWindowOnce() {
    if (windowShownOnce || typeof window === "undefined") return;
    windowShownOnce = true;
    await tick();
    const source = await Promise.race([
      new Promise<"raf">((resolve) => {
        window.requestAnimationFrame(() => {
          window.requestAnimationFrame(() => resolve("raf"));
        });
      }),
      new Promise<"timeout">((resolve) => {
        window.setTimeout(() => resolve("timeout"), 55);
      }),
    ]);
    try {
      await api.windowShow(winLabel, source);
    } catch {
      // Игнорируем ошибку показа окна в изолированном тестовом окружении.
    } finally {
      windowRevealed = true;
    }
  }

  function loadBootstrap() {
    bootError = null;
    api
      .getBootstrapState()
      .then((state) => {
        bootstrap = state;
        applyDomAppearance(state.settings, state.backdropActive);
        void revealWindowOnce();
      })
      .catch((err) => {
        bootError = err instanceof Error ? err.message : String(err);
        void revealWindowOnce();
      });
  }

  loadBootstrap();

  function selectAppTheme(nextTheme: AppThemeId) {
    appThemeId = nextTheme;
    saveAppTheme(nextTheme);
    applyAppearanceTheme(appThemeId, accentColor, {
      isLight: currentIsLight,
      hasVibrancy: currentHasVibrancy,
      isAcrylic: currentIsAcrylic,
    });
  }

  function selectAccentColor(nextHex: string) {
    accentColor = nextHex;
    saveAccentColor(nextHex);
    applyAppearanceTheme(appThemeId, accentColor, {
      isLight: currentIsLight,
      hasVibrancy: currentHasVibrancy,
      isAcrylic: currentIsAcrylic,
    });
  }

  function applyDomAppearance(settings: AppSettings, activeBackdrop: boolean) {
    const prefersDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? true;
    const isLight =
      settings.SelectedThemeIndex === 0 || (settings.SelectedThemeIndex === 2 && !prefersDark);
    const hasVibrancy = activeBackdrop && settings.SelectedBackdropIndex !== 3;
    const isAcrylic = hasVibrancy && settings.SelectedBackdropIndex === 2;
    currentIsLight = isLight;
    currentHasVibrancy = hasVibrancy;
    currentIsAcrylic = isAcrylic;
    saveBackdropPreference(hasVibrancy, isAcrylic);
    applyAppearanceTheme(appThemeId, accentColor, { isLight, hasVibrancy, isAcrylic });
  }

  const initialIsLight =
    typeof window !== "undefined" &&
    window.matchMedia?.("(prefers-color-scheme: dark)").matches === false;
  const isLinuxClient =
    typeof navigator !== "undefined" && /\bLinux\b/i.test(navigator.userAgent);
  const initialBackdrop = loadBackdropPreference(isLinuxClient);
  applyAppearanceTheme(initialAppTheme, initialAccentColor, {
    isLight: initialIsLight,
    hasVibrancy: initialBackdrop.hasVibrancy,
    isAcrylic: initialBackdrop.isAcrylic,
  });

  onMount(() => {

    api
      .getLogsHistory()
      .then((history) => {
        if (logs.length === 0) {
          logs = history;
        } else {
          const merged = [...history, ...logs];
          logs = merged.length > 1000 ? merged.slice(merged.length - 1000) : merged;
        }
      })
      .catch(() => {
        logs = [];
      });

    const mediaQuery = window.matchMedia?.("(prefers-color-scheme: dark)");
    const onSchemeChange = () => {
      if (!bootstrap || bootstrap.settings.SelectedThemeIndex !== 2) return;
      api
        .applyAppearance(bootstrap.settings.SelectedThemeIndex, bootstrap.settings.SelectedBackdropIndex)
        .then((active) => {
          if (bootstrap) applyDomAppearance(bootstrap.settings, active);
        });
    };
    mediaQuery?.addEventListener("change", onSchemeChange);

    const onStorageChange = (event: StorageEvent) => {
      if (event.key !== APP_THEME_STORAGE_KEY && event.key !== ACCENT_COLOR_STORAGE_KEY) return;
      appThemeId = loadAppTheme();
      accentColor = loadAccentColor();
      applyAppearanceTheme(appThemeId, accentColor, {
        isLight: currentIsLight,
        hasVibrancy: currentHasVibrancy,
        isAcrylic: currentIsAcrylic,
      });
    };
    window.addEventListener("storage", onStorageChange);

    let pendingLogsBuffer: LogEntry[] = [];
    let logsFlushTimer: number | null = null;
    const flushPendingLogs = () => {
      logsFlushTimer = null;
      if (pendingLogsBuffer.length === 0) return;
      const batch = pendingLogsBuffer;
      pendingLogsBuffer = [];
      const combined = logs.length === 0 ? batch : [...logs, ...batch];
      logs = combined.length > 1000 ? combined.slice(combined.length - 1000) : combined;
    };

    const unLog = subscribeSafe(events.onLogEntry, (entry) => {
      pendingLogsBuffer.push(entry);
      if (logsFlushTimer === null) {
        logsFlushTimer = window.setTimeout(flushPendingLogs, 60);
      }
    });

    const unDrop = subscribeSafe(events.onFileDrop, (payload) => {
      if (payload.windowLabel !== winLabel || payload.paths.length === 0) return;
      if (!detachedTag && !mediaInfoPath) {
        if (activeTab?.tag !== "Converter" && activeTab?.tag !== "Extractor") {
          openTool("Converter");
        }
      }
      pendingDropPaths = [...pendingDropPaths, ...payload.paths];
    });

    const unReattach = subscribeSafe(events.onReattachTab, (tag) => {
      if (!detachedTag && !mediaInfoPath) {
        openTool(tag);
      }
    });

    return () => {
      mediaQuery?.removeEventListener("change", onSchemeChange);
      window.removeEventListener("storage", onStorageChange);
      if (logsFlushTimer !== null) {
        window.clearTimeout(logsFlushTimer);
      }
      unLog();
      unDrop();
      unReattach();
    };
  });

  function resolveTool(tag: string) {
    return bootstrap?.tools.find((t) => t.tag.toLowerCase() === tag.toLowerCase());
  }

  async function refreshStatistics() {
    try {
      const stats = await api.getStatistics();
      if (bootstrap) bootstrap = { ...bootstrap, statistics: stats };
    } catch (err) {
      actionError = `Не удалось обновить статистику: ${String(err)}`;
    }
  }

  async function resetAllStatistics() {
    try {
      const stats = await api.resetStatistics();
      if (bootstrap) bootstrap = { ...bootstrap, statistics: stats };
    } catch (err) {
      actionError = `Не удалось сбросить статистику: ${String(err)}`;
    }
  }

  $effect(() => {
    if (!bootstrap) return;
    if (activeTab?.tag === "Home" || activeTab?.tag === "Analytics") {
      void refreshStatistics();
    }
  });

  function openTool(tag: string) {
    const def = resolveTool(tag);
    const existing = tabs.find((t) => t.tag.toLowerCase() === tag.toLowerCase());
    if (existing) {
      activateTab(existing.id);
      return;
    }

    if (!def) return;
    tabs = [
      ...tabs,
      {
        id: def.tag,
        tag: def.tag,
        title: def.title,
        isClosable: def.isClosable,
      },
    ];
    activateTab(def.tag);
    api.registerToolLaunch(def.tag).then(() => refreshStatistics());
  }

  function closeTab(id: string) {
    const target = tabs.find((t) => t.id === id);
    if (!target || !target.isClosable) return;
    const idx = tabs.findIndex((t) => t.id === id);
    tabs = tabs.filter((t) => t.id !== id);
    if (activeTabId === id) {
      activateTab(tabs[Math.max(0, idx - 1)]?.id ?? "Home");
    }
  }

  function reorderTabs(fromId: string, toId: string) {
    if (fromId === toId) return;
    const fromIdx = tabs.findIndex((t) => t.id === fromId);
    const toIdx = tabs.findIndex((t) => t.id === toId);
    if (fromIdx <= 0 || toIdx <= 0) return;
    const next = [...tabs];
    const [moved] = next.splice(fromIdx, 1);
    next.splice(toIdx, 0, moved);
    tabs = next;
  }

  async function detachTab(tab: OpenTab) {
    if (!tab.isClosable) return;
    try {
      await api.openDetachedToolWindow(tab.tag, tab.title);
      closeTab(tab.id);
    } catch (err) {
      actionError = `Не удалось открыть отдельное окно: ${String(err)}`;
    }
  }

  async function detachToolByTag(tag: string, title: string) {
    try {
      await api.openDetachedToolWindow(tag, title);
    } catch (err) {
      actionError = `Не удалось открыть отдельное окно: ${String(err)}`;
    }
  }

  function syncUpdatedSettings(updated: AppSettings, active?: boolean) {
    if (bootstrap) {
      bootstrap = {
        ...bootstrap,
        settings: updated,
        backdropActive: typeof active === "boolean" ? active : bootstrap.backdropActive,
      };
    }
    if (typeof active === "boolean") {
      applyDomAppearance(updated, active);
    }
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (detachedTag || mediaInfoPath) return;
    const isPrimaryMod =
      event.ctrlKey || (bootstrap?.osFamily === "macos" && event.metaKey);
    if (isPrimaryMod && event.key.toLowerCase() === "w") {
      event.preventDefault();
      closeTab(activeTabId);
    } else if (event.ctrlKey && event.key === "Tab") {
      event.preventDefault();
      if (tabs.length <= 1) return;
      const idx = tabs.findIndex((t) => t.id === activeTabId);
      const step = event.shiftKey ? -1 : 1;
      const nextIdx = (idx + step + tabs.length) % tabs.length;
      activateTab(tabs[nextIdx].id);
    } else if (event.key === "Escape" && !event.defaultPrevented) {
      const targetTag = (event.target as HTMLElement | null)?.tagName;
      if (targetTag === "INPUT" || targetTag === "SELECT" || targetTag === "TEXTAREA") return;
      if (actionError) {
        actionError = null;
        return;
      }
      activateTab("Home");
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

{#if bootstrap}
  <div class="app-shell" class:ready={windowRevealed} class:tab-motion={tabMotionEnabled}>
    <TitleBar
      appName={bootstrap.settings.AppName}
      {tabs}
      {activeTabId}
      detachedTag={detachedTag ?? (mediaInfoPath ? "Info" : null)}
      detachedTitle={
        mediaInfoPath
          ? "Подробности MediaInfo"
          : (resolveTool(detachedTag ?? "")?.title ?? detachedTag ?? "")
      }
      canReattach={Boolean(detachedTag)}
      onSelectTab={activateTab}
      onCloseTab={closeTab}
      onDetachTab={detachTab}
      onReorderTabs={reorderTabs}
      onReattach={() => detachedTag && api.reattachToolWindow(winLabel, detachedTag)}
      onMinimize={() => api.windowMinimize(winLabel)}
      onToggleMaximize={() => api.windowToggleMaximize(winLabel)}
      onCloseWindow={() => api.windowClose(winLabel)}
    />

    {#if mediaInfoPath}
      <main class="single-content">
        <MediaInfoWindowView filePath={mediaInfoPath} />
      </main>
    {:else if detachedTag}
      <main class="single-content">
        {@render toolPage(detachedTag, true)}
      </main>
    {:else}
      <div class="workspace-body">
        <Sidebar
          categories={bootstrap.categories}
          activeTag={activeTab?.tag ?? "Home"}
          expanded={sidebarExpanded}
          onToggleExpanded={() => (sidebarExpanded = !sidebarExpanded)}
          onSelectTool={openTool}
        />

        <main class="tab-content-host">
          {#each tabs as tab (tab.id)}
            <section class="tab-pane" class:active={tab.id === activeTabId}>
              {@render toolPage(tab.tag, tab.id === activeTabId)}
            </section>
          {/each}
        </main>
      </div>
    {/if}

    {#if actionError}
      <div class="action-banner panel" role="alert">
        <span>{actionError}</span>
        <button class="btn" type="button" onclick={() => (actionError = null)}>Закрыть</button>
      </div>
    {/if}
  </div>
{:else if bootError}
  <div class="boot-error-wrap">
    <div class="boot-error-card panel" role="alert">
      <div class="boot-error-head">
        <BrandMark variant="mark" height={22} />
        <h2>Не удалось запустить Melcora</h2>
      </div>
      <p class="boot-error-msg">{bootError}</p>
      <button class="btn btn-primary" type="button" onclick={loadBootstrap}>Повторить</button>
    </div>
  </div>
{:else}
  <div class="boot-loading" role="status">
    <BrandMark variant="mark" height={42} className="boot-mark" />
    <span>Инициализация Melcora...</span>
  </div>
{/if}

{#snippet toolPage(tag: string, isCurrent: boolean)}
  {#if bootstrap}
    {@const toolDef = resolveTool(tag)}
    {@const ctx: ToolWorkspaceContext = {
      bootstrap,
      tool: toolDef,
      logs,
      incomingPaths: pendingDropPaths,
      isActive: isCurrent,
      brandReady: windowRevealed,
      backdropActive: bootstrap.backdropActive,
      appThemeId,
      accentColor,
      onOpenTool: openTool,
      onDetachTool: (tool) => detachToolByTag(tool.tag, tool.title),
      onConsumeIncoming: () => (pendingDropPaths = []),
      onSettingsChanged: (updated, active) => syncUpdatedSettings(updated, active),
      onSelectAppTheme: selectAppTheme,
      onSelectAccentColor: selectAccentColor,
      onRefreshStatistics: refreshStatistics,
      onResetStatistics: resetAllStatistics,
      onClearAllLogs: () => (logs = []),
    }}
    {@const resolved = resolveToolView(tag, ctx)}
    {#if resolved}
      {@const ActiveView = resolved.component}
      <ActiveView {...resolved.props} />
    {:else if toolDef}
      <ToolStubView tool={toolDef} />
    {/if}
  {/if}
{/snippet}

<style>
  .app-shell {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--backdrop-tint);
  }

  .workspace-body {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  .single-content,
  .tab-content-host {
    flex: 1;
    min-width: 0;
    min-height: 0;
    position: relative;
  }

  .tab-pane {
    display: none;
    width: 100%;
    height: 100%;
  }

  .tab-pane.active {
    display: block;
  }

  .app-shell.tab-motion .tab-pane.active {
    animation: pane-enter 280ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes pane-enter {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .boot-loading {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
    color: var(--text-secondary);
    font-size: 13px;
  }

  .boot-loading :global(.boot-mark) {
    animation: boot-pulse 1.8s ease-in-out infinite;
  }

  @keyframes boot-pulse {
    0%, 100% { opacity: 0.72; transform: scale(0.98); }
    50% { opacity: 1; transform: scale(1.02); }
  }

  .boot-error-wrap {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: var(--backdrop-tint);
  }

  .boot-error-card {
    max-width: 460px;
    width: 100%;
    padding: 22px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
  }

  .boot-error-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .boot-error-card h2 {
    margin: 0;
    font-size: 16px;
  }

  .boot-error-msg {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
    word-break: break-word;
  }

  .action-banner {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 150;
    padding: 10px 14px;
    display: flex;
    align-items: center;
    gap: 12px;
    background: var(--surface-overlay);
    border-color: var(--danger-border);
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.16);
    font-size: 12.5px;
  }

  @media (prefers-reduced-motion: reduce) {
    .tab-pane,
    .boot-loading :global(.boot-mark) {
      animation: none;
    }
  }
</style>
