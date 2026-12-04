<script lang="ts">
  import { onMount } from "svelte";
  import ExtractorFilterSidebar from "../components/ExtractorFilterSidebar.svelte";
  import PathProgressField from "../components/PathProgressField.svelte";
  import StreamTree from "../components/StreamTree.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import { slidingPill } from "../lib/slidingPill";
  import {
    api,
    events,
    normalizePathKey,
    pickDirectoryDialog,
    pickFilesDialog,
    subscribeSafe,
  } from "../lib/ipc";
  import type {
    AppSettings,
    ExtractionFlags,
    ExtractionProgress,
    ExtractionResult,
    ExtractorTreeNode,
    FilterRuleInput,
    FilterRuleMap,
    LogEntry,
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
  let availableOptions = $state<FilterRuleMap>({});
  let selectedRules = $state<FilterRuleInput[]>([]);
  let leftPane = $state<"files" | "tree" | "logs">("tree");
  let outputDirectory = $state("");
  let extractVideo = $state(true);
  let extractAudio = $state(true);
  let extractSubtitles = $state(true);
  let extractFonts = $state(true);
  let packToContainers = $state(false);
  let createSubfolder = $state(true);
  let syncedSettings = false;
  let lastSavedSig = "";
  let autoSaveTimer: ReturnType<typeof setTimeout> | null = null;

  let isScanning = $state(false);
  let isExtracting = $state(false);
  let progressPercent = $state(0);
  let statusText = $state("");
  let results = $state<ExtractionResult[]>([]);

  function buildExtractorSettings(): AppSettings {
    return {
      ...settings,
      ...currentFlags(),
      ExtractorLeftPane: leftPane,
      ExtractorOutputDirectory: outputDirectory.trim(),
    };
  }

  $effect(() => {
    if (!syncedSettings) {
      extractVideo = settings.ExtractVideo;
      extractAudio = settings.ExtractAudio;
      extractSubtitles = settings.ExtractSubtitles;
      extractFonts = settings.ExtractFonts;
      packToContainers = settings.PackToContainers;
      createSubfolder = settings.CreateSubfolder;
      leftPane =
        settings.ExtractorLeftPane === "files" || settings.ExtractorLeftPane === "logs"
          ? settings.ExtractorLeftPane
          : "tree";
      outputDirectory = settings.ExtractorOutputDirectory ?? "";
      syncedSettings = true;
      lastSavedSig = JSON.stringify(buildExtractorSettings());
    }
  });

  $effect(() => {
    if (!syncedSettings) return;
    const next = buildExtractorSettings();
    const sig = JSON.stringify(next);
    if (sig === lastSavedSig) return;
    if (autoSaveTimer !== null) clearTimeout(autoSaveTimer);
    autoSaveTimer = setTimeout(() => {
      autoSaveTimer = null;
      lastSavedSig = sig;
      api.saveSettings(next).then(([saved]) => onSettingsChanged(saved)).catch(() => {});
    }, 250);
  });

  $effect(() => {
    if (isActive && incomingPaths.length > 0) {
      const batch = [...incomingPaths];
      onConsumeIncoming();
      addFiles(batch);
    }
  });

  onMount(() => {
    const unProg = subscribeSafe(events.onExtractionProgress, (report: ExtractionProgress) => {
      const total = Math.max(1, nodes.length);
      const pct = Math.min(
        100,
        Math.max(0, (report.CompletedJobs * 100 + report.PercentComplete) / total),
      );
      progressPercent = pct;
      statusText = `${report.FileName} (${report.CompletedJobs} / ${total})`;
    });

    return () => {
      unProg();
      if (autoSaveTimer !== null) clearTimeout(autoSaveTimer);
    };
  });

  let failedMessages = $derived(
    results.filter((r) => !r.IsSuccess).map((r) => r.ErrorMessage || "Ошибка извлечения"),
  );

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
      // сохранение флагов не блокирует интерфейс
    }
  }

  let scanCancelled = false;

  async function addFiles(rawPaths: string[]) {
    if (rawPaths.length === 0) return;
    isScanning = true;
    scanCancelled = false;
    statusText = "Сканирование потоков ffprobe...";
    try {
      const scanned = await api.scanPathsForFiles(rawPaths);
      const existing = new Set(nodes.map((n) => normalizePathKey(n.FilePath, osFamily)));
      const candidates = scanned.filter((item) => {
        const key = normalizePathKey(item.path, osFamily);
        if (existing.has(key)) return false;
        existing.add(key);
        return true;
      });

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
        const first = nodes[0].FilePath;
        const slash = Math.max(first.lastIndexOf("\\"), first.lastIndexOf("/"));
        if (slash > 0) outputDirectory = first.slice(0, slash);
      }
      await applyFilters(null);
      statusText = `Готово (файлов: ${nodes.length})`;
    } catch (err) {
      statusText = `Ошибка анализа: ${String(err)}`;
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
    applyFilters(trackType);
  }

  function refreshFileState(file: ExtractorTreeNode) {
    const visible = file.Children.filter((c) => c.IsVisible);
    const checked = visible.filter((c) => c.CheckState === true).length;
    if (visible.length === 0 || checked === 0) file.CheckState = false;
    else if (checked === visible.length) file.CheckState = true;
    else file.CheckState = null;
  }

  function toggleFileCheck(fileIdx: number) {
    const copy = [...nodes];
    const file = copy[fileIdx];
    const nextState = file.CheckState !== true;
    for (const ch of file.Children) {
      if (ch.IsVisible) ch.CheckState = nextState;
    }
    refreshFileState(file);
    nodes = copy;
  }

  function toggleTrackCheck(fileIdx: number, trackIndex: number) {
    const copy = [...nodes];
    const file = copy[fileIdx];
    for (const ch of file.Children) {
      if (ch.TrackIndex === trackIndex) ch.CheckState = ch.CheckState !== true;
    }
    refreshFileState(file);
    nodes = copy;
  }

  function removeFile(path: string) {
    nodes = nodes.filter((n) => n.FilePath !== path);
    rebuildAvailableOptions();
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
    if (folder) outputDirectory = folder;
  }

  async function startExtraction() {
    if (nodes.length === 0 || !outputDirectory.trim() || isExtracting) return;
    await persistExtractorSettings();
    isExtracting = true;
    progressPercent = 0;
    results = [];
    statusText = `0 / ${nodes.length}`;
    try {
      const list = await api.startExtraction(nodes, outputDirectory.trim(), currentFlags());
      results = list;
      const errCount = list.filter((r) => !r.IsSuccess).length;
      progressPercent = 100;
      statusText = errCount > 0 ? `Завершено с ошибками (${errCount})` : `Готово (${list.length})`;
    } catch (err) {
      statusText = `Остановлено: ${String(err)}`;
    } finally {
      isExtracting = false;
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
  <!-- ===== ЛЕВАЯ КОЛОНКА (65%) ===== -->
  <section class="left-col">
    <header class="col-header">
      <div class="title-wrap">
        <h2>Экстрактор</h2>
        {#if nodes.length > 0}
          <span class="count-pill tabular">{nodes.length}</span>
        {/if}
      </div>

      <div class="header-actions">
        {#if nodes.length > 0}
          <button class="btn" disabled={isScanning || isExtracting} onclick={pickFiles}>
            <SvgIcon name="Plus" size={13} />
            <span>Файлы</span>
          </button>
          <button class="btn" disabled={isScanning || isExtracting} onclick={pickFolder}>
            <SvgIcon name="Folder" size={13} />
            <span>Папка</span>
          </button>
          <button
            type="button"
            class="btn"
            disabled={isExtracting || isScanning}
            title="Очистить список"
            aria-label="Очистить список файлов"
            onclick={() => {
              nodes = [];
              selectedRules = [];
              availableOptions = {};
              results = [];
              progressPercent = 0;
              statusText = "";
            }}
          >
            <SvgIcon name="Trash" size={13} />
          </button>
        {/if}

        <div class="segmented" use:slidingPill={leftPane}>
          <button
            class="seg-btn"
            class:active={leftPane === "files"}
            title="Список файлов"
            onclick={() => (leftPane = "files")}
          >
            <SvgIcon name="List" size={13} />
            <span>Файлы</span>
          </button>
          <button
            class="seg-btn"
            class:active={leftPane === "tree"}
            title="Дерево потоков"
            onclick={() => (leftPane = "tree")}
          >
            <SvgIcon name="Tree" size={13} />
            <span>Потоки</span>
          </button>
          <button
            class="seg-btn"
            class:active={leftPane === "logs"}
            title="Журнал логов"
            onclick={() => (leftPane = "logs")}
          >
            <SvgIcon name="Logs" size={13} />
            <span>Логи</span>
          </button>
        </div>
      </div>
    </header>

    <div class="work-area">
      {#key leftPane === "logs"}
        <div class="sub-pane-enter">
          {#if leftPane === "logs"}
            <ToolLogsPanel
              {logs}
              source="Extractor"
              compact={true}
              emptyText="Логи извлечения потоков появятся здесь."
            />
          {:else}
            <StreamTree
              {nodes}
              viewMode={leftPane}
              disabled={isScanning || isExtracting}
              onPickFiles={pickFiles}
              onPickFolder={pickFolder}
              onToggleExpand={(idx) => {
                nodes[idx].IsExpanded = !nodes[idx].IsExpanded;
                nodes = [...nodes];
              }}
              onToggleFile={toggleFileCheck}
              onToggleTrack={toggleTrackCheck}
              onRemoveFile={removeFile}
            />
          {/if}
        </div>
      {/key}
    </div>

    <div class="bottom-bar panel">
      <div class="dir-line">
        <PathProgressField
          id="extractor-target-dir"
          ariaLabel="Папка для сохранения потоков"
          bind:value={outputDirectory}
          placeholder="Выберите папку для сохранения потоков..."
          disabled={isExtracting}
          active={isExtracting || isScanning}
          indeterminate={isScanning}
          progress={progressPercent}
          {statusText}
        />
        <button class="btn" disabled={isExtracting} onclick={pickOutDir}>Обзор...</button>
      </div>

      <div class="actions-line">
        <button
          class="btn btn-lg"
          disabled={!outputDirectory.trim()}
          onclick={() => api.openPathInShell(outputDirectory.trim(), false)}
        >
          <SvgIcon name="Folder" size={14} />
          <span>Открыть папку</span>
        </button>

        {#if isExtracting || isScanning}
          <button
            class="btn btn-lg btn-danger action-main"
            onclick={() => {
              if (isScanning) {
                scanCancelled = true;
                void api.cancelOperation("extractor-probe");
              } else {
                void api.cancelOperation("extractor");
              }
            }}
          >
            Отменить
          </button>
        {:else}
          <button
            class="btn btn-lg btn-primary action-main"
            disabled={nodes.length === 0 || !outputDirectory.trim() || isScanning}
            onclick={startExtraction}
          >
            Начать извлечение
          </button>
        {/if}
      </div>

      {#if failedMessages.length > 0}
        <div class="err-strip">{failedMessages[0]}</div>
      {/if}
    </div>
  </section>

  <!-- ===== ПРАВАЯ КОЛОНКА (35%) ===== -->
  <aside class="right-col">
    <header class="col-header">
      <h2>Настройки</h2>
    </header>

    <ExtractorFilterSidebar
      {availableOptions}
      {selectedRules}
      bind:extractVideo
      bind:extractAudio
      bind:extractSubtitles
      bind:extractFonts
      bind:packToContainers
      bind:createSubfolder
      disabled={isScanning || isExtracting}
      onTypeFlagChange={onTypeFlagChange}
      onOptionFlagChange={persistExtractorSettings}
      onToggleRule={toggleRule}
      onResetFilters={() => {
        selectedRules = [];
        applyFilters(null);
      }}
    />
  </aside>
</div>

<style>
  .tool-grid {
    height: 100%;
    padding: var(--layout-top) var(--layout-inset) var(--layout-inset);
    display: grid;
    grid-template-columns: minmax(0, 1.85fr) minmax(300px, 1fr);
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

  .count-pill {
    padding: 1px 7px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 600;
    background: var(--accent-soft);
    color: var(--text-primary);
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
    min-height: var(--bottom-card-height);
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

  .err-strip {
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--danger-soft);
    color: var(--danger-ink);
    font-size: 11.5px;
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
