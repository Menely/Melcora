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

  let { storage, onClearTemp }: {
    storage?: StorageReport;
    onClearTemp: () => Promise<void>;
  } = $props();

  let errorMessage = $state("");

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

<section class="storage-panel module-card" aria-label={t("storage.aria")}>
  {#if storage}
    <p class="intro">{t("storage.intro")}</p>
    {#each storage.notices as notice (notice)}
      <p class="notice">{localizeStorageNotice(notice)}</p>
    {/each}
    <dl class="storage-list">
      {#each storage.entries as entry (entry.id)}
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
            <button type="button" class="btn" aria-label={t("storage.openDirAria", { title })}
              onclick={() => entry.openPath && openDirectory(entry.openPath)}>
              <SvgIcon name="Folder" size={14} />
              <span>{t("common.open")}</span>
            </button>
          {/if}
        </div>
      {/each}
    </dl>
  {:else}
    <p class="intro">{t("storage.unavailable")}</p>
  {/if}
  <div class="cleanup-row">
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
</section>

<style>
  .storage-panel { padding: 14px 16px; }
  .intro, .notice, .error { margin: 0 0 12px; font-size: 12px; line-height: 1.5; }
  .intro { color: var(--text-secondary); }
  .notice { padding: 10px 12px; background: var(--surface-input); border: 1px solid var(--border-subtle); border-radius: var(--radius-sm); }
  .storage-list { margin: 0; }
  .storage-row, .cleanup-row { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; padding: 12px 0; border-top: 1px solid var(--border-subtle); }
  .storage-content { min-width: 0; }
  dt, .cleanup-title { font-size: 13px; font-weight: 550; }
  dd { margin: 4px 0 0; }
  .control { display: block; font-size: 11px; color: var(--text-muted); margin-bottom: 5px; }
  code { display: block; font-size: 11.5px; overflow-wrap: anywhere; color: var(--text-primary); user-select: text; }
  dd p, .cleanup-row p { margin: 5px 0 0; color: var(--text-secondary); font-size: 11.5px; line-height: 1.5; }
  button { flex-shrink: 0; }
  .cleanup-row { padding-bottom: 0; }
  .error { margin-top: 12px; margin-bottom: 0; color: var(--danger); }
  @media (max-width: 560px) { .storage-row, .cleanup-row { flex-direction: column; gap: 10px; } }
</style>
