<script lang="ts">
  import { onMount, untrack } from "svelte";
  import ExtractorFilterSidebar from "../components/ExtractorFilterSidebar.svelte";
  import ExtractorPlanCard from "../components/ExtractorPlanCard.svelte";
  import FileQueue, { type FileQueueStatus } from "../components/FileQueue.svelte";
  import PathProgressField from "../components/PathProgressField.svelte";
  import StreamTree from "../components/StreamTree.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import ToolGuidePanel from "../components/ToolGuidePanel.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import ToolStatusCard from "../components/ToolStatusCard.svelte";
  import { api, events, normalizePathKey, pickDirectoryDialog, pickFilesDialog } from "../lib/ipc";
  import { computeWeightedBatchProgress } from "../lib/batchProgress";
  import { formatBytesLocalized, t } from "../lib/i18n/index.svelte";
  import { ToolSettingsSync } from "../lib/settingsAutosave";
  import { slidingPill } from "../lib/slidingPill";
  import {
    isTextInputTarget,
    parentDirectoryOf,
    parseClipboardPaths,
    reorderQueueByPath,
    resolveAutoOutputDirectory,
  } from "../lib/toolQueue";
  import {
    BatchRunClock,
    bindToolProgressListener,
    cancelOperationBestEffort,
    dispatchOperationControl,
    isOperationCancelledError,
  } from "../lib/toolRunController";
  import { computeQueueStatusCounts, resolveQueueSummaryKind } from "../lib/toolStatusSummary";
  import { progressBelongsToRun } from "../lib/transcoder";
  import type {
    AppSettings,
    ExtractionFlags,
    ExtractionProgressEvent,
    ExtractionResult,
    ExtractorTreeNode,
    FilterRuleInput,
    FilterRuleMap,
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
    settings: AppSettings;
    osFamily?: string;
    logs?: LogEntry[];
    incomingPaths?: string[];
    isActive?: boolean;
    onConsumeIncoming?: () => void;
    onSettingsChanged?: (s: AppSettings) => void;
  } = $props();

  let nodes = $state<ExtractorTreeNode[]>([]);
  let scannedByKey = $state<Record<string, ScannedFileEntry>>({});
  let fileStatuses = $state<Record<string, FileQueueStatus>>({});
  let selectedFilePaths = $state<string[]>([]);
  let availableOptions = $state<FilterRuleMap>({});
  let selectedRules = $state<FilterRuleInput[]>([]);
  let leftPane = $state<"files" | "tree" | "logs" | "guide">("tree");
  let rightTab = $state<"tracks" | "special">("tracks");
  let outputDirectory = $state("");
  let extractVideo = $state(true);
  let extractAudio = $state(true);
  let extractSubtitles = $state(true);
  let extractFonts = $state(true);
  let packToContainers = $state(false);
  let createSubfolder = $state(true);
  let saveAlongsideOriginal = $state(false);
  let outputDirManual = $state(false);

  let scanning = $state(0);
  let isScanning = $derived(scanning > 0);
  let activeOperation = $state<string | null>(null);
  let isExtracting = $derived(activeOperation !== null);
  let disabled = $derived(isExtracting || isScanning);
  let isPaused = $state(false);
  let cancelling = $state(false);
  let controlling = $state(false);
  let progressReady = $state(false);
  let activeJobCount = $state(1);
  let completedJobs = $state(0);
  let etaText = $state("--");
  let currentFileKind = $state<
    "idle" | "scanning" | "paused" | "extracting" | "queue" | "addFiles" | "doneWithErrors" | "done" | "stopped" | "file"
  >("idle");
  let currentFileName = $state("");
  let currentFileTitle = $derived.by(() => {
    switch (currentFileKind) {
      case "idle":
        return t("common.idle");
      case "scanning":
        return t("extractor.analyzingTracks");
      case "paused":
        return t("common.paused");
      case "extracting":
        return t("extractor.extracting");
      case "queue":
        return t("statusCard.inQueue", { count: nodes.length });
      case "addFiles":
        return t("extractor.addFilesPrompt");
      case "doneWithErrors":
        return t("extractor.extractErrorsTitle", { count: errorCount });
      case "done":
        return t("extractor.extractDoneTitle");
      case "stopped":
        return t("extractor.stopped");
      case "file":
        return currentFileName || t("extractor.extracting");
    }
  });
  let progressPercent = $state(0);
  let statusText = $state("");
  let results = $state<ExtractionResult[]>([]);
  let scanCancelled = false;
  let cancelRequested = false;
  let disposed = false;
  let scanTail: Promise<void> = Promise.resolve();
  // Operation-local caches; not reactive state.
  let activeJobPathsById = new Map<string, string>();
  let activeBatchPaths: string[] = [];
  let runPaths = new Set<string>();
  let runWeights = new Map<string, number>();
  const runClock = new BatchRunClock();
  const settingsSync = new ToolSettingsSync(
    api,
    (saved) => onSettingsChanged(saved),
    (err) => {
      console.warn("Failed to persist extractor settings:", err);
      statusText = t("converter.saveSettingsError", { error: String(err) });
    },
  );
  const flushPendingSettings = () => settingsSync.flush();

  const key = (path: string) => normalizePathKey(path, osFamily);

  let PLAN_META = $derived([
    {
      key: "video" as const,
      label: t("extractor.kind.video"),
      icon: "Video",
      catClass: "Video" as const,
      targetRaw: "RAW",
      targetPacked: "MP4",
    },
    {
      key: "audio" as const,
      label: t("extractor.kind.audio"),
      icon: "Audio",
      catClass: "Audio" as const,
      targetRaw: "RAW",
      targetPacked: "M4A",
    },
    {
      key: "subtitle" as const,
      label: t("extractor.kind.subtitle"),
      icon: "Subtitle",
      catClass: "Image" as const,
      targetRaw: "MKS",
      targetPacked: "MKS",
    },
    {
      key: "attachment" as const,
      label: t("extractor.kind.attachment"),
      icon: "Font",
      catClass: "Document" as const,
      targetRaw: "FILE",
      targetPacked: "FILE",
    },
  ]);

  function fileNameFromPath(path: string): string {
    const slash = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
    return slash >= 0 ? path.slice(slash + 1) : path;
  }

  let queueEntries = $derived<ScannedFileEntry[]>(
    nodes.map((node) => {
      const key = normalizePathKey(node.FilePath, osFamily);
      const cached = scannedByKey[key];
      if (cached) return cached;
      return {
        path: node.FilePath,
        name: fileNameFromPath(node.FilePath),
        category: "Video",
        sizeBytes: 0,
        sizeFormatted: node.FileSizeStr || "—",
      };
    }),
  );

  let fileBadges = $derived.by(() => {
    const map: Record<string, string> = {};
    for (const file of nodes) {
      const key = normalizePathKey(file.FilePath, osFamily);
      const visible = file.Children.filter((ch) => ch.IsVisible);
      const checked = visible.filter((ch) => ch.CheckState === true).length;
      map[key] =
        checked > 0
          ? t("extractor.tracksCheckedShort", { checked, total: visible.length })
          : t("extractor.tracksShort", { count: visible.length });
    }
    return map;
  });

  let totalTrackCount = $derived(
    nodes.reduce((sum, file) => sum + file.Children.length, 0),
  );

  let selectedTrackCount = $derived(
    nodes.reduce(
      (sum, file) => sum + file.Children.filter((ch) => ch.IsVisible && ch.CheckState === true).length,
      0,
    ),
  );

  let totalQueueBytes = $derived(
    queueEntries.reduce((sum, item) => sum + (item.sizeBytes || 0), 0),
  );

  let formattedTotalSize = $derived(
    nodes.length === 0
      ? formatBytesLocalized(0)
      : totalQueueBytes > 0
        ? formatBytesLocalized(totalQueueBytes)
        : (nodes[0]?.FileSizeStr || "—"),
  );

  let planCategories = $derived.by(() => {
    return PLAN_META.map((meta) => {
      let selected = 0;
      let visible = 0;
      for (const file of nodes) {
        for (const ch of file.Children) {
          if (ch.TrackType.toLowerCase() !== meta.key) continue;
          if (ch.IsVisible) {
            visible += 1;
            if (ch.CheckState === true) selected += 1;
          }
        }
      }
      return {
        ...meta,
        selected,
        visible,
        targetLabel: packToContainers ? meta.targetPacked : meta.targetRaw,
      };
    }).filter((entry) => entry.visible > 0);
  });

  let openableBottomFolder = $derived.by(() => {
    if (saveAlongsideOriginal) {
      const first = nodes[0]?.FilePath;
      return first ? parentDirectoryOf(first) : "";
    }
    return outputDirectory.trim();
  });

  let queueCounts = $derived(
    computeQueueStatusCounts(
      nodes.map((n) => n.FilePath),
      fileStatuses,
      key,
    ),
  );

  let failedMessages = $derived(
    results.filter((r) => !r.IsSuccess).map((r) => r.ErrorMessage || t("extractor.extractError")),
  );

  let errorCount = $derived(results.filter((r) => !r.IsSuccess).length);

  const STATUS_LABELS = {
    paused: "common.statusPaused",
    running: "common.statusRunning",
    error: "common.statusError",
    success: "common.statusDone",
    ready: "common.statusReady",
    idle: "common.statusIdle",
  } as const;

  let summaryStatus = $derived.by(() => {
    if (isScanning) return { label: t("extractor.analyzingBadge"), kind: "running" as const };
    const kind = resolveQueueSummaryKind({
      running: isExtracting,
      paused: isPaused,
      hasErrors: failedMessages.length > 0,
      counts: queueCounts,
    });
    return { label: t(STATUS_LABELS[kind]), kind };
  });

  function buildExtractorSettings(): AppSettings {
    return {
      ...settings,
      ...currentFlags(),
      ExtractorLeftPane: leftPane,
      ExtractorOutputDirectory: outputDirectory.trim(),
      ExtractorSaveAlongsideOriginal: saveAlongsideOriginal,
    };
  }

  $effect(() => {
    settingsSync.syncIncoming(settings, buildExtractorSettings(), (effectiveSettings) => {
      extractVideo = effectiveSettings.ExtractVideo;
      extractAudio = effectiveSettings.ExtractAudio;
      extractSubtitles = effectiveSettings.ExtractSubtitles;
      extractFonts = effectiveSettings.ExtractFonts;
      packToContainers = effectiveSettings.PackToContainers;
      createSubfolder = effectiveSettings.CreateSubfolder;
      saveAlongsideOriginal = effectiveSettings.ExtractorSaveAlongsideOriginal ?? false;
      leftPane =
        effectiveSettings.ExtractorLeftPane === "files" ||
        effectiveSettings.ExtractorLeftPane === "logs" ||
        effectiveSettings.ExtractorLeftPane === "guide"
          ? effectiveSettings.ExtractorLeftPane
          : "tree";
      outputDirectory = effectiveSettings.ExtractorOutputDirectory ?? "";
      outputDirManual = false;
    });
  });

  $effect(() => {
    settingsSync.scheduleSave(buildExtractorSettings());
  });

  $effect(() => {
    if (!isActive || isExtracting || incomingPaths.length === 0) return;
    const batch = [...incomingPaths];
    onConsumeIncoming();
    untrack(() => {
      void addFiles(batch);
    });
  });

  function receiveProgress(event: ExtractionProgressEvent) {
    if (disposed || !progressBelongsToRun(activeOperation, event)) return;
    const report = event.progress;
    const total = Math.max(1, activeJobCount);
    const jobPct = Math.round(Math.min(100, Math.max(0, report.PercentComplete)));
    const pct = Math.min(
      100,
      Math.max(0, (report.CompletedJobs * 100 + report.PercentComplete) / total),
    );
    progressPercent = pct;
    completedJobs = Math.min(total, report.CompletedJobs);
    if (isPaused) {
      currentFileKind = "paused";
      currentFileName = "";
    } else if (report.FileName) {
      currentFileKind = "file";
      currentFileName = report.FileName;
    } else {
      currentFileKind = "extracting";
      currentFileName = "";
    }
    statusText = isPaused
      ? t("extractor.pausedProgress", { done: completedJobs, total })
      : t("extractor.jobProgress", {
          done: completedJobs,
          total,
          pct: jobPct,
          file: report.FileName,
        });

    let matchPath = activeJobPathsById.get(report.JobId);
    if (!matchPath && report.FileName) {
      const assigned = new Set(activeJobPathsById.values());
      matchPath =
        activeBatchPaths.find((p) => {
          if (assigned.has(p)) return false;
          const name = fileNameFromPath(p);
          const dot = name.lastIndexOf(".");
          const stem = dot > 0 ? name.slice(0, dot) : name;
          return stem === report.FileName;
        }) ??
        activeBatchPaths.find((p) => {
          const name = fileNameFromPath(p);
          const dot = name.lastIndexOf(".");
          const stem = dot > 0 ? name.slice(0, dot) : name;
          return stem === report.FileName;
        });
      if (matchPath) {
        activeJobPathsById.set(report.JobId, matchPath);
      }
    }
    let nextStatuses = fileStatuses;
    if (matchPath) {
      nextStatuses = {
        ...fileStatuses,
        [key(matchPath)]: {
          state: "running",
          percent: jobPct,
        },
      };
      fileStatuses = nextStatuses;
    }
    if (!isPaused) {
      const weightedPct =
        runPaths.size > 0
          ? computeWeightedBatchProgress(runPaths, runWeights, nextStatuses)
          : pct;
      const nextEta = runClock.estimateEtaText(weightedPct, isPaused);
      if (nextEta !== null) {
        etaText = nextEta;
      }
    }
  }

  onMount(() => {
    if (typeof window !== "undefined") {
      window.addEventListener("beforeunload", flushPendingSettings);
    }
    const stopProgress = bindToolProgressListener({
      subscribe: events.onExtractionProgress,
      handler: receiveProgress,
      isDisposed: () => disposed,
      onReady: () => {
        progressReady = true;
      },
      onError: (err) => {
        statusText = t("extractor.analyzeError", { error: String(err) });
      },
    });

    return () => {
      disposed = true;
      if (typeof window !== "undefined") {
        window.removeEventListener("beforeunload", flushPendingSettings);
      }
      settingsSync.dispose();
      stopProgress();
      activeJobPathsById.clear();
      runPaths.clear();
      runWeights.clear();
      if (activeOperation) {
        cancelOperationBestEffort(() => api.cancelOperation("extractor"), "Extractor unmount");
      }
      if (isScanning) {
        scanCancelled = true;
        cancelOperationBestEffort(
          () => api.cancelOperation("extractor-probe"),
          "Extractor probe unmount",
        );
      }
    };
  });

  function currentFlags(): ExtractionFlags {
    return {
      ExtractVideo: extractVideo,
      ExtractAudio: extractAudio,
      ExtractSubtitles: extractSubtitles,
      ExtractFonts: extractFonts,
      PackToContainers: packToContainers,
      CreateSubfolder: createSubfolder,
    };
  }

  async function persistExtractorSettings() {
    await settingsSync.persistNow(buildExtractorSettings());
  }

  async function addFiles(rawPaths: string[]) {
    if (isExtracting || rawPaths.length === 0) return;
    scanning++;
    scanCancelled = false;
    currentFileKind = "scanning";
    currentFileName = "";
    statusText = t("extractor.scanningProbe");
    const task = scanTail.then(async () => {
      try {
        const scanned = await api.scanPathsForFiles(rawPaths);
        if (disposed) return;
        const wasEmpty = nodes.length === 0;
        const existing = new Set(nodes.map((n) => key(n.FilePath)));
        const candidates = scanned.filter((item) => {
          const pathKey = key(item.path);
          if (existing.has(pathKey)) return false;
          existing.add(pathKey);
          return true;
        });

        const nextScanned = { ...scannedByKey };
        for (const entry of candidates) {
          nextScanned[key(entry.path)] = entry;
        }
        scannedByKey = nextScanned;

        const probedNodes: ExtractorTreeNode[] = [];
        let probeError: unknown = null;
        for (let i = 0; i < candidates.length; i += 3) {
          if (scanCancelled || disposed) break;
          const chunk = candidates.slice(i, i + 3);
          const settled = await Promise.allSettled(
            chunk.map((item) => api.probeExtractorFile(item.path)),
          );
          if (disposed) return;
          for (const outcome of settled) {
            if (outcome.status === "fulfilled") {
              probedNodes.push(outcome.value.node);
            } else if (!isOperationCancelledError(outcome.reason, scanCancelled)) {
              probeError ??= outcome.reason;
            }
          }
          if (scanCancelled || probeError !== null) break;
        }

        if (probedNodes.length > 0) {
          nodes = [...nodes, ...probedNodes];
          if (leftPane === "logs" || leftPane === "guide") {
            leftPane = "tree";
          }
          rebuildAvailableOptions();
          const autoDir = resolveAutoOutputDirectory({
            firstFilePath: nodes[0]?.FilePath,
            currentOutputDir: outputDirectory,
            manualOutputDir: outputDirManual,
            wasEmpty,
          });
          if (autoDir) outputDirectory = autoDir;
          await applyFilters(null);
          if (disposed) return;
        }
        if (probeError !== null) {
          throw probeError;
        }
        statusText = scanCancelled
          ? t("extractor.scanStopped", { count: nodes.length })
          : t("extractor.scanDone", { count: nodes.length });
        currentFileKind = nodes.length > 0 ? "queue" : "addFiles";
        currentFileName = "";
      } catch (err) {
        if (!disposed) {
          statusText = isOperationCancelledError(err, scanCancelled)
            ? t("extractor.scanStopped", { count: nodes.length })
            : t("extractor.analyzeError", { error: String(err) });
          currentFileKind = nodes.length > 0 ? "queue" : "addFiles";
          currentFileName = "";
        }
      } finally {
        if (!disposed) scanning--;
      }
    });
    scanTail = task;
    await task;
  }

  function rebuildAvailableOptions() {
    const map: FilterRuleMap = {};
    for (const cat of ["video", "audio", "subtitle", "attachment"]) {
      map[cat] = { Language: {}, Codec: {}, Title: {} };
    }
    for (const file of nodes) {
      for (const track of file.Children) {
        const cat = track.TrackType.toLowerCase();
        if (!map[cat]) continue;
        const lang = (track.Language || "UND").toUpperCase();
        map[cat].Language[lang.toLowerCase()] = lang;
        if (track.Codec) {
          const codec = track.Codec.toUpperCase();
          map[cat].Codec[codec.toLowerCase()] = codec;
        }
        if (track.TrackTitle) {
          map[cat].Title[track.TrackTitle.toLowerCase()] = track.TrackTitle;
        }
      }
    }
    availableOptions = map;
  }

  async function applyFilters(targetCategory: string | null) {
    if (nodes.length === 0) return;
    const filtered = await api.applyExtractorFilters(
      nodes,
      selectedRules,
      currentFlags(),
      targetCategory,
    );
    if (!disposed) nodes = filtered;
  }

  async function onTypeFlagChange() {
    await persistExtractorSettings();
    await applyFilters(null);
  }

  function toggleRule(trackType: string, property: string, value: string) {
    const idx = selectedRules.findIndex(
      (r) =>
        r.trackType === trackType &&
        r.property === property &&
        r.value.toLowerCase() === value.toLowerCase(),
    );
    selectedRules =
      idx >= 0
        ? selectedRules.filter((_, i) => i !== idx)
        : [...selectedRules, { trackType, property, value }];
    void applyFilters(trackType);
  }

  function refreshFileState(file: ExtractorTreeNode) {
    const visible = file.Children.filter((c) => c.IsVisible);
    const checked = visible.filter((c) => c.CheckState === true).length;
    if (visible.length === 0 || checked === 0) file.CheckState = false;
    else if (checked === visible.length) file.CheckState = true;
    else file.CheckState = null;
  }

  function toggleFileCheck(fileIdx: number, forceState?: boolean) {
    const copy = [...nodes];
    const file = copy[fileIdx];
    if (!file) return;
    const nextState = typeof forceState === "boolean" ? forceState : file.CheckState !== true;
    for (const ch of file.Children) {
      if (ch.IsVisible) ch.CheckState = nextState;
    }
    refreshFileState(file);
    nodes = copy;
  }

  function toggleTrackCheck(fileIdx: number, trackIndex: number) {
    const copy = [...nodes];
    const file = copy[fileIdx];
    if (!file) return;
    for (const ch of file.Children) {
      if (ch.TrackIndex === trackIndex) ch.CheckState = ch.CheckState !== true;
    }
    refreshFileState(file);
    nodes = copy;
  }

  function selectAllTracks(selected: boolean) {
    const copy = [...nodes];
    for (const file of copy) {
      for (const ch of file.Children) {
        if (ch.IsVisible) ch.CheckState = selected;
      }
      refreshFileState(file);
    }
    nodes = copy;
  }

  function clearCategorySelection(trackType: string) {
    const copy = [...nodes];
    for (const file of copy) {
      for (const ch of file.Children) {
        if (ch.TrackType.toLowerCase() === trackType) {
          ch.CheckState = false;
        }
      }
      refreshFileState(file);
    }
    nodes = copy;
  }

  function selectOnlyTrack(fileIdx: number, trackIndex: number) {
    const copy = [...nodes];
    const file = copy[fileIdx];
    if (!file) return;
    for (const ch of file.Children) {
      ch.CheckState = ch.TrackIndex === trackIndex;
    }
    refreshFileState(file);
    nodes = copy;
  }

  function selectTracksByType(trackType: string, selected: boolean) {
    const targetKind = trackType.toLowerCase();
    const copy = [...nodes];
    for (const file of copy) {
      for (const ch of file.Children) {
        if (ch.IsVisible && ch.TrackType.toLowerCase() === targetKind) {
          ch.CheckState = selected;
        }
      }
      refreshFileState(file);
    }
    nodes = copy;
  }

  function selectTracksByLanguage(language: string, selected = true) {
    const targetLang = language.trim().toLowerCase();
    if (!targetLang) return;
    const copy = [...nodes];
    for (const file of copy) {
      for (const ch of file.Children) {
        if (ch.IsVisible && ch.Language.trim().toLowerCase() === targetLang) {
          ch.CheckState = selected;
        }
      }
      refreshFileState(file);
    }
    nodes = copy;
  }

  function extractSingleTrack(fileIdx: number, trackIndex: number) {
    const file = nodes[fileIdx];
    if (!file) return;
    const singleNode: ExtractorTreeNode = {
      ...file,
      Children: file.Children.map((ch) => ({
        ...ch,
        IsVisible: ch.TrackIndex === trackIndex,
        CheckState: ch.TrackIndex === trackIndex,
      })),
    };
    void runExtraction([singleNode]);
  }

  function expandAllFiles(expanded: boolean) {
    nodes = nodes.map((file) => ({ ...file, IsExpanded: expanded }));
  }

  function removeFiles(paths: string[]) {
    if (disabled || paths.length === 0) return;
    const removeSet = new Set(paths.map(key));
    nodes = nodes.filter((n) => !removeSet.has(key(n.FilePath)));

    const nextScanned = { ...scannedByKey };
    const nextStatuses = { ...fileStatuses };
    for (const pathKey of removeSet) {
      delete nextScanned[pathKey];
      delete nextStatuses[pathKey];
    }
    scannedByKey = nextScanned;
    fileStatuses = nextStatuses;
    selectedFilePaths = selectedFilePaths.filter((p) => !removeSet.has(key(p)));

    rebuildAvailableOptions();
    selectedRules = selectedRules.filter((rule) => {
      const cat = availableOptions[rule.trackType];
      const prop = cat?.[rule.property];
      if (!prop) return false;
      const needle = rule.value.toLowerCase();
      return Object.keys(prop).some((k) => k.toLowerCase() === needle);
    });

    if (nodes.length > 0) {
      void applyFilters(null);
    } else {
      clearQueueState();
    }
  }

  function clearQueueState() {
    if (disabled) return;
    nodes = [];
    scannedByKey = {};
    fileStatuses = {};
    selectedFilePaths = [];
    selectedRules = [];
    availableOptions = {};
    results = [];
    outputDirectory = "";
    outputDirManual = false;
    completedJobs = 0;
    progressPercent = 0;
    etaText = "--";
    runClock.reset();
    runPaths.clear();
    runWeights.clear();
    activeJobPathsById.clear();
    activeBatchPaths = [];
    currentFileKind = "addFiles";
    currentFileName = "";
    statusText = "";
  }

  function reorderQueue(fromPath: string, toPath: string) {
    if (disabled) return;
    const next = reorderQueueByPath(nodes, (node) => node.FilePath, fromPath, toPath);
    if (next) nodes = next;
  }

  async function pickFiles() {
    try {
      await addFiles(await pickFilesDialog());
    } catch (err) {
      if (!disposed) statusText = t("extractor.analyzeError", { error: String(err) });
    }
  }

  async function pickFolder() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder) await addFiles([folder]);
    } catch (err) {
      if (!disposed) statusText = t("extractor.analyzeError", { error: String(err) });
    }
  }

  async function pickOutDir() {
    if (disabled) return;
    try {
      const folder = await pickDirectoryDialog();
      if (folder && !disposed) {
        outputDirectory = folder;
        outputDirManual = true;
        await persistExtractorSettings();
      }
    } catch (err) {
      if (!disposed) statusText = t("extractor.analyzeError", { error: String(err) });
    }
  }

  async function control(action: "pause" | "resume" | "cancel") {
    if (action === "cancel") cancelRequested = true;
    const accepted = await dispatchOperationControl({
      action,
      operationId: activeOperation,
      getCurrentOperationId: () => activeOperation,
      isDisposed: () => disposed,
      isControlling: () => controlling,
      isCancelling: () => cancelling,
      setControlling: (v) => (controlling = v),
      setCancelling: (v) => (cancelling = v),
      setPaused: (v) => {
        isPaused = v;
        if (action === "pause" && v) {
          currentFileKind = "paused";
          currentFileName = "";
        } else if (action === "resume" && !v) {
          currentFileKind = "extracting";
          currentFileName = "";
        }
      },
      clock: runClock,
      pauseOp: () => api.pauseOperation("extractor"),
      resumeOp: () => api.resumeOperation("extractor"),
      cancelOp: () => api.cancelOperation("extractor"),
      onError: (err) => {
        statusText = t("extractor.stoppedError", { error: String(err) });
      },
    });
    if (!accepted && action === "cancel") cancelRequested = false;
  }

  async function runExtraction(targetNodes: ExtractorTreeNode[]) {
    const targetOutputDirectory = outputDirectory.trim();
    const targetFlags = currentFlags();
    const targetAlongside = saveAlongsideOriginal;
    const hasOutDir = targetAlongside || Boolean(targetOutputDirectory);
    const activeNodes = targetNodes.filter((file) =>
      file.Children.some((ch) => ch.IsVisible && ch.CheckState === true),
    );
    if (activeNodes.length === 0 || !hasOutDir || disabled || !progressReady) return;

    await persistExtractorSettings();
    const operationId = crypto.randomUUID();
    activeOperation = operationId;
    isPaused = false;
    cancelling = false;
    cancelRequested = false;
    activeJobCount = activeNodes.length;
    completedJobs = 0;
    progressPercent = 0;
    etaText = "--";
    runClock.start();
    currentFileKind = "file";
    currentFileName = fileNameFromPath(activeNodes[0].FilePath);
    results = [];
    statusText = `0 / ${activeJobCount}`;

    const nextStatuses = { ...fileStatuses };
    activeBatchPaths = [];
    activeJobPathsById.clear();
    runPaths = new Set();
    runWeights = new Map();
    for (const node of activeNodes) {
      const pathKey = key(node.FilePath);
      nextStatuses[pathKey] = { state: "pending", percent: 0 };
      activeBatchPaths.push(node.FilePath);
      runPaths.add(pathKey);
      const size = scannedByKey[pathKey]?.sizeBytes ?? 0;
      runWeights.set(pathKey, size > 0 ? size : 1);
    }
    fileStatuses = nextStatuses;

    try {
      const list = await api.startExtraction(
        activeNodes,
        targetOutputDirectory,
        targetFlags,
        targetAlongside,
        operationId,
      );
      if (disposed || activeOperation !== operationId) return;
      results = list;
      completedJobs = list.length;

      const updatedStatuses = { ...fileStatuses };
      list.forEach((res, idx) => {
        const path = res.InputFilePath ?? activeBatchPaths[idx];
        if (!path) return;
        const pathKey = key(path);
        updatedStatuses[pathKey] = {
          state: res.IsSuccess ? "success" : "error",
          percent: res.IsSuccess ? 100 : 0,
          outputPath: res.OutputPath ?? null,
          errorMessage: res.ErrorMessage,
        };
      });
      fileStatuses = updatedStatuses;

      const wasCancelled = cancelling || cancelRequested;
      const errCount = list.filter((r) => !r.IsSuccess).length;
      if (wasCancelled) {
        currentFileKind = "stopped";
        currentFileName = "";
        statusText = t("extractor.stopped");
        etaText = "--";
      } else {
        progressPercent = 100;
        currentFileKind = errCount > 0 ? "doneWithErrors" : "done";
        currentFileName = "";
        statusText =
          errCount > 0
            ? t("extractor.extractDoneWithErrors", { count: errCount })
            : t("extractor.extractDoneOk", { count: list.length });
        etaText = runClock.formatElapsedText();
      }
    } catch (err) {
      if (!disposed) {
        etaText = "--";
        const isCancelled = isOperationCancelledError(err, cancelling || cancelRequested);
        const cancelledStatuses = { ...fileStatuses };
        for (const p of activeBatchPaths) {
          const pathKey = key(p);
          if (
            cancelledStatuses[pathKey]?.state === "pending" ||
            cancelledStatuses[pathKey]?.state === "running"
          ) {
            if (isCancelled) {
              delete cancelledStatuses[pathKey];
            } else {
              cancelledStatuses[pathKey] = { state: "error", errorMessage: String(err) };
            }
          }
        }
        fileStatuses = cancelledStatuses;
        statusText = isCancelled
          ? t("extractor.stopped")
          : t("extractor.stoppedError", { error: String(err) });
        currentFileKind = "stopped";
        currentFileName = "";
      }
    } finally {
      if (!disposed && activeOperation === operationId) {
        activeOperation = null;
        isPaused = false;
        cancelling = false;
        cancelRequested = false;
        controlling = false;
        runClock.reset();
        runPaths.clear();
        runWeights.clear();
        activeJobPathsById.clear();
        activeBatchPaths = [];
      }
    }
  }

  function handlePaste(event: ClipboardEvent) {
    if (!isActive || disabled || isTextInputTarget(event.target)) return;
    const lines = parseClipboardPaths(event.clipboardData?.getData("text"));
    if (lines.length > 0) void addFiles(lines);
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (!isActive || disabled || isTextInputTarget(event.target)) return;
    const isPrimaryMod = event.ctrlKey || (osFamily === "macos" && event.metaKey);
    if (isPrimaryMod && event.key.toLowerCase() === "o") {
      event.preventDefault();
      void pickFiles();
    }
  }
