export type DownloaderLeftPane = "formats" | "logs" | "guide";

export interface AppSettings {
  SchemaVersion: number;
  AppName: string;
  Language?: string;
  SelectedThemeIndex: number;
  SelectedBackdropIndex: number;
  BackdropIntensity?: number;
  BackdropAtmosphere?: number;
  BackdropImagePath?: string;
  BackdropImageBlur?: number;
  BackdropImageOpacity?: number;
  VideoFormatIndex: number;
  VideoAudioCopyIndex: number;
  VideoAudioFormatIndex: number;
  VideoSubtitleModeIndex: number;
  VideoSubtitleFormatIndex: number;
  AudioFormatIndex: number;
  AudioAacEncoderIndex: number;
  QaacQualityIndex: number;
  DocumentFormatIndex: number;
  PhotoFormatIndex: number;
  PhotoQualityIndex: number;
  PngCompressionIndex: number;
  WavBitDepthIndex: number;
  FlacCompressionIndex: number;
  BitrateIndex: number;
  IsWebpLossless: boolean;
  OverwriteExisting: boolean;
  UseSuffixVideo: boolean;
  OverwriteVideo: boolean;
  SuffixVideo: string;
  UseSuffixAudio: boolean;
  OverwriteAudio: boolean;
  SuffixAudio: string;
  UseSuffixDocument: boolean;
  OverwriteDocument: boolean;
  SuffixDocument: string;
  UseSuffixImage: boolean;
  OverwriteImage: boolean;
  SuffixImage: string;
  ConverterActiveCategory: number;
  ConverterLeftPane: string;
  ConverterTargetDirectory: string;
  ConverterSaveAlongsideOriginal?: boolean;
  ConverterSharedConcurrencyEnabled: boolean;
  ConverterSharedConcurrency: number;
  ConverterConcurrencyVideo: number;
  ConverterConcurrencyAudio: number;
  ConverterConcurrencyDocument: number;
  ConverterConcurrencyImage: number;
  ConverterSharedSuffixEnabled: boolean;
  UseSuffixShared: boolean;
  SuffixShared: string;
  DownloadTypeIndex: number;
  DownloadQualityIndex: number;
  DownloadAudioFormatIndex: number;
  UseBrowserCookies: boolean;
  SelectedBrowserIndex: number;
  EmbedMetadata: boolean;
  IsAuthEnabled: boolean;
  DownloaderPackSubsIntoMkv: boolean;
  DownloaderInfoTab: string;
  DownloaderLeftPane?: "formats" | "logs" | "guide";
  DownloaderOutputDirectory: string;
  ExtractVideo: boolean;
  ExtractAudio: boolean;
  ExtractSubtitles: boolean;
  ExtractFonts: boolean;
  PackToContainers: boolean;
  CreateSubfolder: boolean;
  ExtractorLeftPane: string;
  ExtractorOutputDirectory: string;
  ExtractorSaveAlongsideOriginal?: boolean;
  TranscoderOptions?: TranscoderOptions;
  TranscoderSettingsTab?: "encoding" | "filters" | "streams" | "output";
  TranscoderLeftPane?: "files" | "logs" | "guide";
  PhotoMasterOptions?: PhotoMasterOptions;
  PhotoMasterSettingsTab?: "geometry" | "compression" | "output";
  PhotoMasterLeftPane?: "files" | "logs" | "guide";
  BackgroundRemoverOptions?: BackgroundRemoverOptions;
  BackgroundRemoverSettingsTab?: "model" | "output" | "edges";
  BackgroundRemoverLeftPane?: "files" | "logs" | "guide";
  WindowWidth: number;
  WindowHeight: number;
  WindowX: number;
  WindowY: number;
  RememberWindowSize: boolean;
}

export interface DailyActivityPoint {
  Date: string;
  Launches: number;
  Files: number;
  Seconds: number;
  Bytes: number;
}

export interface StatisticsData {
  TotalTranscodes?: number;
  TotalPhotoMasters?: number;
  TotalBgRemovals?: number;
  TotalToolLaunches: number;
  TotalProcessedFiles: number;
  TotalTimeInAppTicks: number;
  SessionCount: number;
  FirstSeenDate: string | null;
  TotalProcessedBytes: number;
  TotalConversions: number;
  TotalExtractions: number;
  TotalDownloads: number;
  TotalSuccessJobs: number;
  TotalFailedJobs: number;
  ToolLaunchesByTag: Record<string, number>;
  FilesByCategory: Record<string, number>;
  DailyActivity: DailyActivityPoint[];
}

