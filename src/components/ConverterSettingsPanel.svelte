<script lang="ts">
  import { onMount } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { Tween } from "svelte/motion";
  import { prefersReducedMotion } from "../lib/motion";
  import CustomSelect, { type SelectOption } from "./CustomSelect.svelte";
  import SvgIcon from "./SvgIcon.svelte";
  import { t } from "../lib/i18n/index.svelte";

  // Video options: MKV and MP4 are placed first as primary containers
  const VIDEO_FORMATS = ["MKV", "MP4", "MOV", "WebM", "AVI", "M4V", "TS"];
  let VIDEO_AUDIO_OPTIONS = $derived<SelectOption[]>([
    { value: 0, label: t("convSet.copyStream") },
    { value: 1, label: t("convSet.reencode") },
    { value: 2, label: t("convSet.removeAudio") },
  ]);
  const VIDEO_AUDIO_FORMATS = ["AAC", "OPUS", "MP3", "AC3", "EAC3", "FLAC"];
  let VIDEO_SUBTITLE_OPTIONS = $derived<SelectOption[]>([
    { value: 0, label: t("convSet.copy") },
    { value: 1, label: t("convSet.convert") },
    { value: 2, label: t("convSet.removeSubtitles") },
  ]);
  const VIDEO_SUBTITLE_FORMATS = ["SRT", "ASS", "WebVTT", "MOV_TEXT"];

  // Audio options: for AAC, encoder (FFmpeg or QAAC) is selected via a dedicated control
  const AUDIO_FORMATS = ["AAC", "WAV", "FLAC", "OPUS", "MP3", "ALAC", "AC3", "EAC3"];
  const AAC_ENCODER_OPTIONS: SelectOption[] = [
    { value: 0, label: "FFmpeg" },
    { value: 1, label: "QAAC" },
  ];
  const QAAC_QUALITIES = ["VBR 109", "VBR 112", "VBR 127"];
  const WAV_DEPTHS = ["16-bit", "24-bit", "32-bit Float"];
  const FLAC_LEVELS = ["4", "6", "8", "10", "12"];
  const STANDARD_BITRATE_OPTIONS: SelectOption[] = [
    { value: 0, label: "128 kbps" },
    { value: 1, label: "192 kbps" },
    { value: 2, label: "256 kbps" },
    { value: 3, label: "320 kbps" },
  ];
  const SURROUND_BITRATE_OPTIONS: SelectOption[] = [
    { value: 1, label: "192 kbps" },
    { value: 2, label: "256 kbps" },
    { value: 3, label: "320 kbps" },
    { value: 4, label: "448 kbps" },
  ];

  // Document and image options (PNG is default at index 0)
  const DOC_FORMATS = ["PDF", "DOCX", "DOC"];
  const PHOTO_FORMATS = ["PNG", "JPG", "WEBP", "AVIF", "HEIC", "BMP", "JPEG"];
  const PHOTO_QUALITIES = ["100", "90", "80", "70", "50"];
  let PNG_COMPRESSION_OPTIONS = $derived<SelectOption[]>([
    { value: 0, label: t("convSet.pngFast") },
    { value: 1, label: t("convSet.pngOptimal") },
    { value: 2, label: t("convSet.pngMax") },
  ]);
  let CONCURRENCY_OPTIONS = $derived<SelectOption[]>([
    { value: 0, label: t("common.auto") },
    { value: 1, label: t("convSet.conc1") },
    { value: 2, label: t("convSet.conc2") },
    { value: 3, label: t("convSet.conc3") },
    { value: 4, label: t("convSet.conc4") },
    { value: 6, label: t("convSet.conc6") },
    { value: 8, label: t("convSet.conc8") },
  ]);

  function toOptions(items: string[], suffix = ""): SelectOption[] {
    return items.map((label, value) => ({ value, label: `${label}${suffix}` }));
  }

  const VIDEO_FORMAT_OPTIONS = toOptions(VIDEO_FORMATS);
  const VIDEO_AUDIO_FORMAT_OPTIONS = toOptions(VIDEO_AUDIO_FORMATS);
  const VIDEO_SUBTITLE_FORMAT_OPTIONS = toOptions(VIDEO_SUBTITLE_FORMATS);
  const AUDIO_FORMAT_OPTIONS = toOptions(AUDIO_FORMATS);
  const QAAC_QUALITY_OPTIONS = toOptions(QAAC_QUALITIES);
  const WAV_DEPTH_OPTIONS = toOptions(WAV_DEPTHS);
  const FLAC_LEVEL_OPTIONS = toOptions(FLAC_LEVELS);
  const DOC_FORMAT_OPTIONS = toOptions(DOC_FORMATS);
  const PHOTO_FORMAT_OPTIONS = toOptions(PHOTO_FORMATS);
  const PHOTO_QUALITY_OPTIONS = toOptions(PHOTO_QUALITIES, "%");

  let {
    activeCategory = 0,
    hasQaac = false,
    osFamily = "windows",
    disabled = false,
    onReset = () => {},
    videoFormatIndex = $bindable(0),
    videoAudioCopyIndex = $bindable(0),
    videoAudioFormatIndex = $bindable(0),
    videoSubtitleModeIndex = $bindable(0),
    videoSubtitleFormatIndex = $bindable(0),
    audioFormatIndex = $bindable(0),
    audioAacEncoderIndex = $bindable(1),
    qaacQualityIndex = $bindable(2),
    documentFormatIndex = $bindable(0),
    photoFormatIndex = $bindable(0),
    photoQualityIndex = $bindable(1),
    pngCompressionIndex = $bindable(1),
    wavBitDepthIndex = $bindable(1),
    flacCompressionIndex = $bindable(2),
    bitrateIndex = $bindable(2),
    isWebpLossless = $bindable(false),
    sharedConcurrencyEnabled = $bindable(false),
    sharedConcurrency = $bindable(0),
    concurrencyVideo = $bindable(0),
    concurrencyAudio = $bindable(0),
    concurrencyDocument = $bindable(0),
    concurrencyImage = $bindable(0),
    sharedSuffixEnabled = $bindable(false),
    useSuffixShared = $bindable(false),
    suffixShared = $bindable("_conv"),
    useSuffixVideo = $bindable(false),
    suffixVideo = $bindable("_conv"),
    useSuffixAudio = $bindable(false),
    suffixAudio = $bindable("_conv"),
    useSuffixDocument = $bindable(false),
    suffixDocument = $bindable("_conv"),
    useSuffixImage = $bindable(false),
    suffixImage = $bindable("_conv"),
    saveAlongsideOriginal = $bindable(false),
  }: {
    activeCategory?: number;
    hasQaac?: boolean;
    osFamily?: string;
    disabled?: boolean;
    onReset?: () => void;
    videoFormatIndex?: number;
    videoAudioCopyIndex?: number;
    videoAudioFormatIndex?: number;
    videoSubtitleModeIndex?: number;
    videoSubtitleFormatIndex?: number;
    audioFormatIndex?: number;
    audioAacEncoderIndex?: number;
    qaacQualityIndex?: number;
    documentFormatIndex?: number;
    photoFormatIndex?: number;
    photoQualityIndex?: number;
    pngCompressionIndex?: number;
    wavBitDepthIndex?: number;
    flacCompressionIndex?: number;
    bitrateIndex?: number;
    isWebpLossless?: boolean;
    sharedConcurrencyEnabled?: boolean;
    sharedConcurrency?: number;
    concurrencyVideo?: number;
    concurrencyAudio?: number;
    concurrencyDocument?: number;
    concurrencyImage?: number;
    sharedSuffixEnabled?: boolean;
    useSuffixShared?: boolean;
    suffixShared?: string;
    useSuffixVideo?: boolean;
    suffixVideo?: string;
    useSuffixAudio?: boolean;
    suffixAudio?: string;
    useSuffixDocument?: boolean;
    suffixDocument?: string;
    useSuffixImage?: boolean;
    suffixImage?: string;
    saveAlongsideOriginal?: boolean;
  } = $props();

  let categoryTitle = $derived.by(() => {
    switch (activeCategory) {
      case 0:
        return t("convSet.videoTitle");
      case 1:
        return t("convSet.audioTitle");
      case 2:
        return t("convSet.docTitle");
      case 3:
        return t("convSet.photoTitle");
      default:
        return t("convSet.generalTitle");
    }
  });

  let isSurroundAudio = $derived(audioFormatIndex === 6 || audioFormatIndex === 7);
  let usesStandardBitrate = $derived(
    audioFormatIndex === 0 || audioFormatIndex === 3 || audioFormatIndex === 4,
  );
  let isMp4LikeVideo = $derived(
    videoFormatIndex === 1 || videoFormatIndex === 2 || videoFormatIndex === 5,
  );
  let isMkvVideo = $derived(videoFormatIndex === 0);
  let isWebmVideo = $derived(videoFormatIndex === 3);
  let isAviVideo = $derived(videoFormatIndex === 4);
  let mkvSubtitleFormatOptions = $derived(VIDEO_SUBTITLE_FORMAT_OPTIONS.slice(0, 3));

  $effect(() => {
    if (usesStandardBitrate && bitrateIndex > 3) {
      bitrateIndex = 3;
    } else if (isSurroundAudio && bitrateIndex < 1) {
      bitrateIndex = 1;
    }
    if (isMkvVideo && videoSubtitleFormatIndex > 2) {
      videoSubtitleFormatIndex = 0;
    }
  });

  let useQaacEngine = $derived(
    osFamily === "windows" && audioFormatIndex === 0 && audioAacEncoderIndex === 1 && hasQaac,
  );
  let photoQualityVisible = $derived(
    (photoFormatIndex === 1 ||
      photoFormatIndex === 2 ||
      photoFormatIndex === 3 ||
      photoFormatIndex === 4 ||
      photoFormatIndex === 6) &&
      !(photoFormatIndex === 2 && isWebpLossless),
  );

  // Smoothly animate settings card height when switching tabs or toggling options
  let stageEl = $state<HTMLDivElement | null>(null);
  let bodyEl = $state<HTMLDivElement | null>(null);
  let animateStageHeight = $state(false);
  const stageHeight = new Tween(0, { duration: 220, easing: cubicOut });
  let heightResetTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingFromHeight = 0;

  $effect.pre(() => {
    void activeCategory;
    void videoFormatIndex;
    void videoAudioCopyIndex;
    void videoSubtitleModeIndex;
    void audioFormatIndex;
    void audioAacEncoderIndex;
    void photoFormatIndex;
    void isWebpLossless;
    void sharedConcurrencyEnabled;
    void sharedSuffixEnabled;
    if (stageEl && !prefersReducedMotion()) {
      pendingFromHeight = stageEl.offsetHeight;
    }
  });

  $effect(() => {
    void activeCategory;
    void videoFormatIndex;
    void videoAudioCopyIndex;
    void videoSubtitleModeIndex;
    void audioFormatIndex;
    void audioAacEncoderIndex;
    void photoFormatIndex;
    void isWebpLossless;
    void sharedConcurrencyEnabled;
    void sharedSuffixEnabled;
    if (!bodyEl || prefersReducedMotion()) return;
    const fromHeight = pendingFromHeight;
    pendingFromHeight = 0;
    const targetHeight = bodyEl.offsetHeight;
    if (fromHeight > 0 && targetHeight > 0 && Math.abs(targetHeight - fromHeight) > 1) {
      stageHeight.set(fromHeight, { duration: 0 });
      animateStageHeight = true;
      stageHeight.set(targetHeight, { duration: 220 });
      if (heightResetTimer !== null) clearTimeout(heightResetTimer);
      heightResetTimer = setTimeout(() => {
        animateStageHeight = false;
        heightResetTimer = null;
      }, 235);
    }
  });

  onMount(() => {
    return () => {
      if (heightResetTimer !== null) clearTimeout(heightResetTimer);
    };
  });
