import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { open } from "@tauri-apps/plugin-dialog";
import { shouldAcceptSettingsRevision } from "./settingsRevision";
import type {
  AnalyzedDownloadPayload,
  AppSettings,
  AuthStateDto,
  BackgroundRemoverOptions,
  BgModelInfo,
  BgModelProgress,
  BgRemovalProgress,
  BootstrapState,
  ConversionOptions,
  ConversionProgressEvent,
  ConversionResult,
  TranscoderOptions,
  TranscoderProgress,
  DownloadProgressEvent,
  ExtractionFlags,
  ExtractionProgressEvent,
  ExtractionResult,
  ExtractorTreeNode,
  FilterRuleInput,
  LogEntry,
  MediaInfoDetails,
  NativeFileDropPayload,
  PhotoMasterJobInput,
  PhotoMasterOptions,
  PhotoMasterProgress,
  ProbedExtractorFile,
  ScannedFileEntry,
  SettingsChangedPayload,
  StatisticsData,
  VideoFormat,
  ToolPackagesCatalog,
  ToolPackageProgress,
} from "./types";

export function currentWindowLabel(): string {
  try {
    return getCurrentWebviewWindow().label;
  } catch {
    return "main";
  }
}

/** Normalize path comparison keys by OS filesystem case sensitivity (`Windows` vs `Linux`/`macOS`). */
export function normalizePathKey(path: string, osFamily = "windows"): string {
  return osFamily === "windows" ? path.toLowerCase() : path;
}

export async function pickFilesDialog(
  filters?: { name: string; extensions: string[] }[],
  multiple = true,
): Promise<string[]> {
  const result = await open({
    multiple,
    directory: false,
    filters,
  });
  if (!result) return [];
  return Array.isArray(result) ? result : [result];
}

export async function pickDirectoryDialog(): Promise<string | null> {
  const result = await open({
    multiple: false,
    directory: true,
  });
  if (!result) return null;
  return Array.isArray(result) ? (result[0] ?? null) : result;
}

function cloneSettings(settings: AppSettings): AppSettings {
  return JSON.parse(JSON.stringify(settings)) as AppSettings;
}

let settingsBaseline: AppSettings | undefined;
let settingsRevision = -1;
let settingsSaveTail: Promise<unknown> = Promise.resolve();
const activeOperations = new Map<string, Set<string>>();
let activeToolInstallId: string | null = null;

/** Cancellation ID belongs exclusively to the active tool package installation in this window. */
async function installToolPackage(id: string): Promise<void> {
  if (activeToolInstallId) throw new Error("Tool installation is already running in this window");
  const operationId = crypto.randomUUID();
  activeToolInstallId = operationId;
  try {
    await invoke<void>("install_tool_package_cmd", { id, operationId });
  } finally {
    if (activeToolInstallId === operationId) activeToolInstallId = null;
  }
}

/** Bind an async backend command and its control operations to a per-window operation ID. */
async function runOperation<T>(key: string, command: string, args: Record<string, unknown>, operationId: string = crypto.randomUUID()): Promise<T> {
  const active = activeOperations.get(key) ?? new Set<string>();
  activeOperations.set(key, active);
  active.add(operationId);
  try { return await invoke<T>(command, { ...args, operationId }); }
  finally { active.delete(operationId); if (active.size === 0) activeOperations.delete(key); }
}

async function controlOperation(command: string, key: string): Promise<boolean> {
  const ids = [...(activeOperations.get(key) ?? [])];
  const results = await Promise.all(ids.map(operationId => invoke<boolean>(command, { key, operationId })));
  return results.some(Boolean);
}

/** Sync local settings baseline after a snapshot update, ignoring stale revisions. */
export function acceptSettingsSnapshot(settings: AppSettings, revision?: number): boolean {
  if (settingsBaseline && !shouldAcceptSettingsRevision(settingsRevision, revision)) {
    return false;
  }
  if (revision !== undefined) {
    settingsRevision = revision;
  }
  settingsBaseline = cloneSettings(settings);
  return true;
}