export interface ToolDefinition {
  tag: string;
  title: string;
  description: string;
  category: string;
  isClosable: boolean;
  isAvailable: boolean;
}

export interface ToolCategoryInfo {
  tag: string;
  title: string;
  tools: ToolDefinition[];
}

/** Boundary controlling storage vs external read access. */
export type StorageControl = "application" | "runtimeManaged" | "externalRead";

/** Actual directory or source path and how it is used during the current run. */
export interface StorageEntry {
  id: string;
  title: string;
  path: string | null;
  openPath: string | null;
  control: StorageControl;
  description: string;
}

/** Snapshot of data locations, caches, and potential external read sources. */
export interface StorageReport {
  notices: string[];
  entries: StorageEntry[];
}

export interface BootstrapState {
  settings: AppSettings;
  settingsRevision: number;
  statistics: StatisticsData;
  tools: ToolDefinition[];
  categories: ToolCategoryInfo[];
  hasQaac: boolean;
  osFamily: string;
  backdropActive: boolean;
  appVersion: string;
  tempDir: string;
  logsDir: string;
  storage: StorageReport;
}

export interface SettingsChangedPayload {
  settings: AppSettings;
  revision: number;
}

export interface LogEntry {
  FormattedTimestamp: string;
  FullTimestamp: string;
  Level: string;
  Source: string;
  Message: string;
  ExceptionInfo: string;
}

export type FileCategory = "Video" | "Audio" | "Document" | "Image";

export interface ScannedFileEntry {
  path: string;
  name: string;
  sizeBytes: number;
  sizeFormatted: string;
  category: FileCategory;
}

export interface ConversionOptions {
  TargetDirectory: string;
  VideoFormatIndex: number;
  VideoAudioCopyIndex: number;
  VideoAudioFormatIndex?: number;
  VideoSubtitleModeIndex?: number;
  VideoSubtitleFormatIndex?: number;
  AudioFormatIndex: number;
  AudioAacEncoderIndex?: number;
  QaacQualityIndex: number;
  DocumentFormatIndex: number;
  PhotoFormatIndex: number;
  PhotoQualityIndex: number;
  PngCompressionIndex?: number;
  WavBitDepthIndex: number;
  FlacCompressionIndex: number;
  BitrateIndex: number;
  IsWebpLossless: boolean;
  OverwriteExisting?: boolean;
  OverwriteVideo?: boolean;
  SuffixVideo?: string;
  OverwriteAudio?: boolean;
  SuffixAudio?: string;
  OverwriteDocument?: boolean;
  SuffixDocument?: string;
  OverwriteImage?: boolean;
  SuffixImage?: string;
  ConcurrencyVideo?: number;
  ConcurrencyAudio?: number;
  ConcurrencyDocument?: number;
  ConcurrencyImage?: number;
  SaveAlongsideOriginal?: boolean;
  CategoryTargetDirectories?: Partial<Record<FileCategory, string>>;
  FileTargetDirectories?: Record<string, string>;
}

/** Window-scoped progress payload wrapping any tool progress report with `operationId`. */
export interface OperationProgressPayload<T> {
  operationId: string;
  progress: T;
}

export interface ConversionProgress {
  JobId: string;
  FileName: string;
  PercentComplete: number;
  CompletedJobs: number;
  TotalJobs: number;
  InputFilePath?: string | null;
  OverallPercent?: number | null;
}

export type ConversionProgressEvent = OperationProgressPayload<ConversionProgress>;

export interface ConversionResult {
  JobId: string;
  IsSuccess: boolean;
  OutputFilePath: string | null;
  ErrorMessage: string | null;
  Duration: { secs: number; nanos: number } | number;
  InputFilePath?: string | null;
}

export type TranscoderAccelerator = "cpu" | "nvenc" | "amf" | "qsv" | "vaapi" | "videotoolbox";

