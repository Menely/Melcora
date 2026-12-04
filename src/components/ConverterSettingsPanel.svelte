<script lang="ts">
  import { onMount } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { Tween } from "svelte/motion";
  import { prefersReducedMotion } from "../lib/motion";
  import CustomSelect, { type SelectOption } from "./CustomSelect.svelte";
  import SvgIcon from "./SvgIcon.svelte";

  // Опции видео: MKV и MP4 вынесены в начало как основные контейнеры
  const VIDEO_FORMATS = ["MKV", "MP4", "MOV", "WebM", "AVI", "M4V", "TS"];
  const VIDEO_AUDIO_OPTIONS: SelectOption[] = [
    { value: 0, label: "Копировать поток" },
    { value: 1, label: "Перекодировать" },
    { value: 2, label: "Удалить звук" },
  ];
  const VIDEO_AUDIO_FORMATS = ["AAC", "OPUS", "MP3", "AC3", "EAC3", "FLAC"];
  const VIDEO_SUBTITLE_OPTIONS: SelectOption[] = [
    { value: 0, label: "Копировать" },
    { value: 1, label: "Конвертировать" },
    { value: 2, label: "Удалить субтитры" },
  ];
  const VIDEO_SUBTITLE_FORMATS = ["SRT", "ASS", "WebVTT", "MOV_TEXT"];

  // Опции аудио: для AAC кодировщик (FFmpeg или QAAC) выбирается отдельным параметром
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

  // Опции документов и фото (PNG по умолчанию на позиции 0)
  const DOC_FORMATS = ["PDF", "DOCX", "DOC"];
  const PHOTO_FORMATS = ["PNG", "JPG", "WEBP", "AVIF", "HEIC", "BMP", "JPEG"];
  const PHOTO_QUALITIES = ["100", "90", "80", "70", "50"];
  const PNG_COMPRESSION_OPTIONS: SelectOption[] = [
    { value: 0, label: "Быстрое (3)" },
    { value: 1, label: "Оптимальное (6)" },
    { value: 2, label: "Максимальное (9)" },
  ];
  const CONCURRENCY_OPTIONS: SelectOption[] = [
    { value: 0, label: "Авто" },
    { value: 1, label: "1 файл" },
    { value: 2, label: "2 файла" },
    { value: 3, label: "3 файла" },
    { value: 4, label: "4 файла" },
    { value: 6, label: "6 файлов" },
    { value: 8, label: "8 файлов" },
  ];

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
        return "Параметры видеопотока";
      case 1:
        return "Параметры аудиопотока";
      case 2:
        return "Параметры документов";
      case 3:
        return "Параметры фото";
      default:
        return "Общие настройки";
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

  // Плавное изменение высоты карточки настроек при переключении вкладок и раскрытии опций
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
      title="Сбросить настройки"
      aria-label="Сбросить настройки"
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
          <span>Формат</span>
          <CustomSelect
            ariaLabel="Целевой формат видео"
            options={VIDEO_FORMAT_OPTIONS}
            bind:value={videoFormatIndex}
            {disabled}
            width="156px"
          />
        </div>

        <div class="cfg-row">
          <span>Аудио</span>
          <CustomSelect
            ariaLabel="Режим аудиодорожки видео"
            options={VIDEO_AUDIO_OPTIONS}
            bind:value={videoAudioCopyIndex}
            {disabled}
            width="180px"
          />
        </div>

        {#if videoAudioCopyIndex === 1}
          <div class="cfg-row cfg-subrow">
            <span>Формат аудио</span>
            <CustomSelect
              ariaLabel="Кодек перекодирования аудиодорожки"
              options={VIDEO_AUDIO_FORMAT_OPTIONS}
              bind:value={videoAudioFormatIndex}
              {disabled}
              width="156px"
            />
          </div>
        {/if}

        <div class="cfg-row">
          <span>Субтитры</span>
          <CustomSelect
            ariaLabel="Режим субтитров видео"
            options={VIDEO_SUBTITLE_OPTIONS}
            bind:value={videoSubtitleModeIndex}
            {disabled}
            width="180px"
          />
        </div>

        {#if videoSubtitleModeIndex === 1}
          {#if isMkvVideo}
            <div class="cfg-row cfg-subrow">
              <span>Формат субтитров</span>
              <CustomSelect
                ariaLabel="Целевой формат субтитров"
                options={mkvSubtitleFormatOptions}
                bind:value={videoSubtitleFormatIndex}
                {disabled}
                width="156px"
              />
            </div>
          {:else if isMp4LikeVideo}
            <div class="info-note">
              Контейнеры MP4 / MOV / M4V конвертируют текстовые субтитры в формат MOV_TEXT.
            </div>
          {:else if isWebmVideo}
            <div class="info-note">
              Контейнер WebM конвертирует текстовые субтитры в формат WebVTT.
            </div>
          {/if}
        {/if}

        {#if isWebmVideo}
          <div class="info-note">
            Контейнер WebM перекодирует видео в VP9 и аудио в Opus (если звук не удалён).
          </div>
        {:else if isAviVideo}
          <div class="info-note">
            Контейнер AVI не поддерживает субтитры; при выборе Opus звук перекодируется в MP3.
          </div>
        {/if}
      {:else if activeCategory === 1}
        <div class="cfg-row">
          <span>Формат</span>
          <CustomSelect
            ariaLabel="Целевой формат аудио"
            options={AUDIO_FORMAT_OPTIONS}
            bind:value={audioFormatIndex}
            {disabled}
            width="156px"
          />
        </div>

        {#if audioFormatIndex === 0}
          {#if osFamily === "windows"}
            <div class="cfg-row">
              <span>Кодировщик</span>
              <CustomSelect
                ariaLabel="Кодировщик AAC"
                options={AAC_ENCODER_OPTIONS}
                bind:value={audioAacEncoderIndex}
                {disabled}
                width="156px"
              />
            </div>
          {/if}

          {#if useQaacEngine}
            <div class="cfg-row">
              <span>Качество TVBR</span>
              <CustomSelect
                ariaLabel="Качество QAAC"
                options={QAAC_QUALITY_OPTIONS}
                bind:value={qaacQualityIndex}
                {disabled}
                width="156px"
              />
            </div>
          {:else}
            {#if osFamily === "windows" && audioAacEncoderIndex === 1 && !hasQaac}
              <div class="info-note">
                qaac64 не найден в tools/ — кодирование AAC (.m4a) выполнится через FFmpeg.
              </div>
            {:else if osFamily !== "windows"}
              <div class="info-note">
                На {osFamily === "macos" ? "macOS" : "Linux"} кодирование AAC (.m4a) выполняется встроенным FFmpeg.
              </div>
            {/if}
            <div class="cfg-row">
              <span>Битрейт</span>
              <CustomSelect
                ariaLabel="Битрейт AAC"
                options={STANDARD_BITRATE_OPTIONS}
                bind:value={bitrateIndex}
                {disabled}
                width="156px"
              />
            </div>
          {/if}
        {:else if audioFormatIndex === 1}
          <div class="cfg-row">
            <span>Разрядность</span>
            <CustomSelect
              ariaLabel="Разрядность WAV"
              options={WAV_DEPTH_OPTIONS}
              bind:value={wavBitDepthIndex}
              {disabled}
              width="156px"
            />
          </div>
        {:else if audioFormatIndex === 2}
          <div class="cfg-row">
            <span>Уровень сжатия</span>
            <CustomSelect
              ariaLabel="Уровень сжатия FLAC"
              options={FLAC_LEVEL_OPTIONS}
              bind:value={flacCompressionIndex}
              {disabled}
              width="156px"
            />
          </div>
        {:else if audioFormatIndex === 3 || audioFormatIndex === 4}
          <div class="cfg-row">
            <span>Битрейт</span>
            <CustomSelect
              ariaLabel="Битрейт аудио"
              options={STANDARD_BITRATE_OPTIONS}
              bind:value={bitrateIndex}
              {disabled}
              width="156px"
            />
          </div>
        {:else if audioFormatIndex === 5}
          <div class="info-note">
            {#if osFamily !== "windows"}
              Сжатие без потерь Apple Lossless — кодирование выполняется встроенным FFmpeg ALAC.
            {:else if !hasQaac}
              Сжатие без потерь Apple Lossless — при отсутствии refalac64 используется FFmpeg ALAC.
            {:else}
              Сжатие без потерь Apple Lossless (refalac64 / ALAC) с сохранением исходного качества.
            {/if}
          </div>
        {:else if audioFormatIndex === 6 || audioFormatIndex === 7}
          <div class="cfg-row">
            <span>Битрейт</span>
            <CustomSelect
              ariaLabel="Битрейт многоканального аудио"
              options={SURROUND_BITRATE_OPTIONS}
              bind:value={bitrateIndex}
              {disabled}
              width="156px"
            />
          </div>
        {/if}
      {:else if activeCategory === 2}
        <div class="cfg-row">
          <span>Формат</span>
          <CustomSelect
            ariaLabel="Целевой формат документов"
            options={DOC_FORMAT_OPTIONS}
            bind:value={documentFormatIndex}
            {disabled}
            width="156px"
          />
        </div>
      {:else if activeCategory === 3}
        <div class="cfg-row">
          <span>Формат</span>
          <CustomSelect
            ariaLabel="Целевой формат изображений"
            options={PHOTO_FORMAT_OPTIONS}
            bind:value={photoFormatIndex}
            {disabled}
            width="156px"
          />
        </div>

        {#if photoFormatIndex === 0}
          <div class="cfg-row">
            <span>Уровень сжатия</span>
            <CustomSelect
              ariaLabel="Уровень сжатия PNG"
              options={PNG_COMPRESSION_OPTIONS}
              bind:value={pngCompressionIndex}
              {disabled}
              width="156px"
            />
          </div>
        {:else if photoFormatIndex === 2}
          <div class="cfg-row">
            <span>Сжатие без потерь (Lossless)</span>
            <label class="switch">
              <input type="checkbox" bind:checked={isWebpLossless} {disabled} />
              <span class="switch-track"></span>
            </label>
          </div>
          {#if isWebpLossless}
            <div class="info-note">Выбрано сжатие WebP без потерь качества.</div>
          {/if}
        {:else if photoFormatIndex === 4}
          <div class="info-note">
            {#if osFamily === "windows"}
              Встроенный ImageMagick на Windows поддерживает HEIC только для чтения; для записи используйте AVIF или WEBP.
            {:else}
              Запись в HEIC доступна, если системный ImageMagick собран с поддержкой энкодера libheif.
            {/if}
          </div>
        {:else if photoFormatIndex === 5}
          <div class="info-note">Формат BMP сохраняет изображение без сжатия (RGB Bitmap).</div>
        {/if}

        {#if photoQualityVisible}
          <div class="cfg-row">
            <span>Качество сжатия</span>
            <CustomSelect
              ariaLabel="Качество сжатия фото"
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
              title="Сохранять каждый итоговый файл в папку, где находится его оригинал"
            >
              <SvgIcon name="Folder" size={14} strokeWidth={2} />
              <span>Сохранять рядом с оригиналом</span>
            </span>
            <label class="switch" title="Сохранять каждый файл в папку его оригинала">
              <input type="checkbox" bind:checked={saveAlongsideOriginal} {disabled} />
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="cfg-divider"></div>

        <div class="gen-section">
          <div class="gen-head">
            <span class="gen-title">Одновременно файлов</span>
            <label
              class="gen-shared-toggle"
              title="Применять единое число потоков ко всем видам файлов"
            >
              <span>Общая</span>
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
                <span>Все файлы</span>
              </span>
              <CustomSelect
                ariaLabel="Общее количество одновременно обрабатываемых файлов"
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
                  <span>Видео</span>
                </span>
                <CustomSelect
                  ariaLabel="Одновременная обработка видео"
                  options={CONCURRENCY_OPTIONS}
                  bind:value={concurrencyVideo}
                  {disabled}
                  width="136px"
                />
              </div>
              <div class="cfg-row">
                <span class="cat-cell">
                  <SvgIcon name="Audio" size={14} strokeWidth={2} />
                  <span>Аудио</span>
                </span>
                <CustomSelect
                  ariaLabel="Одновременная обработка аудио"
                  options={CONCURRENCY_OPTIONS}
                  bind:value={concurrencyAudio}
                  {disabled}
                  width="136px"
                />
              </div>
              <div class="cfg-row">
                <span class="cat-cell">
                  <SvgIcon name="Documents" size={14} strokeWidth={2} />
                  <span>Документы</span>
                </span>
                <CustomSelect
                  ariaLabel="Одновременная обработка документов"
                  options={CONCURRENCY_OPTIONS}
                  bind:value={concurrencyDocument}
                  {disabled}
                  width="136px"
                />
              </div>
              <div class="cfg-row">
                <span class="cat-cell">
                  <SvgIcon name="Images" size={14} strokeWidth={2} />
                  <span>Фото</span>
                </span>
                <CustomSelect
                  ariaLabel="Одновременная обработка изображений"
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
            <span class="gen-title">Приписка к имени</span>
            <label
              class="gen-shared-toggle"
              title="Применять единую приписку ко всем видам файлов"
            >
              <span>Общая</span>
              <span class="switch">
                <input type="checkbox" bind:checked={sharedSuffixEnabled} {disabled} />
                <span class="switch-track"></span>
              </span>
            </label>
          </div>

          <div class="output-cols">
            <span>Тип файлов</span>
            <span>Приписка</span>
            <span class="col-right">Вкл.</span>
          </div>

          {#if sharedSuffixEnabled}
            <div class="output-row">
              <div class="cat-cell">
                <SvgIcon name="Settings" size={14} strokeWidth={2} />
                <span>Все файлы</span>
              </div>
              <div class="suffix-slot">
                <input
                  type="text"
                  class="field suffix-input"
                  aria-label="Общая приписка к имени файлов"
                  placeholder="_conv"
                  maxlength={32}
                  bind:value={suffixShared}
                  disabled={disabled || !useSuffixShared}
                />
              </div>
              <label class="switch" title="Добавлять общую приписку к имени и защищать от перезаписи">
                <input type="checkbox" bind:checked={useSuffixShared} {disabled} />
                <span class="switch-track"></span>
              </label>
            </div>
          {:else}
            <div class="output-rows">
              <div class="output-row">
                <div class="cat-cell">
                  <SvgIcon name="Video" size={14} strokeWidth={2} />
                  <span>Видео</span>
                </div>
                <div class="suffix-slot">
                  <input
                    type="text"
                    class="field suffix-input"
                    aria-label="Приписка для видеофайлов"
                    placeholder="_conv"
                    maxlength={32}
                    bind:value={suffixVideo}
                    disabled={disabled || !useSuffixVideo}
                  />
                </div>
                <label class="switch" title="Добавлять приписку к имени видеофайлов и защищать от перезаписи">
                  <input type="checkbox" bind:checked={useSuffixVideo} {disabled} />
                  <span class="switch-track"></span>
                </label>
              </div>

              <div class="output-row">
                <div class="cat-cell">
                  <SvgIcon name="Audio" size={14} strokeWidth={2} />
                  <span>Аудио</span>
                </div>
                <div class="suffix-slot">
                  <input
                    type="text"
                    class="field suffix-input"
                    aria-label="Приписка для аудиофайлов"
                    placeholder="_conv"
                    maxlength={32}
                    bind:value={suffixAudio}
                    disabled={disabled || !useSuffixAudio}
                  />
                </div>
                <label class="switch" title="Добавлять приписку к имени аудиофайлов и защищать от перезаписи">
                  <input type="checkbox" bind:checked={useSuffixAudio} {disabled} />
                  <span class="switch-track"></span>
                </label>
              </div>

              <div class="output-row">
                <div class="cat-cell">
                  <SvgIcon name="Documents" size={14} strokeWidth={2} />
                  <span>Документы</span>
                </div>
                <div class="suffix-slot">
                  <input
                    type="text"
                    class="field suffix-input"
                    aria-label="Приписка для документов"
                    placeholder="_conv"
                    maxlength={32}
                    bind:value={suffixDocument}
                    disabled={disabled || !useSuffixDocument}
                  />
                </div>
                <label class="switch" title="Добавлять приписку к имени документов и защищать от перезаписи">
                  <input type="checkbox" bind:checked={useSuffixDocument} {disabled} />
                  <span class="switch-track"></span>
                </label>
              </div>

              <div class="output-row">
                <div class="cat-cell">
                  <SvgIcon name="Images" size={14} strokeWidth={2} />
                  <span>Фото</span>
                </div>
                <div class="suffix-slot">
                  <input
                    type="text"
                    class="field suffix-input"
                    aria-label="Приписка для изображений"
                    placeholder="_conv"
                    maxlength={32}
                    bind:value={suffixImage}
                    disabled={disabled || !useSuffixImage}
                  />
                </div>
                <label class="switch" title="Добавлять приписку к имени изображений и защищать от перезаписи">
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