</script>

<div class="cfg-card">
  <div class="cfg-head">
    <h3 class="cfg-title">{categoryTitle}</h3>
    <button
      type="button"
      class="reset-btn"
      title={t("convSet.resetTitle")}
      aria-label={t("convSet.resetTitle")}
      {disabled}
      onclick={onReset}
    >
      <SvgIcon name="Reset" size={16} strokeWidth={2.25} />
    </button>
  </div>

  <div
    bind:this={stageEl}
    class="cfg-stage"
    class:is-animating={animateStageHeight}
    style:height={animateStageHeight ? `${stageHeight.current.toFixed(1)}px` : undefined}
  >
    <div bind:this={bodyEl} class="cfg-body">
        {#if activeCategory === 0}
        <div class="cfg-row">
          <span>{t("convSet.format")}</span>
          <CustomSelect
            ariaLabel={t("convSet.videoFormatAria")}
            options={VIDEO_FORMAT_OPTIONS}
            bind:value={videoFormatIndex}
            {disabled}
            width="156px"
          />
        </div>

        <div class="cfg-row">
          <span>{t("convSet.audioMode")}</span>
          <CustomSelect
            ariaLabel={t("convSet.audioModeAria")}
            options={VIDEO_AUDIO_OPTIONS}
            bind:value={videoAudioCopyIndex}
            {disabled}
            width="180px"
          />
        </div>

        {#if videoAudioCopyIndex === 1}
          <div class="cfg-row cfg-subrow">
            <span>{t("convSet.audioFormat")}</span>
            <CustomSelect
              ariaLabel={t("convSet.audioCodecAria")}
              options={VIDEO_AUDIO_FORMAT_OPTIONS}
              bind:value={videoAudioFormatIndex}
              {disabled}
              width="156px"
            />
          </div>
        {/if}

        <div class="cfg-row">
          <span>{t("convSet.subtitles")}</span>
          <CustomSelect
            ariaLabel={t("convSet.subModeAria")}
            options={VIDEO_SUBTITLE_OPTIONS}
            bind:value={videoSubtitleModeIndex}
            {disabled}
            width="180px"
          />
        </div>

        {#if videoSubtitleModeIndex === 1}
          {#if isMkvVideo}
            <div class="cfg-row cfg-subrow">
              <span>{t("convSet.subFormat")}</span>
              <CustomSelect
                ariaLabel={t("convSet.subFormatAria")}
                options={mkvSubtitleFormatOptions}
                bind:value={videoSubtitleFormatIndex}
                {disabled}
                width="156px"
              />
            </div>
          {:else if isMp4LikeVideo}
            <div class="info-note">
              {t("convSet.noteMp4Subs")}
            </div>
          {:else if isWebmVideo}
            <div class="info-note">
              {t("convSet.noteWebmSubs")}
            </div>
          {/if}
        {/if}

        {#if isWebmVideo}
          <div class="info-note">
            {t("convSet.noteWebmReencode")}
          </div>
        {:else if isAviVideo}
          <div class="info-note">
            {t("convSet.noteAvi")}
          </div>
        {/if}
      {:else if activeCategory === 1}
        <div class="cfg-row">
          <span>{t("convSet.format")}</span>
          <CustomSelect
            ariaLabel={t("convSet.audioTargetAria")}
            options={AUDIO_FORMAT_OPTIONS}
            bind:value={audioFormatIndex}
            {disabled}
            width="156px"
          />
        </div>

        {#if audioFormatIndex === 0}
          {#if osFamily === "windows"}
            <div class="cfg-row">
              <span>{t("convSet.encoder")}</span>
              <CustomSelect
                ariaLabel={t("convSet.aacEncoderAria")}
                options={AAC_ENCODER_OPTIONS}
                bind:value={audioAacEncoderIndex}
                {disabled}
                width="156px"
              />
            </div>
          {/if}

          {#if useQaacEngine}
            <div class="cfg-row">
              <span>{t("convSet.tvbrQuality")}</span>
              <CustomSelect
                ariaLabel={t("convSet.qaacQualityAria")}
                options={QAAC_QUALITY_OPTIONS}
                bind:value={qaacQualityIndex}
                {disabled}
                width="156px"
              />
            </div>
          {:else}
            {#if osFamily === "windows" && audioAacEncoderIndex === 1 && !hasQaac}
              <div class="info-note">
                {t("convSet.noQaacWin")}
              </div>
            {:else if osFamily !== "windows"}
              <div class="info-note">
                {t("convSet.unixAacNote", { os: osFamily === "macos" ? "macOS" : "Linux" })}
              </div>
            {/if}
            <div class="cfg-row">
              <span>{t("convSet.bitrate")}</span>
              <CustomSelect
                ariaLabel={t("convSet.aacBitrateAria")}
                options={STANDARD_BITRATE_OPTIONS}
                bind:value={bitrateIndex}
                {disabled}
                width="156px"
              />
            </div>
          {/if}
        {:else if audioFormatIndex === 1}
          <div class="cfg-row">
            <span>{t("convSet.bitDepth")}</span>
            <CustomSelect
              ariaLabel={t("convSet.wavDepthAria")}
              options={WAV_DEPTH_OPTIONS}
              bind:value={wavBitDepthIndex}
              {disabled}
              width="156px"
            />
          </div>
        {:else if audioFormatIndex === 2}
          <div class="cfg-row">
            <span>{t("convSet.compressionLevel")}</span>
            <CustomSelect
              ariaLabel={t("convSet.flacCompAria")}
              options={FLAC_LEVEL_OPTIONS}
              bind:value={flacCompressionIndex}
              {disabled}
              width="156px"
            />
          </div>
        {:else if audioFormatIndex === 3 || audioFormatIndex === 4}
          <div class="cfg-row">
            <span>{t("convSet.bitrate")}</span>
            <CustomSelect
              ariaLabel={t("convSet.audioBitrateAria")}
              options={STANDARD_BITRATE_OPTIONS}
              bind:value={bitrateIndex}
              {disabled}
              width="156px"
            />
          </div>
        {:else if audioFormatIndex === 5}
          <div class="info-note">
            {#if osFamily !== "windows"}
              {t("convSet.alacFfmpegOnly")}
            {:else if !hasQaac}
              {t("convSet.alacFfmpegFallback")}
            {:else}
              {t("convSet.alacQaac")}
            {/if}
          </div>
        {:else if audioFormatIndex === 6 || audioFormatIndex === 7}
          <div class="cfg-row">
            <span>{t("convSet.bitrate")}</span>
            <CustomSelect
              ariaLabel={t("convSet.multichannelBitrateAria")}
              options={SURROUND_BITRATE_OPTIONS}
              bind:value={bitrateIndex}
              {disabled}
              width="156px"
            />
          </div>
        {/if}
      {:else if activeCategory === 2}
        <div class="cfg-row">
          <span>{t("convSet.format")}</span>
          <CustomSelect
            ariaLabel={t("convSet.docFormatAria")}
            options={DOC_FORMAT_OPTIONS}
            bind:value={documentFormatIndex}
            {disabled}
            width="156px"
          />
        </div>
      {:else if activeCategory === 3}
        <div class="cfg-row">
          <span>{t("convSet.format")}</span>
          <CustomSelect
            ariaLabel={t("convSet.imageFormatAria")}
            options={PHOTO_FORMAT_OPTIONS}
            bind:value={photoFormatIndex}
            {disabled}
            width="156px"
          />
        </div>

        {#if photoFormatIndex === 0}
          <div class="cfg-row">
            <span>{t("convSet.compressionLevel")}</span>
            <CustomSelect
              ariaLabel={t("convSet.pngCompAria")}
              options={PNG_COMPRESSION_OPTIONS}
              bind:value={pngCompressionIndex}
              {disabled}
              width="156px"
            />
          </div>
        {:else if photoFormatIndex === 2}
          <div class="cfg-row">
            <span>{t("convSet.webpLossless")}</span>
            <label class="switch">
              <input type="checkbox" bind:checked={isWebpLossless} {disabled} />
              <span class="switch-track"></span>
            </label>
          </div>
          {#if isWebpLossless}
            <div class="info-note">{t("convSet.webpLosslessNote")}</div>
          {/if}
        {:else if photoFormatIndex === 4}
          <div class="info-note">
            {#if osFamily === "windows"}
              {t("convSet.heicWinNote")}
            {:else}
              {t("convSet.heicUnixNote")}
            {/if}
          </div>
        {:else if photoFormatIndex === 5}
          <div class="info-note">{t("convSet.bmpNote")}</div>
        {/if}

        {#if photoQualityVisible}
          <div class="cfg-row">
            <span>{t("convSet.photoQuality")}</span>
            <CustomSelect
              ariaLabel={t("convSet.photoQualityAria")}
              options={PHOTO_QUALITY_OPTIONS}
              bind:value={photoQualityIndex}
              {disabled}
              width="156px"
            />
          </div>
        {/if}
      {:else}
        <div class="gen-section">
          <div class="cfg-row">
            <span
              class="cat-cell"
              title={t("convSet.alongsideTooltip")}
            >
              <SvgIcon name="Folder" size={14} strokeWidth={2} />
              <span>{t("convSet.alongsideTitle")}</span>
            </span>
            <label class="switch" title={t("convSet.alongsideTooltip")}>
              <input type="checkbox" bind:checked={saveAlongsideOriginal} {disabled} />
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="cfg-divider"></div>

        <div class="gen-section">
          <div class="gen-head">
            <span class="gen-title">{t("convSet.concurrencyTitle")}</span>
            <label
              class="gen-shared-toggle"
              title={t("convSet.concurrencySharedTooltip")}
            >
              <span>{t("convSet.shared")}</span>
              <span class="switch">
                <input type="checkbox" bind:checked={sharedConcurrencyEnabled} {disabled} />
                <span class="switch-track"></span>
              </span>
            </label>
          </div>

          {#if sharedConcurrencyEnabled}
            <div class="cfg-row">
              <span class="cat-cell">
                <SvgIcon name="Settings" size={14} strokeWidth={2} />
                <span>{t("convSet.allFiles")}</span>
              </span>
              <CustomSelect
                ariaLabel={t("convSet.concurrencySharedAria")}
                options={CONCURRENCY_OPTIONS}
                bind:value={sharedConcurrency}
                {disabled}
                width="136px"
              />
            </div>
          {:else}
            <div class="gen-rows">
              <div class="cfg-row">
                <span class="cat-cell">
                  <SvgIcon name="Video" size={14} strokeWidth={2} />
                  <span>{t("converter.cat.Video")}</span>
                </span>
                <CustomSelect
                  ariaLabel={t("convSet.concurrencyVideoAria")}
                  options={CONCURRENCY_OPTIONS}
                  bind:value={concurrencyVideo}
                  {disabled}
                  width="136px"
                />
              </div>
              <div class="cfg-row">
                <span class="cat-cell">
                  <SvgIcon name="Audio" size={14} strokeWidth={2} />
                  <span>{t("converter.cat.Audio")}</span>
                </span>
                <CustomSelect
                  ariaLabel={t("convSet.concurrencyAudioAria")}
                  options={CONCURRENCY_OPTIONS}
                  bind:value={concurrencyAudio}
                  {disabled}
                  width="136px"
                />
              </div>
              <div class="cfg-row">
                <span class="cat-cell">
                  <SvgIcon name="Documents" size={14} strokeWidth={2} />
                  <span>{t("converter.cat.Document")}</span>
                </span>
                <CustomSelect
                  ariaLabel={t("convSet.concurrencyDocAria")}
                  options={CONCURRENCY_OPTIONS}
                  bind:value={concurrencyDocument}
                  {disabled}
                  width="136px"
                />
              </div>
              <div class="cfg-row">
                <span class="cat-cell">
                  <SvgIcon name="Images" size={14} strokeWidth={2} />
                  <span>{t("converter.cat.Image")}</span>
                </span>
                <CustomSelect
                  ariaLabel={t("convSet.concurrencyImageAria")}
                  options={CONCURRENCY_OPTIONS}
                  bind:value={concurrencyImage}
                  {disabled}
                  width="136px"
                />
              </div>
            </div>
          {/if}
        </div>

        <div class="cfg-divider"></div>

        <div class="gen-section">
          <div class="gen-head">
            <span class="gen-title">{t("convSet.suffixSectionTitle")}</span>
            <label
              class="gen-shared-toggle"
              title={t("convSet.suffixSharedTooltip")}
            >
              <span>{t("convSet.shared")}</span>
              <span class="switch">
                <input type="checkbox" bind:checked={sharedSuffixEnabled} {disabled} />
                <span class="switch-track"></span>
              </span>
            </label>
          </div>

          <div class="output-cols">
            <span>{t("convSet.colFileType")}</span>
            <span>{t("convSet.colSuffix")}</span>
            <span class="col-right">{t("convSet.colEnabled")}</span>
          </div>

          {#if sharedSuffixEnabled}
            <div class="output-row">
              <div class="cat-cell">
                <SvgIcon name="Settings" size={14} strokeWidth={2} />
                <span>{t("convSet.allFiles")}</span>
              </div>
              <div class="suffix-slot">
                <input
                  type="text"
                  class="field suffix-input"
                  aria-label={t("convSet.suffixSharedAria")}
                  placeholder="_conv"
                  maxlength={32}
                  bind:value={suffixShared}
                  disabled={disabled || !useSuffixShared}
                />
              </div>
              <label class="switch" title={t("convSet.suffixSharedToggle")}>
                <input type="checkbox" bind:checked={useSuffixShared} {disabled} />
                <span class="switch-track"></span>
              </label>
            </div>
          {:else}
            <div class="output-rows">
              <div class="output-row">
                <div class="cat-cell">
                  <SvgIcon name="Video" size={14} strokeWidth={2} />
                  <span>{t("converter.cat.Video")}</span>
                </div>
                <div class="suffix-slot">
                  <input
                    type="text"
                    class="field suffix-input"
                    aria-label={t("convSet.suffixVideoAria")}
                    placeholder="_conv"
                    maxlength={32}
                    bind:value={suffixVideo}
                    disabled={disabled || !useSuffixVideo}
                  />
                </div>
                <label class="switch" title={t("convSet.suffixVideoToggle")}>
                  <input type="checkbox" bind:checked={useSuffixVideo} {disabled} />
                  <span class="switch-track"></span>
                </label>
              </div>

              <div class="output-row">
                <div class="cat-cell">
                  <SvgIcon name="Audio" size={14} strokeWidth={2} />
                  <span>{t("converter.cat.Audio")}</span>
                </div>
                <div class="suffix-slot">
                  <input
                    type="text"
                    class="field suffix-input"
                    aria-label={t("convSet.suffixAudioAria")}
                    placeholder="_conv"
                    maxlength={32}
                    bind:value={suffixAudio}
                    disabled={disabled || !useSuffixAudio}
                  />
                </div>
                <label class="switch" title={t("convSet.suffixAudioToggle")}>
                  <input type="checkbox" bind:checked={useSuffixAudio} {disabled} />
                  <span class="switch-track"></span>
                </label>
              </div>

              <div class="output-row">
                <div class="cat-cell">
                  <SvgIcon name="Documents" size={14} strokeWidth={2} />
                  <span>{t("converter.cat.Document")}</span>
                </div>
                <div class="suffix-slot">
                  <input
                    type="text"
                    class="field suffix-input"
                    aria-label={t("convSet.suffixDocAria")}
                    placeholder="_conv"
                    maxlength={32}
                    bind:value={suffixDocument}
                    disabled={disabled || !useSuffixDocument}
                  />
                </div>
                <label class="switch" title={t("convSet.suffixDocToggle")}>
                  <input type="checkbox" bind:checked={useSuffixDocument} {disabled} />
                  <span class="switch-track"></span>
                </label>
              </div>

              <div class="output-row">
                <div class="cat-cell">
                  <SvgIcon name="Images" size={14} strokeWidth={2} />
                  <span>{t("converter.cat.Image")}</span>
                </div>
                <div class="suffix-slot">
                  <input
                    type="text"
                    class="field suffix-input"
                    aria-label={t("convSet.suffixImageAria")}
                    placeholder="_conv"
                    maxlength={32}
                    bind:value={suffixImage}
                    disabled={disabled || !useSuffixImage}
                  />
                </div>
                <label class="switch" title={t("convSet.suffixImageToggle")}>
                  <input type="checkbox" bind:checked={useSuffixImage} {disabled} />
                  <span class="switch-track"></span>
                </label>
              </div>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .cfg-card {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .cfg-stage {
    position: relative;
  }

  .cfg-stage.is-animating {
    overflow: hidden;
  }

  .cfg-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .gen-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .gen-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .gen-title {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .gen-shared-toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--text-secondary);
    cursor: pointer;
    user-select: none;
  }

  .gen-rows {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .output-cols {
    display: grid;
    grid-template-columns: minmax(96px, 1fr) minmax(84px, 118px) 44px;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    color: var(--text-muted);
  }

  .col-right {
    text-align: right;
  }

  .output-rows {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .output-row {
    display: grid;
    grid-template-columns: minmax(96px, 1fr) minmax(84px, 118px) 44px;
    align-items: center;
    gap: 8px;
    min-height: 28px;
  }

  .output-row .switch {
    justify-self: end;
  }

  .cat-cell {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
    color: var(--text-primary);
    min-width: 0;
  }

  .cat-cell span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .suffix-slot {
    min-height: 28px;
    display: flex;
    align-items: center;
    min-width: 0;
  }

  .suffix-input {
    width: 100%;
    height: 28px;
    padding: 0 8px;
    font-size: 12px;
    min-width: 0;
  }

  .suffix-input:disabled {
    opacity: 0.45;
    cursor: not-allowed;
    pointer-events: none;
  }

  .cfg-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .cfg-title {
    margin: 0;
    font-size: 13.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .reset-btn {
    width: 28px;
    height: 28px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: none;
    border-radius: var(--radius-sm);
    color: var(--text-secondary);
  }

  .reset-btn:hover:not(:disabled) {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .cfg-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .cfg-subrow {
    padding-left: 10px;
    border-left: 2px solid var(--accent-border);
  }

  .cfg-divider {
    height: 1px;
    background: var(--border-subtle);
    margin: 2px 0;
  }

  .info-note {
    padding: 7px 9px;
    border-radius: var(--radius-sm);
    font-size: 11.5px;
    line-height: 1.35;
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }
</style>
