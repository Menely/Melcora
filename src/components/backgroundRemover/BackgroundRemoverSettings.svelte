<script lang="ts">
  import BgModelList from "./BgModelList.svelte";
  import CustomSelect, { type SelectOption } from "../CustomSelect.svelte";
  import SvgIcon from "../SvgIcon.svelte";
  import { t } from "../../lib/i18n/index.svelte";
  import { normalizeHexColor } from "../../lib/backgroundRemover";
  import type {
    BackgroundRemoverFormat,
    BackgroundRemoverOptions,
    BackgroundRemoverOutputMode,
    BgModelInfo,
    BgModelProgress,
  } from "../../lib/types";

  let {
    options,
    activeTab = "model",
    disabled = false,
    models = [],
    downloadingModelId = null,
    downloadProgress = null,
    modelError = "",
    onPatch = (_partial: Partial<BackgroundRemoverOptions>) => {},
    onDownloadModel = (_id: string) => {},
    onCancelDownload = () => {},
    onDeleteModel = (_id: string) => {},
    onPickBgImage = () => {},
    onOpenModelsFolder = () => {},
  }: {
    options: BackgroundRemoverOptions;
    activeTab?: "model" | "output" | "edges";
    disabled?: boolean;
    models?: BgModelInfo[];
    downloadingModelId?: string | null;
    downloadProgress?: BgModelProgress | null;
    modelError?: string;
    onPatch?: (partial: Partial<BackgroundRemoverOptions>) => void;
    onDownloadModel?: (id: string) => void;
    onCancelDownload?: () => void;
    onDeleteModel?: (id: string) => void;
    onPickBgImage?: () => void;
    onOpenModelsFolder?: () => void;
  } = $props();

  const OUTPUT_MODES: BackgroundRemoverOutputMode[] = [
    "transparent",
    "solid",
    "customImage",
    "blur",
    "mask",
  ];
  const COLOR_SWATCHES = ["#FFFFFF", "#000000", "#00FF00", "#1E293B"] as const;
  const PNG_LEVELS = [3, 6, 9] as const;

  let hexDraft = $state("#FFFFFF");

  $effect(() => {
    hexDraft = options.bgColorHex;
  });

  function patch(partial: Partial<BackgroundRemoverOptions>) {
    onPatch(partial);
  }

  let availableFormats = $derived<BackgroundRemoverFormat[]>(
    options.outputMode === "transparent" ? ["png", "webp"] : ["png", "webp", "jpeg"],
  );

  let modeOptions = $derived<SelectOption[]>([
    { value: 0, label: t("bgRemover.modeTransparent") },
    { value: 1, label: t("bgRemover.modeSolid") },
    { value: 2, label: t("bgRemover.modeCustomImage") },
    { value: 3, label: t("bgRemover.modeBlur") },
    { value: 4, label: t("bgRemover.modeMask") },
  ]);
  let modeIndex = $derived(Math.max(0, OUTPUT_MODES.indexOf(options.outputMode)));

  let formatOptions = $derived<SelectOption[]>(
    availableFormats.map((fmt, index) => ({
      value: index,
      label: fmt === "jpeg" ? "JPEG" : fmt === "webp" ? "WebP" : "PNG",
    })),
  );
  let formatIndex = $derived(Math.max(0, availableFormats.indexOf(options.format)));

  let showPngEffort = $derived(
    options.format === "png" &&
      (options.outputMode === "customImage" || options.outputMode === "blur"),
  );
  let showLossyQuality = $derived(options.format === "webp" || options.format === "jpeg");
  let qualityPct = $derived(Math.min(100, Math.max(0, ((options.quality - 1) / 99) * 100)));
  let blurPct = $derived(Math.min(100, Math.max(0, ((options.bgBlurSigma - 1) / 59) * 100)));
  let afPct = $derived(Math.min(100, Math.max(0, (options.alphaMattingFgThreshold / 255) * 100)));
  let abPct = $derived(Math.min(100, Math.max(0, (options.alphaMattingBgThreshold / 255) * 100)));
  let aePct = $derived(Math.min(100, Math.max(0, (options.alphaMattingErodeSize / 40) * 100)));

  function handleModeChange(nextIdx: number) {
    const nextMode = OUTPUT_MODES[nextIdx] ?? "transparent";
    const updates: Partial<BackgroundRemoverOptions> = { outputMode: nextMode };
    if (nextMode === "transparent" && options.format === "jpeg") {
      updates.format = "png";
    }
    patch(updates);
  }

  function applyHexDraft() {
    const normalized = normalizeHexColor(hexDraft);
    if (normalized) {
      hexDraft = normalized;
      patch({ bgColorHex: normalized });
    } else {
      hexDraft = options.bgColorHex;
    }
  }

  function setFgThreshold(raw: number) {
    if (!Number.isFinite(raw)) return;
    const minFg = Math.min(255, options.alphaMattingBgThreshold + 1);
    patch({ alphaMattingFgThreshold: Math.min(255, Math.max(minFg, Math.round(raw))) });
  }

  function setBgThreshold(raw: number) {
    if (!Number.isFinite(raw)) return;
    const maxBg = Math.max(0, options.alphaMattingFgThreshold - 1);
    patch({ alphaMattingBgThreshold: Math.max(0, Math.min(maxBg, Math.round(raw))) });
  }
