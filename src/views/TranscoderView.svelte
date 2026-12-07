<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { UnlistenFn } from "@tauri-apps/api/event";
  import FileQueue, { type FileQueueStatus } from "../components/FileQueue.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import PathProgressField from "../components/PathProgressField.svelte";
  import TranscoderGuidePanel from "../components/transcoder/TranscoderGuidePanel.svelte";
  import TranscoderSettings from "../components/transcoder/TranscoderSettings.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import { api, events, normalizePathKey, pickFilesDialog, pickDirectoryDialog } from "../lib/ipc";
  import { formatBytesLocalized, t } from "../lib/i18n/index.svelte";
  import { mergeSettingsDraft } from "../lib/settingsDraft";
  import { slidingPill } from "../lib/slidingPill";
  import { computeWeightedBatchProgress, countActiveFilters, defaultTranscoderOptions, elapsedActiveSeconds, estimateRemainingSeconds, formatDurationClock, mergeVideoQueue, progressBelongsToRun } from "../lib/transcoder";
  import type { AppSettings, LogEntry, ScannedFileEntry, TranscoderOptions, TranscoderProgress } from "../lib/types";

  let {
    settings,
    osFamily = "windows",
    logs = [],
    incomingPaths = [],
    isActive = true,
    onConsumeIncoming = () => {},
    onSettingsChanged = (_s: AppSettings) => {},
  }: {
    settings?: AppSettings;
    osFamily?: string;
    logs?: LogEntry[];
    incomingPaths?: string[];
    isActive?: boolean;
    onConsumeIncoming?: () => void;
    onSettingsChanged?: (s: AppSettings) => void;
  } = $props();

  let options = $state<TranscoderOptions>(defaultTranscoderOptions());
  let files = $state.raw<ScannedFileEntry[]>([]);
  let statuses = $state<Record<string, FileQueueStatus>>({});
  let selected = $state<string[]>([]);
  let pane = $state<"files" | "logs" | "guide">("files");
  let settingsTab = $state<"encoding" | "filters" | "streams" | "output">("encoding");
  let syncedSettings = false;
  let previousSettings: AppSettings | null = null;
  let lastSavedSig = "";
  let autoSaveTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingSettingsToSave: AppSettings | null = null;
  let activeOperation = $state<string | null>(null);
  let paused = $state(false);
  let cancelling = $state(false);
  let controlling = $state(false);
  let scanning = $state(0);
  let progressReady = $state(false);
  let progress = $state(0);
  let currentFile = $state("");
  let message = $state("");
  let errorMessage = $state("");
  let completed = $state(0);
  let total = $state(0);
  let etaText = $state("--");
  let copiedErrors = $state(false);
  let disposed = false;
  let scanTail: Promise<void> = Promise.resolve();
  // Operation-local lookup cache; it is not rendered state.
  let runPaths = new Set<string>();
  let runWeights = new Map<string, number>();
  let startedAtMs = 0;
  let pausedMsAccumulated = 0;
  let pauseStartedAtMs = 0;
  let lastEtaSeconds: number | null = null;

  let running = $derived(activeOperation !== null);
  let disabled = $derived(running || scanning > 0);
  let canStart = $derived(
    progressReady &&
      !disabled &&
      files.length > 0 &&
      (options.saveAlongsideOriginal || options.outputDirectory.trim().length > 0),
  );
  const key = (path: string) => normalizePathKey(path, osFamily);

  let totalBytes = $derived(files.reduce((sum, f) => sum + (f.sizeBytes || 0), 0));
  let successCount = $derived(
    Object.values(statuses).filter((s) => s.state === "success").length,
  );
  let errorMessages = $derived.by(() => {
    const list: string[] = [];
    if (errorMessage) list.push(errorMessage);
    for (const s of Object.values(statuses)) {
      if (s.state === "error" && s.errorMessage && s.errorMessage !== errorMessage) {
        list.push(s.errorMessage);
      }
    }
    return list;
  });
  let errorCount = $derived(
    Object.values(statuses).filter((s) => s.state === "error").length,
  );

  let accelPrefix = $derived(
    options.accelerator === "cpu" ? "" : `${options.accelerator.toUpperCase()} `,
  );
  let activeFilterCount = $derived(countActiveFilters(options));
  let containerShort = $derived(
    options.container === "original" ? t("transcoder.containerOriginal") : options.container.toUpperCase(),
  );
  let encodingBadge = $derived(
    `${accelPrefix}${options.codec.toUpperCase()} · ${
      options.rateControl === "lossless"
        ? "Lossless"
        : options.rateControl === "bitrate"
          ? `${options.videoBitrateKbps}k`
          : `CRF ${options.quality}`
    }`,
  );
  let profileBadge = $derived(
    `${containerShort}${options.resolution !== "original" ? ` · ${options.resolution}` : ""}${
      options.fps !== "original" ? ` · ${options.fps}fps` : ""
    }${options.fpsMode === "cfr" ? " · CFR" : ""}${
      activeFilterCount > 0 ? ` · +${activeFilterCount}` : ""
    }`,
  );
  let acceleratorLabel = $derived({
    cpu: t("transcoder.accelCpu"), nvenc: t("transcoder.accelNvenc"),
    amf: t("transcoder.accelAmf"), qsv: t("transcoder.accelQsv"),
    vaapi: t("transcoder.accelVaapi"), videotoolbox: t("transcoder.accelVideotoolbox"),
  }[options.accelerator]);
  let encodingInfo = $derived([
    { label: t("transcoder.codec"), value: `${options.codec.toUpperCase()} · ${containerShort}` },
    { label: t("transcoder.rateControl"), value: options.rateControl === "lossless"
      ? t("transcoder.rateLossless") : options.rateControl === "bitrate"
        ? `${options.videoBitrateKbps} kbps` : `CRF ${options.quality}` },
    { label: t("transcoder.accelerator"), value: acceleratorLabel },
    { label: t("transcoder.resolution"), value: `${options.resolution === "original"
      ? t("transcoder.containerOriginal") : options.resolution}${options.fps === "original"
        ? "" : ` · ${options.fps} fps`}${options.fpsMode === "cfr" ? " · CFR" : ""}` },
  ]);

  let fileBadges = $derived.by(() => {
    const map: Record<string, string> = {};
    for (const file of files) {
      let ext = options.container.toUpperCase();
      if (options.container === "original") {
        const dot = file.name.lastIndexOf(".");
        ext = dot > 0 && dot < file.name.length - 1 ? file.name.slice(dot + 1).toUpperCase() : "MKV";
      }
      map[key(file.path)] = `${ext} · ${accelPrefix}${options.codec.toUpperCase()}`;
    }
    return map;
  });

  let openableBottomFolder = $derived.by(() => {
    if (!options.saveAlongsideOriginal && options.outputDirectory.trim()) {
      return options.outputDirectory.trim();
    }
    if (options.saveAlongsideOriginal && files.length > 0) {
      const p = files[0].path;
      const slash = Math.max(p.lastIndexOf("\\"), p.lastIndexOf("/"));
      return slash > 0 ? p.slice(0, slash) : "";
    }
    return "";
  });

  let summaryStatus = $derived.by(() => {
    if (running && paused) return { kind: "paused", label: t("transcoder.statusPaused") };
    if (running) return { kind: "running", label: t("transcoder.statusRunning") };
    if (errorMessages.length > 0) return { kind: "error", label: t("transcoder.statusError") };
    if (completed > 0 && total > 0 && completed >= total) {
      return { kind: "success", label: t("transcoder.statusDone") };
    }
    if (files.length > 0) return { kind: "ready", label: t("transcoder.statusReady") };
    return { kind: "idle", label: t("transcoder.statusIdle") };
  });

  function receiveProgress(event: TranscoderProgress) {
    if (disposed || !progressBelongsToRun(activeOperation, event)) return;
    const report = event.progress;
    const path = report.InputFilePath;
    if (path && runPaths.has(key(path))) {
      statuses[key(path)] = {
        state: "running",
        percent: Math.min(100, Math.max(0, report.PercentComplete)),
      };
    }
    progress = Math.max(progress, Math.min(100, Math.max(0, report.OverallPercent ?? 0)));
    completed = report.CompletedJobs;
    currentFile = report.FileName;
    if (!paused && startedAtMs > 0) {
      const weightedPct =
        runPaths.size > 0
          ? computeWeightedBatchProgress(runPaths, runWeights, statuses)
          : Math.min(100, Math.max(0, report.OverallPercent ?? 0));
      const activeElapsed = elapsedActiveSeconds(
        startedAtMs,
        pausedMsAccumulated,
        pauseStartedAtMs,
        Date.now(),
      );
      const nextEta = estimateRemainingSeconds(activeElapsed, weightedPct, lastEtaSeconds);
      if (nextEta !== null) {
        lastEtaSeconds = nextEta;
        etaText = formatDurationClock(nextEta);
      }
    }
  }

  function buildTranscoderSettings(): AppSettings | null {
    if (!settings) return null;
    return {
      ...settings,
      TranscoderOptions: { ...options },
      TranscoderSettingsTab: settingsTab,
      TranscoderLeftPane: pane,
    };
  }

  $effect(() => {
    if (!settings || settings === previousSettings) return;
    const draft = buildTranscoderSettings() ?? settings;
    const effectiveSettings = mergeSettingsDraft(previousSettings, settings, draft);
    if (autoSaveTimer !== null) {
      clearTimeout(autoSaveTimer);
      autoSaveTimer = null;
    }
    pendingSettingsToSave = null;
    previousSettings = settings;
    if (effectiveSettings.TranscoderOptions) {
      options = { ...defaultTranscoderOptions(), ...effectiveSettings.TranscoderOptions };
    }
    const nextTab = effectiveSettings.TranscoderSettingsTab;
    settingsTab =
      nextTab === "filters" || nextTab === "streams" || nextTab === "output" ? nextTab : "encoding";
    const nextPane = effectiveSettings.TranscoderLeftPane;
    pane = nextPane === "logs" || nextPane === "guide" ? nextPane : "files";
    syncedSettings = true;
    lastSavedSig = JSON.stringify(settings);
  });

  $effect(() => {
    if (!syncedSettings || !settings) return;
    const next = buildTranscoderSettings();
    if (!next) return;
    const sig = JSON.stringify(next);
    if (sig === lastSavedSig) return;
    pendingSettingsToSave = next;
    if (autoSaveTimer !== null) clearTimeout(autoSaveTimer);
    autoSaveTimer = setTimeout(() => {
      autoSaveTimer = null;
      pendingSettingsToSave = null;
      lastSavedSig = sig;
      api
        .saveSettings(next)
        .then(([saved]) => onSettingsChanged(saved))
        .catch(() => {
          lastSavedSig = "";
        });
    }, 150);
  });

  function flushPendingSettings() {
    if (autoSaveTimer !== null) {
      clearTimeout(autoSaveTimer);
      autoSaveTimer = null;
    }
    if (!pendingSettingsToSave) return;
    const toSave = pendingSettingsToSave;
    pendingSettingsToSave = null;
    lastSavedSig = JSON.stringify(toSave);
    void api
      .saveSettings(toSave)
      .then(([saved]) => onSettingsChanged(saved))
      .catch(() => {
        lastSavedSig = "";
      });
  }

  onMount(() => {
    let stop: UnlistenFn | undefined;
    if (typeof window !== "undefined") {
      window.addEventListener("beforeunload", flushPendingSettings);
    }
    void events
      .onTranscodingProgress(receiveProgress)
      .then((unlisten) => {
        if (disposed) unlisten();
        else {
          stop = unlisten;
          progressReady = true;
        }
      })
      .catch((error) => {
        if (!disposed) errorMessage = t("transcoder.eventError", { error: String(error) });
      });
    return () => {
      disposed = true;
      if (typeof window !== "undefined") {
        window.removeEventListener("beforeunload", flushPendingSettings);
      }
      flushPendingSettings();
      stop?.();
      if (activeOperation) {
        void api.cancelOperation("transcoder").catch((error) => {
          errorMessage = t("transcoder.controlError", { error: String(error) });
        });
      }
    };
  });

  $effect(() => {
    if (!isActive || running || incomingPaths.length === 0) return;
    const paths = [...incomingPaths];
    onConsumeIncoming();
    untrack(() => {
      void addPaths(paths);
    });
  });

  async function addPaths(paths: string[]) {
    if (running || paths.length === 0) return;
    scanning++;
    const task = scanTail.then(async () => {
      try {
        const scanned = await api.scanPathsForFiles(paths);
        if (disposed) return;
        const merged = mergeVideoQueue(files, scanned, osFamily);
        files = merged.files;
        message = merged.unsupported ? t("transcoder.unsupported", { count: merged.unsupported }) : "";
      } catch (error) {
        if (!disposed) errorMessage = t("transcoder.scanError", { error: String(error) });
      } finally {
        if (!disposed) scanning--;
      }
    });
    scanTail = task;
    await task;
  }

  async function pickFiles() {
    try {
      await addPaths(
        await pickFilesDialog([
          {
            name: t("transcoder.pickVideo"),
            extensions: [
              "mkv",
              "mp4",
              "mov",
              "avi",
              "webm",
              "m4v",
              "ts",
              "mts",
              "m2ts",
              "wmv",
              "flv",
              "mpg",
              "mpeg",
            ],
          },
        ]),
      );
    } catch (error) {
      errorMessage = t("transcoder.scanError", { error: String(error) });
    }
  }

  async function pickFolder() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder) await addPaths([folder]);
    } catch (error) {
      errorMessage = t("transcoder.scanError", { error: String(error) });
    }
  }

  async function chooseOutput() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder) options.outputDirectory = folder;
    } catch (error) {
      errorMessage = t("transcoder.scanError", { error: String(error) });
    }
  }

  function removeFiles(paths: string[]) {
    if (disabled) return;
    const removed = new Set(paths.map(key));
    files = files.filter((file) => !removed.has(key(file.path)));
    selected = selected.filter((path) => !removed.has(key(path)));
    statuses = Object.fromEntries(
      Object.entries(statuses).filter(([path]) => !removed.has(path)),
    );
  }

  function clearQueue() {
    if (disabled) return;
    files = [];
    selected = [];
    statuses = {};
    progress = 0;
    completed = 0;
    total = 0;
    etaText = "--";
    startedAtMs = 0;
    pausedMsAccumulated = 0;
    pauseStartedAtMs = 0;
    lastEtaSeconds = null;
    runWeights.clear();
    currentFile = "";
    message = "";
    errorMessage = "";
  }

  function reorder(fromPath: string, toPath: string) {
    if (disabled || fromPath === toPath) return;
    const next = [...files];
    const from = next.findIndex((file) => file.path === fromPath);
    const to = next.findIndex((file) => file.path === toPath);
    if (from < 0 || to < 0) return;
    next.splice(to, 0, ...next.splice(from, 1));
    files = next;
  }

  async function start(paths = files.map((file) => file.path)) {
    if (running || scanning > 0 || !progressReady) return;
    if (!paths.length) {
      errorMessage = t("transcoder.queueEmpty");
      return;
    }
    if (!options.saveAlongsideOriginal && !options.outputDirectory.trim()) {
      errorMessage = t("transcoder.outputRequired");
      return;
    }
    const operationId = crypto.randomUUID();
    activeOperation = operationId;
    paused = false;
    cancelling = false;
    progress = 0;
    completed = 0;
    total = paths.length;
    etaText = "--";
    startedAtMs = Date.now();
    pausedMsAccumulated = 0;
    pauseStartedAtMs = 0;
    lastEtaSeconds = null;
    currentFile = "";
    message = "";
    errorMessage = "";
    runPaths = new Set(paths.map(key));
    const sizeByKey = new Map(
      files.map((file) => [key(file.path), file.sizeBytes > 0 ? file.sizeBytes : 1]),
    );
    runWeights = new Map(paths.map((path) => [key(path), sizeByKey.get(key(path)) ?? 1]));
    for (const path of paths) {
      statuses[key(path)] = { state: "pending", percent: 0 };
    }
    const snapshot: TranscoderOptions = {
      ...options,
      outputDirectory: options.outputDirectory.trim(),
    };
    try {
      const results = await api.startTranscoding(paths, snapshot, operationId);
      if (disposed || activeOperation !== operationId) return;
      for (const result of results) {
        if (!result.InputFilePath) continue;
        statuses[key(result.InputFilePath)] = {
          state: result.IsSuccess ? "success" : "error",
          percent: result.IsSuccess ? 100 : 0,
          outputPath: result.OutputFilePath,
          errorMessage: result.ErrorMessage,
        };
      }
      completed = results.length;
      const success = results.filter((result) => result.IsSuccess).length;
      message = cancelling
        ? t("transcoder.cancelled")
        : t("transcoder.completed", {
            success,
            total: paths.length,
            errors: results.length - success,
          });
      if (!cancelling) {
        progress = 100;
        etaText = formatDurationClock(
          elapsedActiveSeconds(startedAtMs, pausedMsAccumulated, pauseStartedAtMs, Date.now()),
        );
      } else {
        etaText = "--";
      }
    } catch (error) {
      if (!disposed) {
        etaText = "--";
        errorMessage = cancelling
          ? t("transcoder.cancelled")
          : t("transcoder.failed", { error: String(error) });
      }
    } finally {
      if (!disposed && activeOperation === operationId) {
        for (const path of paths) {
          if (statuses[key(path)]?.state === "pending" || statuses[key(path)]?.state === "running") {
            statuses[key(path)] = {
              state: "error",
              errorMessage: errorMessage || t("transcoder.cancelled"),
            };
          }
        }
        activeOperation = null;
        paused = false;
        cancelling = false;
        controlling = false;
        startedAtMs = 0;
        pausedMsAccumulated = 0;
        pauseStartedAtMs = 0;
        lastEtaSeconds = null;
        runPaths.clear();
        runWeights.clear();
      }
    }
  }

  async function control(action: "pause" | "resume" | "cancel") {
    if (!running || controlling || cancelling) return;
    const operationId = activeOperation;
    controlling = true;
    try {
      const accepted = await (action === "pause"
        ? api.pauseOperation("transcoder")
        : action === "resume"
          ? api.resumeOperation("transcoder")
          : api.cancelOperation("transcoder"));
      if (disposed || activeOperation !== operationId) return;
      if (!accepted) return;
      if (action === "cancel") {
        cancelling = true;
        paused = false;
        if (pauseStartedAtMs > 0) {
          pausedMsAccumulated += Math.max(0, Date.now() - pauseStartedAtMs);
          pauseStartedAtMs = 0;
        }
      } else if (action === "pause") {
        paused = true;
        if (pauseStartedAtMs === 0) pauseStartedAtMs = Date.now();
      } else {
        paused = false;
        if (pauseStartedAtMs > 0) {
          pausedMsAccumulated += Math.max(0, Date.now() - pauseStartedAtMs);
          pauseStartedAtMs = 0;
        }
      }
    } catch (error) {
      if (!disposed && activeOperation === operationId) {
        errorMessage = t("transcoder.controlError", { error: String(error) });
      }
    } finally {
      if (!disposed && activeOperation === operationId) controlling = false;
    }
  }

  async function copyErrors() {
    if (errorMessages.length === 0) return;
    try {
      await navigator.clipboard.writeText(errorMessages.join("\n"));
      copiedErrors = true;
      setTimeout(() => (copiedErrors = false), 1500);
    } catch {
      // Clipboard may be unavailable.
    }
  }

  function handleKey(event: KeyboardEvent) {
    if (
      !isActive ||
      disabled ||
      !(event.ctrlKey || (osFamily === "macos" && event.metaKey)) ||
      event.key.toLowerCase() !== "o"
    ) {
      return;
    }
    event.preventDefault();
    void pickFiles();
  }

  function handlePaste(event: ClipboardEvent) {
    if (
      !isActive ||
      disabled ||
      /^(INPUT|TEXTAREA|SELECT)$/.test((event.target as HTMLElement | null)?.tagName ?? "")
    ) {
      return;
    }
    const paths =
      event.clipboardData
        ?.getData("text")
        .split(/\r?\n/)
        .map((line) => line.trim().replace(/^"(.*)"$/, "$1"))
        .filter(Boolean) ?? [];
    if (paths.length) void addPaths(paths);
  }
