<script lang="ts">
  import SvgIcon from "./SvgIcon.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { resolveLogSourceMeta } from "../lib/toolRegistry";
  import type { LogEntry, ToolDefinition } from "../lib/types";

  type CompactLevelMode = "events" | "all" | "errors";

  let {
    logs = [],
    source = "ALL",
    tools = [],
    compact = false,
    showToolbar = true,
    showSourceBadge = false,
    levelFilter = "EVENTS",
    searchQuery = "",
    autoScroll = true,
    emptyText,
    onClearExternal,
  }: {
    logs?: LogEntry[];
    source?: string;
    tools?: ToolDefinition[];
    compact?: boolean;
    showToolbar?: boolean;
    showSourceBadge?: boolean;
    levelFilter?: string;
    searchQuery?: string;
    autoScroll?: boolean;
    emptyText?: string;
    onClearExternal?: () => void;
  } = $props();

  let compactMode = $state<CompactLevelMode>("events");
  let clearedBaseline = $state(0);
  let copyDone = $state(false);
  let userPinnedBottom = $state(true);
  let container: HTMLDivElement | null = $state(null);

  const LEVEL_LABELS: Record<string, string> = {
    TRC: "TRC",
    DBG: "DBG",
    INF: "INF",
    WRN: "WRN",
    ERR: "ERR",
    CRT: "CRT",
  };

  let normalizedSource = $derived(source.trim().toLowerCase());

  // Filter by source, verbosity level, search query, and local clear baseline.
  let scopedLogs = $derived.by(() => {
    const startIdx = Math.min(clearedBaseline, logs.length);
    const sliced = startIdx > 0 ? logs.slice(startIdx) : logs;
    if (!normalizedSource || normalizedSource === "all") return sliced;
    return sliced.filter((entry) => (entry.Source || "System").toLowerCase() === normalizedSource);
  });

  let visibleLogs = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    return scopedLogs.filter((entry) => {
      if (compact) {
        if (compactMode === "events" && (entry.Level === "DBG" || entry.Level === "TRC")) {
          return false;
        }
        if (
          compactMode === "errors" &&
          entry.Level !== "WRN" &&
          entry.Level !== "ERR" &&
          entry.Level !== "CRT"
        ) {
          return false;
        }
      } else if (levelFilter !== "ALL") {
        if (levelFilter === "EVENTS") {
          if (entry.Level === "DBG" || entry.Level === "TRC") return false;
        } else if (entry.Level !== levelFilter) {
          return false;
        }
      }

      if (!q) return true;
      const srcMeta = resolveLogSourceMeta(entry.Source, tools);
      return (
        entry.Message.toLowerCase().includes(q) ||
        entry.ExceptionInfo.toLowerCase().includes(q) ||
        srcMeta.label.toLowerCase().includes(q)
      );
    });
  });

  $effect(() => {
    if (
      visibleLogs.length >= 0 &&
      autoScroll &&
      userPinnedBottom &&
      container &&
      container.offsetParent !== null
    ) {
      container.scrollTop = container.scrollHeight;
    }
  });

  function handleScroll() {
    if (!container) return;
    const distance = container.scrollHeight - container.scrollTop - container.clientHeight;
    userPinnedBottom = distance < 24;
  }

  function handleClear() {
    if (onClearExternal) {
      onClearExternal();
    } else {
      clearedBaseline = logs.length;
    }
  }

  async function handleCopy() {
    if (visibleLogs.length === 0) return;
    const lines = visibleLogs.map((entry) => {
      const src = resolveLogSourceMeta(entry.Source, tools).label;
      const base = `[${entry.FormattedTimestamp}] [${entry.Level}] [${src}] ${entry.Message}`;
      return entry.ExceptionInfo ? `${base}\n${entry.ExceptionInfo}` : base;
    });
    try {
      await navigator.clipboard.writeText(lines.join("\n"));
      copyDone = true;
      setTimeout(() => (copyDone = false), 1400);
    } catch {
      // Clipboard may be temporarily unavailable; ignore without breaking the UI.
    }
  }
</script>

