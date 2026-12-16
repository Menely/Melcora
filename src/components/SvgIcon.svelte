<script lang="ts">
  import {
    ArrowDown,
    ArrowLeftRight,
    ArrowUp,
    ArrowUpRight,
    AudioWaveform,
    BookOpen,
    Box,
    Captions,
    Check,
    ChartColumnIncreasing,
    ChevronDown,
    ChevronRight,
    Clapperboard,
    ClipboardPaste,
    Copy,
    Crop,
    Download,
    Eraser,
    ExternalLink,
    FileCode,
    FileText,
    FolderOpen,
    GitBranch,
    House,
    Image,
    Info,
    Layers,
    LayoutGrid,
    Link,
    List,
    Menu,
    Minimize2,
    Minus,
    Package,
    Palette,
    Paperclip,
    Pause,
    Play,
    Plus,
    RotateCcw,
    Scissors,
    Settings,
    SlidersHorizontal,
    Sparkles,
    Square,
    Tags,
    Terminal,
    Trash,
    Upload,
    Video,
    Wrench,
    X,
  } from "@lucide/svelte";
  import type { Component } from "svelte";

  let {
    name = "Default",
    size = 16,
    strokeWidth = 1.7,
  }: {
    name?: string;
    size?: number;
    strokeWidth?: number;
  } = $props();

  const ICON_MAP: Record<string, Component<{ size?: number; strokeWidth?: number }>> = {
    Home: House,
    Converter: ArrowLeftRight,
    Extractor: FileCode,
    Downloader: Download,
    Transcoder: Clapperboard,
    Video: Video,
    Muxing: Layers,
    Downmix: AudioWaveform,
    Audio: AudioWaveform,
    AudioTrim: Scissors,
    MetadataEditor: Tags,
    Metadata: Tags,
    MetadataClear: Eraser,
    Trash: Trash,
    PhotoMaster: Crop,
    BackgroundRemover: Sparkles,
    Images: Image,
    PdfMaster: FileText,
    Documents: FileText,
    Analytics: ChartColumnIncreasing,
    GlobalLogs: Terminal,
    Logs: Terminal,
    Settings: Settings,
    Detach: ExternalLink,
    Reattach: Minimize2,
    ArrowUp: ArrowUp,
    ArrowDown: ArrowDown,
    ArrowUpRight: ArrowUpRight,
    Info: Info,
    Guide: BookOpen,
    Folder: FolderOpen,
    List: List,
    Tree: GitBranch,
    Subtitle: Captions,
    Font: Paperclip,
    Attachment: Paperclip,
    Package: Package,
    Reset: RotateCcw,
    Paste: ClipboardPaste,
    Copy: Copy,
    Upload: Upload,
    Link: Link,
    ChevronDown: ChevronDown,
    ChevronRight: ChevronRight,
    Check: Check,
    Plus: Plus,
    Close: X,
    Minimize: Minus,
    Maximize: Square,
    Menu: Menu,
    General: LayoutGrid,
    Palette: Palette,
    Wrench: Wrench,
    Sliders: SlidersHorizontal,
    Pause: Pause,
    Play: Play,
  };

  let ActiveIcon = $derived(ICON_MAP[name] ?? Box);
</script>

<span class="svg-icon" aria-hidden="true">
  <ActiveIcon {size} {strokeWidth} />
</span>

<style>
  .svg-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    line-height: 0;
    flex-shrink: 0;
  }
</style>
