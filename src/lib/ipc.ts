import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AnalyzedDownloadPayload,
  AppSettings,
  AuthStateDto,
  BootstrapState,
  ConversionOptions,
  ConversionProgress,
  ConversionResult,
  DownloadProgress,
  ExtractionFlags,
  ExtractionProgress,
  ExtractionResult,
  ExtractorTreeNode,
  FilterRuleInput,
  LogEntry,
  MediaInfoDetails,
  NativeFileDropPayload,
  ProbedExtractorFile,
  ScannedFileEntry,
  StatisticsData,
  VideoFormat,
} from "./types";

export function currentWindowLabel(): string {
  try {
    return getCurrentWebviewWindow().label;
  } catch {
    return "main";
  }
}

/** Нормализует ключ пути с учётом регистрозависимости ФС (`Windows` — case-insensitive, `Linux`/`macOS` — точный путь). */
export function normalizePathKey(path: string, osFamily = "windows"): string {
  return osFamily === "windows" ? path.toLowerCase() : path;
}

export async function pickFilesDialog(filters?: { name: string; extensions: string[] }[]): Promise<string[]> {
  const result = await open({
    multiple: true,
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

export const api = {
  getBootstrapState: () => invoke<BootstrapState>("get_bootstrap_state_cmd"),
  saveSettings: (settings: AppSettings) =>
    invoke<[AppSettings, boolean]>("save_settings_cmd", { settings }),
  applyAppearance: (themeIndex: number, backdropIndex: number) =>
    invoke<boolean>("apply_appearance_cmd", { themeIndex, backdropIndex }),
  getLogsHistory: () => invoke<LogEntry[]>("get_logs_history_cmd"),
  getStatistics: () => invoke<StatisticsData>("get_statistics_cmd"),
  registerToolLaunch: (tag?: string) =>
    invoke<void>("register_tool_launch_cmd", { tag: tag ?? null }),
  resetStatistics: () => invoke<StatisticsData>("reset_statistics_cmd"),
  pauseOperation: (key: string) => invoke<boolean>("pause_operation_cmd", { key }),
  resumeOperation: (key: string) => invoke<boolean>("resume_operation_cmd", { key }),
  cancelOperation: (key: string) => invoke<boolean>("cancel_operation_cmd", { key }),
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

  startConversion: (files: string[], options: ConversionOptions) =>
    invoke<ConversionResult[]>("start_conversion_cmd", { files, options }),

  probeExtractorFile: (filePath: string) =>
    invoke<ProbedExtractorFile>("probe_extractor_file_cmd", { filePath }),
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
  startExtraction: (nodes: ExtractorTreeNode[], outputDirectory: string, flags: ExtractionFlags) =>
    invoke<ExtractionResult[]>("start_extraction_cmd", { nodes, outputDirectory, flags }),

  analyzeDownloadUrl: (
    url: string,
    isAuthEnabled: boolean,
    useBrowserCookies: boolean,
    selectedBrowserIndex: number,
  ) =>
    invoke<AnalyzedDownloadPayload>("analyze_download_url_cmd", {
      url,
      isAuthEnabled,
      useBrowserCookies,
      selectedBrowserIndex,
    }),
  startDownload: (request: {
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
  }) => invoke<void>("start_download_cmd", { request }),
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
};

export const events = {
  onLogEntry: (cb: (entry: LogEntry) => void): Promise<UnlistenFn> =>
    listen<LogEntry>("melcora://log-entry", (e) => cb(e.payload)),
  onFileDrop: (cb: (payload: NativeFileDropPayload) => void): Promise<UnlistenFn> =>
    listen<NativeFileDropPayload>("melcora://file-drop", (e) => cb(e.payload)),
  onReattachTab: (cb: (tag: string) => void): Promise<UnlistenFn> =>
    listen<string>("melcora://reattach-tab", (e) => cb(e.payload)),
  onConversionProgress: (cb: (progress: ConversionProgress) => void): Promise<UnlistenFn> =>
    listen<ConversionProgress>("melcora://conversion-progress", (e) => cb(e.payload)),
  onExtractionProgress: (cb: (progress: ExtractionProgress) => void): Promise<UnlistenFn> =>
    listen<ExtractionProgress>("melcora://extraction-progress", (e) => cb(e.payload)),
  onDownloadProgress: (cb: (progress: DownloadProgress) => void): Promise<UnlistenFn> =>
    listen<DownloadProgress>("melcora://download-progress", (e) => cb(e.payload)),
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
