<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/ipc";
  import type { MediaInfoDetails } from "../lib/types";

  let { filePath }: { filePath: string } = $props();

  let details: MediaInfoDetails | null = $state(null);
  let loading = $state(true);
  let errorText = $state("");
  let activeView: "summary" | "text" | "json" | "native" = $state("summary");
  let copiedMsg = $state("");
  let nativeReport = $state("");
  let nativeError = $state("");
  let nativeLoading = $state(false);
  let nativeRequested = false;
  let disposed = false;
  let copyTimer: ReturnType<typeof setTimeout> | undefined;

  onMount(() => {
    void loadSummary();
    return () => { disposed = true; if (copyTimer) clearTimeout(copyTimer); };
  });

  async function loadSummary() {
    try {
      const report = await api.analyzeMediaInfo(filePath);
      if (!disposed) details = report;
    } catch (err) {
      if (!disposed) errorText = String(err);
    } finally {
      if (!disposed) loading = false;
    }
  }

  async function loadNativeReport() {
    activeView = "native";
    if (nativeRequested || nativeLoading) return;
    nativeRequested = true;
    nativeLoading = true;
    nativeError = "";
    try {
      const report = await api.analyzeNativeMediaInfo(filePath);
      if (!disposed) nativeReport = report;
    } catch (error) {
      if (!disposed) nativeError = String(error);
    } finally {
      if (!disposed) nativeLoading = false;
    }
  }

  async function copyCurrent() {
    const text =
      activeView === "native" ? nativeReport :
      activeView === "json" ? details?.RawJsonReport : details?.FormattedTextReport;
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      if (disposed) return;
      copiedMsg = "Скопировано";
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copiedMsg = ""), 1800);
    } catch {
      if (!disposed) copiedMsg = "Не удалось скопировать";
    }
  }
</script>

<div class="mediainfo-page">
  <header class="mi-header panel">
    <div>
      <h2>{details ? details.FileName : "Анализ медиафайла"}</h2>
      <p class="mi-path">{filePath}</p>
    </div>

    <div class="mi-actions">
      <div class="segmented">
        <button class="seg-btn" class:active={activeView === "summary"} onclick={() => (activeView = "summary")}>
          Сводка
        </button>
        <button class="seg-btn" class:active={activeView === "text"} onclick={() => (activeView = "text")}>
          Текст
        </button>
        <button class="seg-btn" class:active={activeView === "json"} onclick={() => (activeView = "json")}>
          JSON ffprobe
        </button>
        <button class="seg-btn" class:active={activeView === "native"} onclick={loadNativeReport}>
          MediaInfo
        </button>
      </div>
      <button class="btn" disabled={activeView === "native" ? !nativeReport : !details} onclick={copyCurrent}>
        {copiedMsg || "Копировать отчёт"}
      </button>
    </div>
  </header>

  <div class="mi-body panel scroll-area">
    {#if activeView === "native"}
      {#if nativeLoading}
        <div class="mi-state" role="status">Анализ файла через MediaInfo…</div>
      {:else if nativeError}
        <div class="mi-state err" role="alert">{nativeError}</div>
        <button type="button" class="btn" onclick={() => { nativeRequested = false; void loadNativeReport(); }}>Повторить анализ MediaInfo</button>
      {:else}
        <pre class="report-pre mono">{nativeReport}</pre>
      {/if}
    {:else if loading}
      <div class="mi-state">Анализ файла через ffprobe...</div>
    {:else if errorText}
      <div class="mi-state err">{errorText}</div>
    {:else if details}
      {#if activeView === "summary"}
        <div class="summary-grid">
          <div class="kpi"><span class="k">Формат</span><span class="v">{details.FormatName}</span></div>
          <div class="kpi"><span class="k">Размер</span><span class="v tabular">{details.FileSizeFormatted}</span></div>
          <div class="kpi"><span class="k">Длительность</span><span class="v tabular">{details.DurationFormatted}</span></div>
          <div class="kpi"><span class="k">Общий битрейт</span><span class="v tabular">{details.OverallBitrateFormatted}</span></div>
        </div>

        {#if details.VideoStreams.length > 0}
          <h3>Видеопотоки</h3>
          <div class="streams-table">
            {#each details.VideoStreams as v (v.Index)}
              <div class="stream-card">
                <strong>#{v.Index} • {v.Codec} ({v.DynamicRange})</strong>
                <span>{v.Resolution} ({v.AspectRatio}) • {v.Fps} • {v.BitrateFormatted} • {v.PixelFormat}</span>
              </div>
            {/each}
          </div>
        {/if}

        {#if details.AudioStreams.length > 0}
          <h3>Аудиодорожки</h3>
          <div class="streams-table">
            {#each details.AudioStreams as a (a.Index)}
              <div class="stream-card">
                <strong>#{a.Index} • {a.Codec} • {a.Language || "UND"}</strong>
                <span>{a.ChannelsFormatted} • {a.SampleRateFormatted} • {a.BitrateFormatted} {a.Title ? `• ${a.Title}` : ""}</span>
              </div>
            {/each}
          </div>
        {/if}

        {#if details.SubtitleStreams.length > 0}
          <h3>Субтитры</h3>
          <div class="streams-table">
            {#each details.SubtitleStreams as s (s.Index)}
              <div class="stream-card">
                <strong>#{s.Index} • {s.Codec} • {s.Language || "UND"}</strong>
                <span>{s.Title || "Без названия"}</span>
              </div>
            {/each}
          </div>
        {/if}
      {:else if activeView === "text"}
        <pre class="report-pre mono">{details.FormattedTextReport}</pre>
      {:else}
        <pre class="report-pre mono">{details.RawJsonReport}</pre>
      {/if}
    {/if}
  </div>
</div>

<style>
  .mediainfo-page {
    height: 100%;
    padding: var(--layout-top) var(--layout-inset) var(--layout-inset);
    display: flex;
    flex-direction: column;
    gap: var(--card-gap);
  }

  .mi-header {
    padding: 14px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .mi-header h2 {
    margin: 0 0 2px;
    font-size: 16px;
  }

  .mi-path {
    margin: 0;
    font-size: 12px;
    color: var(--text-secondary);
    word-break: break-all;
  }

  .mi-actions {
    display: flex;
    gap: 10px;
    align-items: center;
  }

  .mi-body {
    flex: 1;
    padding: 18px;
    user-select: text;
  }

  .mi-state {
    padding: 28px;
    text-align: center;
    color: var(--text-secondary);
  }

  .mi-state.err {
    color: var(--danger-ink);
  }

  .summary-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 10px;
    margin-bottom: 18px;
  }

  .kpi {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .kpi .k {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .kpi .v {
    font-weight: 600;
  }

  h3 {
    margin: 14px 0 8px;
    font-size: 14px;
  }

  .streams-table {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .stream-card {
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    display: flex;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    font-size: 12.5px;
  }

  .report-pre {
    margin: 0;
    white-space: pre-wrap;
    font-size: 12px;
    line-height: 1.5;
  }
</style>
