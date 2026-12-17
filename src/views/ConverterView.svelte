<script lang="ts">
  import { onMount, untrack } from "svelte";
  import ConverterPlanCard, {
    type CategoryPathLine,
    type CategorySummaryItem,
  } from "../components/ConverterPlanCard.svelte";
  import ConverterSettingsPanel from "../components/ConverterSettingsPanel.svelte";
  import FileQueue, { type FileQueueStatus } from "../components/FileQueue.svelte";
  import PathProgressField from "../components/PathProgressField.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import ToolGuidePanel from "../components/ToolGuidePanel.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import ToolStatusCard from "../components/ToolStatusCard.svelte";
  import { api, events, normalizePathKey, pickDirectoryDialog, pickFilesDialog } from "../lib/ipc";
  import { formatBytesLocalized, t } from "../lib/i18n/index.svelte";
  import { computeWeightedBatchProgress } from "../lib/batchProgress";
  import { ToolSettingsSync } from "../lib/settingsAutosave";
  import { slidingPill } from "../lib/slidingPill";
  import {
    isTextInputTarget,
    mergeScannedQueue,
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
    ConversionOptions,
    ConversionProgressEvent,
    ConversionResult,
    FileCategory,
    LogEntry,
    ScannedFileEntry,
  } from "../lib/types";

  let CATEGORIES = $derived([
    { idx: 0, label: t("converter.cat.Video"), icon: "Video", key: "Video" },
    { idx: 1, label: t("converter.cat.Audio"), icon: "Audio", key: "Audio" },
    { idx: 2, label: t("converter.cat.Document"), icon: "Documents", key: "Document" },
    { idx: 3, label: t("converter.cat.Image"), icon: "Images", key: "Image" },
  ] as const);

  const VIDEO_LABELS = ["MKV", "MP4", "MOV", "WebM", "AVI", "M4V", "TS"];
  const AUDIO_LABELS = ["AAC", "WAV", "FLAC", "OPUS", "MP3", "ALAC", "AC3", "EAC3"];
  const DOC_LABELS = ["PDF", "DOCX", "DOC"];
  const PHOTO_LABELS = ["PNG", "JPG", "WEBP", "AVIF", "HEIC", "BMP", "JPEG"];

  let {
    settings,
    hasQaac = false,
    osFamily = "windows",
    logs = [],
    incomingPaths = [],
    isActive = true,
    onConsumeIncoming = () => {},
    onSettingsChanged = (_s: AppSettings) => {},
  }: {
    settings: AppSettings;
    hasQaac?: boolean;
    osFamily?: string;
    logs?: LogEntry[];
    incomingPaths?: string[];
    isActive?: boolean;
    onConsumeIncoming?: () => void;
    onSettingsChanged?: (s: AppSettings) => void;
  } = $props();

  let files = $state.raw<ScannedFileEntry[]>([]);
  let targetDirectory = $state("");
  let targetDirectoryManual = $state(false);
  let leftPane = $state<"files" | "logs" | "guide">("files");
  let activeCategory = $state(0);

  let videoFormatIndex = $state(0);
  let videoAudioCopyIndex = $state(0);
  let videoAudioFormatIndex = $state(0);
  let videoSubtitleModeIndex = $state(0);
  let videoSubtitleFormatIndex = $state(0);
  let audioFormatIndex = $state(0);
  let audioAacEncoderIndex = $state(1);
  let qaacQualityIndex = $state(2);
  let documentFormatIndex = $state(0);
  let photoFormatIndex = $state(0);
  let photoQualityIndex = $state(1);
  let pngCompressionIndex = $state(1);
  let wavBitDepthIndex = $state(1);
  let flacCompressionIndex = $state(2);
  let bitrateIndex = $state(2);
  let isWebpLossless = $state(false);
  let useSuffixVideo = $state(false);
  let suffixVideo = $state("_conv");
  let useSuffixAudio = $state(false);
  let suffixAudio = $state("_conv");
  let useSuffixDocument = $state(false);
  let suffixDocument = $state("_conv");
  let useSuffixImage = $state(false);
  let suffixImage = $state("_conv");
  let sharedConcurrencyEnabled = $state(false);
  let sharedConcurrency = $state(0);
  let concurrencyVideo = $state(0);
  let concurrencyAudio = $state(0);
  let concurrencyDocument = $state(0);
  let concurrencyImage = $state(0);
  let sharedSuffixEnabled = $state(false);
  let useSuffixShared = $state(false);
  let suffixShared = $state("_conv");
  let saveAlongsideOriginal = $state(false);
  let categoryOutputDirs = $state<Partial<Record<FileCategory, string>>>({});
  let fileOutputDirs = $state<Record<string, string>>({});
  let selectedFilePaths = $state<string[]>([]);

  let activeOperation = $state<string | null>(null);
  let isConverting = $derived(activeOperation !== null);
  let isPaused = $state(false);
  let cancelling = $state(false);
  let controlling = $state(false);
  let scanning = $state(0);
  let progressReady = $state(false);
  let disabled = $derived(isConverting || scanning > 0);
  let progressPercent = $state(0);
  let currentFileKind = $state<
    "idle" | "preparing" | "paused" | "processing" | "done" | "doneWithErrors" | "cancelled" | "failed" | "file"
  >("idle");
  let currentFileName = $state("");
  let currentFileTitle = $derived.by(() => {
    switch (currentFileKind) {
      case "idle":
        return t("common.idle");
      case "preparing":
        return t("converter.preparing");
      case "paused":
        return t("common.paused");
      case "processing":
        return t("common.processing");
      case "done":
        return t("common.ready");
      case "doneWithErrors":
        return t("converter.finishedWithErrors");
      case "cancelled":
        return t("converter.stoppedByUser");
      case "failed":
        return t("converter.executionError");
      case "file":
        return currentFileName || t("common.processing");
    }
  });
  let statusText = $state("");
  let etaText = $state("--");
  let scanError = $state("");
  let results = $state<ConversionResult[]>([]);
  let fileStatuses = $state<Record<string, FileQueueStatus>>({});
  let cancelRequested = false;
  let disposed = false;
  let scanTail: Promise<void> = Promise.resolve();
  // Operation-local caches; not reactive state.
  let activeJobProgress = new Map<string, number>();
  let runPaths = new Set<string>();
  let runWeights = new Map<string, number>();
  const runClock = new BatchRunClock();
  const settingsSync = new ToolSettingsSync(
    api,
    (saved) => onSettingsChanged(saved),
    (err) => {
      statusText = t("converter.saveSettingsError", { error: String(err) });
    },
  );
  const flushPendingSettings = () => settingsSync.flush();

  const key = (path: string) => normalizePathKey(path, osFamily);

  function selectCategory(nextIdx: number) {
    activeCategory = nextIdx;
  }

  function selectLeftPane(nextPane: "files" | "logs" | "guide") {
    leftPane = nextPane;
  }

  function buildConverterSettings(): AppSettings {
    const effUseVideo = sharedSuffixEnabled ? useSuffixShared : useSuffixVideo;
    const effUseAudio = sharedSuffixEnabled ? useSuffixShared : useSuffixAudio;
    const effUseDoc = sharedSuffixEnabled ? useSuffixShared : useSuffixDocument;
    const effUseImage = sharedSuffixEnabled ? useSuffixShared : useSuffixImage;

    return {
      ...settings,
      VideoFormatIndex: videoFormatIndex,
      VideoAudioCopyIndex: videoAudioCopyIndex,
      VideoAudioFormatIndex: videoAudioFormatIndex,
      VideoSubtitleModeIndex: videoSubtitleModeIndex,
      VideoSubtitleFormatIndex: videoSubtitleFormatIndex,
      AudioFormatIndex: audioFormatIndex,
      AudioAacEncoderIndex: osFamily === "windows" ? audioAacEncoderIndex : 0,
      QaacQualityIndex: qaacQualityIndex,
      DocumentFormatIndex: documentFormatIndex,
      PhotoFormatIndex: photoFormatIndex,
      PhotoQualityIndex: photoQualityIndex,
      PngCompressionIndex: pngCompressionIndex,
      WavBitDepthIndex: wavBitDepthIndex,
      FlacCompressionIndex: flacCompressionIndex,
      BitrateIndex: bitrateIndex,
      IsWebpLossless: isWebpLossless,
      OverwriteExisting: false,
      UseSuffixVideo: useSuffixVideo,
      OverwriteVideo: !effUseVideo,
      SuffixVideo: suffixVideo.trim() || "_conv",
      UseSuffixAudio: useSuffixAudio,
      OverwriteAudio: !effUseAudio,
      SuffixAudio: suffixAudio.trim() || "_conv",
      UseSuffixDocument: useSuffixDocument,
      OverwriteDocument: !effUseDoc,
      SuffixDocument: suffixDocument.trim() || "_conv",
      UseSuffixImage: useSuffixImage,
      OverwriteImage: !effUseImage,
      SuffixImage: suffixImage.trim() || "_conv",
      ConverterActiveCategory: activeCategory,
      ConverterLeftPane: leftPane,
      ConverterTargetDirectory: targetDirectory.trim(),
      ConverterSaveAlongsideOriginal: saveAlongsideOriginal,
      ConverterSharedConcurrencyEnabled: sharedConcurrencyEnabled,
      ConverterSharedConcurrency: sharedConcurrency,
      ConverterConcurrencyVideo: concurrencyVideo,
      ConverterConcurrencyAudio: concurrencyAudio,
      ConverterConcurrencyDocument: concurrencyDocument,
      ConverterConcurrencyImage: concurrencyImage,
      ConverterSharedSuffixEnabled: sharedSuffixEnabled,
      UseSuffixShared: useSuffixShared,
      SuffixShared: suffixShared.trim() || "_conv",
    };
  }

  $effect(() => {
    settingsSync.syncIncoming(settings, buildConverterSettings(), (effectiveSettings) => {
      videoFormatIndex = effectiveSettings.VideoFormatIndex;
      videoAudioCopyIndex = effectiveSettings.VideoAudioCopyIndex;
      videoAudioFormatIndex = effectiveSettings.VideoAudioFormatIndex ?? 0;
      videoSubtitleModeIndex = effectiveSettings.VideoSubtitleModeIndex ?? 0;
      videoSubtitleFormatIndex = effectiveSettings.VideoSubtitleFormatIndex ?? 0;
      audioFormatIndex = effectiveSettings.AudioFormatIndex;
      audioAacEncoderIndex =
        osFamily === "windows" ? (effectiveSettings.AudioAacEncoderIndex ?? (hasQaac ? 1 : 0)) : 0;
      qaacQualityIndex = effectiveSettings.QaacQualityIndex;
      documentFormatIndex = effectiveSettings.DocumentFormatIndex;
      photoFormatIndex = effectiveSettings.PhotoFormatIndex;
      photoQualityIndex = effectiveSettings.PhotoQualityIndex;
      pngCompressionIndex = effectiveSettings.PngCompressionIndex ?? 1;
      wavBitDepthIndex = effectiveSettings.WavBitDepthIndex ?? 1;
      flacCompressionIndex = effectiveSettings.FlacCompressionIndex ?? 2;
      bitrateIndex = effectiveSettings.BitrateIndex ?? 2;
      isWebpLossless = effectiveSettings.IsWebpLossless;
      // Keep suffixes strictly disabled by default, even when migrating from older settings
      useSuffixVideo = effectiveSettings.UseSuffixVideo ?? false;
      suffixVideo = effectiveSettings.SuffixVideo?.trim() ? effectiveSettings.SuffixVideo : "_conv";
      useSuffixAudio = effectiveSettings.UseSuffixAudio ?? false;
      suffixAudio = effectiveSettings.SuffixAudio?.trim() ? effectiveSettings.SuffixAudio : "_conv";
      useSuffixDocument = effectiveSettings.UseSuffixDocument ?? false;
      suffixDocument = effectiveSettings.SuffixDocument?.trim() ? effectiveSettings.SuffixDocument : "_conv";
      useSuffixImage = effectiveSettings.UseSuffixImage ?? false;
      suffixImage = effectiveSettings.SuffixImage?.trim() ? effectiveSettings.SuffixImage : "_conv";
      sharedConcurrencyEnabled = effectiveSettings.ConverterSharedConcurrencyEnabled ?? false;
      sharedConcurrency = effectiveSettings.ConverterSharedConcurrency ?? 0;
      concurrencyVideo = effectiveSettings.ConverterConcurrencyVideo ?? 0;
      concurrencyAudio = effectiveSettings.ConverterConcurrencyAudio ?? 0;
      concurrencyDocument = effectiveSettings.ConverterConcurrencyDocument ?? 0;
      concurrencyImage = effectiveSettings.ConverterConcurrencyImage ?? 0;
      sharedSuffixEnabled = effectiveSettings.ConverterSharedSuffixEnabled ?? false;
      useSuffixShared = effectiveSettings.UseSuffixShared ?? false;
      suffixShared = effectiveSettings.SuffixShared?.trim() ? effectiveSettings.SuffixShared : "_conv";
      activeCategory = Math.min(4, Math.max(0, effectiveSettings.ConverterActiveCategory ?? 0));
      leftPane =
        effectiveSettings.ConverterLeftPane === "logs" || effectiveSettings.ConverterLeftPane === "guide"
          ? effectiveSettings.ConverterLeftPane
          : "files";
      targetDirectory = effectiveSettings.ConverterTargetDirectory ?? "";
      targetDirectoryManual = false;
      saveAlongsideOriginal = effectiveSettings.ConverterSaveAlongsideOriginal ?? false;
    });
  });

  $effect(() => {
    settingsSync.scheduleSave(buildConverterSettings());
  });

  $effect(() => {
    if (!isActive || isConverting || incomingPaths.length === 0) return;
    const batch = [...incomingPaths];
    onConsumeIncoming();
    untrack(() => {
      void addPaths(batch);
    });
  });

  function receiveProgress(event: ConversionProgressEvent) {
    if (disposed || !progressBelongsToRun(activeOperation, event)) return;
    const report = event.progress;
    const prevJobPct = activeJobProgress.get(report.JobId) ?? 0;
    const nextJobPct = Math.max(prevJobPct, report.PercentComplete);
    activeJobProgress.set(report.JobId, nextJobPct);

    let overall: number;
    if (typeof report.OverallPercent === "number" && Number.isFinite(report.OverallPercent)) {
      overall = Math.min(100, Math.max(progressPercent, report.OverallPercent));
    } else if (report.TotalJobs > 0) {
      let sum = 0;
      for (const val of activeJobProgress.values()) {
        sum += val;
      }
      overall = Math.min(100, Math.max(progressPercent, sum / report.TotalJobs));
    } else {
      overall = 0;
    }

    progressPercent = overall;
    if (isPaused) {
      currentFileKind = "paused";
      currentFileName = "";
    } else if (report.FileName) {
      currentFileKind = "file";
      currentFileName = report.FileName;
    } else {
      currentFileKind = "processing";
      currentFileName = "";
    }
    const filePart = report.FileName ? ` (${report.FileName})` : "";
    statusText = t("converter.jobProgress", {
      done: report.CompletedJobs,
      total: report.TotalJobs,
      pct: Math.round(nextJobPct),
      file: filePart,
    });

    let nextStatuses = fileStatuses;
    if (report.InputFilePath) {
      const pathKey = key(report.InputFilePath);
      const current = fileStatuses[pathKey];
      if (!current || current.state === "pending" || current.state === "running") {
        nextStatuses = {
          ...fileStatuses,
          [pathKey]: {
            state: "running",
            percent: Math.min(100, Math.max(0, nextJobPct)),
          },
        };
        fileStatuses = nextStatuses;
      }
    }

    if (!isPaused) {
      const weightedPct =
        runPaths.size > 0
          ? computeWeightedBatchProgress(runPaths, runWeights, nextStatuses)
          : overall;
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
      subscribe: events.onConversionProgress,
      handler: receiveProgress,
      isDisposed: () => disposed,
      onReady: () => {
        progressReady = true;
      },
      onError: (error) => {
        scanError = t("converter.scanError", { error: String(error) });
      },
    });

    return () => {
      disposed = true;
      if (typeof window !== "undefined") {
        window.removeEventListener("beforeunload", flushPendingSettings);
      }
      settingsSync.dispose();
      stopProgress();
      activeJobProgress.clear();
      runPaths.clear();
      runWeights.clear();
      if (activeOperation) {
        cancelOperationBestEffort(() => api.cancelOperation("converter"), "Converter unmount");
      }
    };
  });

  let presentCategories = $derived(new Set(files.map((f) => f.category)));

  function resolveEffectiveOutputDir(file: ScannedFileEntry): string {
    const fileKey = normalizePathKey(file.path, osFamily);
    const fileDir = fileOutputDirs[fileKey]?.trim();
    if (fileDir) return fileDir;

    const catDir = categoryOutputDirs[file.category]?.trim();
    if (catDir) return catDir;

    if (saveAlongsideOriginal) {
      return parentDirectoryOf(file.path) || targetDirectory.trim();
    }
    return targetDirectory.trim();
  }

  let planOutputState = $derived.by<{
    items: CategorySummaryItem[];
    showPaths: boolean;
  }>(() => {
    if (files.length === 0) return { items: [], showPaths: false };
    const order: FileCategory[] = [];
    const grouped = new Map<FileCategory, ScannedFileEntry[]>();
    for (const f of files) {
      let bucket = grouped.get(f.category);
      if (!bucket) {
        bucket = [];
        grouped.set(f.category, bucket);
        order.push(f.category);
      }
      bucket.push(f);
    }

    const formatForCategory = (cat: FileCategory): string => {
      switch (cat) {
        case "Video":
          return VIDEO_LABELS[videoFormatIndex] ?? "MKV";
        case "Audio":
          return AUDIO_LABELS[audioFormatIndex] ?? "AAC";
        case "Document":
          return DOC_LABELS[documentFormatIndex] ?? "PDF";
        case "Image":
          return PHOTO_LABELS[photoFormatIndex] ?? "PNG";
      }
    };

    const items: CategorySummaryItem[] = [];
    const globalUniqueDirs = new Set<string>();
    const baseDirNorm = targetDirectory.trim()
      ? normalizePathKey(targetDirectory.trim(), osFamily)
      : "";
    let hasPerCategoryMixed = false;
    let hasOverrideDifferentFromBase = false;

    for (const key of order) {
      const cat = CATEGORIES.find((c) => c.key === key);
      const catFiles = grouped.get(key) ?? [];
      if (!cat || catFiles.length === 0) continue;

      const uniqueDirCounts = new Map<string, { path: string; count: number }>();
      for (const file of catFiles) {
        const resolved = resolveEffectiveOutputDir(file);
        if (resolved) {
          const norm = normalizePathKey(resolved, osFamily);
          const entry = uniqueDirCounts.get(norm);
          if (entry) {
            entry.count += 1;
          } else {
            uniqueDirCounts.set(norm, { path: resolved, count: 1 });
          }
          globalUniqueDirs.add(norm);

          const fileKey = normalizePathKey(file.path, osFamily);
          const hasExplicitCustom =
            Boolean(fileOutputDirs[fileKey]?.trim()) || Boolean(categoryOutputDirs[cat.key]?.trim());
          if (hasExplicitCustom && (!baseDirNorm || norm !== baseDirNorm)) {
            hasOverrideDifferentFromBase = true;
          }
        }
      }

      const customCatDir = categoryOutputDirs[cat.key]?.trim();
      const dirStats = Array.from(uniqueDirCounts.values());
      if (dirStats.length > 1) {
        hasPerCategoryMixed = true;
      }

      const outputPathLines: CategoryPathLine[] = dirStats.map((entry) => ({
        path: entry.path,
        count: entry.count,
        showCount: dirStats.length > 1,
      }));
      const dirs = dirStats.map((d) => d.path);
      let outputPathLabel: string | null = null;
      let outputPathTitle: string | null = null;
      let openablePath: string | null = null;
      if (dirs.length === 1) {
        outputPathLabel = dirs[0];
        outputPathTitle = dirs[0];
        openablePath = dirs[0];
      } else if (dirs.length > 1) {
        outputPathLabel =
          saveAlongsideOriginal && !customCatDir
            ? t("converter.originalFoldersCount", { count: dirs.length })
            : t("converter.severalFoldersCount", { count: dirs.length });
        outputPathTitle = dirs.join("\n");
        openablePath = dirs[0] ?? null;
      }

      items.push({
        idx: cat.idx,
        key: cat.key,
        label: cat.label,
        icon: cat.icon,
        count: catFiles.length,
        targetFormat: formatForCategory(cat.key),
        outputPathLines,
        outputPathLabel,
        outputPathTitle,
        hasCustomPath: Boolean(customCatDir),
        openablePath,
      });
    }

    const showPaths =
      hasPerCategoryMixed || globalUniqueDirs.size > 1 || hasOverrideDifferentFromBase;
    return { items, showPaths };
  });

  let queueSummary = $derived(planOutputState.items);
  let showPlanOutputPaths = $derived(planOutputState.showPaths);

  let canStartConversion = $derived(
    progressReady && !disabled && files.length > 0 && files.every((file) => Boolean(resolveEffectiveOutputDir(file))),
  );
  let openableBottomFolder = $derived(
    saveAlongsideOriginal
      ? (files[0] ? parentDirectoryOf(files[0].path) : "") || targetDirectory.trim()
      : targetDirectory.trim(),
  );

  let totalBytes = $derived(files.reduce((sum, item) => sum + item.sizeBytes, 0));
  let formattedTotalSize = $derived(formatBytesLocalized(totalBytes));

  let queueCounts = $derived(
    computeQueueStatusCounts(
      files.map((f) => f.path),
      fileStatuses,
      key,
    ),
  );
  let failedMessages = $derived.by(() => {
    const msgs: string[] = [];
    for (const f of files) {
      const st = fileStatuses[key(f.path)];
      if (st?.state === "error") {
        msgs.push(`${f.name}: ${st.errorMessage || t("converter.unknownError")}`);
      }
    }
    if (msgs.length === 0) {
      for (const r of results) {
        if (!r.IsSuccess) {
          msgs.push(r.ErrorMessage || t("converter.unknownError"));
        }
      }
    }
    return msgs;
  });
  let allErrors = $derived(scanError ? [scanError, ...failedMessages] : failedMessages);
  const STATUS_LABELS = {
    paused: "common.statusPaused",
    running: "common.statusRunning",
    error: "common.statusError",
    success: "common.statusDone",
    ready: "common.statusReady",
    idle: "common.statusIdle",
  } as const;

  let summaryStatus = $derived.by(() => {
    const kind = resolveQueueSummaryKind({
      running: isConverting,
      paused: isPaused,
      hasErrors: allErrors.length > 0,
      counts: queueCounts,
    });
    return { label: t(STATUS_LABELS[kind]), kind };
  });

  async function addPaths(rawPaths: string[]) {
    if (isConverting || rawPaths.length === 0) return;
    scanError = "";
    scanning++;
    const task = scanTail.then(async () => {
      try {
        const scanned = await api.scanPathsForFiles(rawPaths);
        if (disposed) return;
        const wasEmpty = files.length === 0;
        const merged = mergeScannedQueue(files, scanned, osFamily);
        files = merged.files;
        if (leftPane !== "files" && merged.files.length > 0) {
          leftPane = "files";
        }

        if (files.length > 0 && activeCategory < 4) {
          const firstCat = files[0].category;
          const matched = CATEGORIES.find((c) => c.key === firstCat);
          if (matched && !presentCategories.has(CATEGORIES[activeCategory].key)) {
            selectCategory(matched.idx);
          } else if (wasEmpty && matched) {
            selectCategory(matched.idx);
          }
        }

        const autoDir = resolveAutoOutputDirectory({
          firstFilePath: files[0]?.path,
          currentOutputDir: targetDirectory,
          manualOutputDir: targetDirectoryManual,
          wasEmpty,
        });
        if (autoDir) targetDirectory = autoDir;
        statusText = files.length > 0 ? t("statusCard.inQueue", { count: files.length }) : "";
      } catch (err) {
        if (!disposed) {
          scanError = t("converter.scanError", { error: String(err) });
          statusText = scanError;
        }
      } finally {
        if (!disposed) scanning--;
      }
    });
    scanTail = task;
    await task;
  }

  async function pickFiles() {
    try {
      await addPaths(await pickFilesDialog());
    } catch (err) {
      if (!disposed) scanError = t("converter.scanError", { error: String(err) });
    }
  }

  async function pickFolder() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder) await addPaths([folder]);
    } catch (err) {
      if (!disposed) scanError = t("converter.scanError", { error: String(err) });
    }
  }

  async function pickOutDir() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder && !disposed) {
        targetDirectory = folder;
        targetDirectoryManual = true;
      }
    } catch (err) {
      if (!disposed) scanError = t("converter.scanError", { error: String(err) });
    }
  }

  async function setCategoryOutputDir(category: FileCategory) {
    if (disabled) return;
    try {
      const folder = await pickDirectoryDialog();
      if (folder && !disposed) {
        categoryOutputDirs = { ...categoryOutputDirs, [category]: folder };
      }
    } catch (err) {
      if (!disposed) scanError = t("converter.scanError", { error: String(err) });
    }
  }

  function clearCategoryOutputDir(category: FileCategory) {
    if (disabled || !(category in categoryOutputDirs)) return;
    const next = { ...categoryOutputDirs };
    delete next[category];
    categoryOutputDirs = next;
  }

  async function setFilesOutputDir(paths: string[]) {
    if (disabled || paths.length === 0) return;
    try {
      const folder = await pickDirectoryDialog();
      if (!folder || disposed) return;
      const next = { ...fileOutputDirs };
      for (const path of paths) {
        next[key(path)] = folder;
      }
      fileOutputDirs = next;
    } catch (err) {
      if (!disposed) scanError = t("converter.scanError", { error: String(err) });
    }
  }

  function clearFilesOutputDir(paths: string[]) {
    if (disabled || paths.length === 0) return;
    const next = { ...fileOutputDirs };
    let changed = false;
    for (const path of paths) {
      const pathKey = key(path);
      if (pathKey in next) {
        delete next[pathKey];
        changed = true;
      }
    }
    if (changed) {
      fileOutputDirs = next;
    }
  }

  function removeQueuePaths(paths: string[]) {
    if (disabled || paths.length === 0) return;
    const removedKeys = new Set(paths.map(key));
    files = files.filter((f) => !removedKeys.has(key(f.path)));
    selectedFilePaths = selectedFilePaths.filter((p) => !removedKeys.has(key(p)));

    const nextStatuses: Record<string, FileQueueStatus> = {};
    for (const [k, v] of Object.entries(fileStatuses)) {
      if (!removedKeys.has(k)) nextStatuses[k] = v;
    }
    fileStatuses = nextStatuses;

    const nextFileDirs: Record<string, string> = {};
    for (const [k, v] of Object.entries(fileOutputDirs)) {
      if (!removedKeys.has(k)) nextFileDirs[k] = v;
    }
    fileOutputDirs = nextFileDirs;

    if (files.length === 0) {
      clearQueueState();
      return;
    }

    // Prune custom output directories for categories no longer in the queue
    const aliveCats = new Set(files.map((f) => f.category));
    const nextCatDirs: Partial<Record<FileCategory, string>> = {};
    for (const [k, v] of Object.entries(categoryOutputDirs) as [FileCategory, string][]) {
      if (aliveCats.has(k)) nextCatDirs[k] = v;
    }
    categoryOutputDirs = nextCatDirs;

    if (activeCategory < 4 && !aliveCats.has(CATEGORIES[activeCategory].key)) {
      const matched = CATEGORIES.find((c) => c.key === files[0].category);
      if (matched) selectCategory(matched.idx);
    }
  }

  function removeCategory(category: FileCategory) {
    if (disabled) return;
    const paths = files.filter((f) => f.category === category).map((f) => f.path);
    removeQueuePaths(paths);
  }

  function clearQueueState() {
    if (disabled) return;
    files = [];
    results = [];
    fileStatuses = {};
    categoryOutputDirs = {};
    fileOutputDirs = {};
    selectedFilePaths = [];
    scanError = "";
    targetDirectory = "";
    targetDirectoryManual = false;
    activeJobProgress.clear();
    runClock.reset();
    runPaths.clear();
    runWeights.clear();
    progressPercent = 0;
    currentFileKind = "idle";
    currentFileName = "";
    statusText = "";
    etaText = "--";
  }

  function reorderQueue(fromPath: string, toPath: string) {
    if (disabled) return;
    const next = reorderQueueByPath(files, (item) => item.path, fromPath, toPath);
    if (next) files = next;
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
          currentFileKind = "processing";
          currentFileName = "";
        }
      },
      clock: runClock,
      pauseOp: () => api.pauseOperation("converter"),
      resumeOp: () => api.resumeOperation("converter"),
      cancelOp: () => api.cancelOperation("converter"),
      onError: (err) => {
        scanError = String(err);
        statusText = t("converter.stoppedStatus", { msg: scanError });
      },
    });
    if (!accepted && action === "cancel") cancelRequested = false;
  }

  async function runConversion(targetPaths: string[], isSingle = false) {
    if (targetPaths.length === 0 || isConverting || scanning > 0 || !progressReady) return;
    const targetEntries = targetPaths
      .map((p) => files.find((f) => f.path === p))
      .filter((item): item is ScannedFileEntry => Boolean(item));
    const hasAllDirs =
      targetEntries.length === targetPaths.length
        ? targetEntries.every((item) => Boolean(resolveEffectiveOutputDir(item)))
        : Boolean(saveAlongsideOriginal || targetDirectory.trim());
    if (!hasAllDirs) return;
    await settingsSync.persistNow(buildConverterSettings());

    const operationId = crypto.randomUUID();
    activeOperation = operationId;
    isPaused = false;
    cancelling = false;
    cancelRequested = false;
    scanError = "";
    progressPercent = 0;
    activeJobProgress.clear();
    if (!isSingle) {
      results = [];
    }
    const nextStatuses: Record<string, FileQueueStatus> = isSingle ? { ...fileStatuses } : {};
    for (const p of targetPaths) {
      nextStatuses[key(p)] = { state: "pending", percent: 0 };
    }
    fileStatuses = nextStatuses;

    runPaths = new Set(targetPaths.map(key));
    const sizeByKey = new Map(
      files.map((file) => [key(file.path), file.sizeBytes > 0 ? file.sizeBytes : 1]),
    );
    runWeights = new Map(targetPaths.map((p) => [key(p), sizeByKey.get(key(p)) ?? 1]));

    etaText = "--";
    currentFileKind = "preparing";
    currentFileName = "";
    statusText = `0 / ${targetPaths.length}`;
    runClock.start();

    const effSuffixFor = (enabled: boolean, raw: string) => {
      if (sharedSuffixEnabled) {
        return useSuffixShared ? suffixShared.trim() : "";
      }
      return enabled ? raw.trim() : "";
    };
    const effOverwriteFor = (enabled: boolean) => !(sharedSuffixEnabled ? useSuffixShared : enabled);
    const effConcFor = (individual: number) =>
      sharedConcurrencyEnabled ? sharedConcurrency : individual;

    const categoryDirsPayload: Partial<Record<FileCategory, string>> = {};
    for (const [cat, dir] of Object.entries(categoryOutputDirs) as [FileCategory, string][]) {
      const trimmed = dir?.trim();
      if (trimmed) categoryDirsPayload[cat] = trimmed;
    }

    const fileDirsPayload: Record<string, string> = {};
    for (const p of targetPaths) {
      const key = normalizePathKey(p, osFamily);
      const custom = fileOutputDirs[key]?.trim();
      if (custom) {
        fileDirsPayload[p] = custom;
      }
    }

    const options: ConversionOptions = {
      TargetDirectory: targetDirectory.trim(),
      VideoFormatIndex: videoFormatIndex,
      VideoAudioCopyIndex: videoAudioCopyIndex,
      VideoAudioFormatIndex: videoAudioFormatIndex,
      VideoSubtitleModeIndex: videoSubtitleModeIndex,
      VideoSubtitleFormatIndex: videoSubtitleFormatIndex,
      AudioFormatIndex: audioFormatIndex,
      AudioAacEncoderIndex: osFamily === "windows" ? audioAacEncoderIndex : 0,
      QaacQualityIndex: qaacQualityIndex,
      DocumentFormatIndex: documentFormatIndex,
      PhotoFormatIndex: photoFormatIndex,
      PhotoQualityIndex: photoQualityIndex,
      PngCompressionIndex: pngCompressionIndex,
      WavBitDepthIndex: wavBitDepthIndex,
      FlacCompressionIndex: flacCompressionIndex,
      BitrateIndex: bitrateIndex,
      IsWebpLossless: isWebpLossless,
      OverwriteVideo: effOverwriteFor(useSuffixVideo),
      SuffixVideo: effSuffixFor(useSuffixVideo, suffixVideo),
      OverwriteAudio: effOverwriteFor(useSuffixAudio),
      SuffixAudio: effSuffixFor(useSuffixAudio, suffixAudio),
      OverwriteDocument: effOverwriteFor(useSuffixDocument),
      SuffixDocument: effSuffixFor(useSuffixDocument, suffixDocument),
      OverwriteImage: effOverwriteFor(useSuffixImage),
      SuffixImage: effSuffixFor(useSuffixImage, suffixImage),
      ConcurrencyVideo: effConcFor(concurrencyVideo),
      ConcurrencyAudio: effConcFor(concurrencyAudio),
      ConcurrencyDocument: effConcFor(concurrencyDocument),
      ConcurrencyImage: effConcFor(concurrencyImage),
      SaveAlongsideOriginal: saveAlongsideOriginal,
      CategoryTargetDirectories: categoryDirsPayload,
      FileTargetDirectories: fileDirsPayload,
    };

    try {
      const list = await api.startConversion(targetPaths, options, operationId);
      if (disposed || activeOperation !== operationId) return;
      const updatedStatuses: Record<string, FileQueueStatus> = { ...fileStatuses };
      list.forEach((res, idx) => {
        const raw = res.InputFilePath ?? targetPaths[idx] ?? "";
        const pathKey = raw ? key(raw) : "";
        if (!pathKey) return;
        updatedStatuses[pathKey] = {
          state: res.IsSuccess ? "success" : "error",
          percent: 100,
          outputPath: res.OutputFilePath,
          errorMessage: res.ErrorMessage,
        };
      });
      fileStatuses = updatedStatuses;

      if (isSingle) {
        const replaced = new Set(
          list.map((r) => (r.InputFilePath ? key(r.InputFilePath) : "")).filter(Boolean),
        );
        results = [
          ...results.filter((r) => !r.InputFilePath || !replaced.has(key(r.InputFilePath))),
          ...list,
        ];
      } else {
        results = list;
      }

      const wasCancelled = cancelling || cancelRequested;
      const errCnt = list.filter((r) => !r.IsSuccess).length;
      if (wasCancelled) {
        currentFileKind = "cancelled";
        currentFileName = "";
        statusText = t("converter.stoppedByUser");
        etaText = "--";
      } else {
        progressPercent = 100;
        currentFileKind = errCnt > 0 ? "doneWithErrors" : "done";
        currentFileName = "";
        statusText =
          errCnt > 0
            ? t("converter.doneWithErrors", { total: list.length, errors: errCnt })
            : t("converter.doneOk", { total: list.length });
        etaText = runClock.formatElapsedText();
      }
    } catch (err) {
      if (!disposed) {
        etaText = "--";
        const msg = String(err);
        const isCancelled = isOperationCancelledError(err, cancelling || cancelRequested);
        const cancelledStatuses: Record<string, FileQueueStatus> = { ...fileStatuses };
        for (const p of targetPaths) {
          const pathKey = key(p);
          if (
            cancelledStatuses[pathKey]?.state === "pending" ||
            cancelledStatuses[pathKey]?.state === "running"
          ) {
            if (isCancelled) {
              delete cancelledStatuses[pathKey];
            } else {
              cancelledStatuses[pathKey] = { state: "error", errorMessage: msg };
            }
          }
        }
        fileStatuses = cancelledStatuses;
        if (!isCancelled) {
          scanError = msg;
        }
        statusText = isCancelled ? t("converter.stoppedByUser") : t("converter.stoppedStatus", { msg });
        currentFileKind = isCancelled ? "cancelled" : "failed";
        currentFileName = "";
      }
    } finally {
      if (!disposed && activeOperation === operationId) {
        activeOperation = null;
        isPaused = false;
        cancelling = false;
        cancelRequested = false;
        controlling = false;
        activeJobProgress.clear();
        runPaths.clear();
        runWeights.clear();
        runClock.reset();
      }
    }
  }

  function handlePaste(event: ClipboardEvent) {
    if (!isActive || disabled || isTextInputTarget(event.target)) return;
    const lines = parseClipboardPaths(event.clipboardData?.getData("text"));
    if (lines.length > 0) void addPaths(lines);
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
        <h2>{t("converter.title")}</h2>
      </div>

      <div class="header-actions">
        <div class="segmented pane-segmented" use:slidingPill={leftPane}>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={leftPane === "files"}
            title={t("converter.tabFiles")}
            aria-label={t("converter.tabFiles")}
            onclick={() => selectLeftPane("files")}
          >
            <SvgIcon name="List" size={18} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={leftPane === "logs"}
            title={t("converter.tabLogs")}
            aria-label={t("converter.tabLogs")}
            onclick={() => selectLeftPane("logs")}
          >
            <SvgIcon name="Logs" size={18} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={leftPane === "guide"}
            title={t("common.tabGuide")}
            aria-label={t("common.tabGuide")}
            onclick={() => selectLeftPane("guide")}
          >
            <SvgIcon name="Guide" size={18} strokeWidth={2.5} />
          </button>
        </div>
      </div>
    </header>

    <div class="work-area">
      {#key leftPane}
        <div class="sub-pane-enter">
          {#if leftPane === "files"}
            <FileQueue
              {files}
              {fileStatuses}
              {fileOutputDirs}
              bind:selectedPaths={selectedFilePaths}
              {osFamily}
              {disabled}
              shortcutsActive={isActive && leftPane === "files"}
              onPickFiles={pickFiles}
              onPickFolder={pickFolder}
              onClearQueue={clearQueueState}
              onReorder={reorderQueue}
              onRemove={(path) => removeQueuePaths([path])}
              onRemoveMany={removeQueuePaths}
              onConvertSingle={(item) => runConversion([item.path], true)}
              onConvertSelected={(items) =>
                runConversion(
                  items.map((item) => item.path),
                  true,
                )
              }
              onSetFilesOutputDir={setFilesOutputDir}
              onClearFilesOutputDir={clearFilesOutputDir}
            />
          {:else if leftPane === "logs"}
            <ToolLogsPanel
              {logs}
              source="Converter"
              compact={true}
              emptyText={t("converter.logsEmpty")}
            />
          {:else}
            <ToolGuidePanel
              loadRu={() => import("../content/converter-guide.ru.md?raw")}
              loadEn={() => import("../content/converter-guide.en.md?raw")}
            />
          {/if}
        </div>
      {/key}
    </div>

    <div class="bottom-bar panel">
      <div class="dir-line">
        <PathProgressField
          id="converter-target-dir"
          ariaLabel={t("converter.outDirAria")}
          bind:value={targetDirectory}
          displayValueOverride={saveAlongsideOriginal ? t("converter.alongsideOverride") : undefined}
          placeholder={t("converter.outDirPlaceholder")}
          disabled={disabled || saveAlongsideOriginal}
          active={isConverting || scanning > 0}
          indeterminate={scanning > 0}
          progress={progressPercent}
          statusText={scanning > 0 ? t("common.scanning") : isPaused ? t("common.statusPaused") : statusText}
          oninput={() => {
            targetDirectoryManual = Boolean(targetDirectory.trim());
          }}
        />
        <button
          class="btn"
          disabled={disabled || saveAlongsideOriginal}
          title={saveAlongsideOriginal ? t("converter.alongsideDisableHint") : undefined}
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

        {#if isConverting}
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
        {:else}
          <button
            class="btn btn-lg btn-primary action-main"
            disabled={!canStartConversion}
            onclick={() => runConversion(files.map((f) => f.path))}
          >
            {t("converter.start")}
          </button>
        {/if}
      </div>
    </div>
  </section>

  <!-- ===== RIGHT COLUMN (35%) ===== -->
  <aside class="right-col">
    <div class="cat-switcher-wrap">
      <div class="segmented cat-segmented" use:slidingPill={activeCategory}>
        {#each CATEGORIES as cat (cat.idx)}
          {@const hasType = files.length === 0 || presentCategories.has(cat.key)}
          <button
            class="seg-btn accent-active"
            class:active={activeCategory === cat.idx}
            class:muted-cat={!hasType}
            title={cat.label}
            onclick={() => selectCategory(cat.idx)}
          >
            <SvgIcon name={cat.icon} size={17} strokeWidth={2.45} />
            <span>{cat.label}</span>
          </button>
        {/each}
        <button
          type="button"
          class="seg-btn accent-active cat-settings-btn"
          class:active={activeCategory === 4}
          title={t("converter.generalSettings")}
          aria-label={t("converter.generalSettings")}
          onclick={() => selectCategory(4)}
        >
          <SvgIcon name="Settings" size={17} strokeWidth={2.45} />
        </button>
      </div>
    </div>

    <div class="right-cards-scroll scroll-area">
      <div class="settings-panel panel">
        <ConverterSettingsPanel
          {activeCategory}
          {hasQaac}
          {osFamily}
          {disabled}
          bind:videoFormatIndex
          bind:videoAudioCopyIndex
          bind:videoAudioFormatIndex
          bind:videoSubtitleModeIndex
          bind:videoSubtitleFormatIndex
          bind:audioFormatIndex
          bind:audioAacEncoderIndex
          bind:qaacQualityIndex
          bind:documentFormatIndex
          bind:photoFormatIndex
          bind:photoQualityIndex
          bind:pngCompressionIndex
          bind:wavBitDepthIndex
          bind:flacCompressionIndex
          bind:bitrateIndex
          bind:isWebpLossless
          bind:sharedConcurrencyEnabled
          bind:sharedConcurrency
          bind:concurrencyVideo
          bind:concurrencyAudio
          bind:concurrencyDocument
          bind:concurrencyImage
          bind:sharedSuffixEnabled
          bind:useSuffixShared
          bind:suffixShared
          bind:useSuffixVideo
          bind:suffixVideo
          bind:useSuffixAudio
          bind:suffixAudio
          bind:useSuffixDocument
          bind:suffixDocument
          bind:useSuffixImage
          bind:suffixImage
          bind:saveAlongsideOriginal
        />
      </div>

      {#if queueSummary.length > 0}
        <ConverterPlanCard
          {queueSummary}
          {activeCategory}
          showOutputPaths={showPlanOutputPaths}
          {disabled}
          onSelectCategory={selectCategory}
          onRemoveCategory={removeCategory}
          onSetCategoryOutputDir={setCategoryOutputDir}
          onClearCategoryOutputDir={clearCategoryOutputDir}
        />
      {/if}
    </div>

    <ToolStatusCard
      statusKind={summaryStatus.kind}
      statusLabel={summaryStatus.label}
      caption={currentFileTitle === summaryStatus.label
        ? files.length > 0
          ? t("statusCard.inQueue", { count: files.length })
          : t("converter.addFiles")
        : currentFileTitle}
      {progressPercent}
      isRunning={isConverting}
      counts={queueCounts}
      sizeText={formattedTotalSize}
      timeText={isConverting || etaText !== "--" ? etaText : ""}
      errorMessages={allErrors}
      onOpenLogs={() => selectLeftPane("logs")}
    />
  </aside>
</div>

<style>
  .cat-segmented .cat-settings-btn {
    flex: 0 0 30px;
    width: 30px;
    padding: 0;
  }

  .muted-cat {
    opacity: 0.48;
  }
</style>
