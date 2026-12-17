<script lang="ts">
  import LiquidProgressFill from "../LiquidProgressFill.svelte";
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
    <button
      type="button"
      class="folder-icon-btn"
      title={t("bgRemover.openModelsFolder")}
      aria-label={t("bgRemover.openModelsFolder")}
      onclick={onOpenModelsFolder}
    >
      <SvgIcon name="Folder" size={18} strokeWidth={2.25} />
    </button>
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
      {@const isVerifying = isDownloading && downloadProgress?.phase === "verify"}
      <div
        class={[
          "model-card",
          isSelected && "is-selected",
          model.downloaded && !isSelected && "is-installed",
          isDownloading && "is-downloading",
        ]}
      >
        <button
          type="button"
          class="model-select-area"
          {disabled}
          aria-pressed={isSelected}
          onclick={() => onSelectModel(model.id)}
        >
          <div class="model-title-row">
            <span class="model-name">{model.id}</span>
            {#if isDownloading}
              <span class="model-status-pill is-downloading">
                {isVerifying ? t("bgRemover.modelVerifying") : t("packages.phase.download")}
              </span>
            {:else if model.downloaded}
              <span class="model-status-pill is-installed">
                <SvgIcon name="Check" size={11} strokeWidth={2.7} />
                <span>{t("bgRemover.modelInstalled")}</span>
              </span>
            {/if}
          </div>
          <div class="model-meta-row">
            <span class="model-desc">{t(modelDescKey(model.category))}</span>
            {#if !model.downloaded && !isDownloading}
              <span class="model-size tabular">~{formatBytesLocalized(model.estimatedSizeBytes)}</span>
            {/if}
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
            <span class="model-size tabular">
              {formatBytesLocalized(model.sizeBytes ?? model.estimatedSizeBytes)}
            </span>
            <button
              type="button"
              class="trash-icon-btn"
              disabled={disabled || downloadingModelId !== null}
              title={t("bgRemover.deleteModel")}
              aria-label={t("bgRemover.deleteModel")}
              onclick={() => onDeleteModel(model.id)}
            >
              <SvgIcon name="Trash" size={16} strokeWidth={2.1} />
            </button>
          {:else}
            <button
              type="button"
              class="btn btn-sm btn-primary"
              disabled={downloadingModelId !== null}
              onclick={() => onDownloadModel(model.id)}
            >
              <SvgIcon name="Downloader" size={14} strokeWidth={2.25} />
              <span>{t("bgRemover.downloadModel")}</span>
            </button>
          {/if}
        </div>

        {#if isDownloading && downloadProgress}
          <div
            class="model-liquid-progress"
            role="progressbar"
            aria-label={model.id}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={isVerifying ? undefined : pct}
          >
            <LiquidProgressFill
              progress={pct}
              status="running"
              indeterminate={isVerifying}
            />
            <div class="model-liquid-foreground">
              <span class="model-liquid-status">
                {isVerifying
                  ? t("bgRemover.modelVerifying")
                  : downloadProgress.totalBytes > 0
                    ? `${t("packages.phase.download")} · ${formatBytesLocalized(downloadProgress.downloadedBytes)} / ${formatBytesLocalized(downloadProgress.totalBytes)}`
                    : `${t("packages.phase.download")} · ${formatBytesLocalized(downloadProgress.downloadedBytes)}`}
              </span>
              <span class="model-liquid-pct tabular">{isVerifying ? "…" : `${pct}%`}</span>
            </div>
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
    min-height: 30px;
  }

  .cfg-section-label {
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.015em;
    color: var(--text-muted);
  }

  .folder-icon-btn {
    width: 30px;
    height: 30px;
    padding: 0;
    border-radius: var(--radius-xs);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    cursor: pointer;
    transition:
      background-color 150ms var(--ease-standard),
      border-color 150ms var(--ease-standard),
      color 150ms var(--ease-standard),
      transform 120ms var(--ease-standard);
  }

  .folder-icon-btn:hover {
    color: var(--text-primary);
    background: var(--surface-input);
    border-color: var(--border-subtle);
  }

  .folder-icon-btn:active {
    transform: scale(0.94);
  }

  .folder-icon-btn:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px var(--accent-edge);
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
    gap: 8px 10px;
    padding: 9px 11px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--surface-queue-card);
    transition:
      border-color 160ms var(--ease-standard),
      background-color 160ms var(--ease-standard),
      box-shadow 160ms var(--ease-standard);
  }

  .model-card:hover:not(.is-selected) {
    border-color: var(--border-strong);
    background: var(--surface-queue-card-hover);
  }

  .model-card.is-installed {
    background: color-mix(in srgb, var(--success-soft) 16%, var(--surface-queue-card));
  }

  .model-card.is-installed:hover {
    background: color-mix(in srgb, var(--success-soft) 24%, var(--surface-queue-card-hover));
  }

  .model-card.is-selected {
    border-color: color-mix(in srgb, var(--accent) 72%, transparent);
    background: color-mix(in srgb, var(--accent) 14%, var(--surface-queue-card));
  }

  .model-card.is-downloading {
    border-color: color-mix(in srgb, var(--accent) 45%, var(--border-subtle));
  }

  .model-select-area {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    text-align: left;
    background: transparent;
    border: 0;
    border-radius: var(--radius-xs);
    padding: 0;
    cursor: pointer;
    color: inherit;
  }

  .model-select-area:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px var(--accent-edge);
  }

  .model-select-area:disabled {
    cursor: not-allowed;
    opacity: 0.65;
  }

  .model-title-row {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }

  .model-name {
    font-size: 13px;
    font-weight: 700;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .model-status-pill {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 1px 7px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
    background: color-mix(in srgb, var(--surface-input) 85%, transparent);
    color: var(--text-muted);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .model-status-pill.is-installed {
    background: color-mix(in srgb, var(--success) 18%, transparent);
    color: var(--success-ink);
  }

  .model-status-pill.is-downloading {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .model-meta-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }

  .model-desc {
    font-size: 11.5px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .model-size {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-muted);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .model-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .btn-sm {
    height: 28px;
    padding: 0 10px;
    font-size: 12px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    transition:
      background-color 140ms var(--ease-standard),
      border-color 140ms var(--ease-standard),
      transform 120ms var(--ease-standard);
  }

  .btn-sm:active:not(:disabled) {
    transform: scale(0.97);
  }

  .trash-icon-btn {
    width: 30px;
    height: 30px;
    padding: 0;
    border-radius: var(--radius-xs);
    border: none;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition:
      background-color 140ms var(--ease-standard),
      color 140ms var(--ease-standard),
      transform 120ms var(--ease-standard);
  }

  .trash-icon-btn:hover:not(:disabled) {
    color: var(--danger-ink);
    background: var(--danger-soft);
  }

  .trash-icon-btn:active:not(:disabled) {
    transform: scale(0.92);
  }

  .trash-icon-btn:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px var(--accent-edge);
  }

  .trash-icon-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .model-liquid-progress {
    grid-column: 1 / -1;
    position: relative;
    height: 30px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    overflow: hidden;
    display: flex;
    align-items: center;
    animation: melcora-sub-pane-in 180ms cubic-bezier(0.22, 1, 0.36, 1) backwards;
  }

  .model-liquid-foreground {
    position: relative;
    z-index: 1;
    width: 100%;
    padding: 0 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }

  .model-liquid-status {
    font-size: 12px;
    font-weight: 550;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .model-liquid-pct {
    font-size: 12px;
    font-weight: 700;
    color: var(--text-primary);
    flex-shrink: 0;
  }
</style>