export interface TranscoderOptions {
  vaapiDevice?: string | null;
  container: "original" | "mkv" | "mp4" | "webm";
  accelerator: TranscoderAccelerator;
  codec: "h264" | "hevc" | "av1" | "vp9";
  rateControl: "crf" | "bitrate" | "lossless";
  quality: number;
  videoBitrateKbps: number;
  preset: string;
  pixelFormat: "auto" | "yuv420p" | "yuv420p10le";
  resolution: "original" | "2160p" | "1440p" | "1080p" | "720p" | "480p";
  fps: "original" | "60" | "30" | "24";
  fpsMode: "vfr" | "cfr";
  encoderProfile: "auto" | "baseline" | "main" | "high" | "main10";
  tune: "none" | "film" | "animation" | "grain" | "fastdecode";
  deinterlace: "off" | "yadif" | "bwdif";
  denoise: "off" | "light" | "medium" | "strong";
  deblock: "off" | "weak" | "strong";
  sharpen: "off" | "light" | "medium";
  grayscale: boolean;
  cropBlackBars: boolean;
  audioMode: "copy" | "aac" | "opus" | "remove";
  audioBitrateKbps: number;
  audioChannels: "original" | "stereo" | "mono";
  audioNormalizeMode: "off" | "ebu" | "balanced" | "web";
  subtitleMode: "copy" | "text" | "remove";
  outputDirectory: string;
  saveAlongsideOriginal: boolean;
  suffix: string;
  overwrite: boolean;
  preserveMetadata: boolean;
  maxConcurrent: number;
}

export type TranscoderProgress = OperationProgressPayload<ConversionProgress>;

export type PhotoMasterFormat = "original" | "webp" | "jpeg" | "png" | "avif";
export type PhotoMasterCompressionMode = "none" | "quality" | "targetSize";
export type PhotoMasterResizeMode = "none" | "width" | "height" | "fit" | "cover" | "percent";
export type PhotoMasterResizeFilter = "auto" | "lanczos" | "mitchell" | "point";

export interface PhotoMasterOptions {
  format: PhotoMasterFormat;
  compressionMode: PhotoMasterCompressionMode;
  quality: number;
  pngCompression: number;
  targetSizeKb: number;
  minQuality: number;
  cropBlackBars: boolean;
  resizeMode: PhotoMasterResizeMode;
  width: number;
  height: number;
  scalePercent: number;
  withoutEnlargement: boolean;
  resizeFilter: PhotoMasterResizeFilter;
  stripMetadata: boolean;
  preserveIcc: boolean;
  outputDirectory: string;
  saveAlongsideOriginal: boolean;
  suffix: string;
  overwrite: boolean;
  maxConcurrent: number;
}

export interface PhotoMasterJobInput {
  path: string;
  options: PhotoMasterOptions | null;
}

export type PhotoMasterProgress = OperationProgressPayload<ConversionProgress>;

export type BackgroundRemoverOutputMode = "transparent" | "solid" | "customImage" | "blur" | "mask";
export type BackgroundRemoverFormat = "png" | "webp" | "jpeg";

export interface BackgroundRemoverOptions {
  model: string;
  outputMode: BackgroundRemoverOutputMode;
  bgColorHex: string;
  bgImagePath: string;
  bgBlurSigma: number;
  format: BackgroundRemoverFormat;
  quality: number;
  pngCompression: number;
  alphaMatting: boolean;
  alphaMattingFgThreshold: number;
  alphaMattingBgThreshold: number;
  alphaMattingErodeSize: number;
  postProcessMask: boolean;
  outputDirectory: string;
  saveAlongsideOriginal: boolean;
  suffix: string;
  overwrite: boolean;
}

export interface BgModelInfo {
  id: string;
  fileName: string;
  category: string;
  estimatedSizeBytes: number;
  downloaded: boolean;
  sizeBytes: number | null;
  localPath: string;
}

export interface BgModelProgress {
  operationId: string;
  modelId: string;
  phase: "download" | "verify" | "complete";
  downloadedBytes: number;
  totalBytes: number;
}

export type BgRemovalProgress = OperationProgressPayload<ConversionProgress>;

export interface MediaStreamInfo {
  Index: number;
  Type: string;
  Codec: string;
  CodecLongName: string;
  Profile: string;
  Width: number;
  Height: number;
  Channels: number;
  Language: string;
  Filename: string;
  Title: string;
}

export interface ExtractionFlags {
  ExtractVideo: boolean;
  ExtractAudio: boolean;
  ExtractSubtitles: boolean;
  ExtractFonts: boolean;
  PackToContainers: boolean;
  CreateSubfolder: boolean;
}

export interface ExtractorTreeNode {
  DisplayText: string;
  IconGlyph: string;
  FilePath: string;
  TrackIndex: number;
  TrackType: string;
  Codec: string;
  Language: string;
  TrackTitle: string;
  FileSizeStr: string;
  IsFileNode: boolean;
  IsVisible: boolean;
  CheckState: boolean | null;
  IsExpanded: boolean;
  KnownStreams: MediaStreamInfo[] | null;
  Children: ExtractorTreeNode[];
}

export type FilterRuleMap = Record<string, Record<string, Record<string, string>>>;

