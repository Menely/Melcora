<script lang="ts">
  import SvgIcon from "../SvgIcon.svelte";
  import { formatBytesLocalized, t, type TranslationKey } from "../../lib/i18n/index.svelte";
  import { formatModelDownloadPercent } from "../../lib/backgroundRemover";
  import type { BgModelInfo, BgModelProgress } from "../../lib/types";

  let {
    selectedModel,
    models = [],
    disabled = false,
    downloadingModelId = null,
    downloadProgress = null,
    modelError = "",
    onSelectModel = (_id: string) => {},
    onDownloadModel = (_id: string) => {},
    onCancelDownload = () => {},
    onDeleteModel = (_id: string) => {},
    onOpenModelsFolder = () => {},
    onRefreshModels = () => {},
  }: {
    selectedModel: string;
    models?: BgModelInfo[];
    disabled?: boolean;
    downloadingModelId?: string | null;
    downloadProgress?: BgModelProgress | null;
    modelError?: string;
    onSelectModel?: (id: string) => void;
    onDownloadModel?: (id: string) => void;
    onCancelDownload?: () => void;
    onDeleteModel?: (id: string) => void;
    onOpenModelsFolder?: () => void;
    onRefreshModels?: () => void;
  } = $props();

  function modelDescKey(category: string): TranslationKey {
    if (category === "fast") return "bgRemover.modelCatFast";
    if (category === "anime") return "bgRemover.modelCatAnime";
    if (category === "portrait") return "bgRemover.modelCatPortrait";
    if (category === "quality") return "bgRemover.modelCatQuality";
    return "bgRemover.modelCatGeneral";
  }
</script>

