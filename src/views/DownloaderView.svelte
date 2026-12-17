<script lang="ts">
  import { onMount } from "svelte";
  import CustomSelect from "../components/CustomSelect.svelte";
  import FormatSelectors from "../components/FormatSelectors.svelte";
  import PathProgressField from "../components/PathProgressField.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import ToolGuidePanel from "../components/ToolGuidePanel.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import { api, events, pickDirectoryDialog } from "../lib/ipc";
  import { t } from "../lib/i18n/index.svelte";
  import { ToolSettingsSync } from "../lib/settingsAutosave";
  import { slidingPill } from "../lib/slidingPill";
  import {
    bindToolProgressListener,
    cancelOperationBestEffort,
    isOperationCancelledError,
  } from "../lib/toolRunController";
  import { progressBelongsToRun } from "../lib/transcoder";
  import type {
    AppSettings,
    AuthPreset,
    DownloaderLeftPane,
    DownloadProgressEvent,
    GroupedMediaFormats,
    LogEntry,
    SubtitleFormat,
    VideoFormat,
    VideoMetadata,
  } from "../lib/types";

  let {
    settings,
    osFamily = "windows",
    logs = [],
    onSettingsChanged = (_s: AppSettings) => {},
  }: {
    settings: AppSettings;
    osFamily?: string;
    logs?: LogEntry[];
    onSettingsChanged?: (s: AppSettings) => void;
  } = $props();

  const ALL_BROWSERS = [
    { value: 0, label: "Chrome" },
    { value: 1, label: "Edge" },
    { value: 2, label: "Firefox" },
    { value: 3, label: "Opera" },
    { value: 4, label: "Safari" },
    { value: 5, label: "Vivaldi" },
    { value: 6, label: "Brave" },
  ] as const;
  const AUDIO_TARGETS = ["MP3", "M4A", "FLAC"];

  let availableBrowsers = $derived(
    osFamily === "macos" ? ALL_BROWSERS : ALL_BROWSERS.filter((item) => item.value !== 4),
  );

  let url = $state("");
  let analyzedUrl = $state("");
  let outputDirectory = $state("");
  let downloadTypeIndex = $state(0);
  let audioFormatIndex = $state(0);
  let isAuthEnabled = $state(false);
  let useBrowserCookies = $state(false);
  let selectedBrowserIndex = $state(0);
  let embedMetadata = $state(true);
  let packSubsIntoMkv = $state(true);
  let leftPane = $state<DownloaderLeftPane>("formats");

  let authPresets = $state<AuthPreset[]>([]);
  let selectedAuthIdx = $state(-1);
  let newAuthUrl = $state("");
  let newAuthName = $state("");
  let newAuthLogin = $state("");
  let newAuthPassword = $state("");

  let activeAnalyzeOp = $state<string | null>(null);
  let activeDownloadOp = $state<string | null>(null);
  let isAnalyzing = $derived(activeAnalyzeOp !== null);
  let isDownloading = $derived(activeDownloadOp !== null);
  let isBusy = $derived(isAnalyzing || isDownloading);
  let progressReady = $state(false);
  let metadata = $state<VideoMetadata | null>(null);
  let grouped = $state<GroupedMediaFormats | null>(null);
  let cancelAnalyzeRequested = false;
  let cancelDownloadRequested = false;
  let disposed = false;

  let selectedVideoGroupIdx = $state(0);
  let selectedVideoFormatIdx = $state(0);
  let selectedAudioGroupIdx = $state(0);
  let selectedAudioFormatIdx = $state(0);
  let selectedSubGroupIdx = $state(0);
  let selectedSubFormatIdx = $state(0);

  let progressPercent = $state(0);
  let speedText = $state("--");
  let etaText = $state("--");
  let sizeSummary = $state("--");
  let statusKind = $state<
    "ready" | "analyzing" | "formatsReady" | "starting" | "downloading" | "done" | "authSaved" | "custom"
  >("ready");
  let statusCustom = $state("");
  let hasError = $state(false);
  let statusText = $derived.by(() => {
    switch (statusKind) {
      case "ready":
        return t("downloader.readyToAnalyze");
      case "analyzing":
        return t("downloader.analyzingUrl");
      case "formatsReady":
        return t("downloader.formatsReady");
      case "starting":
        return t("downloader.startingDownload");
      case "downloading":
        return t("downloader.downloading");
      case "done":
        return t("downloader.downloadDone");
      case "authSaved":
        return t("downloader.authPresetSaved");
      case "custom":
        return statusCustom;
    }
  });

  const settingsSync = new ToolSettingsSync(
    api,
    (saved) => onSettingsChanged(saved),
    (err) => {
      statusCustom = t("converter.saveSettingsError", { error: String(err) });
      statusKind = "custom";
      hasError = true;
    },
  );
  const flushPendingSettings = () => settingsSync.flush();

  function buildDownloaderSettings(): AppSettings {
    return {
      ...settings,
      DownloadTypeIndex: downloadTypeIndex,
      DownloadAudioFormatIndex: audioFormatIndex,
      IsAuthEnabled: isAuthEnabled,
      UseBrowserCookies: useBrowserCookies,
      SelectedBrowserIndex: selectedBrowserIndex,
      EmbedMetadata: embedMetadata,
      DownloaderPackSubsIntoMkv: packSubsIntoMkv,
      DownloaderLeftPane: leftPane,
      DownloaderInfoTab: settings.DownloaderInfoTab ?? "info",
      DownloaderOutputDirectory: outputDirectory.trim(),
    };
  }

  $effect(() => {
    settingsSync.syncIncoming(settings, buildDownloaderSettings(), (effectiveSettings) => {
      downloadTypeIndex = effectiveSettings.DownloadTypeIndex;
      audioFormatIndex = effectiveSettings.DownloadAudioFormatIndex;
      isAuthEnabled = effectiveSettings.IsAuthEnabled;
      useBrowserCookies = effectiveSettings.UseBrowserCookies;
      selectedBrowserIndex =
        osFamily !== "macos" && effectiveSettings.SelectedBrowserIndex === 4
          ? 0
          : effectiveSettings.SelectedBrowserIndex;
      embedMetadata = effectiveSettings.EmbedMetadata;
      packSubsIntoMkv = effectiveSettings.DownloaderPackSubsIntoMkv ?? true;
      const nextPane = effectiveSettings.DownloaderLeftPane;
      leftPane = nextPane === "logs" || nextPane === "guide" ? nextPane : "formats";
      outputDirectory = effectiveSettings.DownloaderOutputDirectory ?? "";
    });
  });

  $effect(() => {
    if (osFamily !== "macos" && selectedBrowserIndex === 4) {
      selectedBrowserIndex = 0;
    }
  });

  $effect(() => {
    settingsSync.scheduleSave(buildDownloaderSettings());
  });

  onMount(() => {
    if (typeof window !== "undefined") {
      window.addEventListener("beforeunload", flushPendingSettings);
    }
    void api
      .getAuthState()
      .then((auth) => {
        if (disposed) return;
        authPresets = auth.presets;
        selectedAuthIdx = auth.selectedIndex;
      })
      .catch((err) => {
        if (!disposed) {
          console.warn("Failed to load auth presets:", err);
        }
      });

    const stopProgress = bindToolProgressListener<DownloadProgressEvent>({
      subscribe: events.onDownloadProgress,
      handler: (event) => {
        const opId = activeDownloadOp;
        if (disposed || !progressBelongsToRun(opId, event)) return;
        const report = event.progress;
        progressPercent = report.Percent;
        speedText = report.Speed || "--";
        etaText = report.Eta || "--";
        hasError = false;
        if (report.StatusLine) {
          statusCustom = report.StatusLine;
          statusKind = "custom";
        } else {
          statusKind = "downloading";
        }
        void api
          .formatDownloadSummary(report.Percent, report.TotalSize, currentVideoFormat(), currentAudioFormat())
          .then(([summary]) => {
            if (!disposed && activeDownloadOp === opId) {
              sizeSummary = summary;
            }
          })
          .catch((err) => {
            if (!disposed) {
              console.warn("Failed to format download summary:", err);
            }
          });
      },
      isDisposed: () => disposed,
      onReady: () => {
        progressReady = true;
      },
      onError: (err) => {
        statusCustom = t("downloader.downloadError", { error: String(err) });
        statusKind = "custom";
        hasError = true;
      },
    });

    return () => {
      disposed = true;
      if (typeof window !== "undefined") {
        window.removeEventListener("beforeunload", flushPendingSettings);
      }
      settingsSync.dispose();
      stopProgress();
      if (activeDownloadOp) {
        cancelOperationBestEffort(() => api.cancelOperation("downloader"), "Downloader unmount");
      }
      if (activeAnalyzeOp) {
        cancelOperationBestEffort(
          () => api.cancelOperation("downloader-analyze"),
          "Downloader analysis unmount",
        );
      }
    };
  });

  let isAnalyzedForCurrentUrl = $derived(
    Boolean(metadata && grouped && url.trim() && url.trim() === analyzedUrl),
  );

  let modeOptions = $derived([
    { value: 0, label: t("downloader.modeVideo") },
    { value: 1, label: t("downloader.modeAudioOnly") },
    { value: 2, label: t("downloader.modeVideoSubs") },
  ]);

  let audioFormatOptions = $derived(
    AUDIO_TARGETS.map((fmt, idx) => ({ value: idx, label: fmt })),
  );

  let authPresetOptions = $derived(
    authPresets.length === 0
      ? [{ value: -1, label: t("downloader.authNone") }]
      : authPresets.map((preset, idx) => ({ value: idx, label: `${preset.Name} (${preset.Url})` })),
  );

  let browserOptions = $derived(
    availableBrowsers.map((b) => ({ value: b.value, label: b.label })),
  );

  let summaryStatus = $derived.by(() => {
    if (isAnalyzing || isDownloading) return { kind: "running" as const, label: t("common.statusRunning") };
    if (hasError) return { kind: "error" as const, label: t("common.statusError") };
    if (statusKind === "done") return { kind: "success" as const, label: t("common.statusDone") };
    if (isAnalyzedForCurrentUrl) return { kind: "ready" as const, label: t("common.statusReady") };
    return { kind: "idle" as const, label: t("common.statusIdle") };
  });

  function handleUrlInput(value: string) {
    url = value;
    if (value.trim() !== analyzedUrl) {
      metadata = null;
      grouped = null;
      hasError = false;
      progressPercent = 0;
      speedText = "--";
      etaText = "--";
      sizeSummary = "--";
      if (statusKind === "done" || statusKind === "formatsReady" || statusKind === "custom") {
        statusKind = "ready";
      }
    }
  }

  function currentVideoFormat(): VideoFormat | null {
    const g = grouped?.VideoGroups[selectedVideoGroupIdx];
    return g?.Formats[selectedVideoFormatIdx] ?? g?.Formats[0] ?? null;
  }

  function currentAudioFormat(): VideoFormat | null {
    const g = grouped?.AudioGroups[selectedAudioGroupIdx];
    return g?.Formats[selectedAudioFormatIdx] ?? g?.Formats[0] ?? null;
  }

  function currentSubtitleFormat(): SubtitleFormat | null {
    const sg = grouped?.SubtitleGroups[selectedSubGroupIdx];
    if (!sg) return null;
    return sg.Formats[selectedSubFormatIdx] ?? sg.Formats[sg.SelectedIndex ?? 0] ?? sg.Formats[0] ?? null;
  }

  let selectedVideoSummary = $derived.by(() => {
    if (downloadTypeIndex === 1) return t("downloader.disabled");
    const vf = currentVideoFormat();
    if (!vf) return t("downloader.notSelected");
    return `${vf.Resolution} • ${vf.Extension.toUpperCase()}`;
  });

  let selectedAudioSummary = $derived.by(() => {
    const af = currentAudioFormat();
    if (!af) return t("downloader.notSelected");
    return af.AudioStatus || `${af.Extension.toUpperCase()} ${af.Language}`.trim();
  });

  let selectedSubSummary = $derived.by(() => {
    if (downloadTypeIndex !== 2) return t("common.none");
    const sf = currentSubtitleFormat();
    return sf ? `${sf.LanguageCode.toUpperCase()} (${sf.Ext})` : t("downloader.notSelected");
  });

  async function persistDownloaderSettings() {
    await settingsSync.persistNow(buildDownloaderSettings());
  }

  async function pasteUrl() {
    if (isBusy) return;
    try {
      const clip = (await navigator.clipboard.readText()).trim();
      if (!disposed && clip) handleUrlInput(clip);
    } catch {
      // Clipboard may be unavailable
    }
  }

  async function pickOutDir() {
    if (isBusy) return;
    try {
      const folder = await pickDirectoryDialog();
      if (!disposed && folder) outputDirectory = folder;
    } catch (err) {
      if (!disposed) {
        statusCustom = t("downloader.analyzeError", { error: String(err) });
        statusKind = "custom";
        hasError = true;
      }
    }
  }

  async function analyze() {
    const trimmed = url.trim();
    if (!trimmed || isBusy) return;
    const opId = crypto.randomUUID();
    activeAnalyzeOp = opId;
    cancelAnalyzeRequested = false;
    hasError = false;
    progressPercent = 0;
    statusKind = "analyzing";
    try {
      const payload = await api.analyzeDownloadUrl(
        trimmed,
        isAuthEnabled,
        useBrowserCookies,
        selectedBrowserIndex,
      );
      if (disposed || activeAnalyzeOp !== opId) return;
      metadata = payload.metadata;
      grouped = payload.grouped;
      analyzedUrl = trimmed;
      if (leftPane !== "formats") leftPane = "formats";

      selectedVideoGroupIdx = payload.grouped.DefaultVideoIndex ?? 0;
      selectedVideoFormatIdx =
        payload.grouped.VideoGroups[selectedVideoGroupIdx]?.SelectedIndex ?? 0;
      selectedAudioGroupIdx = payload.grouped.DefaultAudioIndex ?? 0;
      selectedAudioFormatIdx =
        payload.grouped.AudioGroups[selectedAudioGroupIdx]?.SelectedIndex ?? 0;
      selectedSubGroupIdx = payload.grouped.DefaultSubtitleIndex ?? 0;
      selectedSubFormatIdx =
        payload.grouped.SubtitleGroups[selectedSubGroupIdx]?.SelectedIndex ?? 0;
      statusKind = "formatsReady";
    } catch (err) {
      if (!disposed && activeAnalyzeOp === opId) {
        if (isOperationCancelledError(err, cancelAnalyzeRequested)) {
          hasError = false;
          statusKind = "ready";
        } else {
          hasError = true;
          statusCustom = t("downloader.analyzeError", { error: String(err) });
          statusKind = "custom";
        }
      }
    } finally {
      if (!disposed && activeAnalyzeOp === opId) {
        activeAnalyzeOp = null;
        cancelAnalyzeRequested = false;
      }
    }
  }

  function buildFormatSelector(): string {
    const vf = currentVideoFormat();
    const af = currentAudioFormat();
    if (downloadTypeIndex === 1) return af?.FormatId || "bestaudio/best";
    if (vf && af) return `${vf.FormatId}+${af.FormatId}/best`;
    return vf?.FormatId || "bestvideo+bestaudio/best";
  }

  async function startDownload() {
    if (!isAnalyzedForCurrentUrl || !outputDirectory.trim() || isBusy || !progressReady) return;
    await persistDownloaderSettings();
    const opId = crypto.randomUUID();
    activeDownloadOp = opId;
    cancelDownloadRequested = false;
    hasError = false;
    progressPercent = 0;
    speedText = "--";
    etaText = "--";
    sizeSummary = "--";
    statusKind = "starting";
    const vf = currentVideoFormat();
    const sub = currentSubtitleFormat();

    try {
      await api.startDownload(
        {
          url: url.trim(),
          outputDirectory: outputDirectory.trim(),
          formatSelector: buildFormatSelector(),
          downloadTypeIndex,
          audioFormatIndex,
          videoExtension: vf?.Extension ?? null,
          subtitleLanguage: sub?.LanguageCode ?? null,
          subtitleIsAuto: sub?.IsAutoGenerated ?? false,
          packSubsIntoMkv,
          embedMetadata,
          isAuthEnabled,
          useBrowserCookies,
          selectedBrowserIndex,
        },
        opId,
      );
      if (disposed || activeDownloadOp !== opId) return;
      progressPercent = 100;
      statusKind = cancelDownloadRequested ? "ready" : "done";
    } catch (err) {
      if (!disposed && activeDownloadOp === opId) {
        if (isOperationCancelledError(err, cancelDownloadRequested)) {
          hasError = false;
          progressPercent = 0;
          statusKind = "formatsReady";
        } else {
          hasError = true;
          statusCustom = t("downloader.downloadError", { error: String(err) });
          statusKind = "custom";
        }
      }
    } finally {
      if (!disposed && activeDownloadOp === opId) {
        activeDownloadOp = null;
        cancelDownloadRequested = false;
      }
    }
  }

  async function cancelActiveOperation() {
    if (isAnalyzing) {
      cancelAnalyzeRequested = true;
      await api.cancelOperation("downloader-analyze").catch((err) => {
        console.warn("Failed to cancel URL analysis:", err);
      });
    } else if (isDownloading) {
      cancelDownloadRequested = true;
      await api.cancelOperation("downloader").catch((err) => {
        console.warn("Failed to cancel download:", err);
      });
    }
  }

  async function selectAuthPreset(idx: number) {
    selectedAuthIdx = idx;
    try {
      await api.saveAuthState({ presets: authPresets, selectedIndex: idx });
    } catch (err) {
      if (!disposed) {
        hasError = true;
        statusCustom = t("downloader.downloadError", { error: String(err) });
        statusKind = "custom";
      }
    }
  }

  async function saveNewPreset() {
    if (!newAuthName.trim() || !newAuthUrl.trim() || isBusy) return;
    const nextList = [
      ...authPresets,
      {
        Name: newAuthName.trim(),
        Url: newAuthUrl.trim(),
        Login: newAuthLogin.trim(),
        Password: newAuthPassword,
      },
    ];
    authPresets = nextList;
    selectedAuthIdx = nextList.length - 1;
    newAuthUrl = "";
    newAuthName = "";
    newAuthLogin = "";
    newAuthPassword = "";
    try {
      await api.saveAuthState({ presets: authPresets, selectedIndex: selectedAuthIdx });
      if (!disposed) {
        hasError = false;
        statusKind = "authSaved";
      }
    } catch (err) {
      if (!disposed) {
        hasError = true;
        statusCustom = t("downloader.downloadError", { error: String(err) });
        statusKind = "custom";
      }
    }
  }
