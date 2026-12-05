<script lang="ts">
  import SvgIcon from "./SvgIcon.svelte";
  import {
    localizeStorageDescription,
    localizeStorageNotice,
    localizeStorageTitle,
    t,
  } from "../lib/i18n/index.svelte";
  import { api } from "../lib/ipc";
  import type { StorageControl, StorageReport } from "../lib/types";

  let { storage, onClearTemp, embedded = false }: {
    storage?: StorageReport;
    onClearTemp: () => Promise<void>;
    embedded?: boolean;
  } = $props();

  let errorMessage = $state("");
  let showInternalPaths = $state(false);
  let showExternalPaths = $state(false);

  const PRIMARY_IDS = new Set(["data", "logs", "temp", "tools", "webview"]);
  const EXTERNAL_IDS = new Set([
    "runtime-data",
    "runtime-cache",
    "runtime-config",
    "system-history",
    "browser-cookies",
  ]);

  let groupedEntries = $derived.by(() => {
    const all = storage?.entries ?? [];
    const primary = all.filter((e) => PRIMARY_IDS.has(e.id));
    const external = all.filter((e) => EXTERNAL_IDS.has(e.id));
    const internal = all.filter((e) => !PRIMARY_IDS.has(e.id) && !EXTERNAL_IDS.has(e.id));
    return { primary, internal, external };
  });

  function controlLabel(control: StorageControl): string {
    return t(`storage.control.${control}`);
  }

  async function openDirectory(path: string) {
    errorMessage = "";
    try {
      await api.openPathInShell(path, false);
    } catch (error) {
      errorMessage = t("storage.openDirError", { error: String(error) });
    }
  }
</script>

<section
  class="storage-panel"
  class:module-card={!embedded}
  class:is-embedded={embedded}
  aria-label={t("storage.aria")}
>
  <div class="cleanup-row cleanup-top">
    <div>
      <div class="cleanup-title">{t("storage.clearTempTitle")}</div>
      <p>{t("storage.clearTempDesc")}</p>
    </div>
    <button type="button" class="btn" onclick={onClearTemp}>
      <SvgIcon name="Trash" size={14} />
      <span>{t("storage.clearTempBtn")}</span>
    </button>
  </div>
  {#if errorMessage}<p class="error" role="alert">{errorMessage}</p>{/if}

  {#if storage}
    <p class="intro">{t("storage.intro")}</p>
    {#each storage.notices as notice (notice)}
      <p class="notice">{localizeStorageNotice(notice)}</p>
    {/each}

    {#snippet entryRows(entries: StorageReport["entries"])}
      <dl class="storage-list">
        {#each entries as entry (entry.id)}
          {@const title = localizeStorageTitle(entry.id, entry.title)}
          {@const description = localizeStorageDescription(entry.id, entry.description)}
          <div class="storage-row">
            <div class="storage-content">
              <dt>{title}</dt>
              <dd>
                <span class="control">{controlLabel(entry.control)}</span>
                {#if entry.path}<code>{entry.path}</code>{/if}
                <p>{description}</p>
              </dd>
            </div>
            {#if entry.openPath}
              <button
                type="button"
                class="btn"
                aria-label={t("storage.openDirAria", { title })}
                onclick={() => entry.openPath && openDirectory(entry.openPath)}
              >
                <SvgIcon name="Folder" size={14} />
                <span>{t("common.open")}</span>
              </button>
            {/if}
          </div>
        {/each}
      </dl>
    {/snippet}

    {#if groupedEntries.primary.length > 0}
      <div class="sub-group-title">{t("storage.groupPrimary")}</div>
      {@render entryRows(groupedEntries.primary)}
    {/if}

    {#if groupedEntries.internal.length > 0}
      <div class="sub-accordion">
        <button
          type="button"
          class="sub-acc-btn"
          aria-expanded={showInternalPaths}
          onclick={() => (showInternalPaths = !showInternalPaths)}
        >
          <span>{t("storage.groupInternal", { count: groupedEntries.internal.length })}</span>
          <span class="sub-acc-chevron" class:open={showInternalPaths}>
            <SvgIcon name="ChevronRight" size={14} strokeWidth={2.2} />
          </span>
        </button>
        {#if showInternalPaths}
          <div class="sub-acc-body">
            {@render entryRows(groupedEntries.internal)}
          </div>
        {/if}
      </div>
    {/if}

    {#if groupedEntries.external.length > 0}
      <div class="sub-accordion">
        <button
          type="button"
          class="sub-acc-btn"
          aria-expanded={showExternalPaths}
          onclick={() => (showExternalPaths = !showExternalPaths)}
        >
          <span>{t("storage.groupExternal", { count: groupedEntries.external.length })}</span>
          <span class="sub-acc-chevron" class:open={showExternalPaths}>
            <SvgIcon name="ChevronRight" size={14} strokeWidth={2.2} />
          </span>
        </button>
        {#if showExternalPaths}
          <div class="sub-acc-body">
            {@render entryRows(groupedEntries.external)}
          </div>
        {/if}
      </div>
    {/if}
  {:else}
    <p class="intro">{t("storage.unavailable")}</p>
  {/if}
</section>

<style>
  .storage-panel { padding: 14px 16px; }
  .storage-panel.is-embedded { padding: 0; }
  .intro, .notice, .error { margin: 0 0 10px; font-size: 12px; line-height: 1.5; }
  .intro { color: var(--text-secondary); margin-top: 10px; }
  .notice { padding: 10px 12px; background: var(--surface-input); border: 1px solid var(--border-subtle); border-radius: var(--radius-sm); }
  .sub-group-title { font-size: 11.5px; font-weight: 600; color: var(--text-muted); margin: 12px 0 4px; }
  .storage-list { margin: 0; }
  .storage-row, .cleanup-row { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; padding: 11px 0; border-top: 1px solid var(--border-subtle); }
  .cleanup-top { border-top: none; padding-top: 0; }
  .storage-content { min-width: 0; }
  dt, .cleanup-title { font-size: 13px; font-weight: 550; }
  dd { margin: 4px 0 0; }
  .control { display: block; font-size: 11px; color: var(--text-muted); margin-bottom: 5px; }
  code { display: block; font-size: 11.5px; overflow-wrap: anywhere; color: var(--text-primary); user-select: text; }
  dd p, .cleanup-row p { margin: 5px 0 0; color: var(--text-secondary); font-size: 11.5px; line-height: 1.5; }
  button { flex-shrink: 0; }
  .sub-accordion { margin-top: 10px; border: 1px solid var(--border-subtle); border-radius: var(--radius-sm); background: var(--surface-input); overflow: hidden; }
  .sub-acc-btn { width: 100%; display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 9px 12px; background: transparent; border: none; color: var(--text-primary); font-size: 12.5px; font-weight: 550; text-align: left; }
  .sub-acc-btn:hover { background: var(--surface-hover-accent); }
  .sub-acc-chevron { display: inline-flex; color: var(--text-muted); transition: transform 180ms var(--ease-standard); }
  .sub-acc-chevron.open { transform: rotate(90deg); color: var(--accent-ink); }
  .sub-acc-body { padding: 0 12px 4px; }
  .error { margin-top: 8px; margin-bottom: 0; color: var(--danger); }
  @media (max-width: 560px) { .storage-row, .cleanup-row { flex-direction: column; gap: 10px; } }
</style>