</script>

<svelte:window onkeydown={handleKey} onpaste={handlePaste} />

<div class="tool-grid">
  <!-- ===== LEFT COLUMN (65%) ===== -->
  <section class="left-col">
    <header class="col-header">
      <div class="title-wrap">
        <h2>{t("transcoder.title")}</h2>
      </div>

      <div class="header-actions">
        <div class="segmented pane-segmented" use:slidingPill={pane}>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={pane === "files"}
            title={t("common.files")}
            aria-label={t("common.files")}
            onclick={() => (pane = "files")}
          >
            <SvgIcon name="List" size={18} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={pane === "logs"}
            title={t("common.logs")}
            aria-label={t("common.logs")}
            onclick={() => (pane = "logs")}
          >
            <SvgIcon name="Logs" size={18} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={pane === "guide"}
            title={t("transcoder.tabGuide")}
            aria-label={t("transcoder.tabGuide")}
            onclick={() => (pane = "guide")}
          >
            <SvgIcon name="Guide" size={18} strokeWidth={2.5} />
          </button>
        </div>
      </div>
    </header>

    <div class="work-area">
      {#key pane}
        <div class="sub-pane-enter">
          {#if pane === "files"}
            <FileQueue
              {files}
              fileStatuses={statuses}
              {fileBadges}
              bind:selectedPaths={selected}
              {osFamily}
              {disabled}
              emptyTitle={t("transcoder.emptyTitle")}
              emptyHint={t("transcoder.emptyHint")}
              singleActionLabel={t("transcoder.start")}
              selectedActionLabel={t("transcoder.start")}
              onPickFiles={pickFiles}
              onPickFolder={pickFolder}
              onClearQueue={clearQueue}
              onRemove={(path) => removeFiles([path])}
              onRemoveMany={removeFiles}
              onReorder={reorder}
              onConvertSingle={(file) => start([file.path])}
              onConvertSelected={(items) => start(items.map((file) => file.path))}
            />
          {:else if pane === "logs"}
            <ToolLogsPanel
              {logs}
              source="Transcoder"
              compact={true}
              emptyText={t("transcoder.logsEmpty")}
            />
          {:else}
            <TranscoderGuidePanel />
          {/if}
        </div>
      {/key}
    </div>

    <div class="bottom-bar panel">
      <div class="dir-line">
        <PathProgressField
          id="transcoder-output"
          ariaLabel={t("transcoder.outDirAria")}
          bind:value={options.outputDirectory}
          displayValueOverride={options.saveAlongsideOriginal ? t("transcoder.alongsideOverride") : undefined}
          placeholder={t("transcoder.output")}
          disabled={disabled || options.saveAlongsideOriginal}
          active={running || scanning > 0}
          indeterminate={scanning > 0}
          {progress}
          statusText={
            scanning > 0
              ? t("transcoder.scanning")
              : paused
                ? t("transcoder.statusPaused")
                : running
                  ? etaText !== "--"
                    ? `${t("transcoder.running")} · ${t("common.remaining")}: ${etaText}`
                    : t("transcoder.running")
                  : message || t("transcoder.running")
          }
        />
        <button
          type="button"
          class="btn"
          disabled={disabled || options.saveAlongsideOriginal}
          title={options.saveAlongsideOriginal ? t("transcoder.alongsideDisableHint") : undefined}
          onclick={chooseOutput}
        >
          {t("common.browse")}
        </button>
      </div>

      <div class="actions-line">
        <button
          type="button"
          class="btn btn-lg"
          disabled={!openableBottomFolder}
          onclick={() => openableBottomFolder && api.openPathInShell(openableBottomFolder, false)}
        >
          <SvgIcon name="Folder" size={14} />
          <span>{t("common.openFolder")}</span>
        </button>

        {#if running}
          <button
            type="button"
            class="btn btn-lg action-main"
            class:btn-primary={paused}
            disabled={controlling || cancelling}
            onclick={() => control(paused ? "resume" : "pause")}
          >
            <SvgIcon name={paused ? "Play" : "Pause"} size={15} strokeWidth={2.2} />
            <span>{paused ? t("common.resume") : t("common.pause")}</span>
          </button>
          <button
            type="button"
            class="btn btn-lg btn-danger action-main"
            disabled={controlling || cancelling}
            onclick={() => control("cancel")}
          >
            <SvgIcon name="Close" size={15} strokeWidth={2.2} />
            <span>{t("common.finish")}</span>
          </button>
        {:else}
          <button
            type="button"
            class="btn btn-lg btn-primary action-main"
            disabled={!canStart}
            onclick={() => start()}
          >
            {t("transcoder.start")}
          </button>
        {/if}
      </div>
    </div>
  </section>

  <!-- ===== RIGHT COLUMN (35%) ===== -->
  <aside class="right-col">
    <div class="cat-switcher-wrap">
      <div class="segmented cat-segmented" use:slidingPill={settingsTab}>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={settingsTab === "encoding"}
          onclick={() => (settingsTab = "encoding")}
        >
          <SvgIcon name="Video" size={17} strokeWidth={2.45} />
          <span>{t("transcoder.tabEncoding")}</span>
        </button>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={settingsTab === "filters"}
          onclick={() => (settingsTab = "filters")}
        >
          <SvgIcon name="Sliders" size={17} strokeWidth={2.45} />
          <span>{t("transcoder.tabFilters")}</span>
        </button>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={settingsTab === "streams"}
          onclick={() => (settingsTab = "streams")}
        >
          <SvgIcon name="Audio" size={17} strokeWidth={2.45} />
          <span>{t("transcoder.tabStreams")}</span>
        </button>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={settingsTab === "output"}
          onclick={() => (settingsTab = "output")}
        >
          <SvgIcon name="Settings" size={17} strokeWidth={2.45} />
          <span>{t("transcoder.tabOutput")}</span>
        </button>
      </div>
    </div>

    <div class="right-cards-scroll scroll-area">
      <TranscoderSettings
        bind:options
        activeTab={settingsTab}
        {osFamily}
        {disabled}
      />
    </div>

    <div class="summary-card panel" class:has-errors={errorMessages.length > 0}>
      <div class="sum-top">
        <div class="sum-title-group">
          <span class="sum-badge sum-badge-{summaryStatus.kind}">{summaryStatus.label}</span>
          <span class="sum-file" title={currentFile || message || profileBadge}>
            {#if running && currentFile}
              {currentFile}
            {:else if message}
              {message}
            {:else if files.length > 0}
              {profileBadge}
            {:else}
              {t("transcoder.addFiles")}
            {/if}
          </span>
        </div>
        <span class="sum-pct tabular">
          {#if running}
            {Math.round(progress)}%
          {:else if total > 0}
            {completed}/{total}
          {/if}
        </span>
      </div>

      <div class="sum-metrics">
        <div class="sum-metric">
          <span class="sum-k">{t("common.files")}</span>
          <strong class="sum-v tabular">
            {running || total > 0 ? `${completed} / ${total}` : `0 / ${files.length}`}
          </strong>
        </div>
        <div class="sum-metric">
          <span class="sum-k">{t("common.size")}</span>
          <strong class="sum-v tabular">{formatBytesLocalized(totalBytes)}</strong>
        </div>
        <div
          class="sum-metric"
          title={running ? t("common.remaining") : etaText !== "--" ? t("common.time") : profileBadge}
        >
          <span class="sum-k">
            {running
              ? t("common.remaining")
              : etaText !== "--"
                ? t("common.time")
                : t("transcoder.encodingLabel")}
          </span>
          <strong class="sum-v tabular">
            {running || etaText !== "--" ? etaText : encodingBadge}
          </strong>
        </div>
        <div class="sum-metric">
          <span class="sum-k">{t("common.result")}</span>
          <strong class="sum-v sum-result tabular">
            <span class="ok">{successCount}</span>
            <span class="sep">/</span>
            <span class:bad={errorCount > 0 || errorMessages.length > 0}>{errorCount}</span>
          </strong>
        </div>
      </div>

      <dl class="tool-info">
        {#each encodingInfo as item (item.label)}
          <div><dt>{item.label}</dt><dd title={item.value}>{item.value}</dd></div>
        {/each}
      </dl>

      {#if errorMessages.length > 0}
        <div class="sum-errors">
          <div class="sum-err-head">
            <span>{t("transcoder.errorsCount", { count: errorMessages.length })}</span>
            <div class="sum-err-actions">
              <button type="button" class="sum-err-btn" onclick={copyErrors}>
                <SvgIcon name="Copy" size={11} />
                <span>{copiedErrors ? t("common.copied") : t("common.copy")}</span>
              </button>
              <button type="button" class="sum-err-btn" onclick={() => (pane = "logs")}>
                <SvgIcon name="Logs" size={11} />
                <span>{t("common.logs")}</span>
              </button>
            </div>
          </div>
          <div class="sum-err-list scroll-area">
            {#each errorMessages as msg, i (`${i}-${msg.slice(0, 20)}`)}
              <div class="sum-err-row">{msg}</div>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  </aside>
</div>

<style>
  .tool-info { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px 12px; margin: 0; }
  .tool-info > div { min-width: 0; }
  .tool-info dt { color: var(--text-muted); font-size: 12px; }
  .tool-info dd { margin: 2px 0 0; color: var(--text-primary); font-size: 12px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

</style>