export const api = {
  startTranscoding: (files: string[], options: TranscoderOptions, operationId: string) =>
    runOperation<ConversionResult[]>("transcoder", "start_transcoding_cmd", { files, options }, operationId),
  startPhotoMaster: (items: PhotoMasterJobInput[], options: PhotoMasterOptions, operationId: string) =>
    runOperation<ConversionResult[]>("photomaster", "start_photo_master_cmd", { items, options }, operationId),
  listBgModels: (): Promise<BgModelInfo[]> => invoke("list_bg_models_cmd"),
  downloadBgModel: (modelId: string, operationId: string) =>
    runOperation<BgModelInfo>("bg-model-download", "download_bg_model_cmd", { modelId }, operationId),
  deleteBgModel: (modelId: string): Promise<void> =>
    invoke("delete_bg_model_cmd", { modelId }),
  startBackgroundRemoval: (files: string[], options: BackgroundRemoverOptions, operationId: string) =>
    runOperation<ConversionResult[]>("bgremover", "start_background_removal_cmd", { files, options }, operationId),
  analyzeNativeMediaInfo: (filePath: string): Promise<string> => invoke("analyze_native_media_info_cmd", { filePath }),
  getToolPackages: (): Promise<ToolPackagesCatalog> => invoke("get_tool_packages_cmd"),
  installToolPackage,
  cancelToolPackage: (): Promise<boolean> => activeToolInstallId
    ? invoke("cancel_tool_package_cmd", { operationId: activeToolInstallId }) : Promise.resolve(false),
  onToolPackageProgress: (cb: (progress: ToolPackageProgress) => void): Promise<UnlistenFn> =>
    listen<ToolPackageProgress>("melcora://tool-package-progress", (event) => {
      if (event.payload.operation_id === activeToolInstallId) cb(event.payload);
    }),
  onToolPackagesChanged: (cb: () => void): Promise<UnlistenFn> =>
    listen("melcora://tool-packages-changed", cb),
  getBootstrapState: async () => {
    const state = await invoke<BootstrapState>("get_bootstrap_state_cmd");
    acceptSettingsSnapshot(state.settings, state.settingsRevision);
    return state;
  },
  saveSettings: (settings: AppSettings) => {
    const baseSettings = settingsBaseline ? cloneSettings(settingsBaseline) : undefined;
    const draft = cloneSettings(settings);
    const task = settingsSaveTail.then(async (): Promise<[AppSettings, boolean]> => {
      const next = { ...settingsBaseline } as AppSettings;
      for (const key of Object.keys(draft) as (keyof AppSettings)[]) {
        if (!baseSettings || JSON.stringify(draft[key]) !== JSON.stringify(baseSettings[key])) {
          Object.assign(next, { [key]: draft[key] });
        }
      }
      const result = await invoke<[AppSettings, boolean, number]>("save_settings_cmd", { settings: next, baseSettings: settingsBaseline });
      const accepted = acceptSettingsSnapshot(result[0], result[2]);
      return [accepted ? result[0] : cloneSettings(settingsBaseline ?? result[0]), result[1]];
    });
    settingsSaveTail = task.catch(() => {});
    return task;
  },
  applyAppearance: (themeIndex: number, backdropIndex: number, backdropIntensity?: number) =>
    invoke<boolean>("apply_appearance_cmd", { themeIndex, backdropIndex, backdropIntensity }),
  getLogsHistory: () => invoke<LogEntry[]>("get_logs_history_cmd"),
  getStatistics: () => invoke<StatisticsData>("get_statistics_cmd"),
  registerToolLaunch: (tag?: string) =>
    invoke<void>("register_tool_launch_cmd", { tag: tag ?? null }),
  resetStatistics: () => invoke<StatisticsData>("reset_statistics_cmd"),
  pauseOperation: (key: string) => controlOperation("pause_operation_cmd", key),
  resumeOperation: (key: string) => controlOperation("resume_operation_cmd", key),
  cancelOperation: (key: string) => controlOperation("cancel_operation_cmd", key),
  scanPathsForFiles: (paths: string[]) => invoke<ScannedFileEntry[]>("scan_paths_for_files_cmd", { paths }),
  clearTempDirectory: () => invoke<number>("clear_temp_directory_cmd"),
  openPathInShell: (path: string, revealFile = false) =>
    invoke<void>("open_path_in_shell_cmd", { path, revealFile }),
  openDetachedToolWindow: (tag: string, title: string) =>
    invoke<string>("open_detached_tool_window_cmd", { tag, title }),
  reattachToolWindow: (windowLabel: string, tag: string) =>
    invoke<void>("reattach_tool_window_cmd", { windowLabel, tag }),
  openMediaInfoWindow: (filePath: string) =>
    invoke<string>("open_media_info_window_cmd", { filePath }),
  windowShow: (windowLabel: string, reason?: string) =>
    invoke<void>("window_show_cmd", { windowLabel, reason: reason ?? null }),
  windowMinimize: (windowLabel: string) => invoke<void>("window_minimize_cmd", { windowLabel }),
  windowToggleMaximize: (windowLabel: string) =>
    invoke<void>("window_toggle_maximize_cmd", { windowLabel }),
  windowClose: (windowLabel: string) => invoke<void>("window_close_cmd", { windowLabel }),

  startConversion: (files: string[], options: ConversionOptions, operationId?: string) =>
    runOperation<ConversionResult[]>("converter", "start_conversion_cmd", { files, options }, operationId),

  probeExtractorFile: (filePath: string) =>
    runOperation<ProbedExtractorFile>("extractor-probe", "probe_extractor_file_cmd", { filePath }),
  applyExtractorFilters: (
    nodes: ExtractorTreeNode[],
    rules: FilterRuleInput[],
    flags: ExtractionFlags,
    targetCategory: string | null,
  ) =>
    invoke<ExtractorTreeNode[]>("apply_extractor_filters_cmd", {
      nodes,
      rules,
      flags,
      targetCategory,
    }),
  startExtraction: (
    nodes: ExtractorTreeNode[],
    outputDirectory: string,
    flags: ExtractionFlags,
    saveAlongsideOriginal?: boolean,
    operationId?: string,
  ) =>
    runOperation<ExtractionResult[]>(
      "extractor",
      "start_extraction_cmd",
      {
        nodes,
        outputDirectory,
        flags,
        saveAlongsideOriginal: Boolean(saveAlongsideOriginal),
      },
      operationId,
    ),

  analyzeDownloadUrl: (
    url: string,
    isAuthEnabled: boolean,
    useBrowserCookies: boolean,
    selectedBrowserIndex: number,
  ) =>
    runOperation<AnalyzedDownloadPayload>("downloader-analyze", "analyze_download_url_cmd", {
      url,
      isAuthEnabled,
      useBrowserCookies,
      selectedBrowserIndex,
    }),
  startDownload: (
    request: {
      url: string;
      outputDirectory: string;
      formatSelector: string;
      downloadTypeIndex: number;
      audioFormatIndex: number;
      videoExtension: string | null;
      subtitleLanguage: string | null;
      subtitleIsAuto: boolean;
      packSubsIntoMkv: boolean;
      embedMetadata: boolean;
      isAuthEnabled: boolean;
      useBrowserCookies: boolean;
      selectedBrowserIndex: number;
    },
    operationId?: string,
  ) => runOperation<void>("downloader", "start_download_cmd", { request }, operationId),
  getAuthState: () => invoke<AuthStateDto>("get_auth_state_cmd"),
  saveAuthState: (payload: AuthStateDto) => invoke<void>("save_auth_state_cmd", { payload }),
  formatDownloadSummary: (
    percent: number,
    totalSize: string,
    video: VideoFormat | null,
    audio: VideoFormat | null,
  ) =>
    invoke<[string, number]>("format_download_summary_cmd", {
      percent,
      totalSize,
      video,
      audio,
    }),

  analyzeMediaInfo: (filePath: string) =>
    invoke<MediaInfoDetails>("analyze_media_info_cmd", { filePath }),

  setBackdropImage: (sourcePath: string) =>
    invoke<[AppSettings, string]>("set_backdrop_image_cmd", { sourcePath }),
  getBackdropImageData: () => invoke<string | null>("get_backdrop_image_data_cmd"),
  clearBackdropImage: () => invoke<AppSettings>("clear_backdrop_image_cmd"),
};

