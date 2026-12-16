<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { UnlistenFn } from "@tauri-apps/api/event";
  import FileQueue, { type FileQueueStatus } from "../components/FileQueue.svelte";
  import PathProgressField from "../components/PathProgressField.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import ToolGuidePanel from "../components/ToolGuidePanel.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import ToolStatusCard from "../components/ToolStatusCard.svelte";
  import BackgroundRemoverSettings from "../components/backgroundRemover/BackgroundRemoverSettings.svelte";
  import { api, events, normalizePathKey, pickDirectoryDialog, pickFilesDialog } from "../lib/ipc";
  import { formatBytesLocalized, t } from "../lib/i18n/index.svelte";
  import {
    bgRemovalProgressBelongsToRun,
    defaultBackgroundRemoverOptions,
    elapsedActiveSeconds,
    estimateRemainingSeconds,
    formatBackgroundRemoverBadge,
    formatDurationClock,
    mergeBackgroundRemoverQueue,
  } from "../lib/backgroundRemover";
  import { computeQueueStatusCounts } from "../lib/toolStatusSummary";
  import { mergeSettingsDraft } from "../lib/settingsDraft";
  import { slidingPill } from "../lib/slidingPill";
  import type {
    AppSettings,
    BackgroundRemoverOptions,
    BgModelInfo,
    BgModelProgress,
    BgRemovalProgress,
    LogEntry,
    ScannedFileEntry,
  } from "../lib/types";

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

  let options = $state<BackgroundRemoverOptions>(defaultBackgroundRemoverOptions());
  let files = $state.raw<ScannedFileEntry[]>([]);
  let statuses = $state<Record<string, FileQueueStatus>>({});
  let selected = $state<string[]>([]);
  let pane = $state<"files" | "logs" | "guide">("files");
  let settingsTab = $state<"model" | "output" | "edges">("model");
  let models = $state<BgModelInfo[]>([]);
  let downloadingModelId = $state<string | null>(null);
  let downloadOperationId: string | null = null;
  let downloadCancelRequested = false;
  let downloadProgress = $state<BgModelProgress | null>(null);
  let modelError = $state("");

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
  let cancelRequested = false;
  let disposed = false;
  let scanTail: Promise<void> = Promise.resolve();
  let runPaths = new Set<string>();
  let startedAtMs = 0;
  let pausedMsAccumulated = 0;
  let pauseStartedAtMs = 0;
  let lastEtaSeconds: number | null = null;

  const key = (path: string) => normalizePathKey(path, osFamily);

  let running = $derived(activeOperation !== null);
  let disabled = $derived(running || scanning > 0);
  let selectedModelInstalled = $derived(
    models.some((m) => m.id === options.model && m.downloaded),
  );
  let hasRequiredBgImage = $derived(
    options.outputMode !== "customImage" || options.bgImagePath.trim().length > 0,
  );
  let canStart = $derived(
    progressReady &&
      !disabled &&
      downloadingModelId === null &&
      files.length > 0 &&
      selectedModelInstalled &&
      hasRequiredBgImage &&
      (options.saveAlongsideOriginal || options.outputDirectory.trim().length > 0),
  );

  let totalBytes = $derived(files.reduce((sum, f) => sum + (f.sizeBytes || 0), 0));
  let queueCounts = $derived(
    computeQueueStatusCounts(
      files.map((file) => file.path),
      statuses,
      key,
    ),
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

  let badgeLabels = $derived({
    transparent: t("bgRemover.badgeTransparent"),
    solid: t("bgRemover.badgeSolid"),
    customImage: t("bgRemover.badgeImage"),
    blur: t("bgRemover.badgeBlur"),
    mask: t("bgRemover.badgeMask"),
    matting: t("bgRemover.badgeMatting"),
  });

  let fileBadges = $derived.by(() => {
    const badge = formatBackgroundRemoverBadge(options, badgeLabels);
    const map: Record<string, string> = {};
    for (const file of files) {
      map[key(file.path)] = badge;
    }
    return map;
  });

  let statusCaption = $derived(
    running && currentFile
      ? currentFile
      : message
        ? message
        : !selectedModelInstalled && models.length > 0
          ? t("bgRemover.modelRequiredShort")
          : files.length > 0
            ? t("statusCard.inQueue", { count: files.length })
            : t("bgRemover.addFiles"),
  );

  let openableBottomFolder = $derived.by(() => {
    if (!options.saveAlongsideOriginal && options.outputDirectory.trim()) {
      return options.outputDirectory.trim();
    }
    if (options.saveAlongsideOriginal && files[0]?.path) {
      const sample = files[0].path;
      const slash = Math.max(sample.lastIndexOf("\\"), sample.lastIndexOf("/"));
      return slash > 0 ? sample.slice(0, slash) : "";
    }
    return "";
  });

  let summaryStatus = $derived.by(() => {
    if (running && paused) return { kind: "paused" as const, label: t("transcoder.statusPaused") };
    if (running) return { kind: "running" as const, label: t("transcoder.statusRunning") };
    if (errorMessages.length > 0) return { kind: "error" as const, label: t("transcoder.statusError") };
    if (completed > 0 && total > 0 && completed >= total) {
      return { kind: "success" as const, label: t("transcoder.statusDone") };
    }
    if (files.length > 0 && selectedModelInstalled) {
      return { kind: "ready" as const, label: t("transcoder.statusReady") };
    }
    return { kind: "idle" as const, label: t("transcoder.statusIdle") };
  });

  function patchOptions(partial: Partial<BackgroundRemoverOptions>) {
    options = { ...options, ...partial };
  }

  function buildBgSettings(): AppSettings | null {
    if (!settings) return null;
    return {
      ...settings,
      BackgroundRemoverOptions: { ...options },
      BackgroundRemoverSettingsTab: settingsTab,
      BackgroundRemoverLeftPane: pane,
    };
  }

  $effect(() => {
    if (!settings || settings === previousSettings) return;
    const draft = buildBgSettings() ?? settings;
    const effective = mergeSettingsDraft(previousSettings, settings, draft);
    if (autoSaveTimer !== null) {
      clearTimeout(autoSaveTimer);
      autoSaveTimer = null;
    }
    pendingSettingsToSave = null;
    previousSettings = settings;
    if (effective.BackgroundRemoverOptions) {
      options = { ...defaultBackgroundRemoverOptions(), ...effective.BackgroundRemoverOptions };
    }
    const nextTab = effective.BackgroundRemoverSettingsTab;
    settingsTab = nextTab === "output" || nextTab === "edges" ? nextTab : "model";
    const nextPane = effective.BackgroundRemoverLeftPane;
    pane = nextPane === "logs" || nextPane === "guide" ? nextPane : "files";
    syncedSettings = true;
    lastSavedSig = JSON.stringify(settings);
  });

  $effect(() => {
    if (!syncedSettings || !settings) return;
    const next = buildBgSettings();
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
        .catch((error) => {
          console.warn("Failed to persist Background Remover settings:", error);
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
      .then(([saved]) => {
        if (!disposed) onSettingsChanged(saved);
      })
      .catch((error) => {
        console.warn("Failed to flush Background Remover settings:", error);
        if (!disposed) lastSavedSig = "";
      });
  }

  async function refreshModels() {
    try {
      const list = await api.listBgModels();
      if (!disposed) models = list;
    } catch (error) {
      if (!disposed) modelError = t("bgRemover.modelLoadError", { error: String(error) });
    }
  }

  async function handleDownloadModel(modelId: string) {
    if (downloadingModelId !== null) return;
    modelError = "";
    const opId = crypto.randomUUID();
    downloadOperationId = opId;
    downloadCancelRequested = false;
    downloadingModelId = modelId;
    downloadProgress = {
      operationId: opId,
      modelId,
      phase: "download",
      downloadedBytes: 0,
      totalBytes: models.find((m) => m.id === modelId)?.estimatedSizeBytes ?? 0,
    };
    try {
      await api.downloadBgModel(modelId, opId);
      if (!disposed) await refreshModels();
    } catch (error) {
      if (!disposed && !downloadCancelRequested) {
        modelError = t("bgRemover.modelDownloadError", { error: String(error) });
      }
    } finally {
      if (!disposed && downloadOperationId === opId) {
        downloadingModelId = null;
        downloadOperationId = null;
        downloadCancelRequested = false;
        downloadProgress = null;
      }
    }
  }

  async function handleCancelDownload() {
    if (!downloadOperationId) return;
    downloadCancelRequested = true;
    try {
      const accepted = await api.cancelOperation("bg-model-download");
      if (!accepted) downloadCancelRequested = false;
    } catch (error) {
      downloadCancelRequested = false;
      if (!disposed) modelError = t("bgRemover.modelDownloadError", { error: String(error) });
    }
  }

  async function handleDeleteModel(modelId: string) {
    if (downloadingModelId !== null || running) return;
    modelError = "";
    try {
      await api.deleteBgModel(modelId);
      if (!disposed) await refreshModels();
    } catch (error) {
      if (!disposed) modelError = t("bgRemover.modelDeleteError", { error: String(error) });
    }
  }

  async function handleOpenModelsFolder() {
    const sample = models[0]?.localPath;
    if (!sample) return;
    const slash = Math.max(sample.lastIndexOf("\\"), sample.lastIndexOf("/"));
    const dir = slash > 0 ? sample.slice(0, slash) : "";
    if (!dir) return;
    try {
      await api.openPathInShell(dir, false);
    } catch (error) {
      if (!disposed) modelError = t("bgRemover.modelLoadError", { error: String(error) });
    }
  }

  function receiveRemovalProgress(event: BgRemovalProgress) {
    if (disposed || !bgRemovalProgressBelongsToRun(activeOperation, event)) return;
    const report = event.progress;
    const path = report.InputFilePath;
    if (path && runPaths.has(key(path))) {
      // Keep rows in running state until final results confirm atomic commit.
      statuses[key(path)] = {
        state: "running",
        percent: Math.min(99, Math.max(0, report.PercentComplete)),
      };
    }
    const overall = Math.min(100, Math.max(0, report.OverallPercent ?? 0));
    progress = Math.max(progress, overall);
    completed = report.CompletedJobs;
    currentFile = report.FileName;
    if (!paused && startedAtMs > 0) {
      const elapsed = elapsedActiveSeconds(
        startedAtMs,
        pausedMsAccumulated,
        pauseStartedAtMs,
        Date.now(),
      );
      const nextEta = estimateRemainingSeconds(elapsed, progress, lastEtaSeconds);
      if (nextEta !== null) {
        lastEtaSeconds = nextEta;
        etaText = formatDurationClock(nextEta);
      }
    }
  }

  function receiveModelProgress(event: BgModelProgress) {
    if (disposed || event.operationId !== downloadOperationId) return;
    downloadProgress = event;
  }

  onMount(() => {
    let stopRemoval: UnlistenFn | undefined;
    let stopModel: UnlistenFn | undefined;
    if (typeof window !== "undefined") {
      window.addEventListener("beforeunload", flushPendingSettings);
    }
    void refreshModels();
    void events
      .onBgRemovalProgress(receiveRemovalProgress)
      .then((unlisten) => {
        if (disposed) unlisten();
        else {
          stopRemoval = unlisten;
          progressReady = true;
        }
      })
      .catch((error) => {
        if (!disposed) errorMessage = t("bgRemover.eventError", { error: String(error) });
      });
    void events
      .onBgModelProgress(receiveModelProgress)
      .then((unlisten) => {
        if (disposed) unlisten();
        else stopModel = unlisten;
      })
      .catch((error) => {
        if (!disposed) modelError = t("bgRemover.modelLoadError", { error: String(error) });
      });

    return () => {
      disposed = true;
      if (typeof window !== "undefined") {
        window.removeEventListener("beforeunload", flushPendingSettings);
      }
      flushPendingSettings();
      stopRemoval?.();
      stopModel?.();
      runPaths.clear();
      if (activeOperation) {
        void api.cancelOperation("bgremover").catch((error) => {
          console.warn("Failed to cancel Background Remover job during unmount:", error);
        });
      }
      if (downloadOperationId) {
        void api.cancelOperation("bg-model-download").catch((error) => {
          console.warn("Failed to cancel model download during unmount:", error);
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
    errorMessage = "";
    scanning++;
    const task = scanTail.then(async () => {
      try {
        const scanned = await api.scanPathsForFiles(paths);
        if (disposed) return;
        const merged = mergeBackgroundRemoverQueue(files, scanned, osFamily);
        files = merged.files;
        message = merged.unsupported
          ? t("bgRemover.unsupported", { count: merged.unsupported })
          : "";
      } catch (error) {
        if (!disposed) errorMessage = t("bgRemover.scanError", { error: String(error) });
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
            name: t("photoMaster.pickImages"),
            extensions: ["jpg", "jpeg", "png", "webp", "bmp", "tiff", "tif", "heic", "heif", "avif"],
          },
        ]),
      );
    } catch (error) {
      errorMessage = t("bgRemover.scanError", { error: String(error) });
    }
  }

  async function pickFolder() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder) await addPaths([folder]);
    } catch (error) {
      errorMessage = t("bgRemover.scanError", { error: String(error) });
    }
  }

  async function pickBgImage() {
    try {
      const picked = await pickFilesDialog(
        [
          {
            name: t("photoMaster.pickImages"),
            extensions: ["jpg", "jpeg", "png", "webp", "bmp", "tiff", "tif"],
          },
        ],
        false,
      );
      if (picked[0] && !disposed) patchOptions({ bgImagePath: picked[0] });
    } catch (error) {
      if (!disposed) errorMessage = t("bgRemover.scanError", { error: String(error) });
    }
  }

  async function chooseOutput() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder && !disposed) patchOptions({ outputDirectory: folder });
    } catch (error) {
      if (!disposed) errorMessage = t("bgRemover.scanError", { error: String(error) });
    }
  }

  function removeFiles(paths: string[]) {
    if (disabled) return;
    const removed = new Set(paths.map(key));
    files = files.filter((file) => !removed.has(key(file.path)));
    selected = selected.filter((path) => !removed.has(key(path)));
    statuses = Object.fromEntries(
      Object.entries(statuses).filter(([pathKey]) => !removed.has(pathKey)),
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
    if (running || scanning > 0 || downloadingModelId !== null || !progressReady) return;
    if (!paths.length) {
      errorMessage = t("bgRemover.queueEmpty");
      return;
    }
    if (!selectedModelInstalled) {
      settingsTab = "model";
      errorMessage = t("bgRemover.modelRequired");
      return;
    }
    if (options.outputMode === "customImage" && !options.bgImagePath.trim()) {
      settingsTab = "output";
      errorMessage = t("bgRemover.bgImageRequired");
      return;
    }
    if (!options.saveAlongsideOriginal && !options.outputDirectory.trim()) {
      errorMessage = t("bgRemover.outputRequired");
      return;
    }

    const operationId = crypto.randomUUID();
    activeOperation = operationId;
    paused = false;
    cancelling = false;
    cancelRequested = false;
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

    const pendingStatuses: Record<string, FileQueueStatus> = { ...statuses };
    for (const path of paths) {
      pendingStatuses[key(path)] = { state: "pending", percent: 0 };
    }
    statuses = pendingStatuses;

    const snapshot: BackgroundRemoverOptions = {
      ...options,
      outputDirectory: options.outputDirectory.trim(),
      bgImagePath: options.bgImagePath.trim(),
    };
    try {
      const results = await api.startBackgroundRemoval(paths, snapshot, operationId);
      if (disposed || activeOperation !== operationId) return;
      const finished: Record<string, FileQueueStatus> = { ...statuses };
      for (const result of results) {
        if (!result.InputFilePath) continue;
        finished[key(result.InputFilePath)] = {
          state: result.IsSuccess ? "success" : "error",
          percent: result.IsSuccess ? 100 : 0,
          outputPath: result.OutputFilePath,
          errorMessage: result.ErrorMessage,
        };
      }
      statuses = finished;
      completed = results.length;
      const success = results.filter((r) => r.IsSuccess).length;
      const wasCancelled = cancelling || cancelRequested;
      message = wasCancelled
        ? t("bgRemover.cancelled")
        : t("bgRemover.completed", {
            success,
            total: paths.length,
            errors: results.length - success,
          });
      if (!wasCancelled) {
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
        if (cancelling || cancelRequested) {
          message = t("bgRemover.cancelled");
        } else {
          errorMessage = t("bgRemover.failed", { error: String(error) });
        }
      }
    } finally {
      if (!disposed && activeOperation === operationId) {
        const finalStatuses: Record<string, FileQueueStatus> = { ...statuses };
        let changed = false;
        for (const path of paths) {
          const st = finalStatuses[key(path)]?.state;
          if (st === "pending" || st === "running") {
            finalStatuses[key(path)] = {
              state: "error",
              errorMessage: errorMessage || t("bgRemover.cancelled"),
            };
            changed = true;
          }
        }
        if (changed) statuses = finalStatuses;
        activeOperation = null;
        paused = false;
        cancelling = false;
        cancelRequested = false;
        controlling = false;
        startedAtMs = 0;
        pausedMsAccumulated = 0;
        pauseStartedAtMs = 0;
        lastEtaSeconds = null;
        runPaths.clear();
      }
    }
  }

  async function control(action: "pause" | "resume" | "cancel") {
    if (!running || controlling || cancelling) return;
    const operationId = activeOperation;
    controlling = true;
    if (action === "cancel") cancelRequested = true;
    try {
      const accepted = await (action === "pause"
        ? api.pauseOperation("bgremover")
        : action === "resume"
          ? api.resumeOperation("bgremover")
          : api.cancelOperation("bgremover"));
      if (disposed || activeOperation !== operationId) return;
      if (!accepted) {
        if (action === "cancel") cancelRequested = false;
        return;
      }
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
      if (action === "cancel") cancelRequested = false;
      if (!disposed && activeOperation === operationId) {
        errorMessage = t("bgRemover.controlError", { error: String(error) });
      }
    } finally {
      if (!disposed && activeOperation === operationId) controlling = false;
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
  <section class="left-col">
    <header class="col-header">
      <div class="title-wrap">
        <h2>{t("bgRemover.title")}</h2>
      </div>

      <div class="header-actions">
        <div class="segmented pane-segmented" use:slidingPill={pane}>
          <button
            type="button"
            class={["seg-btn", "icon-seg-btn", pane === "files" && "active"]}
            title={t("common.files")}
            aria-label={t("common.files")}
            onclick={() => (pane = "files")}
          >
            <SvgIcon name="List" size={18} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            class={["seg-btn", "icon-seg-btn", pane === "logs" && "active"]}
            title={t("common.logs")}
            aria-label={t("common.logs")}
            onclick={() => (pane = "logs")}
          >
            <SvgIcon name="Logs" size={18} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            class={["seg-btn", "icon-seg-btn", pane === "guide" && "active"]}
            title={t("bgRemover.tabGuide")}
            aria-label={t("bgRemover.tabGuide")}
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
              emptyTitle={t("bgRemover.emptyTitle")}
              emptyHint={t("bgRemover.emptyHint")}
              singleActionLabel={t("bgRemover.start")}
              selectedActionLabel={t("bgRemover.start")}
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
              source="BackgroundRemover"
              compact={true}
              emptyText={t("bgRemover.logsEmpty")}
            />
          {:else}
            <ToolGuidePanel
              loadRu={() => import("../content/background-remover-guide.ru.md?raw")}
              loadEn={() => import("../content/background-remover-guide.en.md?raw")}
            />
          {/if}
        </div>
      {/key}
    </div>

    <div class="bottom-bar panel">
      <div class="dir-line">
        <PathProgressField
          id="bgremover-output"
          ariaLabel={t("bgRemover.outDirAria")}
          bind:value={
            () => options.outputDirectory,
            (val) => patchOptions({ outputDirectory: val })
          }
          displayValueOverride={options.saveAlongsideOriginal ? t("bgRemover.alongsideOverride") : undefined}
          placeholder={t("bgRemover.output")}
          disabled={disabled || options.saveAlongsideOriginal}
          active={running || scanning > 0}
          indeterminate={scanning > 0}
          {progress}
          statusText={
            scanning > 0
              ? t("bgRemover.scanning")
              : paused
                ? t("transcoder.statusPaused")
                : running
                  ? etaText !== "--"
                    ? `${t("bgRemover.running")} · ${t("common.remaining")}: ${etaText}`
                    : t("bgRemover.running")
                  : message || t("bgRemover.running")
          }
        />
        <button
          type="button"
          class="btn"
          disabled={disabled || options.saveAlongsideOriginal}
          title={options.saveAlongsideOriginal ? t("bgRemover.alongsideDisableHint") : undefined}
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
            class={["btn", "btn-lg", "action-main", paused && "btn-primary"]}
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
            {t("bgRemover.start")}
          </button>
        {/if}
      </div>
    </div>
  </section>

  <aside class="right-col">
    <div class="cat-switcher-wrap">
      <div class="segmented cat-segmented" use:slidingPill={settingsTab}>
        <button
          type="button"
          class={["seg-btn", "accent-active", settingsTab === "model" && "active"]}
          onclick={() => (settingsTab = "model")}
        >
          <SvgIcon name="BackgroundRemover" size={17} strokeWidth={2.45} />
          <span>{t("bgRemover.tabModel")}</span>
        </button>
        <button
          type="button"
          class={["seg-btn", "accent-active", settingsTab === "output" && "active"]}
          onclick={() => (settingsTab = "output")}
        >
          <SvgIcon name="Settings" size={17} strokeWidth={2.45} />
          <span>{t("bgRemover.tabOutput")}</span>
        </button>
        <button
          type="button"
          class={["seg-btn", "accent-active", settingsTab === "edges" && "active"]}
          onclick={() => (settingsTab = "edges")}
        >
          <SvgIcon name="Sliders" size={17} strokeWidth={2.45} />
          <span>{t("bgRemover.tabEdges")}</span>
        </button>
      </div>
    </div>

    <div class="right-cards-scroll scroll-area">
      <BackgroundRemoverSettings
        {options}
        activeTab={settingsTab}
        {disabled}
        {models}
        {downloadingModelId}
        {downloadProgress}
        {modelError}
        onPatch={patchOptions}
        onDownloadModel={handleDownloadModel}
        onCancelDownload={handleCancelDownload}
        onDeleteModel={handleDeleteModel}
        onPickBgImage={pickBgImage}
        onOpenModelsFolder={handleOpenModelsFolder}
        onRefreshModels={refreshModels}
      />
    </div>

    <ToolStatusCard
      statusKind={summaryStatus.kind}
      statusLabel={summaryStatus.label}
      caption={statusCaption}
      progressPercent={progress}
      isRunning={running}
      counts={queueCounts}
      sizeText={formatBytesLocalized(totalBytes)}
      timeText={running || etaText !== "--" ? etaText : ""}
      {errorMessages}
      onOpenLogs={() => (pane = "logs")}
    />
  </aside>
</div>
