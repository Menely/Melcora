<script lang="ts">
  import SvgIcon from "../components/SvgIcon.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { api } from "../lib/ipc";
  import { collectAvailableLogSources } from "../lib/toolRegistry";
  import type { LogEntry, ToolDefinition } from "../lib/types";

  let {
    logs = [],
    tools = [],
    logsDir = "",
    onClearView = () => {},
  }: {
    logs?: LogEntry[];
    tools?: ToolDefinition[];
    logsDir?: string;
    onClearView?: () => void;
  } = $props();

  let sourceFilter = $state("ALL");
  let levelFilter = $state("EVENTS");
  let search = $state("");
  let autoScroll = $state(true);

  let sourceOptions = $derived(collectAvailableLogSources(logs, tools));
</script>

<div class="logs-page">
  <header class="logs-header">
    <h2>{t("logs.title")}</h2>

    <div class="logs-controls">
      <input
        class="field search-box"
        bind:value={search}
        placeholder={t("logs.searchPlaceholder")}
        aria-label={t("logs.searchAria")}
      />

      <select class="field" bind:value={sourceFilter} aria-label={t("logs.sourceAria")}>
        <option value="ALL">{t("logs.allSources")}</option>
        {#each sourceOptions as opt (opt.tag)}
          <option value={opt.tag}>{opt.label}</option>
        {/each}
      </select>

      <select class="field" bind:value={levelFilter} aria-label={t("logs.levelAria")}>
        <option value="EVENTS">{t("logs.levelEvents")}</option>
        <option value="ALL">{t("logs.levelAll")}</option>
        <option value="DBG">DBG</option>
        <option value="INF">INF</option>
        <option value="WRN">WRN</option>
        <option value="ERR">ERR</option>
        <option value="CRT">CRT</option>
      </select>

      <label class="chk">
        <input type="checkbox" bind:checked={autoScroll} />
        <span>{t("logs.autoScroll")}</span>
      </label>

      {#if logsDir}
        <button class="btn" onclick={() => api.openPathInShell(logsDir, false)}>
          <SvgIcon name="Folder" size={14} />
          <span>{t("logs.openFolder")}</span>
        </button>
      {/if}

      <button class="btn" onclick={onClearView}>
        <SvgIcon name="Trash" size={14} />
        <span>{t("logs.clear")}</span>
      </button>
    </div>
  </header>

  <div class="logs-body">
    <ToolLogsPanel
      {logs}
      {tools}
      source={sourceFilter}
      {levelFilter}
      searchQuery={search}
      {autoScroll}
      showSourceBadge={true}
      emptyText={t("logs.emptyFiltered")}
    />
  </div>
</div>

<style>
  .logs-page {
    height: 100%;
    padding: var(--layout-top) var(--layout-inset) var(--layout-inset);
    display: flex;
    flex-direction: column;
    gap: var(--card-gap);
    min-height: 0;
  }

  .logs-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: var(--header-row-height);
    flex-wrap: wrap;
    flex-shrink: 0;
  }

  h2 {
    margin: 0;
    font-size: 24px;
    font-weight: 700;
    line-height: 1.05;
    letter-spacing: -0.02em;
  }

  .logs-controls {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .search-box {
    width: 220px;
  }

  .chk {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-secondary);
    margin: 0 4px;
  }

  .logs-body {
    flex: 1;
    min-height: 0;
  }
</style>
