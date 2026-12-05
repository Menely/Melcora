<script lang="ts">
  import { onMount } from "svelte";
  import type { UnlistenFn } from "@tauri-apps/api/event";
  import { getLocale, t, type TranslationKey } from "../lib/i18n/index.svelte";
  import { api } from "../lib/ipc";
  import type { ToolPackageProgress, ToolPackagesCatalog, ToolPackageStatus } from "../lib/types";
  import { formatPackageSize, packageAction } from "../lib/toolPackages";

  let {
    embedded = false,
    onCatalogSummary = (_summary: { installed: number; total: number }) => {},
  }: {
    embedded?: boolean;
    onCatalogSummary?: (summary: { installed: number; total: number }) => void;
  } = $props();

  let catalog = $state.raw<ToolPackagesCatalog | null>(null);
  let progress = $state.raw<ToolPackageProgress | null>(null);
  let activeId = $state<string | null>(null);
  let loading = $state(false);
  let batchRunning = $state(false);
  let cancelling = $state(false);
  let message = $state("");
  let errorMessage = $state("");
  let disposed = false;
  let busyId = $derived(activeId ?? catalog?.busy_id ?? null);
  let pendingBatchItems = $derived(
    catalog
      ? catalog.packages.filter((item) => {
          const action = packageAction(item);
          return action === "install" || action === "update";
        })
      : [],
  );
  let missingBatchCount = $derived(
    pendingBatchItems.filter((item) => packageAction(item) === "install").length,
  );
  let progressPercent = $derived(progress && progress.total > 0
    ? Math.max(0, Math.min(100, progress.downloaded / progress.total * 100)) : undefined);

  $effect(() => {
    if (!catalog) return;
    const total = catalog.packages.length;
    const installed = catalog.packages.filter((p) => p.installed).length;
    onCatalogSummary({ installed, total });
  });

  function actionLabel(item: ToolPackageStatus): string {
    return t(`packages.action.${packageAction(item)}` as TranslationKey);
  }

  function phaseLabel(phase: string): string {
    const key = `packages.phase.${phase}` as TranslationKey;
    return phase === "download" || phase === "verify" || phase === "install" || phase === "complete"
      ? t(key)
      : t("packages.phase.install");
  }

  async function refresh(clearError = true) {
    if (loading) return;
    loading = true;
    if (clearError) errorMessage = "";
    try {
      const snapshot = await api.getToolPackages();
      if (!disposed) catalog = snapshot;
    } catch (error) {
      if (!disposed) errorMessage = t("packages.fetchError", { error: String(error) });
    } finally {
      if (!disposed) loading = false;
    }
  }

  async function install(item: ToolPackageStatus) {
    if (busyId || !item.available) return;
    activeId = item.id;
    progress = null;
    errorMessage = "";
    message = "";
    try {
      await api.installToolPackage(item.id);
      if (!disposed) message = t("packages.installDone", { name: item.name });
    } catch (error) {
      if (!disposed) errorMessage = `${item.name}: ${String(error)}`;
    } finally {
      if (!disposed) {
        activeId = null;
        progress = null;
        cancelling = false;
        await refresh(false);
      }
    }
  }

  async function installAllPending() {
    if (busyId || loading || batchRunning || pendingBatchItems.length === 0) return;
    const queue = [...pendingBatchItems];
    batchRunning = true;
    errorMessage = "";
    message = "";
    let installedCount = 0;
    try {
      for (const item of queue) {
        if (disposed || cancelling) break;
        activeId = item.id;
        progress = null;
        try {
          await api.installToolPackage(item.id);
          installedCount += 1;
        } catch (error) {
          if (!disposed) errorMessage = `${item.name}: ${String(error)}`;
          break;
        }
      }
      if (!disposed && installedCount > 0 && !errorMessage) {
        message = t("packages.batchDone", { count: installedCount });
      }
    } finally {
      if (!disposed) {
        batchRunning = false;
        activeId = null;
        progress = null;
        cancelling = false;
        await refresh(false);
      }
    }
  }

  async function cancel() {
    cancelling = true;
    try {
      const accepted = await api.cancelToolPackage();
      if (!disposed) message = accepted ? t("packages.cancelRequested") : t("packages.cancelTooLate");
    } catch (error) {
      if (!disposed) errorMessage = t("packages.cancelError", { error: String(error) });
    } finally {
      if (!disposed) cancelling = false;
    }
  }

  function reportDate(value: string): string {
    const date = new Date(value);
    return Number.isNaN(date.getTime())
      ? value
      : date.toLocaleString(getLocale() === "en" ? "en-US" : "ru-RU");
  }

  onMount(() => {
    let unlisten: UnlistenFn | undefined;
    let unlistenChanged: UnlistenFn | undefined;
    void api.onToolPackagesChanged(() => { if (!disposed) void refresh(false); }).then((stop) => {
      if (disposed) stop(); else unlistenChanged = stop;
    }).catch((error: unknown) => {
      if (!disposed) errorMessage = t("packages.listenCatalogError", { error: String(error) });
    });
    void api.onToolPackageProgress((event) => {
      if (disposed) return;
      progress = event;
      if (catalog) catalog = { ...catalog, busy_id: event.phase === "complete" ? null : event.id };
      if (event.phase === "complete" && !activeId) void refresh();
    }).then((stop) => {
      if (disposed) stop(); else unlisten = stop;
    }).catch((error: unknown) => {
      if (!disposed) errorMessage = t("packages.listenProgressError", { error: String(error) });
    });
    void refresh();
    return () => { disposed = true; unlisten?.(); unlistenChanged?.(); };
  });
