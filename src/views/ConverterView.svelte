<script lang="ts">
  import { mergeSettingsDraft } from "../lib/settingsDraft";
  import { onMount } from "svelte";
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
  import { api, events, normalizePathKey, pickDirectoryDialog, pickFilesDialog, subscribeSafe } from "../lib/ipc";
  import { formatQueueMbLocalized, t } from "../lib/i18n/index.svelte";
  import { moveArrayItem } from "../lib/motion";
  import { slidingPill } from "../lib/slidingPill";
  import type {
    AppSettings,
    ConversionOptions,
    ConversionProgress,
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

  let files = $state<ScannedFileEntry[]>([]);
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
  let syncedSettings = false;
  let previousSettings: AppSettings | null = null;
  let lastSavedSig = "";
  let autoSaveTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingSettingsToSave: AppSettings | null = null;

  let isConverting = $state(false);
  let isPaused = $state(false);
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
  let currentFilePercent = $state("");
  let statusText = $state("");
  let etaText = $state("--");
  let scanError = $state("");
  let results = $state<ConversionResult[]>([]);
  let fileStatuses = $state<Record<string, FileQueueStatus>>({});
  let copiedErrors = $state(false);
  let activeJobProgress = new Map<string, number>();
  let startedAtMs = 0;
  let pauseStartedAtMs = 0;

  function selectCategory(nextIdx: number) {
    activeCategory = nextIdx;
  }

  function selectLeftPane(nextPane: "files" | "logs" | "guide") {
    leftPane = nextPane;
  }

  function parentDirectoryOf(filePath: string): string {
    const slash = Math.max(filePath.lastIndexOf("\\"), filePath.lastIndexOf("/"));
    if (slash < 0) return "";
    if (slash === 0) return filePath.slice(0, 1);
    if (slash === 2 && filePath[1] === ":") return filePath.slice(0, 3);
    return filePath.slice(0, slash);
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
    if (settings !== previousSettings) {
      const effectiveSettings = mergeSettingsDraft(previousSettings, settings, buildConverterSettings());
      if (autoSaveTimer !== null) {
        clearTimeout(autoSaveTimer);
        autoSaveTimer = null;
      }
      pendingSettingsToSave = null;
      previousSettings = settings;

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
      syncedSettings = true;
      lastSavedSig = JSON.stringify(settings);
    }
  });

  $effect(() => {
    if (!syncedSettings) return;
    const next = buildConverterSettings();
    const sig = JSON.stringify(next);
    if (sig === lastSavedSig) return;
    pendingSettingsToSave = next;
    if (autoSaveTimer !== null) clearTimeout(autoSaveTimer);
    autoSaveTimer = setTimeout(() => {
      autoSaveTimer = null;
      pendingSettingsToSave = null;
      lastSavedSig = sig;
      api.saveSettings(next).then(([saved]) => onSettingsChanged(saved)).catch((err) => { statusText = t("converter.saveSettingsError", { error: String(err) }); lastSavedSig = ""; });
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
    void api.saveSettings(toSave).then(([saved]) => onSettingsChanged(saved)).catch(() => { lastSavedSig = ""; });
  }

  $effect(() => {
    if (isActive && incomingPaths.length > 0) {
      const batch = [...incomingPaths];
      onConsumeIncoming();
      addPaths(batch);
    }
  });

  onMount(() => {
    if (typeof window !== "undefined") {
      window.addEventListener("beforeunload", flushPendingSettings);
    }
    const unProg = subscribeSafe(events.onConversionProgress, (report: ConversionProgress) => {
      if (!isConverting) return;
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
      currentFilePercent = `${Math.round(nextJobPct)}%`;
      const filePart = report.FileName ? ` (${report.FileName})` : "";
      statusText = t("converter.jobProgress", {
        done: report.CompletedJobs,
        total: report.TotalJobs,
        pct: Math.round(nextJobPct),
        file: filePart,
      });

      if (report.InputFilePath) {
        const key = normalizePathKey(report.InputFilePath, osFamily);
        const current = fileStatuses[key];
        if (!current || current.state === "pending" || current.state === "running") {
          fileStatuses = {
            ...fileStatuses,
            [key]: {
              state: "running",
              percent: nextJobPct,
            },
          };
        }
      }

      if (overall > 1 && startedAtMs > 0) {
        const elapsed = (Date.now() - startedAtMs) / 1000;
        const remaining = Math.max(0, (elapsed / overall) * 100 - elapsed);
        etaText = formatEta(remaining);
      }
    });

    return () => {
      if (typeof window !== "undefined") {
        window.removeEventListener("beforeunload", flushPendingSettings);
      }
      flushPendingSettings();
      unProg();
    };
  });

  let presentCategories = $derived(new Set(files.map((f) => f.category)));
  let summaryFormatLabel = $derived.by(() => {
    const active =
      activeCategory === 0
        ? (VIDEO_LABELS[videoFormatIndex] ?? "MKV")
        : activeCategory === 1
          ? (AUDIO_LABELS[audioFormatIndex] ?? "AAC")
          : activeCategory === 2
            ? (DOC_LABELS[documentFormatIndex] ?? "PDF")
            : activeCategory === 3
              ? (PHOTO_LABELS[photoFormatIndex] ?? "PNG")
              : "—";
    if (planOutputState.items.length === 0) return active;
    return planOutputState.items.map((item) => item.targetFormat).join(" · ");
  });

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
    files.length > 0 && files.every((file) => Boolean(resolveEffectiveOutputDir(file))),
  );
  let openableBottomFolder = $derived(
    saveAlongsideOriginal
      ? (files[0] ? parentDirectoryOf(files[0].path) : "") || targetDirectory.trim()
      : targetDirectory.trim(),
  );

  let totalBytes = $derived(files.reduce((sum, item) => sum + item.sizeBytes, 0));
  let formattedTotalSize = $derived(formatQueueMbLocalized(totalBytes));

  let completedInQueue = $derived(
    files.filter((f) => {
      const st = fileStatuses[normalizePathKey(f.path, osFamily)]?.state;
      return st === "success" || st === "error";
    }).length,
  );
  let successCount = $derived(
    files.filter((f) => fileStatuses[normalizePathKey(f.path, osFamily)]?.state === "success").length,
  );
  let errorCount = $derived(
    files.filter((f) => fileStatuses[normalizePathKey(f.path, osFamily)]?.state === "error").length,
  );
  let failedMessages = $derived.by(() => {
    const msgs: string[] = [];
    for (const f of files) {
      const st = fileStatuses[normalizePathKey(f.path, osFamily)];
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
  let summaryStatus = $derived.by(() => {
    if (isConverting && isPaused) return { label: t("common.pause"), kind: "paused" as const };
    if (isConverting) return { label: t("converter.inProgress"), kind: "running" as const };
    if (allErrors.length > 0) return { label: t("converter.withErrors"), kind: "error" as const };
    if (results.length > 0 && errorCount === 0) return { label: t("common.ready"), kind: "success" as const };
    return { label: t("common.idle"), kind: "idle" as const };
  });

  async function addPaths(rawPaths: string[]) {
    if (rawPaths.length === 0) return;
    scanError = "";
    const wasEmpty = files.length === 0;
    try {
      const scanned = await api.scanPathsForFiles(rawPaths);
      const existing = new Set(files.map((f) => normalizePathKey(f.path, osFamily)));
      const merged = [...files];
      for (const item of scanned) {
        const key = normalizePathKey(item.path, osFamily);
        if (!existing.has(key)) {
          merged.push(item);
          existing.add(key);
        }
      }
      files = merged;

      if (files.length > 0 && activeCategory < 4) {
        const firstCat = files[0].category;
        const matched = CATEGORIES.find((c) => c.key === firstCat);
        if (matched && !presentCategories.has(CATEGORIES[activeCategory].key)) {
          selectCategory(matched.idx);
        } else if (merged.length === scanned.length && matched) {
          selectCategory(matched.idx);
        }
      }

      if (files.length > 0 && ((wasEmpty && !targetDirectoryManual) || !targetDirectory.trim())) {
        const autoDir = parentDirectoryOf(files[0].path);
        if (autoDir) targetDirectory = autoDir;
      }
      statusText = t("converter.inQueueCount", { count: files.length });
    } catch (err) {
      scanError = t("converter.scanError", { error: String(err) });
      statusText = scanError;
    }
  }

  async function pickFiles() {
    const picked = await pickFilesDialog();
    await addPaths(picked);
  }

  async function pickFolder() {
    const folder = await pickDirectoryDialog();
    if (folder) await addPaths([folder]);
  }

  async function pickOutDir() {
    const folder = await pickDirectoryDialog();
    if (folder) {
      targetDirectory = folder;
      targetDirectoryManual = true;
    }
  }

  function resetCategorySettings() {
    videoFormatIndex = 0;
    videoAudioCopyIndex = 0;
    videoAudioFormatIndex = 0;
    videoSubtitleModeIndex = 0;
    videoSubtitleFormatIndex = 0;
    audioFormatIndex = 0;
    audioAacEncoderIndex = osFamily === "windows" && hasQaac ? 1 : 0;
    qaacQualityIndex = 2;
    documentFormatIndex = 0;
    photoFormatIndex = 0;
    photoQualityIndex = 1;
    pngCompressionIndex = 1;
    wavBitDepthIndex = 1;
    flacCompressionIndex = 2;
    bitrateIndex = 2;
    isWebpLossless = false;
    useSuffixVideo = false;
    suffixVideo = "_conv";
    useSuffixAudio = false;
    suffixAudio = "_conv";
    useSuffixDocument = false;
    suffixDocument = "_conv";
    useSuffixImage = false;
    suffixImage = "_conv";
    sharedConcurrencyEnabled = false;
    sharedConcurrency = 0;
    concurrencyVideo = 0;
    concurrencyAudio = 0;
    concurrencyDocument = 0;
    concurrencyImage = 0;
    sharedSuffixEnabled = false;
    useSuffixShared = false;
    suffixShared = "_conv";
    saveAlongsideOriginal = false;
  }

  async function setCategoryOutputDir(category: FileCategory) {
    if (isConverting) return;
    const folder = await pickDirectoryDialog();
    if (folder) {
      categoryOutputDirs = { ...categoryOutputDirs, [category]: folder };
    }
  }

  function clearCategoryOutputDir(category: FileCategory) {
    if (isConverting || !(category in categoryOutputDirs)) return;
    const next = { ...categoryOutputDirs };
    delete next[category];
    categoryOutputDirs = next;
  }

  async function setFilesOutputDir(paths: string[]) {
    if (isConverting || paths.length === 0) return;
    const folder = await pickDirectoryDialog();
    if (!folder) return;
    const next = { ...fileOutputDirs };
    for (const path of paths) {
      next[normalizePathKey(path, osFamily)] = folder;
    }
    fileOutputDirs = next;
  }

  function clearFilesOutputDir(paths: string[]) {
    if (isConverting || paths.length === 0) return;
    const next = { ...fileOutputDirs };
    let changed = false;
    for (const path of paths) {
      const key = normalizePathKey(path, osFamily);
      if (key in next) {
        delete next[key];
        changed = true;
      }
    }
    if (changed) {
      fileOutputDirs = next;
    }
  }

  function removeQueuePaths(paths: string[]) {
    if (isConverting || paths.length === 0) return;
    const removedKeys = new Set(paths.map((p) => normalizePathKey(p, osFamily)));
    files = files.filter((f) => !removedKeys.has(normalizePathKey(f.path, osFamily)));
    selectedFilePaths = selectedFilePaths.filter(
      (p) => !removedKeys.has(normalizePathKey(p, osFamily)),
    );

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
    if (isConverting) return;
    const paths = files.filter((f) => f.category === category).map((f) => f.path);
    removeQueuePaths(paths);
  }

  function clearQueueState() {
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
    progressPercent = 0;
    currentFileKind = "idle";
    currentFileName = "";
    currentFilePercent = "";
    statusText = "";
    etaText = "--";
  }

  async function persistFormatPreferences() {
    if (autoSaveTimer !== null) {
      clearTimeout(autoSaveTimer);
      autoSaveTimer = null;
    }
    const updated = buildConverterSettings();
    lastSavedSig = JSON.stringify(updated);
    try {
      const [saved] = await api.saveSettings(updated);
      onSettingsChanged(saved);
    } catch {
      // Do not block conversion launch if saving preferences fails
    }
  }

  async function togglePauseConversion() {
    if (!isConverting) return;
    if (!isPaused) {
      const ok = await api.pauseOperation("converter");
      if (ok) {
        isPaused = true;
        pauseStartedAtMs = Date.now();
        currentFileKind = "paused";
        currentFileName = "";
      }
    } else {
      const ok = await api.resumeOperation("converter");
      if (ok) {
        isPaused = false;
        if (pauseStartedAtMs > 0) {
          startedAtMs += Date.now() - pauseStartedAtMs;
          pauseStartedAtMs = 0;
        }
        currentFileKind = "processing";
        currentFileName = "";
      }
    }
  }

  async function runConversion(targetPaths: string[], isSingle = false) {
    if (targetPaths.length === 0 || isConverting) return;
    const targetEntries = targetPaths
      .map((p) => files.find((f) => f.path === p))
      .filter((item): item is ScannedFileEntry => Boolean(item));
    const hasAllDirs =
      targetEntries.length === targetPaths.length
        ? targetEntries.every((item) => Boolean(resolveEffectiveOutputDir(item)))
        : Boolean(saveAlongsideOriginal || targetDirectory.trim());
    if (!hasAllDirs) return;
    await persistFormatPreferences();

    isConverting = true;
    isPaused = false;
    pauseStartedAtMs = 0;
    scanError = "";
    progressPercent = 0;
    activeJobProgress.clear();
    if (!isSingle) {
      results = [];
    }
    const nextStatuses: Record<string, FileQueueStatus> = isSingle ? { ...fileStatuses } : {};
    for (const p of targetPaths) {
      nextStatuses[normalizePathKey(p, osFamily)] = { state: "pending", percent: 0 };
    }
    fileStatuses = nextStatuses;

    etaText = "--";
    currentFileKind = "preparing";
    currentFileName = "";
    currentFilePercent = "0%";
    statusText = `0 / ${targetPaths.length}`;
    startedAtMs = Date.now();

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
      const list = await api.startConversion(targetPaths, options);
      const updatedStatuses: Record<string, FileQueueStatus> = { ...fileStatuses };
      list.forEach((res, idx) => {
        const raw = res.InputFilePath ?? targetPaths[idx] ?? "";
        const key = raw ? normalizePathKey(raw, osFamily) : "";
        if (!key) return;
        updatedStatuses[key] = {
          state: res.IsSuccess ? "success" : "error",
          percent: 100,
          outputPath: res.OutputFilePath,
          errorMessage: res.ErrorMessage,
        };
      });
      fileStatuses = updatedStatuses;

      if (isSingle) {
        const replaced = new Set(
          list
            .map((r) => (r.InputFilePath ? normalizePathKey(r.InputFilePath, osFamily) : ""))
            .filter(Boolean),
        );
        results = [
          ...results.filter(
            (r) => !r.InputFilePath || !replaced.has(normalizePathKey(r.InputFilePath, osFamily)),
          ),
          ...list,
        ];
      } else {
        results = list;
      }

      const errCnt = list.filter((r) => !r.IsSuccess).length;
      progressPercent = 100;
      currentFileKind = errCnt > 0 ? "doneWithErrors" : "done";
      currentFileName = "";
      currentFilePercent = "100%";
      statusText =
        errCnt > 0
          ? t("converter.doneWithErrors", { total: list.length, errors: errCnt })
          : t("converter.doneOk", { total: list.length });
      etaText = formatEta((Date.now() - startedAtMs) / 1000);
    } catch (err) {
      const msg = String(err);
      const lowerMsg = msg.toLowerCase();
      const isCancelled = lowerMsg.includes("cancel") || lowerMsg.includes("отмен");
      const cancelledStatuses: Record<string, FileQueueStatus> = { ...fileStatuses };
      for (const p of targetPaths) {
        const key = normalizePathKey(p, osFamily);
        if (cancelledStatuses[key]?.state === "pending" || cancelledStatuses[key]?.state === "running") {
          if (isCancelled) {
            delete cancelledStatuses[key];
          } else {
            cancelledStatuses[key] = { state: "error", errorMessage: msg };
          }
        }
      }
      fileStatuses = cancelledStatuses;
      if (!isCancelled) {
        scanError = msg;
      }
      statusText = t("converter.stoppedStatus", { msg });
      currentFileKind = isCancelled ? "cancelled" : "failed";
      currentFileName = "";
    } finally {
      isConverting = false;
      isPaused = false;
      pauseStartedAtMs = 0;
    }
  }

  async function copyErrors() {
    if (allErrors.length === 0) return;
    try {
      await navigator.clipboard.writeText(allErrors.join("\n"));
      copiedErrors = true;
      window.setTimeout(() => (copiedErrors = false), 1500);
    } catch {
      // Ignore clipboard access error
    }
  }

  function formatEta(secs: number): string {
    const s = Math.max(0, Math.floor(secs));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const rem = s % 60;
    return [h, m, rem].map((v) => String(v).padStart(2, "0")).join(":");
  }

  function handlePaste(event: ClipboardEvent) {
    if (!isActive || isConverting) return;
    const tag = (event.target as HTMLElement | null)?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA") return;
    const text = event.clipboardData?.getData("text")?.trim();
    if (!text) return;
    const lines = text
      .split(/\r?\n/)
      .map((line) => line.trim().replace(/^"(.*)"$/, "$1"))
      .filter(Boolean);
    if (lines.length > 0) addPaths(lines);
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (!isActive || isConverting) return;
    const isPrimaryMod = event.ctrlKey || (osFamily === "macos" && event.metaKey);
    if (isPrimaryMod && event.key.toLowerCase() === "o") {
      event.preventDefault();
      pickFiles();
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
            title={t("transcoder.tabGuide")}
            aria-label={t("transcoder.tabGuide")}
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
              disabled={isConverting}
              onPickFiles={pickFiles}
              onPickFolder={pickFolder}
              onClearQueue={clearQueueState}
              onReorder={(fromPath, toPath) => {
                if (isConverting || fromPath === toPath) return;
                const fromIdx = files.findIndex((f) => f.path === fromPath);
                const toIdx = files.findIndex((f) => f.path === toPath);
                if (fromIdx >= 0 && toIdx >= 0) {
                  files = moveArrayItem(files, fromIdx, toIdx);
                }
              }}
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
          disabled={isConverting || saveAlongsideOriginal}
          active={isConverting}
          progress={progressPercent}
          {statusText}
          oninput={() => {
            targetDirectoryManual = Boolean(targetDirectory.trim());
          }}
        />
        <button
          class="btn"
          disabled={isConverting || saveAlongsideOriginal}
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
            onclick={togglePauseConversion}
          >
            <SvgIcon name={isPaused ? "Play" : "Pause"} size={15} strokeWidth={2.2} />
            <span>{isPaused ? t("common.resume") : t("common.pause")}</span>
          </button>
          <button
            type="button"
            class="btn btn-lg btn-danger action-main"
            onclick={() => {
              isPaused = false;
              api.cancelOperation("converter");
            }}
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
          disabled={isConverting}
          onReset={resetCategorySettings}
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
          disabled={isConverting}
          onSelectCategory={selectCategory}
          onRemoveCategory={removeCategory}
          onSetCategoryOutputDir={setCategoryOutputDir}
          onClearCategoryOutputDir={clearCategoryOutputDir}
        />
      {/if}
    </div>

    <div class="summary-card panel" class:has-errors={allErrors.length > 0}>
      <div class="sum-top">
        <div class="sum-title-group">
          <span class="sum-badge sum-badge-{summaryStatus.kind}">{summaryStatus.label}</span>
          <span class="sum-file" title={currentFileTitle}>
            {currentFileTitle === summaryStatus.label ? (files.length > 0 ? t("converter.inQueueCount", { count: files.length }) : t("converter.addFiles")) : currentFileTitle}
          </span>
        </div>
        <span class="sum-pct tabular">
          {#if currentFilePercent}
            {currentFilePercent}
          {:else if files.length > 0}
            {completedInQueue}/{files.length}
          {/if}
        </span>
      </div>

      <div class="sum-metrics">
        <div class="sum-metric">
          <span class="sum-k">{t("common.files")}</span>
          <strong class="sum-v tabular">{completedInQueue} / {files.length}</strong>
        </div>
        <div class="sum-metric">
          <span class="sum-k">{t("common.size")}</span>
          <strong class="sum-v tabular">{formattedTotalSize}</strong>
        </div>
        <div class="sum-metric" title={summaryFormatLabel}>
          <span class="sum-k">
            {isConverting
              ? t("common.remaining")
              : etaText !== "--"
                ? t("common.time")
                : t("converter.formatLabel")}
          </span>
          <strong class="sum-v tabular">
            {isConverting || etaText !== "--" ? etaText : summaryFormatLabel}
          </strong>
        </div>
        <div class="sum-metric">
          <span class="sum-k">{t("common.result")}</span>
          <strong class="sum-v sum-result tabular">
            <span class="ok">{successCount}</span>
            <span class="sep">/</span>
            <span class:bad={errorCount > 0 || allErrors.length > 0}>{errorCount}</span>
          </strong>
        </div>
      </div>

      {#if allErrors.length > 0}
        <div class="sum-errors">
          <div class="sum-err-head">
            <span>{t("converter.errorsCount", { count: allErrors.length })}</span>
            <div class="sum-err-actions">
              <button type="button" class="sum-err-btn" onclick={copyErrors}>
                <SvgIcon name="Copy" size={11} />
                <span>{copiedErrors ? t("common.copied") : t("common.copy")}</span>
              </button>
              <button type="button" class="sum-err-btn" onclick={() => selectLeftPane("logs")}>
                <SvgIcon name="Logs" size={11} />
                <span>{t("common.logs")}</span>
              </button>
            </div>
          </div>
          <div class="sum-err-list scroll-area">
            {#each allErrors as msg, i (`${i}-${msg.slice(0, 20)}`)}
              <div class="sum-err-row">{msg}</div>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  </aside>
</div>

<style>
  .tool-grid {
    height: 100%;
    padding: var(--layout-top) var(--layout-inset) var(--layout-inset);
    display: grid;
    grid-template-columns: minmax(0, 1.85fr) minmax(332px, 1fr);
    gap: var(--card-gap);
    min-height: 0;
  }

  .left-col,
  .right-col {
    display: flex;
    flex-direction: column;
    gap: var(--card-gap);
    min-width: 0;
    min-height: 0;
  }

  .col-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    height: var(--header-row-height);
    min-height: var(--header-row-height);
    flex-shrink: 0;
  }

  .title-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  h2 {
    margin: 0;
    font-size: 24px;
    font-weight: 700;
    line-height: 1.05;
    letter-spacing: -0.02em;
  }

  .header-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .work-area {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .bottom-bar {
    padding: 12px 14px;
    height: var(--bottom-card-height);
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 8px;
    flex-shrink: 0;
  }

  .summary-card {
    margin-top: auto;
    flex-shrink: 0;
    padding: 12px 16px;
    min-height: var(--bottom-card-height);
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 8px;
    transition: border-color 220ms var(--ease-standard);
  }

  .summary-card.has-errors {
    border-color: var(--danger-border);
  }

  .dir-line,
  .actions-line {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .action-main {
    flex: 1;
  }

  .cat-switcher-wrap {
    display: flex;
    justify-content: center;
    height: var(--header-row-height);
    min-height: var(--header-row-height);
    align-items: center;
    flex-shrink: 0;
  }

  .pane-segmented .icon-seg-btn {
    width: 34px;
    padding: 0;
  }

  .cat-segmented {
    width: 100%;
    justify-content: space-between;
  }

  .cat-segmented .seg-btn {
    flex: 1 1 auto;
    padding: 0 7px;
    gap: 4px;
    white-space: nowrap;
  }

  .cat-segmented .cat-settings-btn {
    flex: 0 0 30px;
    width: 30px;
    padding: 0;
  }

  .muted-cat {
    opacity: 0.48;
  }

  .right-cards-scroll {
    flex: 0 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--card-gap);
    overflow-y: auto;
    overflow-x: hidden;
  }

  .settings-panel {
    flex-shrink: 0;
    padding: 12px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sum-top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }

  .sum-title-group {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    flex: 1;
  }

  .sum-badge {
    padding: 2px 7px;
    border-radius: var(--radius-pill);
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.01em;
    flex-shrink: 0;
    background: var(--surface-input);
    color: var(--text-secondary);
  }

  .sum-badge-running {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .sum-badge-paused {
    background: color-mix(in srgb, #f59e0b 18%, transparent);
    color: #f59e0b;
  }

  .sum-badge-success {
    background: color-mix(in srgb, var(--success) 16%, transparent);
    color: var(--success);
  }

  .sum-badge-error {
    background: var(--danger-soft);
    color: var(--danger-ink);
  }

  .sum-file {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sum-pct {
    font-size: 12.5px;
    font-weight: 700;
    color: var(--accent-ink);
    flex-shrink: 0;
  }

  .sum-metrics {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 12px;
  }

  .sum-metric {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px;
    padding: 3px 6px;
    border-radius: var(--radius-xs);
    background: color-mix(in srgb, var(--surface-input) 62%, transparent);
    min-width: 0;
  }

  .sum-k {
    font-size: 11px;
    color: var(--text-muted);
    white-space: nowrap;
  }

  .sum-v {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    white-space: nowrap;
  }

  .sum-result {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }

  .sum-result .ok {
    color: var(--success);
  }

  .sum-result .sep {
    color: var(--text-muted);
    font-weight: 400;
  }

  .sum-result .bad {
    color: var(--danger-ink);
  }

  .sum-errors {
    margin-top: 2px;
    padding: 7px 9px;
    border-radius: var(--radius-sm);
    background: var(--danger-soft);
    border: 1px solid var(--danger-border);
    color: var(--danger-ink);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .sum-err-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
    font-weight: 600;
  }

  .sum-err-actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .sum-err-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 6px;
    border-radius: var(--radius-xs);
    font-size: 11px;
    font-weight: 500;
    color: var(--danger-ink);
    border: none;
  }

  .sum-err-btn:hover {
    background: color-mix(in srgb, var(--danger) 20%, transparent);
  }

  .sum-err-list {
    max-height: 76px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11.5px;
    user-select: text;
  }

  .sum-err-row {
    line-height: 1.35;
    word-break: break-word;
  }

  @media (max-width: 900px) {
    .tool-grid {
      grid-template-columns: 1fr;
      overflow-y: auto;
    }

    .left-col {
      min-height: 360px;
    }
  }
</style>
