<script lang="ts">
  import CustomSelect, { type SelectOption } from "../CustomSelect.svelte";
  import SvgIcon from "../SvgIcon.svelte";
  import { t } from "../../lib/i18n/index.svelte";
  import { changeCodec, changeContainer, codecChoices, VIDEO_PRESETS } from "../../lib/transcoder";
  import type { TranscoderOptions } from "../../lib/types";

  let {
    options = $bindable<TranscoderOptions>(),
    activeTab = "encoding",
    disabled = false,
    onReset = () => {},
  }: {
    options: TranscoderOptions;
    activeTab?: "encoding" | "output";
    disabled?: boolean;
    onReset?: () => void;
  } = $props();

  const CONTAINERS: TranscoderOptions["container"][] = ["mkv", "mp4", "webm"];
  const CONTAINER_LABELS: Record<TranscoderOptions["container"], string> = {
    mkv: "MKV",
    mp4: "MP4",
    webm: "WebM",
  };
  const CODEC_LABELS: Record<TranscoderOptions["codec"], string> = {
    h264: "H.264 / x264",
    hevc: "H.265 / x265",
    av1: "AV1 / SVT-AV1",
    vp9: "VP9 / libvpx",
  };
  const AUDIO_BITRATES = [96, 128, 160, 192, 256, 320] as const;

  let containerOptions = $derived<SelectOption[]>(
    CONTAINERS.map((value, idx) => ({ value: idx, label: CONTAINER_LABELS[value] })),
  );
  let containerIndex = $derived(Math.max(0, CONTAINERS.indexOf(options.container)));

  let availableCodecs = $derived(codecChoices(options.container));
  let codecOptions = $derived<SelectOption[]>(
    availableCodecs.map((codec, idx) => ({ value: idx, label: CODEC_LABELS[codec] })),
  );
  let codecIndex = $derived(Math.max(0, availableCodecs.indexOf(options.codec)));

  let presets = $derived(
    options.codec === "av1"
      ? Array.from({ length: 14 }, (_, index) => String(index))
      : options.codec === "vp9"
        ? Array.from({ length: 6 }, (_, index) => String(index))
        : [...VIDEO_PRESETS],
  );
  let presetOptions = $derived<SelectOption[]>(
    presets.map((label, idx) => ({ value: idx, label })),
  );
  let presetIndex = $derived(Math.max(0, presets.indexOf(options.preset)));

  let maxQuality = $derived(options.codec === "h264" || options.codec === "hevc" ? 51 : 63);

  let availableAudioModes = $derived<TranscoderOptions["audioMode"][]>(
    [
      ...(options.container === "mkv" ? (["copy"] as const) : []),
      ...(options.container !== "webm" ? (["aac"] as const) : []),
      ...(options.container !== "mp4" ? (["opus"] as const) : []),
      "remove" as const,
    ],
  );
  let audioModeLabels = $derived<Record<TranscoderOptions["audioMode"], string>>({
    copy: t("transcoder.copy"),
    aac: "AAC (FFmpeg)",
    opus: "Opus",
    remove: t("transcoder.remove"),
  });
  let audioModeOptions = $derived<SelectOption[]>(
    availableAudioModes.map((mode, idx) => ({ value: idx, label: audioModeLabels[mode] })),
  );
  let audioModeIndex = $derived(Math.max(0, availableAudioModes.indexOf(options.audioMode)));

  let audioBitrateOptions = $derived<SelectOption[]>(
    AUDIO_BITRATES.map((kbps, idx) => ({ value: idx, label: `${kbps} kbps` })),
  );
  let audioBitrateIndex = $derived.by(() => {
    const exact = AUDIO_BITRATES.indexOf(
      options.audioBitrateKbps as (typeof AUDIO_BITRATES)[number],
    );
    if (exact >= 0) return exact;
    let nearestIdx = 3;
    let bestDiff = Number.POSITIVE_INFINITY;
    AUDIO_BITRATES.forEach((kbps, idx) => {
      const diff = Math.abs(kbps - options.audioBitrateKbps);
      if (diff < bestDiff) {
        bestDiff = diff;
        nearestIdx = idx;
      }
    });
    return nearestIdx;
  });

  let availableSubtitleModes = $derived<TranscoderOptions["subtitleMode"][]>(
    [
      ...(options.container === "mkv" ? (["copy"] as const) : []),
      "text" as const,
      "remove" as const,
    ],
  );
  let subtitleModeLabels = $derived<Record<TranscoderOptions["subtitleMode"], string>>({
    copy: t("transcoder.copy"),
    text: t("transcoder.text"),
    remove: t("transcoder.remove"),
  });
  let subtitleModeOptions = $derived<SelectOption[]>(
    availableSubtitleModes.map((mode, idx) => ({ value: idx, label: subtitleModeLabels[mode] })),
  );
  let subtitleModeIndex = $derived(
    Math.max(0, availableSubtitleModes.indexOf(options.subtitleMode)),
  );

  let concurrencyOptions = $derived<SelectOption[]>([
    { value: 1, label: t("transcoder.conc1") },
    { value: 2, label: t("transcoder.conc2") },
    { value: 3, label: t("transcoder.conc3") },
    { value: 4, label: t("transcoder.conc4") },
  ]);

  let panelTitle = $derived(
    activeTab === "encoding" ? t("transcoder.tabEncoding") : t("transcoder.tabOutput"),
  );