</script>

<section
  class="tools-panel"
  class:module-card={!embedded}
  class:is-embedded={embedded}
  aria-label={t("packages.aria")}
  aria-busy={loading || Boolean(busyId)}
>
  <div class="panel-head">
    <div>
      <h3>{t("packages.heading")}</h3>
      <p class="description">{t("packages.subtitle")}</p>
    </div>
    <div class="head-actions">
      {#if pendingBatchItems.length > 0}
        <button
          type="button"
          class="btn btn-primary"
          disabled={loading || Boolean(busyId)}
          onclick={installAllPending}
        >
          {missingBatchCount > 0
            ? t("packages.installMissing", { count: pendingBatchItems.length })
            : t("packages.updateAll", { count: pendingBatchItems.length })}
        </button>
      {/if}
      <button type="button" class="btn" disabled={loading || Boolean(busyId)} onclick={() => refresh()}>
        {loading ? t("packages.checking") : t("packages.checkUpdates")}
      </button>
    </div>
  </div>
  {#if catalog}
    <div class="catalog-info">
      <span>{t("packages.toolsDirectory", { platform: catalog.platform })}</span>
      <code>{catalog.tools_directory}</code>
      {#if catalog.generated_at}<span>{t("packages.preparedAt", { date: reportDate(catalog.generated_at) })}</span>{/if}
    </div>
    {#if catalog.warning}<p class="notice" role="status">{catalog.warning}</p>{/if}
    <ul class="package-list">
      {#each catalog.packages as item (item.id)}
        {@const btnLabel = actionLabel(item)}
        <li class="package-row">
          <div class="package-info">
            <div class="package-title">
              <span>{item.name}</span>
              <span class={item.installed ? "badge installed" : "badge"}>{item.installed ? t("packages.installed") : t("packages.notInstalled")}</span>
            </div>
            <p class="versions">
              {#if item.installed}{t("packages.localVersion", { version: item.installed_version ?? t("packages.unknownVersion") })}{/if}
              {#if item.available}<span>{t("packages.availableVersion", { version: item.available_version ?? t("packages.versionNotSpecified"), size: formatPackageSize(item.size, getLocale()) })}</span>
              {:else}<span>{t("packages.notPublished")}</span>{/if}
            </p>
            <code>{item.path}</code>
            {#if item.id === "qaac"}<p class="description">{t("packages.qaacDesc")}</p>{/if}
            {#if item.id === "libreoffice"}<p class="description">{t("packages.libreofficeDesc")}</p>{/if}
            {#if item.license}<span class="license">{t("packages.license", { license: item.license })}</span>{/if}
          </div>
          <button type="button" class="btn" disabled={loading || Boolean(busyId) || !item.available}
            aria-label={`${btnLabel}: ${item.name}`}
            onclick={() => install(item)}>
            {busyId === item.id ? t("packages.installing") : btnLabel}
          </button>
        </li>
      {/each}
    </ul>
  {:else if loading}
    <p class="description" role="status">{t("packages.loadingCatalog")}</p>
  {/if}
  {#if busyId}
    <div class="install-progress" role="status">
      <div class="progress-head">
        <span>{progress?.id === busyId ? phaseLabel(progress.phase) : t("packages.phase.install")} · {busyId}</span>
        {#if activeId}
          <button type="button" class="btn" disabled={cancelling || progress?.phase === "install"} onclick={cancel}>
            {cancelling ? t("packages.cancelling") : t("common.cancel")}
          </button>
        {:else}<span class="description">{t("packages.otherWindow")}</span>{/if}
      </div>
      {#if progress?.id === busyId && progress.phase === "download"}
        <progress max="100" value={progressPercent} aria-label={t("packages.downloadProgressAria")}></progress>
        <span class="description">
          {progress.total > 0
            ? t("packages.downloadedOf", {
                downloaded: formatPackageSize(progress.downloaded, getLocale()),
                total: formatPackageSize(progress.total, getLocale()),
              })
            : formatPackageSize(progress.downloaded, getLocale())}
        </span>
      {/if}
    </div>
  {/if}
  {#if message}<p class="message" role="status">{message}</p>{/if}
  {#if errorMessage}<p class="error" role="alert">{errorMessage}</p>{/if}
</section>

<style>
  .tools-panel { padding: 14px 16px; }
  .tools-panel.is-embedded { padding: 0; }
  .panel-head, .package-row, .progress-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
  .head-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  h3 { margin: 0; font-size: 13px; font-weight: 600; }
  .description, .versions, .license, .catalog-info, .message, .error, .notice { font-size: 11.5px; line-height: 1.5; }
  .description, .versions, .license, .catalog-info { color: var(--text-secondary); }
  p { margin: 4px 0 0; }
  code { display: block; overflow-wrap: anywhere; font-size: 11px; user-select: text; color: var(--text-primary); }
  .catalog-info { display: grid; gap: 4px; padding: 12px 0; }
  .package-list { list-style: none; padding: 0; margin: 0; }
  .package-row { padding: 12px 0; border-top: 1px solid var(--border-subtle); }
  .package-info { min-width: 0; }
  .package-title { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; font-size: 13px; font-weight: 550; }
  .badge { font-size: 10px; font-weight: 400; color: var(--text-muted); }
  .installed { color: var(--success-ink); }
  .versions { display: flex; flex-wrap: wrap; gap: 4px 12px; margin-bottom: 4px; }
  .license { display: inline-block; margin-top: 4px; }
  button { flex-shrink: 0; }
  .notice, .install-progress { padding: 10px 12px; background: var(--surface-input); border: 1px solid var(--border-subtle); border-radius: var(--radius-sm); }
  .notice { margin-bottom: 12px; }
  .install-progress { margin-top: 10px; }
  .progress-head { align-items: center; font-size: 12px; }
  progress { display: block; width: 100%; height: 6px; margin: 10px 0 6px; accent-color: var(--accent); }
  .message, .error { margin-top: 12px; }
  .message { color: var(--text-secondary); }
  .error { color: var(--danger); overflow-wrap: anywhere; }
  @media (max-width: 560px) { .panel-head, .package-row { flex-direction: column; gap: 10px; } }
  @media (prefers-reduced-motion: reduce) { progress { animation: none; } }
</style>