<div class="logs-panel-root" class:compact>
  {#if compact && showToolbar}
    <div class="compact-toolbar">
      <div class="mode-pills" role="tablist" aria-label={t("logs.compactToolbarAria")}>
        <button
          type="button"
          class="mode-btn"
          class:active={compactMode === "events"}
          onclick={() => (compactMode = "events")}
        >
          {t("logs.compactEvents")}
        </button>
        <button
          type="button"
          class="mode-btn"
          class:active={compactMode === "errors"}
          onclick={() => (compactMode = "errors")}
        >
          {t("logs.compactErrors")}
        </button>
        <button
          type="button"
          class="mode-btn"
          class:active={compactMode === "all"}
          onclick={() => (compactMode = "all")}
        >
          {t("logs.compactAll")} (DBG)
        </button>
      </div>

      <span class="logs-count tabular">{visibleLogs.length}</span>

      <div class="compact-actions">
        <button
          type="button"
          class="tool-mini-btn"
          title={t("common.copy")}
          disabled={visibleLogs.length === 0}
          onclick={handleCopy}
        >
          <SvgIcon name="Copy" size={12} />
          <span>{copyDone ? t("common.copied") : t("common.copy")}</span>
        </button>
        <button
          type="button"
          class="tool-mini-btn"
          title={t("logs.clear")}
          disabled={scopedLogs.length === 0}
          onclick={handleClear}
        >
          <SvgIcon name="Trash" size={12} />
          <span>{t("logs.clear")}</span>
        </button>
      </div>
    </div>
  {/if}

  <div class="logs-scroll scroll-area" bind:this={container} onscroll={handleScroll}>
    {#if visibleLogs.length === 0}
      <div class="empty-logs">{emptyText ?? t("logs.emptyDefault")}</div>
    {:else}
      {#each visibleLogs as entry, idx (`${entry.FullTimestamp}-${entry.Source}-${idx}`)}
        {@const srcMeta = resolveLogSourceMeta(entry.Source, tools)}
        <div class="log-entry lvl-{entry.Level}" class:with-source={showSourceBadge}>
          <span class="ts mono tabular">{entry.FormattedTimestamp}</span>
          <span class="lvl mono">{LEVEL_LABELS[entry.Level] ?? entry.Level}</span>
          {#if showSourceBadge}
            <span class="src-badge" style="--src-color: {srcMeta.color};">{srcMeta.label}</span>
          {/if}
          <span class="msg">{entry.Message}</span>
          {#if entry.ExceptionInfo}
            <div class="exc mono">{entry.ExceptionInfo}</div>
          {/if}
        </div>
      {/each}
    {/if}
  </div>
</div>

<style>
  .logs-panel-root {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    gap: 6px;
  }

  .compact-toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
    flex-wrap: wrap;
  }

  .mode-pills {
    display: inline-flex;
    padding: 2px;
    border-radius: var(--radius-xs);
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    gap: 2px;
  }

  .mode-btn {
    padding: 3px 8px;
    border: none;
    border-radius: 4px;
    font-size: 11px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .mode-btn:hover {
    color: var(--text-primary);
  }

  .mode-btn.active {
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 600;
  }

  .logs-count {
    font-size: 11px;
    color: var(--text-muted);
  }

  .compact-actions {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .tool-mini-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 7px;
    border-radius: var(--radius-xs);
    font-size: 11px;
    color: var(--text-secondary);
    background: var(--surface-card-muted);
  }

  .tool-mini-btn:hover:not(:disabled) {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .logs-scroll {
    flex: 1;
    min-height: 0;
    padding: 8px 10px;
    border-radius: var(--radius-md);
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 3px;
    user-select: text;
  }

  :global([data-theme="light"]) .logs-scroll {
    background: var(--surface-panel);
  }

  .empty-logs {
    margin: auto;
    font-size: 12px;
    color: var(--text-muted);
    text-align: center;
    padding: 12px;
  }

  .log-entry {
    display: grid;
    grid-template-columns: 58px 40px 1fr;
    align-items: start;
    gap: 8px;
    padding: 4px 6px;
    border-radius: var(--radius-xs);
    font-size: 12.5px;
    line-height: 1.42;
  }

  .logs-panel-root.compact .log-entry {
    grid-template-columns: 54px 36px 1fr;
    gap: 6px;
    padding: 3px 5px;
    font-size: 12px;
  }

  .log-entry.with-source {
    grid-template-columns: 58px 40px auto 1fr;
  }

  .log-entry:hover {
    background: var(--surface-hover);
  }

  .ts {
    color: var(--text-muted);
    font-size: 11px;
    padding-top: 2px;
  }

  .lvl {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.02em;
    color: var(--text-muted);
    background: var(--surface-card-muted);
    margin-top: 1px;
  }

  .lvl-INF .lvl {
    color: var(--accent-ink);
    background: var(--accent-soft);
  }

  .lvl-WRN .lvl {
    color: var(--warning-ink);
    background: var(--warning-soft);
  }

  .lvl-ERR .lvl,
  .lvl-CRT .lvl {
    color: var(--danger-ink);
    background: var(--danger-soft);
  }

  .src-badge {
    display: inline-flex;
    align-items: center;
    padding: 1px 7px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    color: var(--src-color);
    background: color-mix(in srgb, var(--src-color) 14%, transparent);
    white-space: nowrap;
    margin-top: 1px;
  }

  .msg {
    color: var(--text-primary);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .lvl-DBG .msg,
  .lvl-TRC .msg {
    color: var(--text-secondary);
  }

  .exc {
    grid-column: 2 / -1;
    margin-top: 2px;
    padding: 4px 8px;
    border-left: 2px solid var(--danger-border);
    background: var(--danger-soft);
    border-radius: 0 5px 5px 0;
    color: var(--danger-ink);
    font-size: 11.5px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