</script>

{#key activeTab}
  <div class="tab-cards-enter">
    {#if activeTab === "model"}
      <BgModelList
        selectedModel={options.model}
        {models}
        {disabled}
        {downloadingModelId}
        {downloadProgress}
        {modelError}
        onSelectModel={(id) => patch({ model: id })}
        {onDownloadModel}
        {onCancelDownload}
        {onDeleteModel}
        {onOpenModelsFolder}
      />
    {:else if activeTab === "output"}
  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("bgRemover.cardBackground")}</div>

    <div class="cfg-row">
      <span>{t("bgRemover.outputMode")}</span>
      <CustomSelect
        ariaLabel={t("bgRemover.outputMode")}
        options={modeOptions}
        value={modeIndex}
        onchange={(val) => handleModeChange(Number(val))}
        {disabled}
        width="180px"
      />
    </div>

    {#if options.outputMode === "solid"}
      <div class="cfg-row">
        <span>{t("bgRemover.bgColor")}</span>
        <div class="color-combo">
          <input
            type="color"
            class="color-picker"
            aria-label={t("bgRemover.bgColor")}
            value={options.bgColorHex}
            {disabled}
            oninput={(e) => {
              const val = e.currentTarget.value.toUpperCase();
              hexDraft = val;
              patch({ bgColorHex: val });
            }}
          />
          <input
            type="text"
            class="field hex-field tabular"
            aria-label={t("bgRemover.bgColorHex")}
            bind:value={hexDraft}
            {disabled}
            onblur={applyHexDraft}
            onkeydown={(e) => {
              if (e.key === "Enter") applyHexDraft();
            }}
          />
        </div>
      </div>
      <div class="preset-pills compact" role="group" aria-label={t("bgRemover.bgColor")}>
        {#each COLOR_SWATCHES as swatch (swatch)}
          <button
            type="button"
            class={["swatch-chip", options.bgColorHex === swatch && "active"]}
            aria-label={swatch}
            title={swatch}
            {disabled}
            onclick={() => {
              hexDraft = swatch;
              patch({ bgColorHex: swatch });
            }}
          >
            <span class="swatch-dot" style={`background: ${swatch}`}></span>
            <span class="tabular">{swatch}</span>
          </button>
        {/each}
      </div>
    {:else if options.outputMode === "customImage"}
      <div class="bg-image-row">
        <input
          type="text"
          class="field bg-image-field"
          placeholder={t("bgRemover.bgImagePlaceholder")}
          aria-label={t("bgRemover.bgImage")}
          value={options.bgImagePath}
          {disabled}
          oninput={(e) => patch({ bgImagePath: e.currentTarget.value })}
        />
        <button
          type="button"
          class="btn btn-sm"
          {disabled}
          onclick={onPickBgImage}
        >
          {t("common.browse")}
        </button>
      </div>
    {:else if options.outputMode === "blur"}
      <div class="cfg-row">
        <span>{t("bgRemover.blurStrength")}</span>
        <div class="rate-num-box">
          <input
            class="field rate-num-input tabular"
            type="number"
            min="1"
            max="60"
            aria-label={t("bgRemover.blurStrength")}
            value={options.bgBlurSigma}
            {disabled}
            onchange={(e) => {
              const n = Number(e.currentTarget.value);
              if (Number.isFinite(n)) {
                patch({ bgBlurSigma: Math.min(60, Math.max(1, Math.round(n))) });
              }
            }}
          />
          <span class="rate-unit">px</span>
        </div>
      </div>
      <div class="slider-row">
        <input
          type="range"
          min="1"
          max="60"
          step="1"
          aria-label={t("bgRemover.blurStrength")}
          style={`--slider-pct: ${blurPct}%`}
          value={options.bgBlurSigma}
          {disabled}
          oninput={(e) => patch({ bgBlurSigma: Number(e.currentTarget.value) })}
        />
      </div>
    {/if}
  </div>

  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("bgRemover.cardFormat")}</div>

    <div class="cfg-row">
      <span>{t("bgRemover.format")}</span>
      <CustomSelect
        ariaLabel={t("bgRemover.format")}
        options={formatOptions}
        value={formatIndex}
        onchange={(idx) => patch({ format: availableFormats[Number(idx)] ?? "png" })}
        {disabled}
        width="140px"
      />
    </div>

    {#if showLossyQuality}
      <div class="cfg-row">
        <span>{t("bgRemover.quality")}</span>
        <div class="rate-num-box">
          <input
            class="field rate-num-input tabular"
            type="number"
            min="1"
            max="100"
            aria-label={t("bgRemover.quality")}
            value={options.quality}
            {disabled}
            onchange={(e) => {
              const n = Number(e.currentTarget.value);
              if (Number.isFinite(n)) {
                patch({ quality: Math.min(100, Math.max(1, Math.round(n))) });
              }
            }}
          />
          <span class="rate-unit">%</span>
        </div>
      </div>
      <div class="slider-row">
        <input
          type="range"
          min="1"
          max="100"
          step="1"
          aria-label={t("bgRemover.quality")}
          style={`--slider-pct: ${qualityPct}%`}
          value={options.quality}
          {disabled}
          oninput={(e) => patch({ quality: Number(e.currentTarget.value) })}
        />
      </div>
    {:else if showPngEffort}
      <div class="cfg-row">
        <span>{t("photoMaster.pngCompression")}</span>
        <div class="preset-pills compact">
          {#each PNG_LEVELS as level (level)}
            <button
              type="button"
              class={["preset-chip", options.pngCompression === level && "active"]}
              {disabled}
              onclick={() => patch({ pngCompression: level })}
            >
              {level}
            </button>
          {/each}
        </div>
      </div>
    {/if}
  </div>

  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("bgRemover.cardOutput")}</div>

    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("bgRemover.alongside")}</div>
      </div>
      <label class="switch">
        <input
          type="checkbox"
          checked={options.saveAlongsideOriginal}
          {disabled}
          onchange={(e) => patch({ saveAlongsideOriginal: e.currentTarget.checked })}
        />
        <span class="switch-track"></span>
      </label>
    </div>

    <div class="cfg-row">
      <span>{t("bgRemover.suffix")}</span>
      <input
        type="text"
        class="field suffix-field"
        aria-label={t("bgRemover.suffix")}
        value={options.suffix}
        {disabled}
        oninput={(e) => patch({ suffix: e.currentTarget.value })}
      />
    </div>

    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("bgRemover.overwrite")}</div>
      </div>
      <label class="switch">
        <input
          type="checkbox"
          checked={options.overwrite}
          {disabled}
          onchange={(e) => patch({ overwrite: e.currentTarget.checked })}
        />
        <span class="switch-track"></span>
      </label>
    </div>
  </div>
{:else}
  <div class="settings-panel panel">
    <div class="card-head-row">
      <div class="cfg-section-label">{t("bgRemover.cardEdges")}</div>
      {#if options.alphaMatting}
        <button
          type="button"
          class="mini-link-btn"
          {disabled}
          onclick={() =>
            patch({
              alphaMattingFgThreshold: 240,
              alphaMattingBgThreshold: 10,
              alphaMattingErodeSize: 10,
            })}
        >
          <SvgIcon name="Reset" size={11} />
          <span>{t("bgRemover.resetDefaults")}</span>
        </button>
      {/if}
    </div>

    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("bgRemover.alphaMatting")}</div>
      </div>
      <label class="switch">
        <input
          type="checkbox"
          checked={options.alphaMatting}
          {disabled}
          onchange={(e) => patch({ alphaMatting: e.currentTarget.checked })}
        />
        <span class="switch-track"></span>
      </label>
    </div>

    {#if options.alphaMatting}
      <div class="cfg-divider"></div>

      <div class="cfg-row">
        <span>{t("bgRemover.afThreshold")}</span>
        <input
          class="field rate-num-input tabular"
          type="number"
          min="1"
          max="255"
          aria-label={t("bgRemover.afThreshold")}
          value={options.alphaMattingFgThreshold}
          {disabled}
          onchange={(e) => setFgThreshold(Number(e.currentTarget.value))}
        />
      </div>
      <div class="slider-row">
        <input
          type="range"
          min="1"
          max="255"
          step="1"
          aria-label={t("bgRemover.afThreshold")}
          style={`--slider-pct: ${afPct}%`}
          value={options.alphaMattingFgThreshold}
          {disabled}
          oninput={(e) => setFgThreshold(Number(e.currentTarget.value))}
        />
      </div>

      <div class="cfg-row">
        <span>{t("bgRemover.abThreshold")}</span>
        <input
          class="field rate-num-input tabular"
          type="number"
          min="0"
          max="254"
          aria-label={t("bgRemover.abThreshold")}
          value={options.alphaMattingBgThreshold}
          {disabled}
          onchange={(e) => setBgThreshold(Number(e.currentTarget.value))}
        />
      </div>
      <div class="slider-row">
        <input
          type="range"
          min="0"
          max="254"
          step="1"
          aria-label={t("bgRemover.abThreshold")}
          style={`--slider-pct: ${abPct}%`}
          value={options.alphaMattingBgThreshold}
          {disabled}
          oninput={(e) => setBgThreshold(Number(e.currentTarget.value))}
        />
      </div>

      <div class="cfg-row">
        <span>{t("bgRemover.aeErodeSize")}</span>
        <input
          class="field rate-num-input tabular"
          type="number"
          min="0"
          max="40"
          aria-label={t("bgRemover.aeErodeSize")}
          value={options.alphaMattingErodeSize}
          {disabled}
          onchange={(e) => {
            const n = Number(e.currentTarget.value);
            if (Number.isFinite(n)) {
              patch({ alphaMattingErodeSize: Math.min(40, Math.max(0, Math.round(n))) });
            }
          }}
        />
      </div>
      <div class="slider-row">
        <input
          type="range"
          min="0"
          max="40"
          step="1"
          aria-label={t("bgRemover.aeErodeSize")}
          style={`--slider-pct: ${aePct}%`}
          value={options.alphaMattingErodeSize}
          {disabled}
          oninput={(e) => patch({ alphaMattingErodeSize: Number(e.currentTarget.value) })}
        />
      </div>
    {/if}

    <div class="cfg-divider"></div>

    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("bgRemover.postProcessMask")}</div>
      </div>
      <label class="switch">
        <input
          type="checkbox"
          checked={options.postProcessMask}
          {disabled}
          onchange={(e) => patch({ postProcessMask: e.currentTarget.checked })}
        />
        <span class="switch-track"></span>
      </label>
    </div>
    </div>
  {/if}
  </div>
{/key}

<style>
  .tab-cards-enter {
    display: flex;
    flex-direction: column;
    gap: var(--card-gap);
    flex-shrink: 0;
    animation: melcora-sub-pane-in 220ms cubic-bezier(0.22, 1, 0.36, 1) backwards;
  }

  .card-head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .cfg-section-label {
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.015em;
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

  .mini-link-btn:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px var(--accent-edge);
  }

  .mini-link-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .btn-sm {
    height: 28px;
    padding: 0 10px;
    font-size: 12px;
    flex-shrink: 0;
  }

  .cfg-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 30px;
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .cfg-row > span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .color-combo {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .color-picker {
    width: 30px;
    height: 28px;
    padding: 2px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--surface-input);
    cursor: pointer;
    transition: border-color 140ms var(--ease-standard);
  }

  .color-picker:hover:not(:disabled) {
    border-color: var(--border-strong);
  }

  .color-picker:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px var(--accent-edge);
  }

  .hex-field {
    width: 84px;
    height: 28px;
    padding: 0 7px;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
  }

  .preset-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .preset-pills.compact {
    justify-content: flex-end;
  }

  .swatch-chip,
  .preset-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 8px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--surface-input);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 140ms var(--ease-standard), color 140ms var(--ease-standard), border-color 140ms var(--ease-standard);
  }

  .swatch-chip:hover:not(:disabled):not(.active),
  .preset-chip:hover:not(:disabled):not(.active) {
    background: var(--surface-panel);
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .swatch-chip:focus-visible,
  .preset-chip:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px var(--accent-edge);
  }

  .swatch-chip.active,
  .preset-chip.active {
    background: var(--accent-soft);
    color: var(--accent-ink);
    border-color: var(--accent);
  }

  .swatch-dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 1px solid rgba(128, 128, 128, 0.45);
    flex-shrink: 0;
  }

  .bg-image-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .bg-image-field {
    flex: 1;
    min-width: 0;
    height: 28px;
    padding: 0 8px;
    font-size: 12px;
  }

  .rate-num-box {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .rate-num-input {
    width: 64px;
    height: 28px;
    padding: 0 7px;
    font-size: 12px;
    font-weight: 600;
    text-align: right;
  }

  .rate-unit {
    font-size: 11px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .slider-row {
    display: flex;
    align-items: center;
    padding: 2px 2px 4px;
  }

  .slider-row input[type="range"] {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: 18px;
    margin: 0;
    background: transparent;
    cursor: pointer;
  }

  .slider-row input[type="range"]:focus-visible {
    outline: none;
  }

  .slider-row input[type="range"]::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 999px;
    background: linear-gradient(
      to right,
      var(--accent) var(--slider-pct, 50%),
      var(--surface-input) var(--slider-pct, 50%)
    );
  }

  .slider-row input[type="range"]::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 13px;
    height: 13px;
    border-radius: 50%;
    margin-top: -4.5px;
    background: var(--accent);
    border: 2px solid var(--surface-panel);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.32);
    transition: transform 140ms var(--ease-standard), box-shadow 140ms var(--ease-standard);
  }

  .slider-row input[type="range"]:hover:not(:disabled)::-webkit-slider-thumb {
    transform: scale(1.14);
  }

  .slider-row input[type="range"]:active:not(:disabled)::-webkit-slider-thumb {
    transform: scale(1.06);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .slider-row input[type="range"]:focus-visible::-webkit-slider-thumb {
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .slider-row input[type="range"]::-moz-range-track {
    height: 4px;
    border-radius: 999px;
    background: var(--surface-input);
  }

  .slider-row input[type="range"]::-moz-range-progress {
    height: 4px;
    border-radius: 999px;
    background: var(--accent);
  }

  .slider-row input[type="range"]::-moz-range-thumb {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: var(--accent);
    border: 2px solid var(--surface-panel);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.32);
  }

  .slider-row input[type="range"]:disabled {
    cursor: not-allowed;
    opacity: 0.55;
  }

  .cfg-divider {
    height: 1px;
    background: var(--border-subtle);
    margin: 1px 0;
  }

  .switch-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 28px;
  }

  .switch-text {
    min-width: 0;
    flex: 1;
  }

  .switch-title {
    font-size: 12.5px;
    color: var(--text-primary);
    line-height: 1.3;
  }

  .suffix-field {
    width: 140px;
    height: 28px;
    padding: 0 9px;
    font-size: 12px;
    flex-shrink: 0;
  }
</style>