export interface ProbedExtractorFile {
  node: ExtractorTreeNode;
  availableOptions: FilterRuleMap;
}

export interface FilterRuleInput {
  trackType: string;
  property: string;
  value: string;
}

export interface ExtractionProgress {
  JobId: string;
  FileName: string;
  PercentComplete: number;
  CompletedJobs: number;
}

export type ExtractionProgressEvent = OperationProgressPayload<ExtractionProgress>;

export interface ExtractionResult {
  JobId: string;
  IsSuccess: boolean;
  ErrorMessage: string;
  InputFilePath?: string | null;
  OutputPath?: string | null;
}

export interface VideoFormat {
  FormatId: string;
  Extension: string;
  Resolution: string;
  FileSize: string;
  VideoCodec: string;
  AudioCodec: string;
  Fps: string;
  Note: string;
  AudioStatus: string;
  Hdr: string;
  Bitrate: string;
  Language: string;
}

export interface VideoFormatGroup {
  Quality: string;
  IsSeparator: boolean;
  Formats: VideoFormat[];
  SelectedIndex: number | null;
  IsSelected: boolean;
}

export interface SubtitleFormat {
  LanguageCode: string;
  Name: string;
  Ext: string;
  IsAutoGenerated: boolean;
}

export interface SubtitleFormatGroup {
  LanguageCode: string;
  Formats: SubtitleFormat[];
  SelectedIndex: number | null;
  IsSelected: boolean;
}

export interface VideoMetadata {
  Id: string;
  Title: string;
  Channel: string;
  ViewCount: string;
  Duration: string;
  ThumbnailUrl: string;
  Formats: VideoFormat[];
  Subtitles: SubtitleFormat[];
}

export interface GroupedMediaFormats {
  VideoGroups: VideoFormatGroup[];
  AudioGroups: VideoFormatGroup[];
  SubtitleGroups: SubtitleFormatGroup[];
  DefaultVideoIndex: number | null;
  DefaultAudioIndex: number | null;
  DefaultSubtitleIndex: number | null;
}

export interface AnalyzedDownloadPayload {
  metadata: VideoMetadata;
  grouped: GroupedMediaFormats;
}

export interface DownloadProgress {
  Percent: number;
  Speed: string;
  Eta: string;
  TotalSize: string;
  StatusLine: string;
}

export type DownloadProgressEvent = OperationProgressPayload<DownloadProgress>;

export interface AuthPreset {
  Name: string;
  Url: string;
  Login: string;
  Password: string;
}

export interface AuthStateDto {
  presets: AuthPreset[];
  selectedIndex: number;
}

export interface MediaInfoVideoStream {
  Index: number;
  Codec: string;
  CodecLongName: string;
  Resolution: string;
  AspectRatio: string;
  Fps: string;
  BitrateFormatted: string;
  PixelFormat: string;
  ColorSpace: string;
  DynamicRange: string;
}

export interface MediaInfoAudioStream {
  Index: number;
  Codec: string;
  CodecLongName: string;
  ChannelsFormatted: string;
  SampleRateFormatted: string;
  BitrateFormatted: string;
  Language: string;
  Title: string;
}

export interface MediaInfoSubtitleStream {
  Index: number;
  Codec: string;
  Language: string;
  Title: string;
}

export interface MediaInfoDetails {
  FilePath: string;
  FileName: string;
  FileSizeFormatted: string;
  FormatName: string;
  DurationFormatted: string;
  OverallBitrateFormatted: string;
  VideoStreams: MediaInfoVideoStream[];
  AudioStreams: MediaInfoAudioStream[];
  SubtitleStreams: MediaInfoSubtitleStream[];
  RawJsonReport: string;
  FormattedTextReport: string;
}

export interface NativeFileDropPayload {
  windowLabel: string;
  paths: string[];
}

/** Status of a single external tool in the package catalog. */
export interface ToolPackageStatus {
  id: string;
  name: string;
  installed_version: string | null;
  available_version: string | null;
  installed: boolean;
  available: boolean;
  path: string;
  size: number | null;
  license: string | null;
}

/** Snapshot of the local toolset and available GitHub release packages. */
export interface ToolPackagesCatalog {
  platform: string;
  tools_directory: string;
  generated_at: string | null;
  warning: string | null;
  busy_id: string | null;
  packages: ToolPackageStatus[];
}

/** Package install progress: extraction and commit are reported separately from download. */
export interface ToolPackageProgress {
  operation_id: string;
  id: string;
  phase: "download" | "verify" | "install" | "complete";
  downloaded: number;
  total: number;
}