<div class="settings-panel panel">
  <div class="card-head-row">
    <div class="cfg-section-label">{t("bgRemover.cardModels")}</div>
    <div class="head-actions">
      <button
        type="button"
        class="icon-action-btn compact"
        disabled={downloadingModelId !== null}
        title={t("bgRemover.refreshModels")}
        aria-label={t("bgRemover.refreshModels")}
        onclick={onRefreshModels}
      >
        <SvgIcon name="Reset" size={12} />
      </button>
      <button
        type="button"
        class="mini-link-btn"
        onclick={onOpenModelsFolder}
      >
        <SvgIcon name="Folder" size={12} />
        <span>{t("bgRemover.openModelsFolder")}</span>
      </button>
    </div>
  </div>

  {#if modelError}
    <div class="model-error-banner" role="alert">{modelError}</div>
  {/if}

  <div class="model-list">
    {#each models as model (model.id)}
      {@const isSelected = selectedModel === model.id}
      {@const isDownloading = downloadingModelId === model.id}
      {@const pct =
        isDownloading && downloadProgress
          ? formatModelDownloadPercent(downloadProgress.downloadedBytes, downloadProgress.totalBytes)
          : 0}
      <div class={["model-card", isSelected && "is-selected"]}>
        <button
          type="button"
          class="model-select-area"
          {disabled}
          aria-pressed={isSelected}
          onclick={() => onSelectModel(model.id)}
        >
          <div class="model-title-row">
            <span class="model-name">{model.id}</span>
            <span class={["model-status-pill", model.downloaded && "is-installed"]}>
              {model.downloaded ? t("bgRemover.modelInstalled") : t("bgRemover.modelMissing")}
            </span>
          </div>
          <div class="model-meta-row">
            <span class="model-desc">{t(modelDescKey(model.category))}</span>
            <span class="model-size tabular">
              {model.sizeBytes
                ? formatBytesLocalized(model.sizeBytes)
                : `~${formatBytesLocalized(model.estimatedSizeBytes)}`}
            </span>
          </div>
        </button>

        <div class="model-actions">
          {#if isDownloading}
            <button
              type="button"
              class="btn btn-sm btn-danger"
              onclick={onCancelDownload}
            >
              {t("bgRemover.cancelDownload")}
            </button>
          {:else if model.downloaded}
            <button
              type="button"
              class="icon-action-btn"
              disabled={disabled || downloadingModelId !== null}
              title={t("bgRemover.deleteModel")}
              aria-label={t("bgRemover.deleteModel")}
              onclick={() => onDeleteModel(model.id)}
            >
              <SvgIcon name="Trash" size={13} />
            </button>
          {:else}
            <button
              type="button"
              class="btn btn-sm btn-primary"
              disabled={downloadingModelId !== null}
              onclick={() => onDownloadModel(model.id)}
            >
              <SvgIcon name="Downloader" size={12} />
              <span>{t("bgRemover.downloadModel")}</span>
            </button>
          {/if}
        </div>

        {#if isDownloading && downloadProgress}
          <div class="model-progress-wrap">
            <div
              class="model-progress-track"
              role="progressbar"
              aria-label={model.id}
              aria-valuemin="0"
              aria-valuemax="100"
              aria-valuenow={pct}
            >
              <div class="model-progress-fill" style={`width: ${pct}%`}></div>
            </div>
            <span class="model-progress-text tabular">
              {downloadProgress.phase === "verify"
                ? t("bgRemover.modelVerifying")
                : `${pct}% · ${formatBytesLocalized(downloadProgress.downloadedBytes)}`}
            </span>
          </div>
        {/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .card-head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .head-actions {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex-shrink: 0;
  }

  .cfg-section-label {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--text-muted);
  }

  .mini-link-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 7px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--surface-input);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 140ms var(--ease-standard), color 140ms var(--ease-standard);
  }

  .mini-link-btn:hover:not(:disabled) {
    color: var(--text-primary);
    background: var(--surface-panel);
  }

  .model-error-banner {
    padding: 6px 9px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--danger-border);
    background: var(--danger-soft);
    color: var(--danger-ink);
    font-size: 12px;
    line-height: 1.3;
  }

  .model-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .model-card {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px 8px;
    padding: 8px 9px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-input) 58%, transparent);
    transition: border-color 140ms var(--ease-standard), background-color 140ms var(--ease-standard);
  }

  .model-card.is-selected {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent-soft) 45%, var(--surface-input));
  }

  .model-select-area {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    text-align: left;
    background: transparent;
    border: 0;
    padding: 0;
    cursor: pointer;
    color: inherit;
  }

  .model-select-area:disabled {
    cursor: not-allowed;
    opacity: 0.65;
  }

  .model-title-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .model-name {
    font-size: 12.5px;
    font-weight: 700;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .model-status-pill {
    padding: 1px 6px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
    background: var(--surface-panel);
    color: var(--text-muted);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .model-status-pill.is-installed {
    background: color-mix(in srgb, var(--success) 18%, transparent);
    color: var(--success-ink);
  }

  .model-meta-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-width: 0;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .model-desc {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .model-size {
    color: var(--text-muted);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .model-actions {
    display: flex;
    align-items: center;
    flex-shrink: 0;
  }

  .btn-sm {
    height: 26px;
    padding: 0 9px;
    font-size: 11.5px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .icon-action-btn {
    width: 26px;
    height: 26px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--surface-input);
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color 140ms var(--ease-standard), color 140ms var(--ease-standard), border-color 140ms var(--ease-standard);
  }

  .icon-action-btn.compact {
    width: 22px;
    height: 22px;
  }

  .icon-action-btn:hover:not(:disabled) {
    color: var(--text-primary);
    border-color: var(--border-strong);
    background: var(--surface-panel);
  }

  .model-actions .icon-action-btn:hover:not(:disabled) {
    color: var(--danger-ink);
    border-color: var(--danger-border);
    background: var(--danger-soft);
  }

  .icon-action-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .model-progress-wrap {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .model-progress-track {
    flex: 1;
    height: 4px;
    border-radius: 999px;
    background: var(--surface-panel);
    overflow: hidden;
  }

  .model-progress-fill {
    height: 100%;
    border-radius: 999px;
    background: var(--accent);
    transition: width 120ms linear;
  }

  .model-progress-text {
    font-size: 11px;
    color: var(--text-muted);
    white-space: nowrap;
    flex-shrink: 0;
  }
</style>
