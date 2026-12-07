<script lang="ts">
  import { onMount } from "svelte";
  import ExtractorFilterSidebar from "../components/ExtractorFilterSidebar.svelte";
  import FileQueue, { type FileQueueStatus } from "../components/FileQueue.svelte";
  import PathProgressField from "../components/PathProgressField.svelte";
  import StreamTree from "../components/StreamTree.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import ToolGuidePanel from "../components/ToolGuidePanel.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import {
    api,
    events,
    normalizePathKey,
    pickDirectoryDialog,
    pickFilesDialog,
    subscribeSafe,
  } from "../lib/ipc";
  import { mergeSettingsDraft } from "../lib/settingsDraft";
  import { formatBytesLocalized, t } from "../lib/i18n/index.svelte";
  import { slidingPill } from "../lib/slidingPill";
  import type {
    AppSettings,
    ExtractionFlags,
    ExtractionProgress,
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
  let syncedSettings = false;
  let previousSettings: AppSettings | null = null;
  let lastSavedSig = "";
  let autoSaveTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingSettingsToSave: AppSettings | null = null;

  let isScanning = $state(false);
  let isExtracting = $state(false);
  let isPaused = $state(false);
  let activeJobCount = $state(1);
  let activeJobPathsById = new Map<string, string>();
  let activeBatchPaths: string[] = [];
  let completedJobs = $state(0);
  let currentFilePercent = $state("");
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
        return t("converter.inQueueCount", { count: nodes.length });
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
  let copiedErrors = $state(false);
  let scanCancelled = false;

  let PLAN_META = $derived([
    { key: "video", label: t("extractor.kind.video"), icon: "Video", catClass: "Video", targetRaw: "RAW", targetPacked: "MP4" },
    { key: "audio", label: t("extractor.kind.audio"), icon: "Audio", catClass: "Audio", targetRaw: "RAW", targetPacked: "M4A" },
    { key: "subtitle", label: t("extractor.kind.subtitle"), icon: "Subtitle", catClass: "Image", targetRaw: "MKS", targetPacked: "MKS" },
    { key: "attachment", label: t("extractor.kind.attachment"), icon: "Font", catClass: "Document", targetRaw: "FILE", targetPacked: "FILE" },
  ]);

  function fileNameFromPath(path: string): string {
    const slash = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
    return slash >= 0 ? path.slice(slash + 1) : path;
  }

  function fileDirFromPath(path: string): string {
    const slash = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
    return slash > 0 ? path.slice(0, slash) : "";
  }

  function moveArrayItem<T>(arr: T[], fromIdx: number, toIdx: number): T[] {
    if (fromIdx === toIdx || fromIdx < 0 || toIdx < 0 || fromIdx >= arr.length || toIdx >= arr.length) {
      return arr;
    }
    const next = [...arr];
    const [moved] = next.splice(fromIdx, 1);
    next.splice(toIdx, 0, moved);
    return next;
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

  let selectedFilesCount = $derived(
    nodes.filter((file) => file.Children.some((ch) => ch.IsVisible && ch.CheckState === true)).length,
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

  let selectedStreamsSummary = $derived(
    planCategories.filter(item => item.selected > 0)
      .map(item => `${item.label} × ${item.selected} → ${item.targetLabel}`).join(" · "),
  );

  let openableBottomFolder = $derived.by(() => {
    if (saveAlongsideOriginal) {
      const first = nodes[0]?.FilePath;
      return first ? fileDirFromPath(first) : "";
    }
    return outputDirectory.trim();
  });

  let failedMessages = $derived(
    results.filter((r) => !r.IsSuccess).map((r) => r.ErrorMessage || t("extractor.extractError")),
  );

  let successCount = $derived(results.filter((r) => r.IsSuccess).length);
  let errorCount = $derived(results.filter((r) => !r.IsSuccess).length);

  let summaryStatus = $derived.by(() => {
    if (isScanning) return { label: t("extractor.analyzingBadge"), kind: "running" as const };
    if (isExtracting && isPaused) return { label: t("common.pause"), kind: "paused" as const };
    if (isExtracting) return { label: t("extractor.extractingBadge"), kind: "running" as const };
    if (results.length > 0 && failedMessages.length > 0) return { label: t("common.error"), kind: "error" as const };
    if (results.length > 0) return { label: t("common.ready"), kind: "success" as const };
    return { label: t("common.idle"), kind: "idle" as const };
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
    if (settings !== previousSettings) {
      const effectiveSettings = mergeSettingsDraft(previousSettings, settings, buildExtractorSettings());
      if (autoSaveTimer !== null) {
        clearTimeout(autoSaveTimer);
        autoSaveTimer = null;
      }
      pendingSettingsToSave = null;
      previousSettings = settings;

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
      syncedSettings = true;
      lastSavedSig = JSON.stringify(settings);
    }
  });

  $effect(() => {
    if (!syncedSettings) return;
    const next = buildExtractorSettings();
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
        .catch((err) => {
          statusText = t("converter.saveSettingsError", { error: String(err) });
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

  $effect(() => {
    if (isActive && incomingPaths.length > 0) {
      const batch = [...incomingPaths];
      onConsumeIncoming();
      addFiles(batch);
    }
  });

  onMount(() => {
    if (typeof window !== "undefined") {
      window.addEventListener("beforeunload", flushPendingSettings);
    }
    const unProg = subscribeSafe(events.onExtractionProgress, (report: ExtractionProgress) => {
      if (!isExtracting) return;
      const total = Math.max(1, activeJobCount);
      const jobPct = Math.round(Math.min(100, Math.max(0, report.PercentComplete)));
      const pct = Math.min(
        100,
        Math.max(0, (report.CompletedJobs * 100 + report.PercentComplete) / total),
      );
      progressPercent = pct;
      completedJobs = Math.min(total, report.CompletedJobs);
      currentFilePercent = `${jobPct}%`;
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
      if (matchPath) {
        const key = normalizePathKey(matchPath, osFamily);
        fileStatuses = {
          ...fileStatuses,
          [key]: {
            state: jobPct >= 100 ? "success" : "running",
            percent: jobPct,
          },
        };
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
    if (autoSaveTimer !== null) {
      clearTimeout(autoSaveTimer);
      autoSaveTimer = null;
    }
    const updated = buildExtractorSettings();
    lastSavedSig = JSON.stringify(updated);
    try {
      const [saved] = await api.saveSettings(updated);
      onSettingsChanged(saved);
    } catch {
      // Do not block UI if flag persistence fails
    }
  }

  async function addFiles(rawPaths: string[]) {
    if (rawPaths.length === 0) return;
    isScanning = true;
    scanCancelled = false;
    currentFileKind = "scanning";
    currentFileName = "";
    statusText = t("extractor.scanningProbe");
    try {
      const scanned = await api.scanPathsForFiles(rawPaths);
      const existing = new Set(nodes.map((n) => normalizePathKey(n.FilePath, osFamily)));
      const candidates = scanned.filter((item) => {
        const key = normalizePathKey(item.path, osFamily);
        if (existing.has(key)) return false;
        existing.add(key);
        return true;
      });

      const nextScanned = { ...scannedByKey };
      for (const entry of candidates) {
        nextScanned[normalizePathKey(entry.path, osFamily)] = entry;
      }
      scannedByKey = nextScanned;

      const probedNodes: ExtractorTreeNode[] = [];
      for (let i = 0; i < candidates.length; i += 3) {
        if (scanCancelled) break;
        const chunk = candidates.slice(i, i + 3);
        const batch = await Promise.all(chunk.map((item) => api.probeExtractorFile(item.path)));
        for (const item of batch) probedNodes.push(item.node);
      }

      nodes = [...nodes, ...probedNodes];
      rebuildAvailableOptions();
      if (!outputDirectory && nodes.length > 0) {
        const dir = fileDirFromPath(nodes[0].FilePath);
        if (dir) outputDirectory = dir;
      }
      await applyFilters(null);
      statusText = scanCancelled
        ? t("extractor.scanStopped", { count: nodes.length })
        : t("extractor.scanDone", { count: nodes.length });
      currentFileKind = nodes.length > 0 ? "queue" : "addFiles";
      currentFileName = "";
    } catch (err) {
      statusText = scanCancelled
        ? t("extractor.scanStopped", { count: nodes.length })
        : t("extractor.analyzeError", { error: String(err) });
    } finally {
      isScanning = false;
    }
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
    nodes = await api.applyExtractorFilters(nodes, selectedRules, currentFlags(), targetCategory);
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
    if (paths.length === 0) return;
    const removeSet = new Set(paths.map((p) => normalizePathKey(p, osFamily)));
    nodes = nodes.filter((n) => !removeSet.has(normalizePathKey(n.FilePath, osFamily)));

    const nextScanned = { ...scannedByKey };
    const nextStatuses = { ...fileStatuses };
    for (const key of removeSet) {
      delete nextScanned[key];
      delete nextStatuses[key];
    }
    scannedByKey = nextScanned;
    fileStatuses = nextStatuses;
    selectedFilePaths = selectedFilePaths.filter(
      (p) => !removeSet.has(normalizePathKey(p, osFamily)),
    );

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
    nodes = [];
    scannedByKey = {};
    fileStatuses = {};
    selectedFilePaths = [];
    selectedRules = [];
    availableOptions = {};
    results = [];
    completedJobs = 0;
    progressPercent = 0;
    currentFilePercent = "";
    currentFileKind = "addFiles";
    currentFileName = "";
    statusText = "";
  }

  async function pickFiles() {
    const picked = await pickFilesDialog();
    await addFiles(picked);
  }

  async function pickFolder() {
    const folder = await pickDirectoryDialog();
    if (folder) await addFiles([folder]);
  }

  async function pickOutDir() {
    const folder = await pickDirectoryDialog();
    if (folder) {
      outputDirectory = folder;
      await persistExtractorSettings();
    }
  }

  async function togglePause() {
    if (!isExtracting) return;
    if (!isPaused) {
      const ok = await api.pauseOperation("extractor");
      if (ok) isPaused = true;
    } else {
      const ok = await api.resumeOperation("extractor");
      if (ok) isPaused = false;
    }
  }

  async function runExtraction(targetNodes: ExtractorTreeNode[]) {
    const hasOutDir = saveAlongsideOriginal || Boolean(outputDirectory.trim());
    const activeNodes = targetNodes.filter((file) =>
      file.Children.some((ch) => ch.IsVisible && ch.CheckState === true),
    );
    if (activeNodes.length === 0 || !hasOutDir || isExtracting) return;

    await persistExtractorSettings();
    isExtracting = true;
    isPaused = false;
    activeJobCount = activeNodes.length;
    completedJobs = 0;
    progressPercent = 0;
    currentFilePercent = "0%";
    currentFileKind = "file";
    currentFileName = fileNameFromPath(activeNodes[0].FilePath);
    results = [];
    statusText = `0 / ${activeJobCount}`;

    const nextStatuses = { ...fileStatuses };
    activeBatchPaths = [];
    activeJobPathsById.clear();
    for (const node of activeNodes) {
      const key = normalizePathKey(node.FilePath, osFamily);
      nextStatuses[key] = { state: "pending", percent: 0 };
      activeBatchPaths.push(node.FilePath);
    }
    fileStatuses = nextStatuses;

    try {
      const list = await api.startExtraction(
        activeNodes,
        outputDirectory.trim(),
        currentFlags(),
        saveAlongsideOriginal,
      );
      results = list;
      completedJobs = list.length;
      progressPercent = 100;
      currentFilePercent = "";
      const errCount = list.filter((r) => !r.IsSuccess).length;
      currentFileKind = errCount > 0 ? "doneWithErrors" : "done";
      currentFileName = "";
      statusText =
        errCount > 0
          ? t("extractor.extractDoneWithErrors", { count: errCount })
          : t("extractor.extractDoneOk", { count: list.length });

      const updatedStatuses = { ...fileStatuses };
      list.forEach((res, idx) => {
        const path = activeBatchPaths[idx];
        if (!path) return;
        const key = normalizePathKey(path, osFamily);
        updatedStatuses[key] = {
          state: res.IsSuccess ? "success" : "error",
          percent: res.IsSuccess ? 100 : 0,
          errorMessage: res.ErrorMessage,
        };
      });
      fileStatuses = updatedStatuses;
    } catch (err) {
      statusText = t("extractor.stoppedError", { error: String(err) });
      currentFileKind = "stopped";
      currentFileName = "";
      currentFilePercent = "";
    } finally {
      isExtracting = false;
      isPaused = false;
    }
  }

  async function copyErrors() {
    if (failedMessages.length === 0) return;
    try {
      await navigator.clipboard.writeText(failedMessages.join("\n"));
      copiedErrors = true;
      setTimeout(() => (copiedErrors = false), 1500);
    } catch {
      // Clipboard may be unavailable.
    }
  }

  function handlePaste(event: ClipboardEvent) {
    if (!isActive || isScanning || isExtracting) return;
    const tag = (event.target as HTMLElement | null)?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA") return;
    const text = event.clipboardData?.getData("text")?.trim();
    if (!text) return;
    const lines = text
      .split(/\r?\n/)
      .map((line) => line.trim().replace(/^"(.*)"$/, "$1"))
      .filter(Boolean);
    if (lines.length > 0) addFiles(lines);
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (!isActive || isScanning || isExtracting) return;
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
            title={t("transcoder.tabGuide")}
            aria-label={t("transcoder.tabGuide")}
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
              disabled={isScanning || isExtracting}
              emptyTitle={t("extractor.emptyTitle")}
              emptyHint={t("extractor.emptyHint")}
              singleActionLabel={t("extractor.extractSingle")}
              selectedActionLabel={t("extractor.extractSelected")}
              onPickFiles={pickFiles}
              onPickFolder={pickFolder}
              onClearQueue={clearQueueState}
              onReorder={(fromPath, toPath) => {
                if (isScanning || isExtracting || fromPath === toPath) return;
                const fromIdx = nodes.findIndex((n) => n.FilePath === fromPath);
                const toIdx = nodes.findIndex((n) => n.FilePath === toPath);
                if (fromIdx >= 0 && toIdx >= 0) {
                  nodes = moveArrayItem(nodes, fromIdx, toIdx);
                }
              }}
              onRemove={(path) => removeFiles([path])}
              onRemoveMany={removeFiles}
              onConvertSingle={(item) => {
                const target = nodes.find((n) => n.FilePath === item.path);
                if (target) void runExtraction([target]);
              }}
              onConvertSelected={(items) => {
                const set = new Set(items.map((i) => normalizePathKey(i.path, osFamily)));
                const targets = nodes.filter((n) => set.has(normalizePathKey(n.FilePath, osFamily)));
                if (targets.length > 0) void runExtraction(targets);
              }}
            />
          {:else}
            <StreamTree
              {nodes}
              {osFamily}
              disabled={isScanning || isExtracting}
              canExtract={saveAlongsideOriginal || Boolean(outputDirectory.trim())}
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
              onExtractSingleTrack={extractSingleTrack}
              onRemoveFile={(path) => removeFiles([path])}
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
          disabled={isExtracting || saveAlongsideOriginal}
          active={isExtracting || isScanning}
          indeterminate={isScanning}
          progress={progressPercent}
          {statusText}
        />
        <button
          class="btn"
          disabled={isExtracting || saveAlongsideOriginal}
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
            onclick={togglePause}
          >
            <SvgIcon name={isPaused ? "Play" : "Pause"} size={15} strokeWidth={2.2} />
            <span>{isPaused ? t("common.resume") : t("common.pause")}</span>
          </button>
          <button
            type="button"
            class="btn btn-lg btn-danger action-main"
            onclick={() => {
              isPaused = false;
              void api.cancelOperation("extractor");
            }}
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
            disabled={nodes.length === 0 ||
              selectedTrackCount === 0 ||
              (!saveAlongsideOriginal && !outputDirectory.trim()) ||
              isScanning}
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
        disabled={isScanning || isExtracting}
        onTypeFlagChange={onTypeFlagChange}
        onOptionFlagChange={persistExtractorSettings}
        onToggleRule={toggleRule}
        onResetFilters={() => {
          selectedRules = [];
          void applyFilters(null);
        }}
      />

      {#if planCategories.length > 0}
        <div class="plan-card panel">
          <div class="plan-head">
            <span>{t("extractor.planTitle")}</span>
            {#if selectedTrackCount > 0}
              <span class="plan-sub tabular">{t("extractor.planSelected", { count: selectedTrackCount })}</span>
            {/if}
          </div>

          <div class="plan-list">
            {#each planCategories as item (item.key)}
              <div class="plan-row" class:plan-active={item.selected > 0}>
                <span class="plan-ico cat-{item.catClass}">
                  <SvgIcon name={item.icon} size={15} strokeWidth={2.1} />
                </span>
                <span class="plan-label">{item.label}</span>
                <span class="plan-count tabular">{item.selected}/{item.visible}</span>
                <span class="plan-arrow" aria-hidden="true">→</span>
                <span class="plan-target">{item.targetLabel}</span>
                {#if item.selected > 0}
                  <button
                    type="button"
                    class="plan-clear"
                    title={t("extractor.planClearCatTitle", { label: item.label })}
                    aria-label={t("extractor.planClearCatAria", { label: item.label })}
                    disabled={isScanning || isExtracting}
                    onclick={() => clearCategorySelection(item.key)}
                  >
                    <SvgIcon name="Close" size={12} strokeWidth={2.2} />
                  </button>
                {/if}
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </div>

    <div class="summary-card panel" class:has-errors={failedMessages.length > 0}>
      <div class="sum-top">
        <div class="sum-title-group">
          <span class="sum-badge sum-badge-{summaryStatus.kind}">{summaryStatus.label}</span>
          <span class="sum-file" title={currentFileTitle}>
            {#if isExtracting || isScanning}
              {currentFileTitle}
            {:else if nodes.length > 0}
              {selectedTrackCount > 0
                ? t("extractor.toExtract", { count: selectedTrackCount })
                : t("extractor.selectTracks")}
            {:else}
              {t("extractor.addFilesPrompt")}
            {/if}
          </span>
        </div>
        <span class="sum-pct tabular">
          {#if isExtracting && currentFilePercent}
            {currentFilePercent}
          {:else if isExtracting || results.length > 0}
            {completedJobs}/{activeJobCount}
          {:else if nodes.length > 0}
            {packToContainers ? t("extractor.modePackedShort") : t("extractor.modeRawShort")}
          {/if}
        </span>
      </div>

      <div class="sum-context">
        <div class="sum-context-row">
          <span class="sum-k">{t("toolInfo.selectedStreams")}</span>
          <span class="sum-context-value">{selectedStreamsSummary || t("extractor.selectTracks")}</span>
        </div>
        <div class="sum-context-row">
          <span class="sum-k">{t("toolInfo.processingMode")}</span>
          <span class="sum-context-value">{t("toolInfo.streamCopy")} · {packToContainers ? t("extractor.modePackedShort") : t("extractor.modeRawShort")}</span>
        </div>
      </div>

      <div class="sum-metrics">
        <div class="sum-metric">
          <span class="sum-k">{t("common.files")}</span>
          <strong class="sum-v tabular">
            {isExtracting || results.length > 0
              ? `${completedJobs} / ${activeJobCount}`
              : `${selectedFilesCount} / ${nodes.length}`}
          </strong>
        </div>
        <div class="sum-metric">
          <span class="sum-k">{t("extractor.tracksLabel")}</span>
          <strong class="sum-v tabular">{selectedTrackCount} / {totalTrackCount}</strong>
        </div>
        <div class="sum-metric">
          <span class="sum-k">{t("common.size")}</span>
          <strong class="sum-v tabular">{formattedTotalSize}</strong>
        </div>
        <div class="sum-metric">
          <span class="sum-k">{t("common.result")}</span>
          <strong class="sum-v sum-result tabular">
            <span class="ok">{successCount}</span>
            <span class="sep">/</span>
            <span class:bad={errorCount > 0 || failedMessages.length > 0}>{errorCount}</span>
          </strong>
        </div>
      </div>

      {#if failedMessages.length > 0}
        <div class="sum-errors">
          <div class="sum-err-head">
            <span>{t("converter.errorsCount", { count: failedMessages.length })}</span>
            <div class="sum-err-actions">
              <button type="button" class="sum-err-btn" onclick={copyErrors}>
                <SvgIcon name="Copy" size={11} />
                <span>{copiedErrors ? t("common.copied") : t("common.copy")}</span>
              </button>
              <button type="button" class="sum-err-btn" onclick={() => (leftPane = "logs")}>
                <SvgIcon name="Logs" size={11} />
                <span>{t("common.logs")}</span>
              </button>
            </div>
          </div>
          <div class="sum-err-list scroll-area">
            {#each failedMessages as msg, i (`${i}-${msg.slice(0, 20)}`)}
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

  .pane-segmented .icon-seg-btn {
    width: 34px;
    padding: 0;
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

  .cat-segmented {
    width: 100%;
    justify-content: space-between;
  }

  .cat-segmented .seg-btn {
    flex: 1 1 0;
    padding: 0 10px;
    gap: 6px;
    white-space: nowrap;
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

  .plan-card {
    flex-shrink: 0;
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .plan-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
    font-weight: 600;
  }

  .plan-sub {
    font-size: 12px;
    font-weight: 600;
    color: var(--accent-ink);
  }

  .plan-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .plan-row {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 6px 9px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .plan-row.plan-active {
    background: var(--surface-queue-card);
    color: var(--text-primary);
  }

  .plan-ico {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
  }

  .cat-Video { color: var(--cat-video, #aba0d4); }
  .cat-Audio { color: var(--cat-audio, #7fb4b6); }
  .cat-Image { color: var(--cat-images, #c9b086); }
  .cat-Document { color: var(--cat-documents, #7fae98); }

  .plan-label {
    font-weight: 600;
    flex: 1;
    min-width: 0;
  }

  .plan-count {
    font-size: 12px;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--surface-elevated);
    color: var(--text-secondary);
  }

  .plan-row.plan-active .plan-count {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .plan-arrow {
    color: var(--text-muted);
    font-size: 12px;
  }

  .plan-target {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    min-width: 34px;
    text-align: right;
  }

  .plan-clear {
    width: 20px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: var(--radius-xs);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }

  .plan-clear:hover:not(:disabled) {
    background: var(--danger-soft);
    color: var(--danger-ink);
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
    font-size: 12px;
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

  .sum-context,
  .sum-context-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .sum-context-value {
    font-size: 12px;
    line-height: 1.4;
    color: var(--text-secondary);
    overflow-wrap: anywhere;
    user-select: text;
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
    font-size: 12px;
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
    font-size: 12px;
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
    font-size: 12px;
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
    font-size: 12px;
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
