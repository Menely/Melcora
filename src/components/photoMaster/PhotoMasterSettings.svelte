<script lang="ts">
  import CustomSelect, { type SelectOption } from "../CustomSelect.svelte";
  import { t } from "../../lib/i18n/index.svelte";
  import { slidingPill } from "../../lib/slidingPill";
  import type {
    PhotoMasterCompressionMode,
    PhotoMasterFormat,
    PhotoMasterOptions,
    PhotoMasterResizeFilter,
    PhotoMasterResizeMode,
  } from "../../lib/types";

  let {
    options,
    activeTab = "geometry",
    disabled = false,
    isSelectionScope = false,
    allTargetFilesArePng = false,
    onPatch = (_partial: Partial<PhotoMasterOptions>) => {},
  }: {
    options: PhotoMasterOptions;
    activeTab?: "geometry" | "compression" | "output";
    disabled?: boolean;
    isSelectionScope?: boolean;
    allTargetFilesArePng?: boolean;
    onPatch?: (partial: Partial<PhotoMasterOptions>) => void;
  } = $props();

  const FORMATS: PhotoMasterFormat[] = ["original", "webp", "jpeg", "png", "avif"];
  const RESIZE_MODES: PhotoMasterResizeMode[] = [
    "none",
    "width",
    "height",
    "fit",
    "cover",
    "percent",
  ];
  const RESIZE_FILTERS: PhotoMasterResizeFilter[] = ["auto", "lanczos", "mitchell", "point"];
  const COMPRESSION_MODES: PhotoMasterCompressionMode[] = ["none", "quality", "targetSize"];
  const PNG_LEVELS = [3, 6, 9] as const;
  const TARGET_PRESETS_KB = [200, 500, 1024, 2048] as const;
  const PERCENT_PRESETS = [10, 25, 50, 75, 150, 200] as const;
  const WIDTH_PRESETS = [
    { label: "4K · 3840", width: 3840 },
    { label: "2K · 2560", width: 2560 },
    { label: "1920", width: 1920 },
    { label: "1280", width: 1280 },
    { label: "1080", width: 1080 },
    { label: "800", width: 800 },
    { label: "512", width: 512 },
  ] as const;
  const HEIGHT_PRESETS = [
    { label: "2160", height: 2160 },
    { label: "1440", height: 1440 },
    { label: "1080", height: 1080 },
    { label: "720", height: 720 },
    { label: "512", height: 512 },
    { label: "480", height: 480 },
  ] as const;
  const BOX_PRESETS = [
    { label: "4K", width: 3840, height: 2160 },
    { label: "2K", width: 2560, height: 1440 },
    { label: "1080p", width: 1920, height: 1080 },
    { label: "720p", width: 1280, height: 720 },
    { label: "480p", width: 854, height: 480 },
    { label: "1:1 · 1080", width: 1080, height: 1080 },
    { label: "1:1 · 512", width: 512, height: 512 },
    { label: "9:16", width: 1080, height: 1920 },
    { label: "4:5", width: 1080, height: 1350 },
  ] as const;

  let sizeUnit = $state<"kb" | "mb">("kb");

  function patch(partial: Partial<PhotoMasterOptions>) {
    onPatch(partial);
  }

  let resizeModeOptions = $derived<SelectOption[]>([
    { value: 0, label: t("photoMaster.resizeNone") },
    { value: 1, label: t("photoMaster.resizeWidth") },
    { value: 2, label: t("photoMaster.resizeHeight") },
    { value: 3, label: t("photoMaster.resizeFit") },
    { value: 4, label: t("photoMaster.resizeCover") },
    { value: 5, label: t("photoMaster.resizePercent") },
  ]);
  let resizeModeIndex = $derived(Math.max(0, RESIZE_MODES.indexOf(options.resizeMode)));

  let filterOptions = $derived<SelectOption[]>([
    { value: 0, label: t("photoMaster.filterAuto") },
    { value: 1, label: t("photoMaster.filterLanczos") },
    { value: 2, label: t("photoMaster.filterMitchell") },
    { value: 3, label: t("photoMaster.filterPoint") },
  ]);
  let filterIndex = $derived(Math.max(0, RESIZE_FILTERS.indexOf(options.resizeFilter)));

  let formatOptions = $derived<SelectOption[]>([
    { value: 0, label: t("photoMaster.formatOriginal") },
    { value: 1, label: "WebP" },
    { value: 2, label: "JPEG" },
    { value: 3, label: "PNG" },
    { value: 4, label: "AVIF" },
  ]);
  let formatIndex = $derived(Math.max(0, FORMATS.indexOf(options.format)));

  let concurrencyOptions = $derived<SelectOption[]>([
    { value: 1, label: t("photoMaster.conc1") },
    { value: 2, label: t("photoMaster.conc2") },
    { value: 3, label: t("photoMaster.conc3") },
    { value: 4, label: t("photoMaster.conc4") },
  ]);

  let showWidth = $derived(
    options.resizeMode === "width" || options.resizeMode === "fit" || options.resizeMode === "cover",
  );
  let showHeight = $derived(
    options.resizeMode === "height" || options.resizeMode === "fit" || options.resizeMode === "cover",
  );
  let isPngTarget = $derived(
    options.format === "png" || (options.format === "original" && allTargetFilesArePng),
  );
  let qualityPct = $derived(Math.min(100, Math.max(0, ((options.quality - 1) / 99) * 100)));
  let minQualityPct = $derived(
    Math.min(100, Math.max(0, ((options.minQuality - 10) / 80) * 100)),
  );
  let displayedTargetSize = $derived(
    sizeUnit === "mb" ? Math.round((options.targetSizeKb / 1024) * 100) / 100 : options.targetSizeKb,
  );

  function setTargetSizeFromInput(raw: number) {
    if (!Number.isFinite(raw)) return;
    const kb = sizeUnit === "mb" ? Math.round(raw * 1024) : Math.round(raw);
    patch({ targetSizeKb: Math.min(102400, Math.max(10, kb)) });
  }