</script>

<div class="cfg-card">
  <div class="cfg-head">
    <h3 class="cfg-title">{panelTitle}</h3>
    <button
      type="button"
      class="reset-btn"
      title={t("transcoder.settingsReset")}
      aria-label={t("transcoder.settingsReset")}
      {disabled}
      onclick={onReset}
    >
      <SvgIcon name="Reset" size={16} strokeWidth={2.25} />
    </button>
  </div>

  <div class="cfg-body">
    {#if activeTab === "encoding"}
      <div class="cfg-row">
        <span>{t("transcoder.container")}</span>
        <CustomSelect
          ariaLabel={t("transcoder.container")}
          options={containerOptions}
          value={containerIndex}
          {disabled}
          width="156px"
          onchange={(idx) => {
            const next = CONTAINERS[idx];
            if (next) options = changeContainer(options, next);
          }}
        />
      </div>

      <div class="cfg-row">
        <span>{t("transcoder.codec")}</span>
        <CustomSelect
          ariaLabel={t("transcoder.codec")}
          options={codecOptions}
          value={codecIndex}
          {disabled}
          width="156px"
          onchange={(idx) => {
            const next = availableCodecs[idx];
            if (next) options = changeCodec(options, next);
          }}
        />
      </div>

      <div class="cfg-row" title={t("transcoder.qualityHint")}>
        <span>{t("transcoder.quality")}</span>
        <div class="crf-control">
          <input
            type="range"
            min="0"
            max={maxQuality}
            step="1"
            {disabled}
            bind:value={options.quality}
            aria-label={t("transcoder.quality")}
          />
          <span class="crf-val tabular">{options.quality}</span>
        </div>
      </div>

      <div class="cfg-row" title={t("transcoder.speedHint")}>
        <span>{t("transcoder.speed")}</span>
        <CustomSelect
          ariaLabel={t("transcoder.speed")}
          options={presetOptions}
          value={presetIndex}
          {disabled}
          width="156px"
          onchange={(idx) => {
            const next = presets[idx];
            if (next) options.preset = next;
          }}
        />
      </div>

      <div class="cfg-divider"></div>

      <div class="cfg-row">
        <span>{t("transcoder.audio")}</span>
        <CustomSelect
          ariaLabel={t("transcoder.audio")}
          options={audioModeOptions}
          value={audioModeIndex}
          {disabled}
          width="172px"
          onchange={(idx) => {
            const next = availableAudioModes[idx];
            if (next) options.audioMode = next;
          }}
        />
      </div>

      {#if options.audioMode === "aac" || options.audioMode === "opus"}
        <div class="cfg-row cfg-subrow">
          <span>{t("transcoder.bitrate")}</span>
          <CustomSelect
            ariaLabel={t("transcoder.bitrate")}
            options={audioBitrateOptions}
            value={audioBitrateIndex}
            {disabled}
            width="140px"
            onchange={(idx) => {
              const kbps = AUDIO_BITRATES[idx];
              if (kbps) options.audioBitrateKbps = kbps;
            }}
          />
        </div>
      {/if}

      <div class="cfg-row">
        <span>{t("transcoder.subtitles")}</span>
        <CustomSelect
          ariaLabel={t("transcoder.subtitles")}
          options={subtitleModeOptions}
          value={subtitleModeIndex}
          {disabled}
          width="172px"
          onchange={(idx) => {
            const next = availableSubtitleModes[idx];
            if (next) options.subtitleMode = next;
          }}
        />
      </div>

      <p class="cfg-note">{t("transcoder.streamHint")}</p>
    {:else}
      <div class="switch-row">
        <div class="switch-text">
          <div class="switch-title">{t("transcoder.alongside")}</div>
        </div>
        <label class="switch">
          <input type="checkbox" bind:checked={options.saveAlongsideOriginal} {disabled} />
          <span class="switch-track"></span>
        </label>
      </div>

      <div class="cfg-row">
        <span>{t("transcoder.suffix")}</span>
        <input
          type="text"
          class="field suffix-field"
          aria-label={t("transcoder.suffix")}
          placeholder="_transcoded"
          maxlength={80}
          bind:value={options.suffix}
          {disabled}
        />
      </div>

      <div class="switch-row">
        <div class="switch-text">
          <div class="switch-title">{t("transcoder.overwrite")}</div>
        </div>
        <label class="switch">
          <input type="checkbox" bind:checked={options.overwrite} {disabled} />
          <span class="switch-track"></span>
        </label>
      </div>

      <div class="cfg-row" title={t("transcoder.concurrencyHint")}>
        <span>{t("transcoder.concurrency")}</span>
        <CustomSelect
          ariaLabel={t("transcoder.concurrency")}
          options={concurrencyOptions}
          bind:value={options.maxConcurrent}
          {disabled}
          width="140px"
        />
      </div>

      <p class="cfg-note">{t("transcoder.safeOutput")}</p>
    {/if}
  </div>
</div>

<style>
  .cfg-card {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .cfg-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .cfg-title {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .reset-btn {
    width: 28px;
    height: 28px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--radius-xs);
    color: var(--text-muted);
    transition:
      background-color 180ms var(--ease-standard),
      color 180ms var(--ease-standard),
      transform 220ms var(--ease-standard);
  }

  .reset-btn:hover:not(:disabled) {
    background: var(--surface-hover-accent);
    color: var(--accent-ink);
  }

  .reset-btn:active:not(:disabled) {
    transform: rotate(-35deg) scale(0.94);
  }

  .cfg-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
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

  .cfg-subrow {
    padding-left: 12px;
    color: var(--text-secondary);
  }

  .crf-control {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 172px;
    flex-shrink: 0;
  }

  .crf-control input[type="range"] {
    flex: 1;
    min-width: 0;
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }

  .crf-val {
    min-width: 28px;
    height: 24px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    background: var(--surface-elevated);
    color: var(--text-primary);
    font-size: 11.5px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .cfg-divider {
    height: 1px;
    background: var(--border-subtle);
    margin: 2px 0;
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

  .cfg-note {
    margin: 2px 0 0;
    font-size: 11px;
    line-height: 1.4;
    color: var(--text-muted);
  }
</style>