</script>

<div class="tool-grid">
  <!-- ===== LEFT COLUMN (65%) ===== -->
  <section class="left-col">
    <header class="col-header">
      <div class="title-wrap">
        <h2>{t("downloader.title")}</h2>
      </div>

      <div class="header-actions">
        <div class="segmented pane-segmented" use:slidingPill={leftPane}>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={leftPane === "formats"}
            title={t("downloader.tabFormats")}
            aria-label={t("downloader.tabFormats")}
            onclick={() => (leftPane = "formats")}
          >
            <SvgIcon name="List" size={18} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={leftPane === "logs"}
            title={t("common.logs")}
            aria-label={t("common.logs")}
            onclick={() => (leftPane = "logs")}
          >
            <SvgIcon name="Logs" size={18} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={leftPane === "guide"}
            title={t("common.tabGuide")}
            aria-label={t("common.tabGuide")}
            onclick={() => (leftPane = "guide")}
          >
            <SvgIcon name="Guide" size={18} strokeWidth={2.5} />
          </button>
        </div>
      </div>
    </header>

    <div class="work-area">
      {#key leftPane}
        <div class="sub-pane-enter">
          {#if leftPane === "formats"}
            <div class="dl-formats-pane">
              {#if metadata}
                <div class="preview-card drop-surface">
                  {#if metadata.ThumbnailUrl}
                    <img class="thumb" src={metadata.ThumbnailUrl} alt={metadata.Title} />
                  {/if}
                  <div class="preview-info">
                    <div class="preview-title" title={metadata.Title || t("downloader.untitled")}>
                      {metadata.Title || t("downloader.untitled")}
                    </div>
                    <div class="preview-channel" title={metadata.Channel}>{metadata.Channel}</div>
                    <div class="preview-meta">
                      {#if metadata.ViewCount}<span>{metadata.ViewCount}</span>{/if}
                      {#if metadata.Duration}<span>• {metadata.Duration}</span>{/if}
                    </div>
                  </div>
                </div>
              {:else}
                <div class="preview-empty drop-surface">
                  <span class="preview-ico"><SvgIcon name="Link" size={28} /></span>
                  <span class="preview-empty-text">{t("downloader.emptyPreview")}</span>
                </div>
              {/if}

              <div class="formats-host">
                <FormatSelectors
                  {grouped}
                  {downloadTypeIndex}
                  bind:selectedVideoGroupIdx
                  bind:selectedVideoFormatIdx
                  bind:selectedAudioGroupIdx
                  bind:selectedAudioFormatIdx
                  bind:selectedSubGroupIdx
                  bind:selectedSubFormatIdx
                />
              </div>
            </div>
          {:else if leftPane === "logs"}
            <ToolLogsPanel
              {logs}
              source="Downloader"
              compact={true}
              emptyText={t("downloader.logsEmpty")}
            />
          {:else}
            <ToolGuidePanel
              loadRu={() => import("../content/downloader-guide.ru.md?raw")}
              loadEn={() => import("../content/downloader-guide.en.md?raw")}
            />
          {/if}
        </div>
      {/key}
    </div>

    <div class="bottom-bar panel">
      <div class="dir-line">
        <input
          class="field flex-1"
          aria-label={t("downloader.urlAria")}
          value={url}
          disabled={isBusy}
          placeholder={t("downloader.urlPlaceholder")}
          oninput={(e) => handleUrlInput(e.currentTarget.value)}
          onkeydown={(e) => {
            if (e.key === "Enter" && !isBusy) {
              if (isAnalyzedForCurrentUrl) void startDownload();
              else void analyze();
            }
          }}
        />
        <button
          type="button"
          class="btn btn-icon"
          title={t("downloader.pasteTitle")}
          aria-label={t("downloader.pasteAria")}
          disabled={isBusy}
          onclick={pasteUrl}
        >
          <SvgIcon name="Paste" size={14} />
        </button>

        {#if isBusy}
          <button type="button" class="btn btn-danger action-w" onclick={cancelActiveOperation}>
            {t("common.cancel")}
          </button>
        {:else if isAnalyzedForCurrentUrl}
          <button
            type="button"
            class="btn btn-primary action-w"
            disabled={!outputDirectory.trim() || !progressReady}
            onclick={startDownload}
          >
            {t("downloader.download")}
          </button>
        {:else}
          <button
            type="button"
            class="btn btn-primary action-w"
            disabled={!url.trim()}
            onclick={analyze}
          >
            {t("downloader.analyze")}
          </button>
        {/if}
      </div>

      <div class="dir-line">
        <PathProgressField
          bind:value={outputDirectory}
          placeholder={t("downloader.outDirPlaceholder")}
          ariaLabel={t("downloader.outDirAria")}
          disabled={isBusy}
          active={isBusy}
          indeterminate={isAnalyzing}
          progress={progressPercent}
          {statusText}
        />
        <button
          type="button"
          class="btn btn-icon"
          title={t("downloader.openOutDirTitle")}
          aria-label={t("downloader.openOutDirAria")}
          disabled={!outputDirectory.trim()}
          onclick={() => api.openPathInShell(outputDirectory.trim(), false)}
        >
          <SvgIcon name="Folder" size={14} />
        </button>
        <button type="button" class="btn action-w" disabled={isBusy} onclick={pickOutDir}>
          {t("common.browse")}
        </button>
      </div>
    </div>
  </section>

  <!-- ===== RIGHT COLUMN (35%) ===== -->
  <aside class="right-col">
    <header class="col-header">
      <h2 class="settings-col-title">{t("downloader.settingsTitle")}</h2>
    </header>

    <div class="right-cards-scroll scroll-area">
      <div class="settings-panel panel">
        <div class="cfg-section-label">{t("downloader.modeTitle")}</div>

        <div class="cfg-row">
          <span>{t("downloader.modeTitle")}</span>
          <CustomSelect
            width="156px"
            ariaLabel={t("downloader.modeTitle")}
            bind:value={downloadTypeIndex}
            options={modeOptions}
            disabled={isBusy}
            onchange={persistDownloaderSettings}
          />
        </div>

        {#if downloadTypeIndex === 1}
          <div class="cfg-row">
            <span>{t("downloader.audioFormat")}</span>
            <CustomSelect
              width="156px"
              ariaLabel={t("downloader.audioFormat")}
              bind:value={audioFormatIndex}
              options={audioFormatOptions}
              disabled={isBusy}
              onchange={persistDownloaderSettings}
            />
          </div>
        {/if}

        {#if downloadTypeIndex === 2}
          <div class="switch-row">
            <span class="switch-text switch-title">{t("downloader.packSubsMkv")}</span>
            <label class="switch">
              <input
                type="checkbox"
                disabled={isBusy}
                bind:checked={packSubsIntoMkv}
                onchange={persistDownloaderSettings}
              />
              <span class="switch-track"></span>
            </label>
          </div>
        {/if}

        <div class="cfg-divider"></div>

        <div class="switch-row">
          <span class="switch-text switch-title cfg-section-title">{t("downloader.authTitle")}</span>
          <label class="switch">
            <input
              type="checkbox"
              disabled={isBusy}
              bind:checked={isAuthEnabled}
              onchange={persistDownloaderSettings}
            />
            <span class="switch-track"></span>
          </label>
        </div>

        {#if isAuthEnabled}
          <CustomSelect
            width="100%"
            ariaLabel={t("downloader.authSelectAria")}
            bind:value={selectedAuthIdx}
            options={authPresetOptions}
            disabled={isBusy || authPresets.length === 0}
            onchange={(idx) => void selectAuthPreset(idx)}
          />

          <div class="sub-caption">{t("downloader.authAddCaption")}</div>
          <input
            class="field"
            disabled={isBusy}
            aria-label={t("downloader.authUrlAria")}
            bind:value={newAuthUrl}
            placeholder={t("downloader.authUrlPlaceholder")}
          />
          <input
            class="field"
            disabled={isBusy}
            aria-label={t("downloader.authNameAria")}
            bind:value={newAuthName}
            placeholder={t("downloader.authNamePlaceholder")}
          />
          <input
            class="field"
            disabled={isBusy}
            aria-label={t("downloader.authLoginAria")}
            bind:value={newAuthLogin}
            placeholder={t("downloader.authLoginPlaceholder")}
          />
          <input
            class="field"
            type="password"
            disabled={isBusy}
            aria-label={t("downloader.authPasswordAria")}
            bind:value={newAuthPassword}
            placeholder={t("downloader.authPasswordPlaceholder")}
          />
          <button
            type="button"
            class="btn btn-primary align-end"
            disabled={isBusy || !newAuthName.trim() || !newAuthUrl.trim()}
            onclick={saveNewPreset}
          >
            {t("downloader.authSave")}
          </button>
        {/if}

        <div class="cfg-divider"></div>

        <div class="cfg-section-label">{t("downloader.metaCookiesTitle")}</div>

        <div class="switch-row">
          <span class="switch-text switch-title">{t("downloader.embedMeta")}</span>
          <label class="switch">
            <input
              type="checkbox"
              disabled={isBusy}
              bind:checked={embedMetadata}
              onchange={persistDownloaderSettings}
            />
            <span class="switch-track"></span>
          </label>
        </div>

        <div class="switch-row">
          <span class="switch-text switch-title">{t("downloader.useCookies")}</span>
          <label class="switch">
            <input
              type="checkbox"
              disabled={isBusy}
              bind:checked={useBrowserCookies}
              onchange={persistDownloaderSettings}
            />
            <span class="switch-track"></span>
          </label>
        </div>

        {#if useBrowserCookies}
          <div class="cfg-row">
            <span>{t("downloader.cookiesBrowser")}</span>
            <CustomSelect
              width="156px"
              ariaLabel={t("downloader.cookiesBrowser")}
              bind:value={selectedBrowserIndex}
              options={browserOptions}
              disabled={isBusy}
              onchange={persistDownloaderSettings}
            />
          </div>
        {/if}
      </div>
    </div>

    <div class="bottom-bar dl-info-card panel">
      <div class="dl-info-head" role="status" aria-live="polite">
        <span class={["dl-status-badge", `dl-badge-${summaryStatus.kind}`]}>{summaryStatus.label}</span>
        <span class="info-status" title={statusText}>{statusText}</span>
        {#if isDownloading || progressPercent > 0}
          <span class="dl-pct tabular">{Math.round(Math.min(100, Math.max(0, progressPercent)))}%</span>
        {/if}
      </div>

      <div class="info-grid tabular">
        <div
          class="info-cell"
          title={downloadTypeIndex === 1
            ? `${AUDIO_TARGETS[audioFormatIndex] ?? "MP3"} · ${selectedAudioSummary}`
            : `${selectedVideoSummary} · ${selectedAudioSummary}${downloadTypeIndex === 2 ? ` · ${selectedSubSummary}` : ""}`}
        >
          <span class="info-k">{t("downloader.kvStream")}</span>
          <strong class="info-v">
            {downloadTypeIndex === 1
              ? `${AUDIO_TARGETS[audioFormatIndex] ?? "MP3"} · ${selectedAudioSummary}`
              : downloadTypeIndex === 2
                ? `${selectedVideoSummary} + ${selectedSubSummary}${packSubsIntoMkv ? " · MKV" : ""}`
                : selectedVideoSummary}
          </strong>
        </div>
        <div class="info-cell">
          <span class="info-k">{t("downloader.kvSpeed")}</span>
          <strong class="info-v">{speedText}</strong>
        </div>
        <div class="info-cell">
          <span class="info-k">{t("downloader.kvSize")}</span>
          <strong class="info-v">{sizeSummary}</strong>
        </div>
        <div class="info-cell">
          <span class="info-k">{t("downloader.kvEta")}</span>
          <strong class="info-v">{etaText}</strong>
        </div>
      </div>
    </div>
  </aside>
</div>

<style>
  .dl-formats-pane {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--card-gap);
  }

  .preview-empty,
  .preview-card {
    min-height: 108px;
    padding: 10px 12px;
    display: flex;
    align-items: center;
    flex-shrink: 0;
  }

  .preview-empty {
    justify-content: center;
    gap: 10px;
    color: var(--text-secondary);
  }

  .preview-ico {
    color: var(--accent-ink);
    display: inline-flex;
  }

  .preview-empty-text {
    font-size: 13px;
    font-weight: 500;
  }

  .preview-card {
    gap: 14px;
  }

  .thumb {
    width: 158px;
    height: 88px;
    border-radius: 6px;
    object-fit: cover;
    background: var(--surface-input);
    flex-shrink: 0;
  }

  .preview-info {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .preview-title {
    font-size: 14px;
    font-weight: 650;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .preview-channel {
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .preview-meta {
    display: flex;
    gap: 6px;
    font-size: 12px;
    color: var(--text-muted);
  }

  .formats-host {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .cfg-section-title {
    font-weight: 600;
  }

  .sub-caption {
    font-size: 12px;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .align-end {
    align-self: flex-end;
  }

  .flex-1 {
    flex: 1;
    min-width: 0;
  }

  .action-w {
    width: 126px;
    flex-shrink: 0;
  }

  .dl-info-card {
    margin-top: auto;
    padding: 10px 14px;
    gap: 8px;
  }

  .dl-info-head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .dl-status-badge {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 7px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 650;
    letter-spacing: 0.01em;
    flex-shrink: 0;
  }

  .dl-badge-idle {
    background: var(--surface-input);
    color: var(--text-muted);
  }

  .dl-badge-ready {
    background: var(--surface-elevated);
    color: var(--text-secondary);
  }

  .dl-badge-running {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .dl-badge-success {
    background: var(--success-soft);
    color: var(--success-ink);
  }

  .dl-badge-error {
    background: var(--danger-soft);
    color: var(--danger-ink);
  }

  .info-status {
    flex: 1;
    min-width: 0;
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dl-pct {
    font-size: 12px;
    font-weight: 650;
    color: var(--accent-ink);
    flex-shrink: 0;
  }

  .info-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    min-width: 0;
  }

  .info-cell {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px;
    padding: 4px 8px;
    border-radius: var(--radius-xs);
    background: color-mix(in srgb, var(--surface-input) 62%, transparent);
    min-width: 0;
    overflow: hidden;
  }

  .info-k {
    font-size: 12px;
    line-height: 1.2;
    color: var(--text-muted);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .info-v {
    font-size: 12px;
    line-height: 1.2;
    font-weight: 600;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
</style>
