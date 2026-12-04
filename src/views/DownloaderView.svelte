<script lang="ts">
  import { mergeSettingsDraft } from "../lib/settingsDraft";
  import { onMount } from "svelte";
  import FormatSelectors from "../components/FormatSelectors.svelte";
  import PathProgressField from "../components/PathProgressField.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import { slidingPill } from "../lib/slidingPill";
  import { api, events, pickDirectoryDialog, subscribeSafe } from "../lib/ipc";
  import type {
    AppSettings,
    AuthPreset,
    DownloadProgress,
    GroupedMediaFormats,
    LogEntry,
    SubtitleFormat,
    VideoFormat,
    VideoMetadata,
  } from "../lib/types";

  let {
    settings,
    osFamily = "windows",
    logs = [],
    onSettingsChanged = (_s: AppSettings) => {},
  }: {
    settings: AppSettings;
    osFamily?: string;
    logs?: LogEntry[];
    onSettingsChanged?: (s: AppSettings) => void;
  } = $props();

  const ALL_BROWSERS = [
    { value: 0, label: "Chrome" },
    { value: 1, label: "Edge" },
    { value: 2, label: "Firefox" },
    { value: 3, label: "Opera" },
    { value: 4, label: "Safari" },
    { value: 5, label: "Vivaldi" },
    { value: 6, label: "Brave" },
  ] as const;
  const AUDIO_TARGETS = ["MP3", "M4A", "FLAC"];

  let availableBrowsers = $derived(
    osFamily === "macos" ? ALL_BROWSERS : ALL_BROWSERS.filter((item) => item.value !== 4),
  );

  let url = $state("");
  let analyzedUrl = $state("");
  let outputDirectory = $state("");
  let downloadTypeIndex = $state(0);
  let audioFormatIndex = $state(0);
  let isAuthEnabled = $state(false);
  let useBrowserCookies = $state(false);
  let selectedBrowserIndex = $state(0);
  let embedMetadata = $state(true);
  let packSubsIntoMkv = $state(true);
  let syncedSettings = false;
  let previousSettings: AppSettings | null = null;
  let lastSavedSig = "";
  let autoSaveTimer: ReturnType<typeof setTimeout> | null = null;

  let authPresets = $state<AuthPreset[]>([]);
  let selectedAuthIdx = $state(-1);
  let newAuthUrl = $state("");
  let newAuthName = $state("");
  let newAuthLogin = $state("");
  let newAuthPassword = $state("");

  let infoTab = $state<"info" | "logs">("info");
  let isAnalyzing = $state(false);
  let isDownloading = $state(false);
  let metadata = $state<VideoMetadata | null>(null);
  let grouped = $state<GroupedMediaFormats | null>(null);

  let selectedVideoGroupIdx = $state(0);
  let selectedVideoFormatIdx = $state(0);
  let selectedAudioGroupIdx = $state(0);
  let selectedAudioFormatIdx = $state(0);
  let selectedSubGroupIdx = $state(0);
  let selectedSubFormatIdx = $state(0);

  let progressPercent = $state(0);
  let speedText = $state("--");
  let etaText = $state("--");
  let sizeSummary = $state("--");
  let statusText = $state("Готов к анализу");

  function buildDownloaderSettings(): AppSettings {
    return {
      ...settings,
      DownloadTypeIndex: downloadTypeIndex,
      DownloadAudioFormatIndex: audioFormatIndex,
      IsAuthEnabled: isAuthEnabled,
      UseBrowserCookies: useBrowserCookies,
      SelectedBrowserIndex: selectedBrowserIndex,
      EmbedMetadata: embedMetadata,
      DownloaderPackSubsIntoMkv: packSubsIntoMkv,
      DownloaderInfoTab: infoTab,
      DownloaderOutputDirectory: outputDirectory.trim(),
    };
  }

  $effect(() => {
    if (settings !== previousSettings) {
      const effectiveSettings = mergeSettingsDraft(previousSettings, settings, buildDownloaderSettings());
      if (autoSaveTimer !== null) {
        clearTimeout(autoSaveTimer);
        autoSaveTimer = null;
      }
      previousSettings = settings;

      downloadTypeIndex = effectiveSettings.DownloadTypeIndex;
      audioFormatIndex = effectiveSettings.DownloadAudioFormatIndex;
      isAuthEnabled = effectiveSettings.IsAuthEnabled;
      useBrowserCookies = effectiveSettings.UseBrowserCookies;
      selectedBrowserIndex =
        osFamily !== "macos" && effectiveSettings.SelectedBrowserIndex === 4
          ? 0
          : effectiveSettings.SelectedBrowserIndex;
      embedMetadata = effectiveSettings.EmbedMetadata;
      packSubsIntoMkv = effectiveSettings.DownloaderPackSubsIntoMkv ?? true;
      infoTab = effectiveSettings.DownloaderInfoTab === "logs" ? "logs" : "info";
      outputDirectory = effectiveSettings.DownloaderOutputDirectory ?? "";
      syncedSettings = true;
      lastSavedSig = JSON.stringify(settings);
    }
  });

  $effect(() => {
    if (osFamily !== "macos" && selectedBrowserIndex === 4) {
      selectedBrowserIndex = 0;
    }
  });

  $effect(() => {
    if (!syncedSettings) return;
    const next = buildDownloaderSettings();
    const sig = JSON.stringify(next);
    if (sig === lastSavedSig) return;
    if (autoSaveTimer !== null) clearTimeout(autoSaveTimer);
    autoSaveTimer = setTimeout(() => {
      autoSaveTimer = null;
      lastSavedSig = sig;
      api.saveSettings(next).then(([saved]) => onSettingsChanged(saved)).catch((err) => { statusText = `Не удалось сохранить настройки: ${String(err)}`; lastSavedSig = ""; });
    }, 250);
  });

  onMount(() => {
    api.getAuthState().then((auth) => {
      authPresets = auth.presets;
      selectedAuthIdx = auth.selectedIndex;
    });

    const unProg = subscribeSafe(events.onDownloadProgress, (report: DownloadProgress) => {
      if (!isDownloading) return;
      progressPercent = report.Percent;
      speedText = report.Speed || "--";
      etaText = report.Eta || "--";
      statusText = report.StatusLine || "Загрузка...";
      api
        .formatDownloadSummary(report.Percent, report.TotalSize, currentVideoFormat(), currentAudioFormat())
        .then(([summary]) => {
          sizeSummary = summary;
        });
    });

    return () => {
      unProg();
      if (autoSaveTimer !== null) clearTimeout(autoSaveTimer);
    };
  });

  let isAnalyzedForCurrentUrl = $derived(
    Boolean(metadata && grouped && url.trim() && url.trim() === analyzedUrl),
  );

  function handleUrlInput(value: string) {
    url = value;
    if (value.trim() !== analyzedUrl) {
      metadata = null;
      grouped = null;
    }
  }

  function currentVideoFormat(): VideoFormat | null {
    const g = grouped?.VideoGroups[selectedVideoGroupIdx];
    return g?.Formats[selectedVideoFormatIdx] ?? g?.Formats[0] ?? null;
  }

  function currentAudioFormat(): VideoFormat | null {
    const g = grouped?.AudioGroups[selectedAudioGroupIdx];
    return g?.Formats[selectedAudioFormatIdx] ?? g?.Formats[0] ?? null;
  }

  function currentSubtitleFormat(): SubtitleFormat | null {
    const sg = grouped?.SubtitleGroups[selectedSubGroupIdx];
    if (!sg) return null;
    return sg.Formats[selectedSubFormatIdx] ?? sg.Formats[sg.SelectedIndex ?? 0] ?? sg.Formats[0] ?? null;
  }

  let selectedVideoSummary = $derived.by(() => {
    if (downloadTypeIndex === 1) return "Отключено";
    const vf = currentVideoFormat();
    if (!vf) return "Не выбрано";
    return `${vf.Resolution} • ${vf.Extension.toUpperCase()}`;
  });

  let selectedAudioSummary = $derived.by(() => {
    const af = currentAudioFormat();
    if (!af) return "Не выбрано";
    return af.AudioStatus || `${af.Extension.toUpperCase()} ${af.Language}`.trim();
  });

  let selectedSubSummary = $derived.by(() => {
    if (downloadTypeIndex !== 2) return "Нет";
    const sf = currentSubtitleFormat();
    return sf ? `${sf.LanguageCode.toUpperCase()} (${sf.Ext})` : "Не выбрано";
  });

  async function persistDownloaderSettings() {
    if (autoSaveTimer !== null) {
      clearTimeout(autoSaveTimer);
      autoSaveTimer = null;
    }
    const updated = buildDownloaderSettings();
    lastSavedSig = JSON.stringify(updated);
    try {
      const [saved] = await api.saveSettings(updated);
      onSettingsChanged(saved);
    } catch {
      // сохранение настроек не блокируем работой
    }
  }

  async function pasteUrl() {
    try {
      const clip = (await navigator.clipboard.readText()).trim();
      if (clip) handleUrlInput(clip);
    } catch {
      // буфер обмена недоступен
    }
  }

  async function pickOutDir() {
    const folder = await pickDirectoryDialog();
    if (folder) outputDirectory = folder;
  }

  async function analyze() {
    const trimmed = url.trim();
    if (!trimmed || isAnalyzing || isDownloading) return;
    isAnalyzing = true;
    progressPercent = 0;
    statusText = "Анализ ссылки через yt-dlp...";
    try {
      const payload = await api.analyzeDownloadUrl(
        trimmed,
        isAuthEnabled,
        useBrowserCookies,
        selectedBrowserIndex,
      );
      metadata = payload.metadata;
      grouped = payload.grouped;
      analyzedUrl = trimmed;

      selectedVideoGroupIdx = payload.grouped.DefaultVideoIndex ?? 0;
      selectedVideoFormatIdx =
        payload.grouped.VideoGroups[selectedVideoGroupIdx]?.SelectedIndex ?? 0;
      selectedAudioGroupIdx = payload.grouped.DefaultAudioIndex ?? 0;
      selectedAudioFormatIdx =
        payload.grouped.AudioGroups[selectedAudioGroupIdx]?.SelectedIndex ?? 0;
      selectedSubGroupIdx = payload.grouped.DefaultSubtitleIndex ?? 0;
      selectedSubFormatIdx =
        payload.grouped.SubtitleGroups[selectedSubGroupIdx]?.SelectedIndex ?? 0;
      statusText = "Форматы получены";
    } catch (err) {
      statusText = `Ошибка анализа: ${String(err)}`;
    } finally {
      isAnalyzing = false;
    }
  }

  function buildFormatSelector(): string {
    const vf = currentVideoFormat();
    const af = currentAudioFormat();
    if (downloadTypeIndex === 1) return af?.FormatId || "bestaudio/best";
    if (vf && af) return `${vf.FormatId}+${af.FormatId}/best`;
    return vf?.FormatId || "bestvideo+bestaudio/best";
  }

  async function startDownload() {
    if (!isAnalyzedForCurrentUrl || !outputDirectory.trim() || isDownloading) return;
    await persistDownloaderSettings();
    isDownloading = true;
    progressPercent = 0;
    statusText = "Запуск загрузки...";
    const vf = currentVideoFormat();
    const sub = currentSubtitleFormat();

    try {
      await api.startDownload({
        url: url.trim(),
        outputDirectory: outputDirectory.trim(),
        formatSelector: buildFormatSelector(),
        downloadTypeIndex,
        audioFormatIndex,
        videoExtension: vf?.Extension ?? null,
        subtitleLanguage: sub?.LanguageCode ?? null,
        subtitleIsAuto: sub?.IsAutoGenerated ?? false,
        packSubsIntoMkv,
        embedMetadata,
        isAuthEnabled,
        useBrowserCookies,
        selectedBrowserIndex,
      });
      progressPercent = 100;
      statusText = "Загрузка завершена";
    } catch (err) {
      statusText = `Ошибка загрузки: ${String(err)}`;
    } finally {
      isDownloading = false;
    }
  }

  async function selectAuthPreset(idx: number) {
    selectedAuthIdx = idx;
    await api.saveAuthState({ presets: authPresets, selectedIndex: idx });
  }

  async function saveNewPreset() {
    if (!newAuthName.trim() || !newAuthUrl.trim()) return;
    const nextList = [
      ...authPresets,
      {
        Name: newAuthName.trim(),
        Url: newAuthUrl.trim(),
        Login: newAuthLogin.trim(),
        Password: newAuthPassword,
      },
    ];
    authPresets = nextList;
    selectedAuthIdx = nextList.length - 1;
    newAuthUrl = "";
    newAuthName = "";
    newAuthLogin = "";
    newAuthPassword = "";
    await api.saveAuthState({ presets: authPresets, selectedIndex: selectedAuthIdx });
    statusText = "Шаблон авторизации сохранён";
  }