</script>

{#if activeTab === "geometry"}
  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("photoMaster.cardBorders")}</div>
    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("photoMaster.cropBlackBars")}</div>
      </div>
      <label class="switch">
        <input
          type="checkbox"
          checked={options.cropBlackBars}
          {disabled}
          onchange={(e) => patch({ cropBlackBars: e.currentTarget.checked })}
        />
        <span class="switch-track"></span>
      </label>
    </div>
  </div>

  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("photoMaster.cardResize")}</div>

    <div class="cfg-row">
      <span>{t("photoMaster.resizeMode")}</span>
      <CustomSelect
        ariaLabel={t("photoMaster.resizeMode")}
        options={resizeModeOptions}
        value={resizeModeIndex}
        onchange={(idx) => patch({ resizeMode: RESIZE_MODES[Number(idx)] ?? "none" })}
        {disabled}
        width="174px"
      />
    </div>

    {#if options.resizeMode !== "none"}
      {#if options.resizeMode === "percent"}
        <div class="cfg-row">
          <span>{t("photoMaster.scalePercent")}</span>
          <div class="rate-num-box">
            <input
              class="field rate-num-input tabular"
              type="number"
              min="5"
              max="400"
              value={options.scalePercent}
              {disabled}
              onchange={(e) => {
                const n = Number(e.currentTarget.value);
                if (Number.isFinite(n)) {
                  patch({ scalePercent: Math.min(400, Math.max(5, Math.round(n))) });
                }
              }}
            />
            <span class="rate-unit">%</span>
          </div>
        </div>
        <div class="preset-pills">
          {#each PERCENT_PRESETS as pct (pct)}
            <button
              type="button"
              class="preset-chip"
              class:active={options.scalePercent === pct}
              {disabled}
              onclick={() => patch({ scalePercent: pct })}
            >
              {pct}%
            </button>
          {/each}
        </div>
      {:else}
        <div class="preset-pills">
          {#if options.resizeMode === "width"}
            {#each WIDTH_PRESETS as preset (preset.width)}
              <button
                type="button"
                class="preset-chip"
                class:active={options.width === preset.width}
                {disabled}
                onclick={() => patch({ width: preset.width })}
              >
                {preset.label}
              </button>
            {/each}
          {:else if options.resizeMode === "height"}
            {#each HEIGHT_PRESETS as preset (preset.height)}
              <button
                type="button"
                class="preset-chip"
                class:active={options.height === preset.height}
                {disabled}
                onclick={() => patch({ height: preset.height })}
              >
                {preset.label}
              </button>
            {/each}
          {:else}
            {#each BOX_PRESETS as preset (preset.label)}
              <button
                type="button"
                class="preset-chip"
                class:active={options.width === preset.width && options.height === preset.height}
                {disabled}
                onclick={() => patch({ width: preset.width, height: preset.height })}
              >
                {preset.label}
              </button>
            {/each}
          {/if}
        </div>

        {#if showWidth}
          <div class="cfg-row">
            <span>{t("photoMaster.width")}</span>
            <div class="rate-num-box">
              <input
                class="field rate-num-input tabular"
                type="number"
                min="16"
                max="16384"
                value={options.width}
                {disabled}
                onchange={(e) => {
                  const n = Number(e.currentTarget.value);
                  if (Number.isFinite(n)) {
                    patch({ width: Math.min(16384, Math.max(16, Math.round(n))) });
                  }
                }}
              />
              <span class="rate-unit">px</span>
            </div>
          </div>
        {/if}

        {#if showHeight}
          <div class="cfg-row">
            <span>{t("photoMaster.height")}</span>
            <div class="rate-num-box">
              <input
                class="field rate-num-input tabular"
                type="number"
                min="16"
                max="16384"
                value={options.height}
                {disabled}
                onchange={(e) => {
                  const n = Number(e.currentTarget.value);
                  if (Number.isFinite(n)) {
                    patch({ height: Math.min(16384, Math.max(16, Math.round(n))) });
                  }
                }}
              />
              <span class="rate-unit">px</span>
            </div>
          </div>
        {/if}

        {#if options.resizeMode !== "cover"}
          <div class="cfg-divider"></div>
          <div class="switch-row">
            <div class="switch-text">
              <div class="switch-title">{t("photoMaster.withoutEnlargement")}</div>
            </div>
            <label class="switch">
              <input
                type="checkbox"
                checked={options.withoutEnlargement}
                {disabled}
                onchange={(e) => patch({ withoutEnlargement: e.currentTarget.checked })}
              />
              <span class="switch-track"></span>
            </label>
          </div>
        {/if}
      {/if}

      <div class="cfg-divider"></div>
      <div class="cfg-row">
        <span>{t("photoMaster.resizeFilter")}</span>
        <CustomSelect
          ariaLabel={t("photoMaster.resizeFilter")}
          options={filterOptions}
          value={filterIndex}
          onchange={(idx) => patch({ resizeFilter: RESIZE_FILTERS[Number(idx)] ?? "auto" })}
          {disabled}
          width="174px"
        />
      </div>
    {/if}
  </div>
{:else if activeTab === "compression"}
  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("photoMaster.cardFormatCompression")}</div>

    <div class="cfg-row">
      <span>{t("photoMaster.format")}</span>
      <CustomSelect
        ariaLabel={t("photoMaster.format")}
        options={formatOptions}
        value={formatIndex}
        onchange={(idx) => patch({ format: FORMATS[Number(idx)] ?? "original" })}
        {disabled}
        width="174px"
      />
    </div>

    <div class="cfg-section-label">{t("photoMaster.compressionMode")}</div>
    <div class="segmented comp-segmented" use:slidingPill={options.compressionMode}>
      {#each COMPRESSION_MODES as mode (mode)}
        <button
          type="button"
          class="seg-btn"
          class:active={options.compressionMode === mode}
          {disabled}
          onclick={() => patch({ compressionMode: mode })}
        >
          {mode === "none"
            ? t("photoMaster.compNone")
            : mode === "quality"
              ? t("photoMaster.compQuality")
              : t("photoMaster.compTargetSize")}
        </button>
      {/each}
    </div>

    {#if options.compressionMode === "quality"}
      {#if isPngTarget}
        <div class="cfg-row">
          <span>{t("photoMaster.pngCompression")}</span>
          <div class="preset-pills compact">
            {#each PNG_LEVELS as lvl (lvl)}
              <button
                type="button"
                class="preset-chip"
                class:active={options.pngCompression === lvl}
                {disabled}
                onclick={() => patch({ pngCompression: lvl })}
              >
                {lvl === 3
                  ? t("photoMaster.pngFast")
                  : lvl === 6
                    ? t("photoMaster.pngBalanced")
                    : t("photoMaster.pngMax")}
              </button>
            {/each}
          </div>
        </div>
      {:else}
        <div class="cfg-row">
          <span>{t("photoMaster.quality")}</span>
          <div class="rate-num-box">
            <input
              class="field rate-num-input crf-num tabular"
              type="number"
              min="1"
              max="100"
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
        <div class="crf-slider-row">
          <input
            type="range"
            min="1"
            max="100"
            value={options.quality}
            {disabled}
            aria-label={t("photoMaster.quality")}
            style:--slider-pct="{qualityPct}%"
            oninput={(e) => patch({ quality: Number(e.currentTarget.value) })}
          />
        </div>
      {/if}
    {:else if options.compressionMode === "targetSize"}
      <div class="cfg-row">
        <span>{t("photoMaster.targetSize")}</span>
        <div class="rate-combo">
          <input
            class="field rate-num-input tabular"
            type="number"
            min={sizeUnit === "mb" ? "0.1" : "10"}
            max={sizeUnit === "mb" ? "100" : "102400"}
            step={sizeUnit === "mb" ? "0.1" : "10"}
            value={displayedTargetSize}
            {disabled}
            onchange={(e) => setTargetSizeFromInput(Number(e.currentTarget.value))}
          />
          <div class="segmented unit-segmented" use:slidingPill={sizeUnit}>
            <button
              type="button"
              class="seg-btn"
              class:active={sizeUnit === "kb"}
              {disabled}
              onclick={() => (sizeUnit = "kb")}
            >
              {t("photoMaster.kbShort")}
            </button>
            <button
              type="button"
              class="seg-btn"
              class:active={sizeUnit === "mb"}
              {disabled}
              onclick={() => (sizeUnit = "mb")}
            >
              {t("photoMaster.mbShort")}
            </button>
          </div>
        </div>
      </div>

      <div class="preset-pills">
        {#each TARGET_PRESETS_KB as kb (kb)}
          <button
            type="button"
            class="preset-chip"
            class:active={options.targetSizeKb === kb}
            {disabled}
            onclick={() => patch({ targetSizeKb: kb })}
          >
            {kb >= 1024 ? `${kb / 1024} ${t("photoMaster.mbShort")}` : `${kb} ${t("photoMaster.kbShort")}`}
          </button>
        {/each}
      </div>

      {#if !isPngTarget}
        <div class="cfg-divider"></div>
        <div class="cfg-row">
          <span>{t("photoMaster.minQuality")}</span>
          <div class="rate-num-box">
            <input
              class="field rate-num-input crf-num tabular"
              type="number"
              min="10"
              max="90"
              value={options.minQuality}
              {disabled}
              onchange={(e) => {
                const n = Number(e.currentTarget.value);
                if (Number.isFinite(n)) {
                  patch({ minQuality: Math.min(90, Math.max(10, Math.round(n))) });
                }
              }}
            />
            <span class="rate-unit">%</span>
          </div>
        </div>
        <div class="crf-slider-row">
          <input
            type="range"
            min="10"
            max="90"
            value={options.minQuality}
            {disabled}
            aria-label={t("photoMaster.minQuality")}
            style:--slider-pct="{minQualityPct}%"
            oninput={(e) => patch({ minQuality: Number(e.currentTarget.value) })}
          />
        </div>
      {/if}
    {/if}
  </div>

  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("photoMaster.cardMetadata")}</div>

    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("photoMaster.stripMetadata")}</div>
      </div>
      <label class="switch">
        <input
          type="checkbox"
          checked={options.stripMetadata}
          {disabled}
          onchange={(e) => patch({ stripMetadata: e.currentTarget.checked })}
        />
        <span class="switch-track"></span>
      </label>
    </div>

    {#if options.stripMetadata}
      <div class="cfg-divider"></div>
      <div class="switch-row">
        <div class="switch-text">
          <div class="switch-title">{t("photoMaster.preserveIcc")}</div>
        </div>
        <label class="switch">
          <input
            type="checkbox"
            checked={options.preserveIcc}
            {disabled}
            onchange={(e) => patch({ preserveIcc: e.currentTarget.checked })}
          />
          <span class="switch-track"></span>
        </label>
      </div>
    {/if}
  </div>
{:else}
  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("photoMaster.cardOutput")}</div>

    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("photoMaster.alongside")}</div>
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

    <div class="cfg-divider"></div>

    <div class="cfg-row">
      <span>{t("photoMaster.suffix")}</span>
      <input
        class="field suffix-field"
        type="text"
        value={options.suffix}
        placeholder="_photo"
        {disabled}
        oninput={(e) => patch({ suffix: e.currentTarget.value })}
      />
    </div>

    <div class="cfg-divider"></div>

    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("photoMaster.overwrite")}</div>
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

    {#if !isSelectionScope}
      <div class="cfg-divider"></div>

      <div class="cfg-row">
        <span>{t("photoMaster.concurrency")}</span>
        <CustomSelect
          ariaLabel={t("photoMaster.concurrency")}
          options={concurrencyOptions}
          value={options.maxConcurrent}
          onchange={(val) => patch({ maxConcurrent: Number(val) || 2 })}
          {disabled}
          width="140px"
        />
      </div>
    {/if}
  </div>
{/if}

<style>
  .cfg-section-label {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--text-muted);
    margin-bottom: -2px;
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

  .comp-segmented {
    width: 100%;
  }

  .comp-segmented .seg-btn {
    flex: 1 1 0;
    font-size: 11.5px;
    padding: 0 6px;
    white-space: nowrap;
  }

  .unit-segmented .seg-btn {
    height: 22px;
    padding: 0 8px;
    font-size: 11px;
  }

  .preset-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .preset-pills.compact {
    justify-content: flex-end;
  }

  .preset-chip {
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

  .preset-chip:hover:not(:disabled) {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .preset-chip.active {
    background: var(--accent-soft);
    color: var(--accent-ink);
    border-color: var(--accent);
  }

  .preset-chip:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .rate-combo {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .rate-num-box {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .rate-num-input {
    width: 72px;
    height: 28px;
    padding: 0 7px;
    font-size: 12px;
    font-weight: 600;
    text-align: right;
  }

  .crf-num {
    width: 58px;
  }

  .rate-unit {
    font-size: 11px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .crf-slider-row {
    display: flex;
    align-items: center;
    padding: 2px 2px 4px;
  }

  .crf-slider-row input[type="range"] {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: 18px;
    margin: 0;
    background: transparent;
    cursor: pointer;
  }

  .crf-slider-row input[type="range"]:focus-visible {
    outline: none;
  }

  .crf-slider-row input[type="range"]::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 999px;
    background: linear-gradient(
      to right,
      var(--accent) var(--slider-pct, 50%),
      var(--surface-input) var(--slider-pct, 50%)
    );
  }

  .crf-slider-row input[type="range"]::-webkit-slider-thumb {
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

  .crf-slider-row input[type="range"]:hover:not(:disabled)::-webkit-slider-thumb {
    transform: scale(1.14);
  }

  .crf-slider-row input[type="range"]:focus-visible::-webkit-slider-thumb {
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .crf-slider-row input[type="range"]::-moz-range-track {
    height: 4px;
    border-radius: 999px;
    background: var(--surface-input);
  }

  .crf-slider-row input[type="range"]::-moz-range-progress {
    height: 4px;
    border-radius: 999px;
    background: var(--accent);
  }

  .crf-slider-row input[type="range"]::-moz-range-thumb {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: var(--accent);
    border: 2px solid var(--surface-panel);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.32);
  }

  .crf-slider-row input[type="range"]:disabled {
    cursor: not-allowed;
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
