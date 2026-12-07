<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { UnlistenFn } from "@tauri-apps/api/event";
  import FileQueue, { type FileQueueStatus } from "../components/FileQueue.svelte";
  import PathProgressField from "../components/PathProgressField.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import ToolGuidePanel from "../components/ToolGuidePanel.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import PhotoMasterSettings from "../components/photoMaster/PhotoMasterSettings.svelte";
  import { api, events, normalizePathKey, pickDirectoryDialog, pickFilesDialog } from "../lib/ipc";
  import { formatBytesLocalized, t } from "../lib/i18n/index.svelte";
  import {
    clonePhotoMasterOptions,
    computeWeightedBatchProgress,
    defaultPhotoMasterOptions,
    elapsedActiveSeconds,
    estimateRemainingSeconds,
    formatDurationClock,
    formatPhotoMasterBadge,
    resolvePhotoMasterExtension,
    formatTargetSizeCompact,
    mergeImageQueue,
    photoMasterProgressBelongsToRun,
  } from "../lib/photoMaster";
  import { mergeSettingsDraft } from "../lib/settingsDraft";
  import { slidingPill } from "../lib/slidingPill";
  import type {
    AppSettings,
    LogEntry,
    PhotoMasterJobInput,
    PhotoMasterOptions,
    PhotoMasterProgress,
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

  let options = $state<PhotoMasterOptions>(defaultPhotoMasterOptions());
  let fileOverrides = $state<Record<string, PhotoMasterOptions>>({});
  let files = $state.raw<ScannedFileEntry[]>([]);
  let statuses = $state<Record<string, FileQueueStatus>>({});
  let selected = $state<string[]>([]);
  let editingScope = $state<"global" | "selected">("global");
  let pane = $state<"files" | "logs" | "guide">("files");
  let settingsTab = $state<"geometry" | "compression" | "output">("geometry");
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
  let copyTimer: ReturnType<typeof setTimeout> | null = null;
  let cancelRequested = false;
  let disposed = false;
  let scanTail: Promise<void> = Promise.resolve();
  // Operation-local timing and weight caches; not reactive state.
  let runPaths = new Set<string>();
  let runWeights = new Map<string, number>();
  let startedAtMs = 0;
  let pausedMsAccumulated = 0;
  let pauseStartedAtMs = 0;
  let lastEtaSeconds: number | null = null;

  const key = (path: string) => normalizePathKey(path, osFamily);

  let running = $derived(activeOperation !== null);
  let disabled = $derived(running || scanning > 0);
  let effectiveScope = $derived<"global" | "selected">(
    selected.length > 0 && editingScope === "selected" ? "selected" : "global",
  );
  let activeOptions = $derived.by(() => {
    if (effectiveScope === "selected" && selected.length > 0) {
      return fileOverrides[key(selected[0])] ?? options;
    }
    return options;
  });
  let customOverrideKeys = $derived(new Set(Object.keys(fileOverrides)));
  let fileOutputDirs = $derived.by(() => {
    const map: Record<string, string> = {};
    for (const [k, ov] of Object.entries(fileOverrides)) {
      if (!ov.saveAlongsideOriginal && ov.outputDirectory.trim() && ov.outputDirectory.trim() !== options.outputDirectory.trim()) {
        map[k] = ov.outputDirectory.trim();
      }
    }
    return map;
  });
  let allTargetFilesArePng = $derived.by(() => {
    const targets = effectiveScope === "selected" && selected.length > 0 ? selected : files.map((f) => f.path);
    return targets.length > 0 && targets.every((p) => p.toLowerCase().endsWith(".png"));
  });
  let overriddenSelectedCount = $derived(
    selected.filter((p) => Boolean(fileOverrides[key(p)])).length,
  );
  let canStart = $derived(
    progressReady &&
      !disabled &&
      files.length > 0 &&
      files.every((file) => {
        const eff = fileOverrides[key(file.path)] ?? options;
        return eff.saveAlongsideOriginal || eff.outputDirectory.trim().length > 0;
      }),
  );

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

  let badgeLabels = $derived({
    crop: t("photoMaster.cropShort"),
    noCompression: t("photoMaster.noCompShort"),
    kbUnit: t("photoMaster.kbShort"),
    mbUnit: t("photoMaster.mbShort"),
    customMark: "★",
  });

  // Summarize the real per-file pipeline, including overrides in either scope.
  let photoInfo = $derived.by(() => {
    const targets = effectiveScope === "selected"
      ? files.filter((file) => selected.includes(file.path)) : files;
    const pipelines = targets.length > 0
      ? targets.map((file) => ({ options: fileOverrides[key(file.path)] ?? options, name: file.name }))
      : [{ options: activeOptions, name: "" }];
    const summarize = (label: string, value: (opts: PhotoMasterOptions, name: string) => string) => {
      const variants = [...new Set(pipelines.map((pipeline) => value(pipeline.options, pipeline.name)))];
      return { label, value: variants.length === 1 ? variants[0] : t("toolInfo.mixed"), title: variants.join("; ") };
    };
    return [
      summarize(t("photoMaster.format"), (opts, name) => opts.format === "original" && !name
        ? t("photoMaster.formatOriginal") : resolvePhotoMasterExtension(opts.format, name)),
      summarize(t("photoMaster.resizeMode"), (opts) => {
        if (opts.resizeMode === "none") return t("photoMaster.resizeNone");
        if (opts.resizeMode === "percent") return `${opts.scalePercent}%`;
        if (opts.resizeMode === "width") return `${t("photoMaster.resizeWidth")} · ${opts.width} px`;
        if (opts.resizeMode === "height") return `${t("photoMaster.resizeHeight")} · ${opts.height} px`;
        return `${opts.width}×${opts.height} · ${t(opts.resizeMode === "cover"
          ? "photoMaster.resizeCover" : "photoMaster.resizeFit")}`;
      }),
      summarize(t("photoMaster.compressionMode"), (opts, name) => {
        if (opts.compressionMode === "none") return t("photoMaster.compNone");
        if (opts.compressionMode === "targetSize") return `≤${formatTargetSizeCompact(opts.targetSizeKb,
          t("photoMaster.kbShort"), t("photoMaster.mbShort"))}`;
        if (!name && opts.format === "original") return `${opts.quality}% · PNG ${opts.pngCompression} / 9`;
        return resolvePhotoMasterExtension(opts.format, name) === "PNG"
          ? `PNG · ${opts.pngCompression} / 9` : `${opts.quality}%`;
      }),
      summarize(t("toolInfo.effects"), (opts) => [
        opts.cropBlackBars ? t("photoMaster.cropShort") : "",
        opts.stripMetadata ? t("photoMaster.stripMetadata") : "",
        opts.preserveIcc ? t("photoMaster.preserveIcc") : "",
      ].filter(Boolean).join(" · ") || t("common.none")),
    ];
  });

  let pipelineSummaryBadge = $derived(photoInfo.slice(0, 3).map((item) => item.value).join(" · "));

  let fileBadges = $derived.by(() => {
    const map: Record<string, string> = {};
    for (const file of files) {
      const k = key(file.path);
      const override = fileOverrides[k];
      map[k] = formatPhotoMasterBadge(
        override ?? options,
        file.name,
        badgeLabels,
        Boolean(override),
      );
    }
    return map;
  });

  let openableBottomFolder = $derived.by(() => {
    const eff = activeOptions;
    if (!eff.saveAlongsideOriginal && eff.outputDirectory.trim()) {
      return eff.outputDirectory.trim();
    }
    if (eff.saveAlongsideOriginal) {
      const samplePath =
        effectiveScope === "selected" && selected.length > 0 ? selected[0] : files[0]?.path;
      if (samplePath) {
        const slash = Math.max(samplePath.lastIndexOf("\\"), samplePath.lastIndexOf("/"));
        return slash > 0 ? samplePath.slice(0, slash) : "";
      }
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

  function updateActiveOptions(partial: Partial<PhotoMasterOptions>) {
    if (effectiveScope === "selected" && selected.length > 0) {
      const nextOverrides = { ...fileOverrides };
      for (const path of selected) {
        const k = key(path);
        nextOverrides[k] = { ...(nextOverrides[k] ?? clonePhotoMasterOptions(options)), ...partial };
      }
      fileOverrides = nextOverrides;
      return;
    }
    options = { ...options, ...partial };
  }

  async function setFilesOutputDir(paths: string[]) {
    if (disabled || paths.length === 0) return;
    try {
      const folder = await pickDirectoryDialog();
      if (!folder || disposed) return;
      const nextOverrides = { ...fileOverrides };
      for (const path of paths) {
        const k = key(path);
        nextOverrides[k] = {
          ...(nextOverrides[k] ?? clonePhotoMasterOptions(options)),
          outputDirectory: folder,
          saveAlongsideOriginal: false,
        };
      }
      fileOverrides = nextOverrides;
    } catch (error) {
      if (!disposed) errorMessage = t("photoMaster.scanError", { error: String(error) });
    }
  }

  function clearFilesOutputDir(paths: string[]) {
    if (disabled || paths.length === 0) return;
    const nextOverrides = { ...fileOverrides };
    for (const path of paths) {
      const k = key(path);
      const existing = nextOverrides[k];
      if (!existing) continue;
      nextOverrides[k] = {
        ...existing,
        outputDirectory: options.outputDirectory,
        saveAlongsideOriginal: options.saveAlongsideOriginal,
      };
    }
    fileOverrides = nextOverrides;
  }

  function applyCurrentToSelected(paths: string[]) {
    if (disabled || paths.length === 0) return;
    const nextOverrides = { ...fileOverrides };
    for (const path of paths) {
      nextOverrides[key(path)] = clonePhotoMasterOptions(options);
    }
    fileOverrides = nextOverrides;
    editingScope = "selected";
  }

  function resetSelectedOverrides(paths: string[]) {
    if (disabled || paths.length === 0) return;
    const nextOverrides = { ...fileOverrides };
    for (const path of paths) {
      delete nextOverrides[key(path)];
    }
    fileOverrides = nextOverrides;
    if (!selected.some((path) => Boolean(nextOverrides[key(path)]))) {
      editingScope = "global";
    }
  }

  function receiveProgress(event: PhotoMasterProgress) {
    if (disposed || !photoMasterProgressBelongsToRun(activeOperation, event)) return;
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

  function buildPhotoMasterSettings(): AppSettings | null {
    if (!settings) return null;
    return {
      ...settings,
      PhotoMasterOptions: { ...options },
      PhotoMasterSettingsTab: settingsTab,
      PhotoMasterLeftPane: pane,
    };
  }

  $effect(() => {
    if (selected.length === 0 && editingScope !== "global") {
      editingScope = "global";
    }
  });

  $effect(() => {
    if (!settings || settings === previousSettings) return;
    const draft = buildPhotoMasterSettings() ?? settings;
    const effectiveSettings = mergeSettingsDraft(previousSettings, settings, draft);
    if (autoSaveTimer !== null) {
      clearTimeout(autoSaveTimer);
      autoSaveTimer = null;
    }
    pendingSettingsToSave = null;
    previousSettings = settings;
    if (effectiveSettings.PhotoMasterOptions) {
      options = { ...defaultPhotoMasterOptions(), ...effectiveSettings.PhotoMasterOptions };
    }
    const nextTab = effectiveSettings.PhotoMasterSettingsTab;
    settingsTab =
      nextTab === "compression" || nextTab === "output" ? nextTab : "geometry";
    const nextPane = effectiveSettings.PhotoMasterLeftPane;
    pane = nextPane === "logs" || nextPane === "guide" ? nextPane : "files";
    syncedSettings = true;
    lastSavedSig = JSON.stringify(settings);
  });

  $effect(() => {
    if (!syncedSettings || !settings) return;
    const next = buildPhotoMasterSettings();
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
      .then(([saved]) => {
        if (!disposed) onSettingsChanged(saved);
      })
      .catch(() => {
        if (!disposed) lastSavedSig = "";
      });
  }

  onMount(() => {
    let stop: UnlistenFn | undefined;
    if (typeof window !== "undefined") {
      window.addEventListener("beforeunload", flushPendingSettings);
    }
    void events
      .onPhotoMasterProgress(receiveProgress)
      .then((unlisten) => {
        if (disposed) unlisten();
        else {
          stop = unlisten;
          progressReady = true;
        }
      })
      .catch((error) => {
        if (!disposed) errorMessage = t("photoMaster.eventError", { error: String(error) });
      });
    return () => {
      disposed = true;
      if (copyTimer !== null) {
        clearTimeout(copyTimer);
        copyTimer = null;
      }
      if (typeof window !== "undefined") {
        window.removeEventListener("beforeunload", flushPendingSettings);
      }
      flushPendingSettings();
      stop?.();
      runPaths.clear();
      runWeights.clear();
      if (activeOperation) {
        void api.cancelOperation("photomaster").catch(() => {
          // Component is unmounting; swallow shutdown cancel errors cleanly.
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
        const merged = mergeImageQueue(files, scanned, osFamily);
        files = merged.files;
        message = merged.unsupported
          ? t("photoMaster.unsupported", { count: merged.unsupported })
          : "";
      } catch (error) {
        if (!disposed) errorMessage = t("photoMaster.scanError", { error: String(error) });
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
            extensions: [
              "jpg",
              "jpeg",
              "png",
              "webp",
              "avif",
              "bmp",
              "heic",
              "heif",
              "gif",
              "tiff",
              "tif",
              "ico",
              "tga",
            ],
          },
        ]),
      );
    } catch (error) {
      errorMessage = t("photoMaster.scanError", { error: String(error) });
    }
  }

  async function pickFolder() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder) await addPaths([folder]);
    } catch (error) {
      errorMessage = t("photoMaster.scanError", { error: String(error) });
    }
  }

  async function chooseOutput() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder && !disposed) updateActiveOptions({ outputDirectory: folder });
    } catch (error) {
      if (!disposed) errorMessage = t("photoMaster.scanError", { error: String(error) });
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
    fileOverrides = Object.fromEntries(
      Object.entries(fileOverrides).filter(([pathKey]) => !removed.has(pathKey)),
    );
  }

  function clearQueue() {
    if (disabled) return;
    files = [];
    selected = [];
    statuses = {};
    fileOverrides = {};
    editingScope = "global";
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
      errorMessage = t("photoMaster.queueEmpty");
      return;
    }
    const items: PhotoMasterJobInput[] = paths.map((path) => {
      const override = fileOverrides[key(path)];
      return {
        path,
        options: override
          ? { ...clonePhotoMasterOptions(override), outputDirectory: override.outputDirectory.trim() }
          : null,
      };
    });
    const missingOutput = items.some((item) => {
      const eff = item.options ?? options;
      return !eff.saveAlongsideOriginal && !eff.outputDirectory.trim();
    });
    if (missingOutput) {
      errorMessage = t("photoMaster.outputRequired");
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
    const sizeByKey = new Map(
      files.map((file) => [key(file.path), file.sizeBytes > 0 ? file.sizeBytes : 1]),
    );
    runWeights = new Map(paths.map((path) => [key(path), sizeByKey.get(key(path)) ?? 1]));
    const pendingStatuses: Record<string, FileQueueStatus> = { ...statuses };
    for (const path of paths) {
      pendingStatuses[key(path)] = { state: "pending", percent: 0 };
    }
    statuses = pendingStatuses;

    const snapshot: PhotoMasterOptions = {
      ...options,
      outputDirectory: options.outputDirectory.trim(),
    };
    try {
      const results = await api.startPhotoMaster(items, snapshot, operationId);
      if (disposed || activeOperation !== operationId) return;
      const finishedStatuses: Record<string, FileQueueStatus> = { ...statuses };
      for (const result of results) {
        if (!result.InputFilePath) continue;
        finishedStatuses[key(result.InputFilePath)] = {
          state: result.IsSuccess ? "success" : "error",
          percent: result.IsSuccess ? 100 : 0,
          outputPath: result.OutputFilePath,
          errorMessage: result.ErrorMessage,
        };
      }
      statuses = finishedStatuses;
      completed = results.length;
      const success = results.filter((result) => result.IsSuccess).length;
      const wasCancelled = cancelling || cancelRequested;
      message = wasCancelled
        ? t("photoMaster.cancelled")
        : t("photoMaster.completed", {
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
          message = t("photoMaster.cancelled");
        } else {
          errorMessage = t("photoMaster.failed", { error: String(error) });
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
              errorMessage: errorMessage || t("photoMaster.cancelled"),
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
        runWeights.clear();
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
        ? api.pauseOperation("photomaster")
        : action === "resume"
          ? api.resumeOperation("photomaster")
          : api.cancelOperation("photomaster"));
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
        errorMessage = t("photoMaster.controlError", { error: String(error) });
      }
    } finally {
      if (!disposed && activeOperation === operationId) controlling = false;
    }
  }

  async function copyErrors() {
    if (errorMessages.length === 0) return;
    try {
      await navigator.clipboard.writeText(errorMessages.join("\n"));
      if (disposed) return;
      copiedErrors = true;
      if (copyTimer !== null) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => {
        copyTimer = null;
        if (!disposed) copiedErrors = false;
      }, 1500);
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
        <h2>{t("photoMaster.title")}</h2>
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
            title={t("photoMaster.tabGuide")}
            aria-label={t("photoMaster.tabGuide")}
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
              {fileOutputDirs}
              {fileBadges}
              {customOverrideKeys}
              bind:selectedPaths={selected}
              {osFamily}
              {disabled}
              emptyTitle={t("photoMaster.emptyTitle")}
              emptyHint={t("photoMaster.emptyHint")}
              singleActionLabel={t("photoMaster.start")}
              selectedActionLabel={t("photoMaster.start")}
              onPickFiles={pickFiles}
              onPickFolder={pickFolder}
              onClearQueue={clearQueue}
              onRemove={(path) => removeFiles([path])}
              onRemoveMany={removeFiles}
              onReorder={reorder}
              onConvertSingle={(file) => start([file.path])}
              onConvertSelected={(items) => start(items.map((file) => file.path))}
              onSetFilesOutputDir={setFilesOutputDir}
              onClearFilesOutputDir={clearFilesOutputDir}
              onApplySettingsToSelected={applyCurrentToSelected}
              onResetSelectedSettings={resetSelectedOverrides}
            />
          {:else if pane === "logs"}
            <ToolLogsPanel
              {logs}
              source="PhotoMaster"
              compact={true}
              emptyText={t("photoMaster.logsEmpty")}
            />
          {:else}
            <ToolGuidePanel
              loadRu={() => import("../content/photo-master-guide.ru.md?raw")}
              loadEn={() => import("../content/photo-master-guide.en.md?raw")}
            />
          {/if}
        </div>
      {/key}
    </div>

    <div class="bottom-bar panel">
      <div class="dir-line">
        <PathProgressField
          id="photomaster-output"
          ariaLabel={t("photoMaster.outDirAria")}
          bind:value={
            () => activeOptions.outputDirectory,
            (val) => updateActiveOptions({ outputDirectory: val })
          }
          displayValueOverride={activeOptions.saveAlongsideOriginal ? t("photoMaster.alongsideOverride") : undefined}
          placeholder={t("photoMaster.output")}
          disabled={disabled || activeOptions.saveAlongsideOriginal}
          active={running || scanning > 0}
          indeterminate={scanning > 0}
          {progress}
          statusText={
            scanning > 0
              ? t("photoMaster.scanning")
              : paused
                ? t("transcoder.statusPaused")
                : running
                  ? etaText !== "--"
                    ? `${t("photoMaster.running")} · ${t("common.remaining")}: ${etaText}`
                    : t("photoMaster.running")
                  : message || t("photoMaster.running")
          }
        />
        <button
          type="button"
          class="btn"
          disabled={disabled || activeOptions.saveAlongsideOriginal}
          title={activeOptions.saveAlongsideOriginal ? t("photoMaster.alongsideDisableHint") : undefined}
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
            {t("photoMaster.start")}
          </button>
        {/if}
      </div>
    </div>
  </section>

  <!-- ===== RIGHT COLUMN (35%) ===== -->
  <aside class="right-col">
    {#if selected.length > 0 && !running}
      <div class="scope-bar panel">
        <div class="segmented scope-segmented" use:slidingPill={effectiveScope}>
          <button
            type="button"
            class="seg-btn"
            class:active={effectiveScope === "global"}
            onclick={() => (editingScope = "global")}
          >
            {t("photoMaster.scopeGlobal")}
          </button>
          <button
            type="button"
            class="seg-btn accent-active"
            class:active={effectiveScope === "selected"}
            onclick={() => (editingScope = "selected")}
          >
            {t("photoMaster.scopeSelected", { count: selected.length })}
          </button>
        </div>

        {#if overriddenSelectedCount > 0}
          <button
            type="button"
            class="scope-reset-btn"
            onclick={() => resetSelectedOverrides(selected)}
          >
            {t("photoMaster.scopeReset", { count: overriddenSelectedCount })}
          </button>
        {:else if effectiveScope === "selected"}
          <button
            type="button"
            class="scope-pin-btn"
            onclick={() => applyCurrentToSelected(selected)}
          >
            {t("photoMaster.scopeApplyGlobal")}
          </button>
        {/if}
      </div>
    {/if}

    <div class="cat-switcher-wrap">
      <div class="segmented cat-segmented" use:slidingPill={settingsTab}>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={settingsTab === "geometry"}
          onclick={() => (settingsTab = "geometry")}
        >
          <SvgIcon name="PhotoMaster" size={17} strokeWidth={2.45} />
          <span>{t("photoMaster.tabGeometry")}</span>
        </button>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={settingsTab === "compression"}
          onclick={() => (settingsTab = "compression")}
        >
          <SvgIcon name="Sliders" size={17} strokeWidth={2.45} />
          <span>{t("photoMaster.tabCompression")}</span>
        </button>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={settingsTab === "output"}
          onclick={() => (settingsTab = "output")}
        >
          <SvgIcon name="Settings" size={17} strokeWidth={2.45} />
          <span>{t("photoMaster.tabOutput")}</span>
        </button>
      </div>
    </div>

    <div class="right-cards-scroll scroll-area">
      <PhotoMasterSettings
        options={activeOptions}
        activeTab={settingsTab}
        {disabled}
        isSelectionScope={effectiveScope === "selected"}
        {allTargetFilesArePng}
        onPatch={updateActiveOptions}
      />
    </div>

    <div class="summary-card panel" class:has-errors={errorMessages.length > 0}>
      <div class="sum-top">
        <div class="sum-title-group">
          <span class="sum-badge sum-badge-{summaryStatus.kind}">{summaryStatus.label}</span>
          <span class="sum-file" title={currentFile || message || pipelineSummaryBadge}>
            {#if running && currentFile}
              {currentFile}
            {:else if message}
              {message}
            {:else if files.length > 0}
              {pipelineSummaryBadge}
            {:else}
              {t("photoMaster.addFiles")}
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
          title={running ? t("common.remaining") : etaText !== "--" ? t("common.time") : pipelineSummaryBadge}
        >
          <span class="sum-k">
            {running
              ? t("common.remaining")
              : etaText !== "--"
                ? t("common.time")
                : t("photoMaster.pipelineLabel")}
          </span>
          <strong class="sum-v tabular">
            {running || etaText !== "--" ? etaText : pipelineSummaryBadge}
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

      <div class="tool-info-scope">{effectiveScope === "selected"
        ? t("photoMaster.scopeSelected", { count: selected.length }) : t("toolInfo.queueSettings")}</div>
      <dl class="tool-info">
        {#each photoInfo as item (item.label)}
          <div><dt>{item.label}</dt><dd title={item.title}>{item.value}</dd></div>
        {/each}
      </dl>

      {#if errorMessages.length > 0}
        <div class="sum-errors">
          <div class="sum-err-head">
            <span>{t("photoMaster.errorsCount", { count: errorMessages.length })}</span>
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
  .tool-info-scope { color: var(--text-muted); font-size: 12px; }

  .scope-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    flex-shrink: 0;
  }

  .scope-segmented {
    flex: 1;
    min-width: 0;
  }

  .scope-segmented .seg-btn {
    flex: 1 1 0;
    font-size: 12px;
    padding: 0 8px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .scope-reset-btn,
  .scope-pin-btn {
    padding: 4px 9px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--surface-input);
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    flex-shrink: 0;
    transition: background-color 140ms var(--ease-standard), color 140ms var(--ease-standard);
  }

  .scope-reset-btn:hover,
  .scope-pin-btn:hover {
    color: var(--text-primary);
    background: var(--surface-panel);
  }
</style>