</script>

<div class="tool-grid">
  <!-- ===== ЛЕВАЯ КОЛОНКА (65%) ===== -->
  <section class="left-col">
    <header class="col-header">
      <h2>Загрузчик</h2>
    </header>

    <!-- Блок превью видео -->
    {#if metadata}
      <div class="preview-card drop-surface">
        {#if metadata.ThumbnailUrl}
          <img class="thumb" src={metadata.ThumbnailUrl} alt={metadata.Title} />
        {/if}
        <div class="preview-info">
          <div class="preview-title" title={metadata.Title || "Без названия"}>{metadata.Title || "Без названия"}</div>
          <div class="preview-channel" title={metadata.Channel}>{metadata.Channel}</div>
          <div class="preview-meta">
            {#if metadata.ViewCount}<span>{metadata.ViewCount}</span>{/if}
            {#if metadata.Duration}<span>• {metadata.Duration}</span>{/if}
          </div>
        </div>
      </div>
    {:else}
      <div class="preview-empty drop-surface">
        <span class="preview-ico"><SvgIcon name="Link" size={28} /></span>
        <span class="preview-empty-text">Ожидание ссылки на медиа (YouTube, HLS, DASH)</span>
      </div>
    {/if}

    <!-- Таблица форматов -->
    <div class="formats-host">
      <FormatSelectors
        {grouped}
        {downloadTypeIndex}
        bind:selectedVideoGroupIdx
        bind:selectedVideoFormatIdx
        bind:selectedAudioGroupIdx
        bind:selectedAudioFormatIdx
        bind:selectedSubGroupIdx
        bind:selectedSubFormatIdx
      />
    </div>

    <!-- Нижняя карточка управления загрузкой -->
    <div class="bottom-card panel">
      <div class="input-line">
        <input
          class="field flex-1"
          aria-label="Ссылка на видео или аудио"
          value={url}
          disabled={isAnalyzing || isDownloading}
          placeholder="Вставьте ссылку на видео или аудио..."
          oninput={(e) => handleUrlInput(e.currentTarget.value)}
          onkeydown={(e) => {
            if (e.key === "Enter") {
              if (isAnalyzedForCurrentUrl) startDownload();
              else analyze();
            }
          }}
        />
        <button
          type="button"
          class="btn btn-icon"
          title="Вставить URL из буфера"
          aria-label="Вставить URL из буфера обмена"
          disabled={isAnalyzing || isDownloading}
          onclick={pasteUrl}
        >
          <SvgIcon name="Paste" size={14} />
        </button>

        {#if isDownloading || isAnalyzing}
          <button
            class="btn btn-danger action-w"
            onclick={() => api.cancelOperation(isAnalyzing ? "downloader-analyze" : "downloader")}
          >
            Отмена
          </button>
        {:else if isAnalyzedForCurrentUrl}
          <button
            class="btn btn-primary action-w"
            disabled={!outputDirectory.trim()}
            onclick={startDownload}
          >
            Скачать
          </button>
        {:else}
          <button
            class="btn btn-primary action-w"
            disabled={!url.trim()}
            onclick={analyze}
          >
            Анализировать
          </button>
        {/if}
      </div>

      <div class="input-line">
        <PathProgressField
          bind:value={outputDirectory}
          placeholder="Выберите папку для сохранения загрузки..."
          ariaLabel="Папка для сохранения загрузки"
          disabled={isDownloading}
          active={isDownloading || isAnalyzing}
          indeterminate={isAnalyzing}
          progress={progressPercent}
          {statusText}
        />
        <button
          type="button"
          class="btn btn-icon"
          title="Открыть папку"
          aria-label="Открыть папку сохранения"
          disabled={!outputDirectory.trim()}
          onclick={() => api.openPathInShell(outputDirectory.trim(), false)}
        >
          <SvgIcon name="Folder" size={14} />
        </button>
        <button class="btn action-w" disabled={isDownloading} onclick={pickOutDir}>Обзор...</button>
      </div>
    </div>
  </section>

  <!-- ===== ПРАВАЯ КОЛОНКА (35%) ===== -->
  <aside class="right-col">
    <header class="col-header">
      <h2>Настройки</h2>
    </header>

    <div class="settings-panel panel scroll-area">
      <!-- Блок 1: Режим скачивания -->
      <div class="cfg-group">
        <div class="cfg-row">
          <span class="cfg-bold">Режим скачивания</span>
          <select
            class="field cfg-select"
            bind:value={downloadTypeIndex}
            onchange={persistDownloaderSettings}
          >
            <option value={0}>Видео</option>
            <option value={1}>Только аудио</option>
            <option value={2}>Видео + сабы</option>
          </select>
        </div>

        {#if downloadTypeIndex === 1}
          <div class="cfg-row">
            <span>Аудиоформат</span>
            <select
              class="field cfg-select"
              bind:value={audioFormatIndex}
              onchange={persistDownloaderSettings}
            >
              {#each AUDIO_TARGETS as fmt, idx (fmt)}
                <option value={idx}>{fmt}</option>
              {/each}
            </select>
          </div>
        {/if}

        {#if downloadTypeIndex === 2}
          <div class="cfg-row">
            <span>Запаковать в MKV</span>
            <label class="switch">
              <input type="checkbox" bind:checked={packSubsIntoMkv} />
              <span class="switch-track"></span>
            </label>
          </div>
        {/if}
      </div>

      <!-- Блок 2: Авторизация -->
      <div class="cfg-group">
        <div class="cfg-row">
          <span class="cfg-bold">Авторизация</span>
          <label class="switch">
            <input type="checkbox" bind:checked={isAuthEnabled} onchange={persistDownloaderSettings} />
            <span class="switch-track"></span>
          </label>
        </div>

        {#if isAuthEnabled}
          <select
            class="field"
            aria-label="Выбор сохранённого шаблона авторизации"
            value={selectedAuthIdx}
            onchange={(e) => selectAuthPreset(Number(e.currentTarget.value))}
          >
            {#if authPresets.length === 0}
              <option value={-1}>Нет сохранённых шаблонов</option>
            {:else}
              {#each authPresets as preset, idx (`${preset.Name}-${idx}`)}
                <option value={idx}>{preset.Name} ({preset.Url})</option>
              {/each}
            {/if}
          </select>

          <div class="sub-caption">Добавить новый шаблон:</div>
          <input class="field" aria-label="URL сайта для нового шаблона" bind:value={newAuthUrl} placeholder="Ссылка на сайт (URL)" />
          <input class="field" aria-label="Название нового шаблона" bind:value={newAuthName} placeholder="Название шаблона" />
          <input class="field" aria-label="Логин или E-mail" bind:value={newAuthLogin} placeholder="Логин / E-mail" />
          <input class="field" type="password" aria-label="Пароль для шаблона" bind:value={newAuthPassword} placeholder="Пароль" />
          <button
            class="btn btn-primary align-end"
            disabled={!newAuthName.trim() || !newAuthUrl.trim()}
            onclick={saveNewPreset}
          >
            Сохранить шаблон
          </button>
        {/if}
      </div>

      <!-- Блок 3: Метаданные и Cookies -->
      <div class="cfg-group">
        <div class="cfg-bold">Метаданные и Cookies</div>

        <div class="cfg-row">
          <span>Встроить метаданные и обложку</span>
          <label class="switch">
            <input type="checkbox" bind:checked={embedMetadata} onchange={persistDownloaderSettings} />
            <span class="switch-track"></span>
          </label>
        </div>

        <div class="cfg-row">
          <span>Использовать Cookies (18+, Подписки)</span>
          <label class="switch">
            <input
              type="checkbox"
              bind:checked={useBrowserCookies}
              onchange={persistDownloaderSettings}
            />
            <span class="switch-track"></span>
          </label>
        </div>

        {#if useBrowserCookies}
          <div class="cfg-row">
            <span>Браузер для Cookies</span>
            <select
              class="field cfg-select"
              bind:value={selectedBrowserIndex}
              onchange={persistDownloaderSettings}
            >
              {#each availableBrowsers as browser (browser.value)}
                <option value={browser.value}>{browser.label}</option>
              {/each}
            </select>
          </div>
        {/if}
      </div>
    </div>

    <!-- Нижний инфо-блок, выровненный по высоте с левой нижней карточкой -->
    <div class="bottom-card panel">
      <div class="bottom-head">
        <div class="info-status" title={statusText}>{statusText}</div>
        <div class="segmented mini-seg" use:slidingPill={infoTab}>
          <button
            class="seg-btn"
            class:active={infoTab === "info"}
            onclick={() => (infoTab = "info")}
          >
            <SvgIcon name="Info" size={12} />
            <span>Информация</span>
          </button>
          <button
            class="seg-btn"
            class:active={infoTab === "logs"}
            onclick={() => (infoTab = "logs")}
          >
            <SvgIcon name="Logs" size={12} />
            <span>Логи</span>
          </button>
        </div>
      </div>

      {#key infoTab}
        <div class="sub-pane-enter">
          {#if infoTab === "info"}
            <div class="info-grid">
              <div class="info-col">
                <div class="info-kv"><span>Видео:</span><strong>{selectedVideoSummary}</strong></div>
                <div class="info-kv"><span>Аудио:</span><strong>{selectedAudioSummary}</strong></div>
                <div class="info-kv"><span>Сабы:</span><strong>{selectedSubSummary}</strong></div>
              </div>
              <div class="info-col">
                <div class="info-kv"><span>Скорость:</span><strong class="tabular">{speedText}</strong></div>
                <div class="info-kv"><span>Время:</span><strong class="tabular">{etaText}</strong></div>
                <div class="info-kv"><span>Объём:</span><strong class="tabular">{sizeSummary}</strong></div>
              </div>
            </div>
          {:else}
            <div class="downloader-logs-wrap">
              <ToolLogsPanel
                {logs}
                source="Downloader"
                compact={true}
                showToolbar={false}
                levelFilter="EVENTS"
                emptyText="Логи анализа и загрузки появятся здесь."
              />
            </div>
          {/if}
        </div>
      {/key}
    </div>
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
    height: var(--header-row-height);
    min-height: var(--header-row-height);
    flex-shrink: 0;
  }

  h2 {
    margin: 0;
    font-size: 24px;
    font-weight: 700;
    line-height: 1.05;
    letter-spacing: -0.02em;
  }

  .preview-empty,
  .preview-card {
    min-height: 108px;
    padding: 10px 12px;
    display: flex;
    align-items: center;
    flex-shrink: 0;
  }

  .preview-empty {
    justify-content: center;
    gap: 10px;
    color: var(--text-secondary);
  }

  .preview-ico {
    color: var(--accent-ink);
    display: inline-flex;
  }

  .preview-empty-text {
    font-size: 13px;
    font-weight: 500;
  }

  .preview-card {
    gap: 14px;
  }

  .thumb {
    width: 158px;
    height: 88px;
    border-radius: 6px;
    object-fit: cover;
    background: var(--surface-input);
    flex-shrink: 0;
  }

  .preview-info {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .preview-title {
    font-size: 14px;
    font-weight: 650;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .preview-channel {
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .preview-meta {
    display: flex;
    gap: 6px;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .formats-host {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .settings-panel {
    flex: 0 1 auto;
    min-height: 0;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .cfg-group {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-top: 12px;
    border-top: 1px solid var(--border-subtle);
  }

  .cfg-group:first-child {
    padding-top: 0;
    border-top: none;
  }

  .cfg-bold {
    font-size: 13px;
    font-weight: 600;
  }

  .cfg-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12.5px;
  }

  .cfg-select {
    width: 148px;
    flex-shrink: 0;
  }

  .sub-caption {
    font-size: 11.5px;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .align-end {
    align-self: flex-end;
  }

  .bottom-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }

  .mini-seg .seg-btn {
    height: 22px;
    padding: 0 8px;
    font-size: 11px;
  }

  .bottom-card {
    height: var(--bottom-card-height);
    margin-top: auto;
    padding: 11px 14px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 8px;
    flex-shrink: 0;
  }

  .input-line {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .flex-1 {
    flex: 1;
  }

  .action-w {
    width: 126px;
    flex-shrink: 0;
  }

  .info-status {
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .info-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .info-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .info-kv {
    display: flex;
    justify-content: space-between;
    gap: 6px;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .info-kv strong {
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .downloader-logs-wrap {
    flex: 1;
    min-height: 0;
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