</script>

<svelte:window onpaste={handlePaste} onkeydown={handleKeyDown} />

<div class="tool-grid">
  <!-- ===== LEFT COLUMN (65%) ===== -->
  <section class="left-col">
    <header class="col-header">
      <div class="title-wrap">
        <h2>{t("extractor.title")}</h2>
      </div>

      <div class="header-actions">
        <div class="segmented pane-segmented" use:slidingPill={leftPane}>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={leftPane === "tree"}
            title={t("extractor.tabTree")}
            aria-label={t("extractor.tabTree")}
            onclick={() => (leftPane = "tree")}
          >
            <SvgIcon name="Tree" size={18} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={leftPane === "files"}
            title={t("extractor.tabFiles")}
            aria-label={t("extractor.tabFiles")}
            onclick={() => (leftPane = "files")}
          >
            <SvgIcon name="List" size={18} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={leftPane === "logs"}
            title={t("extractor.tabLogs")}
            aria-label={t("extractor.tabLogs")}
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
          {#if leftPane === "logs"}
            <ToolLogsPanel
              {logs}
              source="Extractor"
              compact={true}
              emptyText={t("extractor.logsEmpty")}
            />
          {:else if leftPane === "guide"}
            <ToolGuidePanel
              loadRu={() => import("../content/extractor-guide.ru.md?raw")}
              loadEn={() => import("../content/extractor-guide.en.md?raw")}
            />
          {:else if leftPane === "files"}
            <FileQueue
              files={queueEntries}
              {fileStatuses}
              {fileBadges}
              bind:selectedPaths={selectedFilePaths}
              {osFamily}
              {disabled}
              shortcutsActive={isActive && leftPane === "files"}
              emptyTitle={t("extractor.emptyTitle")}
              emptyHint={t("extractor.emptyHint")}
              singleActionLabel={t("extractor.extractSingle")}
              selectedActionLabel={t("extractor.extractSelected")}
              onPickFiles={pickFiles}
              onPickFolder={pickFolder}
              onClearQueue={clearQueueState}
              onReorder={reorderQueue}
              onRemove={(path) => removeFiles([path])}
              onRemoveMany={removeFiles}
              onConvertSingle={(item) => {
                const target = nodes.find((n) => n.FilePath === item.path);
                if (target) void runExtraction([target]);
              }}
              onConvertSelected={(items) => {
                const set = new Set(items.map((i) => key(i.path)));
                const targets = nodes.filter((n) => set.has(key(n.FilePath)));
                if (targets.length > 0) void runExtraction(targets);
              }}
            />
          {:else}
            <StreamTree
              {nodes}
              {fileStatuses}
              bind:selectedPaths={selectedFilePaths}
              {osFamily}
              {disabled}
              canExtract={saveAlongsideOriginal || Boolean(outputDirectory.trim())}
              shortcutsActive={isActive && leftPane === "tree"}
              onPickFiles={pickFiles}
              onPickFolder={pickFolder}
              onClearQueue={clearQueueState}
              onToggleExpand={(idx) => {
                const copy = [...nodes];
                if (copy[idx]) copy[idx] = { ...copy[idx], IsExpanded: !copy[idx].IsExpanded };
                nodes = copy;
              }}
              onExpandAll={expandAllFiles}
              onToggleFile={toggleFileCheck}
              onToggleTrack={toggleTrackCheck}
              onSelectOnlyTrack={selectOnlyTrack}
              onSelectTracksByType={selectTracksByType}
              onSelectTracksByLanguage={selectTracksByLanguage}
              onSelectAllTracks={selectAllTracks}
              onExtractFile={(fileNode) => void runExtraction([fileNode])}
              onExtractSelected={(items) => {
                if (items.length > 0) void runExtraction(items);
              }}
              onExtractSingleTrack={extractSingleTrack}
              onRemoveFile={(path) => removeFiles([path])}
              onRemoveMany={removeFiles}
              onReorder={reorderQueue}
            />
          {/if}
        </div>
      {/key}
    </div>

    <div class="bottom-bar panel">
      <div class="dir-line">
        <PathProgressField
          id="extractor-target-dir"
          ariaLabel={t("extractor.outDirAria")}
          bind:value={outputDirectory}
          displayValueOverride={saveAlongsideOriginal ? t("extractor.alongsideOverride") : undefined}
          placeholder={t("extractor.outDirPlaceholder")}
          disabled={disabled || saveAlongsideOriginal}
          active={isExtracting || isScanning}
          indeterminate={isScanning}
          progress={progressPercent}
          oninput={() => {
            outputDirManual = Boolean(outputDirectory.trim());
          }}
          {statusText}
        />
        <button
          class="btn"
          disabled={disabled || saveAlongsideOriginal}
          title={saveAlongsideOriginal ? t("extractor.alongsideDisableHint") : undefined}
          onclick={pickOutDir}
        >
          {t("common.browse")}
        </button>
      </div>

      <div class="actions-line">
        <button
          class="btn btn-lg"
          disabled={!openableBottomFolder}
          onclick={() => openableBottomFolder && api.openPathInShell(openableBottomFolder, false)}
        >
          <SvgIcon name="Folder" size={14} />
          <span>{t("common.openFolder")}</span>
        </button>

        {#if isExtracting}
          <button
            type="button"
            class="btn btn-lg action-main"
            class:btn-primary={isPaused}
            disabled={controlling || cancelling}
            onclick={() => control(isPaused ? "resume" : "pause")}
          >
            <SvgIcon name={isPaused ? "Play" : "Pause"} size={15} strokeWidth={2.2} />
            <span>{isPaused ? t("common.resume") : t("common.pause")}</span>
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
        {:else if isScanning}
          <button
            type="button"
            class="btn btn-lg btn-danger action-main"
            onclick={() => {
              scanCancelled = true;
              void api.cancelOperation("extractor-probe");
            }}
          >
            <SvgIcon name="Close" size={15} strokeWidth={2.2} />
            <span>{t("common.cancel")}</span>
          </button>
        {:else}
          <button
            class="btn btn-lg btn-primary action-main"
            disabled={!progressReady ||
              disabled ||
              nodes.length === 0 ||
              selectedTrackCount === 0 ||
              (!saveAlongsideOriginal && !outputDirectory.trim())}
            onclick={() => runExtraction(nodes)}
          >
            {t("extractor.start")}
          </button>
        {/if}
      </div>
    </div>
  </section>

  <!-- ===== RIGHT COLUMN (35%) ===== -->
  <aside class="right-col">
    <div class="cat-switcher-wrap">
      <div class="segmented cat-segmented" use:slidingPill={rightTab}>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={rightTab === "tracks"}
          onclick={() => (rightTab = "tracks")}
        >
          <SvgIcon name="Tree" size={17} strokeWidth={2.45} />
          <span>{t("extractor.rightTabTracks")}</span>
        </button>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={rightTab === "special"}
          onclick={() => (rightTab = "special")}
        >
          <SvgIcon name="Settings" size={17} strokeWidth={2.45} />
          <span>{t("extractor.rightTabSpecial")}</span>
        </button>
      </div>
    </div>

    <div class="right-cards-scroll scroll-area">
      <ExtractorFilterSidebar
        activeTab={rightTab}
        {availableOptions}
        {selectedRules}
        bind:extractVideo
        bind:extractAudio
        bind:extractSubtitles
        bind:extractFonts
        bind:packToContainers
        bind:createSubfolder
        bind:saveAlongsideOriginal
        {disabled}
        onTypeFlagChange={onTypeFlagChange}
        onOptionFlagChange={persistExtractorSettings}
        onToggleRule={toggleRule}
        onResetFilters={() => {
          selectedRules = [];
          void applyFilters(null);
        }}
      />

      <ExtractorPlanCard
        categories={planCategories}
        {selectedTrackCount}
        {disabled}
        onClearCategory={clearCategorySelection}
      />
    </div>

    <ToolStatusCard
      statusKind={summaryStatus.kind}
      statusLabel={summaryStatus.label}
      caption={isExtracting || isScanning || results.length > 0
        ? currentFileTitle
        : nodes.length > 0
          ? selectedTrackCount > 0
            ? t("extractor.toExtract", { count: selectedTrackCount })
            : t("extractor.selectTracks")
          : t("extractor.addFilesPrompt")}
      {progressPercent}
      isRunning={isExtracting}
      counts={queueCounts}
      sizeText={formattedTotalSize}
      extraLabel={t("extractor.tracksLabel")}
      extraValue={`${selectedTrackCount} / ${totalTrackCount}`}
      timeText={isExtracting || etaText !== "--" ? etaText : ""}
      errorMessages={failedMessages}
      onOpenLogs={() => (leftPane = "logs")}
    />
  </aside>
</div>

<style>
  .cat-segmented .seg-btn {
    flex: 1 1 0;
    padding: 0 10px;
    gap: 6px;
  }
</style>
