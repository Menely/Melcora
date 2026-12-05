<script lang="ts">
  import CustomSelect, { type SelectOption } from "../CustomSelect.svelte";
  import { t } from "../../lib/i18n/index.svelte";
  import {
    availableAccelerators,
    changeAccelerator,
    changeCodec,
    changeContainer,
    changePixelFormat,
    changeRateControl,
    codecChoices,
    maxQualityFor,
    pixelFormatChoices,
    presetChoices,
    profileChoices,
    supportsLossless,
    tuneChoices,
  } from "../../lib/transcoder";
  import type { TranscoderAccelerator, TranscoderOptions } from "../../lib/types";

  let {
    options = $bindable<TranscoderOptions>(),
    activeTab = "encoding",
    osFamily = "windows",
    disabled = false,
  }: {
    options: TranscoderOptions;
    activeTab?: "encoding" | "filters" | "streams" | "output";
    osFamily?: string;
    disabled?: boolean;
  } = $props();

  const CONTAINERS: TranscoderOptions["container"][] = ["original", "mkv", "mp4", "webm"];
  const CODEC_LABELS: Record<TranscoderOptions["codec"], string> = {
    h264: "H.264",
    hevc: "H.265 / HEVC",
    av1: "AV1",
    vp9: "VP9",
  };
  const AUDIO_BITRATES = [96, 128, 160, 192, 256, 320] as const;
  const RESOLUTIONS: TranscoderOptions["resolution"][] = [
    "original",
    "2160p",
    "1440p",
    "1080p",
    "720p",
    "480p",
  ];
  const FPS_VALUES: TranscoderOptions["fps"][] = ["original", "60", "30", "24"];
  const FPS_MODES: TranscoderOptions["fpsMode"][] = ["vfr", "cfr"];
  const DEINTERLACE_MODES: TranscoderOptions["deinterlace"][] = ["off", "yadif", "bwdif"];
  const DEBLOCK_MODES: TranscoderOptions["deblock"][] = ["off", "weak", "strong"];
  const DENOISE_MODES: TranscoderOptions["denoise"][] = ["off", "light", "medium", "strong"];
  const SHARPEN_MODES: TranscoderOptions["sharpen"][] = ["off", "light", "medium"];
  const NORMALIZE_MODES: TranscoderOptions["audioNormalizeMode"][] = [
    "off",
    "ebu",
    "balanced",
    "web",
  ];
  const AUDIO_CHANNELS: TranscoderOptions["audioChannels"][] = ["original", "stereo", "mono"];

  let accelList = $derived(availableAccelerators(osFamily));
  let accelLabels = $derived<Record<TranscoderAccelerator, string>>({
    cpu: t("transcoder.accelCpu"),
    nvenc: t("transcoder.accelNvenc"),
    amf: t("transcoder.accelAmf"),
    qsv: t("transcoder.accelQsv"),
    vaapi: t("transcoder.accelVaapi"),
    videotoolbox: t("transcoder.accelVideotoolbox"),
  });
  let accelOptions = $derived<SelectOption[]>(
    accelList.map((acc, idx) => ({ value: idx, label: accelLabels[acc] })),
  );
  let accelIndex = $derived(Math.max(0, accelList.indexOf(options.accelerator)));

  let containerLabels = $derived<Record<TranscoderOptions["container"], string>>({
    original: t("transcoder.containerOriginal"),
    mkv: "MKV",
    mp4: "MP4",
    webm: "WebM",
  });
  let containerOptions = $derived<SelectOption[]>(
    CONTAINERS.map((value, idx) => ({ value: idx, label: containerLabels[value] })),
  );
  let containerIndex = $derived(Math.max(0, CONTAINERS.indexOf(options.container)));

  let availableCodecs = $derived(codecChoices(options.container, options.accelerator));
  let codecOptions = $derived<SelectOption[]>(
    availableCodecs.map((codec, idx) => ({ value: idx, label: CODEC_LABELS[codec] })),
  );
  let codecIndex = $derived(Math.max(0, availableCodecs.indexOf(options.codec)));

  let losslessSupported = $derived(supportsLossless(options.accelerator, options.codec));
  let rateControlModes = $derived<TranscoderOptions["rateControl"][]>(
    losslessSupported ? ["crf", "bitrate", "lossless"] : ["crf", "bitrate"],
  );
  let rateControlOptions = $derived<SelectOption[]>(
    rateControlModes.map((mode, idx) => ({
      value: idx,
      label:
        mode === "crf"
          ? "CRF"
          : mode === "bitrate"
            ? t("transcoder.rateBitrate")
            : t("transcoder.rateLossless"),
    })),
  );
  let rateControlIndex = $derived(Math.max(0, rateControlModes.indexOf(options.rateControl)));
  let maxQuality = $derived(maxQualityFor(options.accelerator, options.codec));
  let crfSliderPercent = $derived(
    maxQuality > 0 ? Math.min(100, Math.max(0, (options.quality / maxQuality) * 100)) : 0,
  );

  let presets = $derived(presetChoices(options.accelerator, options.codec));
  let nvencLabels = $derived<Record<string, string>>({
    p1: t("transcoder.nvencP1"),
    p2: t("transcoder.nvencP2"),
    p3: t("transcoder.nvencP3"),
    p4: t("transcoder.nvencP4"),
    p5: t("transcoder.nvencP5"),
    p6: t("transcoder.nvencP6"),
    p7: t("transcoder.nvencP7"),
  });
  let tierLabels = $derived<Record<string, string>>({
    speed: t("transcoder.tierSpeed"),
    balanced: t("transcoder.tierBalanced"),
    quality: t("transcoder.tierQuality"),
  });
  let presetOptions = $derived<SelectOption[]>(
    presets.map((preset, idx) => ({
      value: idx,
      label:
        options.accelerator === "nvenc"
          ? (nvencLabels[preset] ?? preset)
          : options.accelerator === "amf" ||
              options.accelerator === "vaapi" ||
              options.accelerator === "videotoolbox"
            ? (tierLabels[preset] ?? preset)
            : preset,
    })),
  );
  let presetIndex = $derived(Math.max(0, presets.indexOf(options.preset)));

  let availablePixelFormats = $derived(pixelFormatChoices(options.accelerator, options.codec));
  let pixelFormatLabels = $derived<Record<TranscoderOptions["pixelFormat"], string>>({
    auto: t("transcoder.pixAuto"),
    yuv420p: t("transcoder.pix8"),
    yuv420p10le: t("transcoder.pix10"),
  });
  let pixelFormatOptions = $derived<SelectOption[]>(
    availablePixelFormats.map((fmt, idx) => ({ value: idx, label: pixelFormatLabels[fmt] })),
  );
  let pixelFormatIndex = $derived(Math.max(0, availablePixelFormats.indexOf(options.pixelFormat)));

  let resolutionOptions = $derived<SelectOption[]>([
    { value: 0, label: t("transcoder.resOriginal") },
    { value: 1, label: "2160p (4K)" },
    { value: 2, label: "1440p (2K)" },
    { value: 3, label: "1080p (Full HD)" },
    { value: 4, label: "720p (HD)" },
    { value: 5, label: "480p (SD)" },
  ]);
  let resolutionIndex = $derived(Math.max(0, RESOLUTIONS.indexOf(options.resolution)));

  let fpsOptions = $derived<SelectOption[]>([
    { value: 0, label: t("transcoder.fpsOriginal") },
    { value: 1, label: "60 fps" },
    { value: 2, label: "30 fps" },
    { value: 3, label: "24 fps" },
  ]);
  let fpsIndex = $derived(Math.max(0, FPS_VALUES.indexOf(options.fps)));

  let fpsModeOptions = $derived<SelectOption[]>([
    { value: 0, label: t("transcoder.fpsModeVfr") },
    { value: 1, label: t("transcoder.fpsModeCfr") },
  ]);
  let fpsModeIndex = $derived(Math.max(0, FPS_MODES.indexOf(options.fpsMode)));

  let availableProfiles = $derived(
    profileChoices(options.codec, options.pixelFormat, options.rateControl),
  );
  let profileLabels = $derived<Record<TranscoderOptions["encoderProfile"], string>>({
    auto: t("transcoder.profileAuto"),
    baseline: "Baseline",
    main: "Main",
    high: "High",
    main10: "Main10",
  });
  let profileOptions = $derived<SelectOption[]>(
    availableProfiles.map((profile, idx) => ({ value: idx, label: profileLabels[profile] })),
  );
  let profileIndex = $derived(Math.max(0, availableProfiles.indexOf(options.encoderProfile)));

  let deinterlaceOptions = $derived<SelectOption[]>([
    { value: 0, label: t("transcoder.filterOff") },
    { value: 1, label: t("transcoder.deintYadif") },
    { value: 2, label: t("transcoder.deintBwdif") },
  ]);
  let deinterlaceIndex = $derived(Math.max(0, DEINTERLACE_MODES.indexOf(options.deinterlace)));

  let deblockOptions = $derived<SelectOption[]>([
    { value: 0, label: t("transcoder.filterOff") },
    { value: 1, label: t("transcoder.deblockWeak") },
    { value: 2, label: t("transcoder.deblockStrong") },
  ]);
  let deblockIndex = $derived(Math.max(0, DEBLOCK_MODES.indexOf(options.deblock)));

  let denoiseOptions = $derived<SelectOption[]>([
    { value: 0, label: t("transcoder.filterOff") },
    { value: 1, label: t("transcoder.filterLight") },
    { value: 2, label: t("transcoder.filterMedium") },
    { value: 3, label: t("transcoder.filterStrong") },
  ]);
  let denoiseIndex = $derived(Math.max(0, DENOISE_MODES.indexOf(options.denoise)));

  let sharpenOptions = $derived<SelectOption[]>([
    { value: 0, label: t("transcoder.filterOff") },
    { value: 1, label: t("transcoder.sharpenLight") },
    { value: 2, label: t("transcoder.sharpenMedium") },
  ]);
  let sharpenIndex = $derived(Math.max(0, SHARPEN_MODES.indexOf(options.sharpen)));

  let normalizeModeOptions = $derived<SelectOption[]>([
    { value: 0, label: t("transcoder.filterOff") },
    { value: 1, label: t("transcoder.normEbu") },
    { value: 2, label: t("transcoder.normBalanced") },
    { value: 3, label: t("transcoder.normWeb") },
  ]);
  let normalizeModeIndex = $derived(
    Math.max(0, NORMALIZE_MODES.indexOf(options.audioNormalizeMode)),
  );

  let availableTunes = $derived(tuneChoices(options.accelerator, options.codec));
  let tuneLabels = $derived<Record<TranscoderOptions["tune"], string>>({
    none: t("transcoder.tuneNone"),
    film: t("transcoder.tuneFilm"),
    animation: t("transcoder.tuneAnimation"),
    grain: t("transcoder.tuneGrain"),
    fastdecode: t("transcoder.tuneFastdecode"),
  });
  let tuneOptions = $derived<SelectOption[]>(
    availableTunes.map((tune, idx) => ({ value: idx, label: tuneLabels[tune] })),
  );
  let tuneIndex = $derived(Math.max(0, availableTunes.indexOf(options.tune)));

  let availableAudioModes = $derived<TranscoderOptions["audioMode"][]>(
    [
      ...(options.container === "mkv" || options.container === "original"
        ? (["copy"] as const)
        : []),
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

  let audioChannelOptions = $derived<SelectOption[]>([
    { value: 0, label: t("transcoder.chOriginal") },
    { value: 1, label: t("transcoder.chStereo") },
    { value: 2, label: t("transcoder.chMono") },
  ]);
  let audioChannelIndex = $derived(Math.max(0, AUDIO_CHANNELS.indexOf(options.audioChannels)));

  let availableSubtitleModes = $derived<TranscoderOptions["subtitleMode"][]>(
    [
      ...(options.container === "mkv" || options.container === "original"
        ? (["copy"] as const)
        : []),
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

  let qualityEditing = $state(false);
  let qualityDraft = $state("23");
  let bitrateEditing = $state(false);
  let bitrateDraft = $state("4000");

  $effect(() => {
    if (!qualityEditing) qualityDraft = String(options.quality);
  });

  $effect(() => {
    if (!bitrateEditing) bitrateDraft = String(options.videoBitrateKbps);
  });

  function handleQualityInput(rawText: string) {
    qualityDraft = rawText;
    const parsed = Number.parseInt(rawText.trim(), 10);
    if (Number.isFinite(parsed) && parsed >= 0 && parsed <= maxQuality) {
      options.quality = parsed;
    }
  }

  function commitQualityDraft() {
    qualityEditing = false;
    const parsed = Number.parseInt(qualityDraft.trim(), 10);
    if (Number.isFinite(parsed)) {
      options.quality = Math.max(0, Math.min(maxQuality, parsed));
    }
    qualityDraft = String(options.quality);
  }

  function handleBitrateInput(rawText: string) {
    bitrateDraft = rawText;
    const parsed = Number.parseInt(rawText.trim(), 10);
    if (Number.isFinite(parsed) && parsed >= 200 && parsed <= 100_000) {
      options.videoBitrateKbps = parsed;
    }
  }

  function commitBitrateDraft() {
    bitrateEditing = false;
    const parsed = Number.parseInt(bitrateDraft.trim(), 10);
    if (Number.isFinite(parsed)) {
      options.videoBitrateKbps = Math.max(200, Math.min(100_000, parsed));
    }
    bitrateDraft = String(options.videoBitrateKbps);
  }
</script>

{#if activeTab === "encoding"}
  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("transcoder.sectionCodec")}</div>

    <div class="cfg-row">
      <span>{t("transcoder.accelerator")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.accelerator")}
        options={accelOptions}
        value={accelIndex}
        {disabled}
        width="172px"
        onchange={(idx) => {
          const next = accelList[idx];
          if (next) options = changeAccelerator(options, next);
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
        width="172px"
        onchange={(idx) => {
          const next = availableCodecs[idx];
          if (next) options = changeCodec(options, next);
        }}
      />
    </div>

    <div class="cfg-row" title={t("transcoder.qualityHint")}>
      <span>{t("transcoder.rateControl")}</span>
      <div class="rate-combo">
        <CustomSelect
          ariaLabel={t("transcoder.rateControl")}
          options={rateControlOptions}
          value={rateControlIndex}
          {disabled}
          width="102px"
          onchange={(idx) => {
            const next = rateControlModes[idx];
            if (next) options = changeRateControl(options, next);
          }}
        />
        {#if options.rateControl === "bitrate"}
          <div class="rate-num-box">
            <input
              type="number"
              class="field rate-num-input tabular"
              min="200"
              max="100000"
              step="100"
              {disabled}
              aria-label={t("transcoder.videoBitrate")}
              value={bitrateDraft}
              onfocus={() => (bitrateEditing = true)}
              oninput={(e) => handleBitrateInput(e.currentTarget.value)}
              onblur={commitBitrateDraft}
              onchange={commitBitrateDraft}
            />
            <span class="rate-unit">kbps</span>
          </div>
        {:else if options.rateControl === "crf"}
          <input
            type="number"
            class="field rate-num-input crf-num tabular"
            min="0"
            max={maxQuality}
            step="1"
            {disabled}
            aria-label={t("transcoder.quality")}
            value={qualityDraft}
            onfocus={() => (qualityEditing = true)}
            oninput={(e) => handleQualityInput(e.currentTarget.value)}
            onblur={commitQualityDraft}
            onchange={commitQualityDraft}
          />
        {/if}
      </div>
    </div>

    {#if options.rateControl === "crf"}
      <div class="crf-slider-row">
        <input
          type="range"
          min="0"
          max={maxQuality}
          step="1"
          style="--slider-pct: {crfSliderPercent}%"
          {disabled}
          bind:value={options.quality}
          aria-label={t("transcoder.quality")}
        />
      </div>
    {/if}

    <div class="cfg-row" title={t("transcoder.speedHint")}>
      <span>{t("transcoder.speed")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.speed")}
        options={presetOptions}
        value={presetIndex}
        {disabled}
        width="172px"
        onchange={(idx) => {
          const next = presets[idx];
          if (next) options.preset = next;
        }}
      />
    </div>
  </div>

  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("transcoder.sectionFrame")}</div>

    <div class="cfg-row">
      <span>{t("transcoder.container")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.container")}
        options={containerOptions}
        value={containerIndex}
        {disabled}
        width="164px"
        onchange={(idx) => {
          const next = CONTAINERS[idx];
          if (next) options = changeContainer(options, next);
        }}
      />
    </div>

    <div class="cfg-row">
      <span>{t("transcoder.resolution")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.resolution")}
        options={resolutionOptions}
        value={resolutionIndex}
        {disabled}
        width="164px"
        onchange={(idx) => {
          const next = RESOLUTIONS[idx];
          if (next) options.resolution = next;
        }}
      />
    </div>

    <div class="cfg-row">
      <span>{t("transcoder.fps")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.fps")}
        options={fpsOptions}
        value={fpsIndex}
        {disabled}
        width="164px"
        onchange={(idx) => {
          const next = FPS_VALUES[idx];
          if (next) options.fps = next;
        }}
      />
    </div>

    <div class="cfg-row">
      <span>{t("transcoder.fpsMode")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.fpsMode")}
        options={fpsModeOptions}
        value={fpsModeIndex}
        {disabled}
        width="164px"
        onchange={(idx) => {
          const next = FPS_MODES[idx];
          if (next) options.fpsMode = next;
        }}
      />
    </div>

    <div class="cfg-row">
      <span>{t("transcoder.pixelFormat")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.pixelFormat")}
        options={pixelFormatOptions}
        value={pixelFormatIndex}
        {disabled}
        width="164px"
        onchange={(idx) => {
          const next = availablePixelFormats[idx];
          if (next) options = changePixelFormat(options, next);
        }}
      />
    </div>

    {#if availableProfiles.length > 1}
      <div class="cfg-row">
        <span>{t("transcoder.encoderProfile")}</span>
        <CustomSelect
          ariaLabel={t("transcoder.encoderProfile")}
          options={profileOptions}
          value={profileIndex}
          {disabled}
          width="164px"
          onchange={(idx) => {
            const next = availableProfiles[idx];
            if (next) options.encoderProfile = next;
          }}
        />
      </div>
    {/if}

    {#if availableTunes.length > 1}
      <div class="cfg-row">
        <span>{t("transcoder.tune")}</span>
        <CustomSelect
          ariaLabel={t("transcoder.tune")}
          options={tuneOptions}
          value={tuneIndex}
          {disabled}
          width="164px"
          onchange={(idx) => {
            const next = availableTunes[idx];
            if (next) options.tune = next;
          }}
        />
      </div>
    {/if}
  </div>
{:else if activeTab === "filters"}
  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("transcoder.sectionCleanup")}</div>

    <div class="cfg-row">
      <span>{t("transcoder.deinterlace")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.deinterlace")}
        options={deinterlaceOptions}
        value={deinterlaceIndex}
        {disabled}
        width="164px"
        onchange={(idx) => {
          const next = DEINTERLACE_MODES[idx];
          if (next) options.deinterlace = next;
        }}
      />
    </div>

    <div class="cfg-row">
      <span>{t("transcoder.deblock")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.deblock")}
        options={deblockOptions}
        value={deblockIndex}
        {disabled}
        width="164px"
        onchange={(idx) => {
          const next = DEBLOCK_MODES[idx];
          if (next) options.deblock = next;
        }}
      />
    </div>

    <div class="cfg-row">
      <span>{t("transcoder.denoise")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.denoise")}
        options={denoiseOptions}
        value={denoiseIndex}
        {disabled}
        width="164px"
        onchange={(idx) => {
          const next = DENOISE_MODES[idx];
          if (next) options.denoise = next;
        }}
      />
    </div>

    <div class="cfg-row">
      <span>{t("transcoder.sharpen")}</span>
      <CustomSelect
        ariaLabel={t("transcoder.sharpen")}
        options={sharpenOptions}
        value={sharpenIndex}
        {disabled}
        width="164px"
        onchange={(idx) => {
          const next = SHARPEN_MODES[idx];
          if (next) options.sharpen = next;
        }}
      />
    </div>

    <div class="cfg-divider"></div>

    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("transcoder.cropBlackBars")}</div>
      </div>
      <label class="switch">
        <input type="checkbox" bind:checked={options.cropBlackBars} {disabled} />
        <span class="switch-track"></span>
      </label>
    </div>
  </div>

  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("transcoder.sectionColor")}</div>

    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("transcoder.grayscale")}</div>
      </div>
      <label class="switch">
        <input type="checkbox" bind:checked={options.grayscale} {disabled} />
        <span class="switch-track"></span>
      </label>
    </div>
  </div>
{:else if activeTab === "streams"}
  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("transcoder.sectionAudio")}</div>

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
          width="146px"
          onchange={(idx) => {
            const kbps = AUDIO_BITRATES[idx];
            if (kbps) options.audioBitrateKbps = kbps;
          }}
        />
      </div>

      <div class="cfg-row cfg-subrow">
        <span>{t("transcoder.audioChannels")}</span>
        <CustomSelect
          ariaLabel={t("transcoder.audioChannels")}
          options={audioChannelOptions}
          value={audioChannelIndex}
          {disabled}
          width="146px"
          onchange={(idx) => {
            const next = AUDIO_CHANNELS[idx];
            if (next) options.audioChannels = next;
          }}
        />
      </div>

      <div class="cfg-row cfg-subrow">
        <span>{t("transcoder.audioNormalizeMode")}</span>
        <CustomSelect
          ariaLabel={t("transcoder.audioNormalizeMode")}
          options={normalizeModeOptions}
          value={normalizeModeIndex}
          {disabled}
          width="172px"
          onchange={(idx) => {
            const next = NORMALIZE_MODES[idx];
            if (next) options.audioNormalizeMode = next;
          }}
        />
      </div>
    {/if}
  </div>

  <div class="settings-panel panel">
    <div class="cfg-section-label">{t("transcoder.sectionSubtitles")}</div>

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
  </div>
{:else}
  <div class="settings-panel panel">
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

    <div class="switch-row">
      <div class="switch-text">
        <div class="switch-title">{t("transcoder.preserveMetadata")}</div>
      </div>
      <label class="switch">
        <input type="checkbox" bind:checked={options.preserveMetadata} {disabled} />
        <span class="switch-track"></span>
      </label>
    </div>

    <div class="cfg-divider"></div>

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

  .cfg-subrow {
    padding-left: 12px;
    color: var(--text-secondary);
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
    width: 68px;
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