export const events = {
  onTranscodingProgress: (cb: (progress: TranscoderProgress) => void): Promise<UnlistenFn> =>
    listen<TranscoderProgress>("melcora://transcoding-progress", (event) => cb(event.payload)),
  onPhotoMasterProgress: (cb: (progress: PhotoMasterProgress) => void): Promise<UnlistenFn> =>
    listen<PhotoMasterProgress>("melcora://photomaster-progress", (event) => cb(event.payload)),
  onBgModelProgress: (cb: (progress: BgModelProgress) => void): Promise<UnlistenFn> =>
    listen<BgModelProgress>("melcora://bg-model-progress", (event) => cb(event.payload)),
  onBgRemovalProgress: (cb: (progress: BgRemovalProgress) => void): Promise<UnlistenFn> =>
    listen<BgRemovalProgress>("melcora://bg-removal-progress", (event) => cb(event.payload)),
  onSettingsChanged: (cb: (settings: AppSettings) => void): Promise<UnlistenFn> =>
    listen<SettingsChangedPayload>("melcora://settings-changed", (event) => {
      if (acceptSettingsSnapshot(event.payload.settings, event.payload.revision)) {
        cb(event.payload.settings);
      }
    }),
  onLogEntry: (cb: (entry: LogEntry) => void): Promise<UnlistenFn> =>
    listen<LogEntry>("melcora://log-entry", (e) => cb(e.payload)),
  onFileDrop: (cb: (payload: NativeFileDropPayload) => void): Promise<UnlistenFn> =>
    listen<NativeFileDropPayload>("melcora://file-drop", (e) => cb(e.payload)),
  onReattachTab: (cb: (tag: string) => void): Promise<UnlistenFn> =>
    listen<string>("melcora://reattach-tab", (e) => cb(e.payload)),
  onConversionProgress: (cb: (progress: ConversionProgressEvent) => void): Promise<UnlistenFn> =>
    listen<ConversionProgressEvent>("melcora://conversion-progress", (e) => cb(e.payload)),
  onExtractionProgress: (cb: (progress: ExtractionProgressEvent) => void): Promise<UnlistenFn> =>
    listen<ExtractionProgressEvent>("melcora://extraction-progress", (e) => cb(e.payload)),
  onDownloadProgress: (cb: (progress: DownloadProgressEvent) => void): Promise<UnlistenFn> =>
    listen<DownloadProgressEvent>("melcora://download-progress", (e) => cb(e.payload)),
  onBackdropImageChanged: (cb: (payload: unknown) => void): Promise<UnlistenFn> =>
    listen("melcora://backdrop-image-changed", (e) => cb(e.payload)),
};

export function subscribeSafe<T>(
  register: (cb: (payload: T) => void) => Promise<UnlistenFn>,
  cb: (payload: T) => void,
): () => void {
  let disposed = false;
  let unlisten: UnlistenFn | undefined;
  register((payload) => {
    if (!disposed) cb(payload);
  }).then((fn) => {
    if (disposed) {
      fn();
    } else {
      unlisten = fn;
    }
  });
  return () => {
    disposed = true;
    unlisten?.();
  };
}
