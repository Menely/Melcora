<script lang="ts">
  import SvgIcon from "./SvgIcon.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import type { GroupedMediaFormats } from "../lib/types";

  let {
    grouped = null,
    downloadTypeIndex = 0,
    selectedVideoGroupIdx = $bindable(0),
    selectedVideoFormatIdx = $bindable(0),
    selectedAudioGroupIdx = $bindable(0),
    selectedAudioFormatIdx = $bindable(0),
    selectedSubGroupIdx = $bindable(0),
    selectedSubFormatIdx = $bindable(0),
  }: {
    grouped?: GroupedMediaFormats | null;
    downloadTypeIndex?: number;
    selectedVideoGroupIdx?: number;
    selectedVideoFormatIdx?: number;
    selectedAudioGroupIdx?: number;
    selectedAudioFormatIdx?: number;
    selectedSubGroupIdx?: number;
    selectedSubFormatIdx?: number;
  } = $props();

  function selectVideoGroup(idx: number) {
    if (!grouped) return;
    selectedVideoGroupIdx = idx;
    selectedVideoFormatIdx = grouped.VideoGroups[idx]?.SelectedIndex ?? 0;
  }

  function selectAudioGroup(idx: number) {
    if (!grouped) return;
    selectedAudioGroupIdx = idx;
    selectedAudioFormatIdx = grouped.AudioGroups[idx]?.SelectedIndex ?? 0;
  }

  function selectSubGroup(idx: number) {
    if (!grouped) return;
    selectedSubGroupIdx = idx;
    selectedSubFormatIdx = grouped.SubtitleGroups[idx]?.SelectedIndex ?? 0;
  }
</script>

{#if !grouped}
  <div class="empty-formats panel">
    <div class="empty-ico">
      <SvgIcon name="Downloader" size={38} strokeWidth={1.6} />
    </div>
    <div class="empty-title">{t("downloader.formatsEmptyTitle")}</div>
    <p class="empty-sub">{t("downloader.formatsEmptySub")}</p>
  </div>
{:else}
  <div class="formats-panel panel scroll-area">
    {#if downloadTypeIndex !== 1 && grouped.VideoGroups.length > 0}
      <div class="fmt-section">
        <div class="sec-head">
          <span>{t("converter.cat.Video")}</span>
          <span class="sec-cnt tabular">{grouped.VideoGroups.length}</span>
        </div>

        <div class="tbl-head video-cols">
          <span>{t("downloader.colQuality")}</span>
          <span>{t("downloader.colFormat")}</span>
          <span>{t("downloader.colResolution")}</span>
          <span>{t("downloader.colSize")}</span>
          <span>{t("downloader.colCodec")}</span>
          <span>{t("downloader.colFps")}</span>
          <span>{t("downloader.colBitrate")}</span>
        </div>

        <div class="tbl-body">
          {#each grouped.VideoGroups as g, idx (`v-${idx}-${g.Quality}`)}
            {#if g.IsSeparator}
              <div class="tbl-sep">{g.Quality}</div>
            {:else}
              {@const curFmt =
                idx === selectedVideoGroupIdx
                  ? (g.Formats[selectedVideoFormatIdx] ?? g.Formats[0])
                  : (g.Formats[g.SelectedIndex ?? 0] ?? g.Formats[0])}
              {@const rowTitle = `${g.Quality}${curFmt?.Resolution ? ` • ${curFmt.Resolution}` : ""}${curFmt?.VideoCodec ? ` • ${curFmt.VideoCodec}` : ""}${curFmt?.FileSize ? ` • ${curFmt.FileSize}` : ""}`}
              <div
                class="tbl-row video-cols"
                class:selected={idx === selectedVideoGroupIdx}
              >
                <button
                  type="button"
                  class="row-select-btn"
                  aria-pressed={idx === selectedVideoGroupIdx}
                  aria-label={t("downloader.selectVideoQualityAria", { quality: g.Quality })}
                  title={rowTitle}
                  onclick={() => selectVideoGroup(idx)}
                ></button>
                <span class="cell-quality">{g.Quality}</span>
                <span class="cell-select-wrap">
                  <select
                    class="cell-select"
                    aria-label={t("downloader.videoFormatForQualityAria", { quality: g.Quality })}
                    value={idx === selectedVideoGroupIdx ? selectedVideoFormatIdx : (g.SelectedIndex ?? 0)}
                    onfocus={() => {
                      if (idx !== selectedVideoGroupIdx) selectVideoGroup(idx);
                    }}
                    onclick={() => {
                      if (idx !== selectedVideoGroupIdx) selectVideoGroup(idx);
                    }}
                    onchange={(e) => {
                      selectedVideoGroupIdx = idx;
                      selectedVideoFormatIdx = Number(e.currentTarget.value);
                    }}
                  >
                    {#each g.Formats as f, fIdx (f.FormatId)}
                      <option value={fIdx}>
                        {f.Extension.toUpperCase()}{f.Hdr ? ` (${f.Hdr})` : ""}
                      </option>
                    {/each}
                  </select>
                </span>
                <span class="cell-primary tabular">{curFmt?.Resolution || "-"}</span>
                <span class="cell-muted tabular">{curFmt?.FileSize || "-"}</span>
                <span class="cell-muted">{curFmt?.VideoCodec || "-"}</span>
                <span class="cell-fps tabular">{curFmt?.Fps || "-"}</span>
                <span class="cell-muted tabular">{curFmt?.Bitrate || "-"}</span>
              </div>
            {/if}
          {/each}
        </div>
      </div>
    {/if}

    {#if grouped.AudioGroups.length > 0}
      <div class="fmt-section">
        <div class="sec-head">
          <span>{t("converter.cat.Audio")}</span>
          <span class="sec-cnt tabular">{grouped.AudioGroups.length}</span>
        </div>

        <div class="tbl-head audio-cols">
          <span>{t("downloader.colTrackLang")}</span>
          <span>{t("downloader.colFormat")}</span>
          <span>{t("downloader.colSize")}</span>
          <span>{t("downloader.colStatus")}</span>
          <span>{t("downloader.colBitrate")}</span>
        </div>

        <div class="tbl-body">
          {#each grouped.AudioGroups as g, idx (`a-${idx}-${g.Quality}`)}
            {#if g.IsSeparator}
              <div class="tbl-sep">{g.Quality}</div>
            {:else}
              {@const curFmt =
                idx === selectedAudioGroupIdx
                  ? (g.Formats[selectedAudioFormatIdx] ?? g.Formats[0])
                  : (g.Formats[g.SelectedIndex ?? 0] ?? g.Formats[0])}
              {@const audioTitle = `${g.Quality}${curFmt?.AudioCodec ? ` • ${curFmt.AudioCodec}` : ""}${curFmt?.FileSize ? ` • ${curFmt.FileSize}` : ""}`}
              <div
                class="tbl-row audio-cols"
                class:selected={idx === selectedAudioGroupIdx}
              >
                <button
                  type="button"
                  class="row-select-btn"
                  aria-pressed={idx === selectedAudioGroupIdx}
                  aria-label={t("downloader.selectAudioTrackAria", { quality: g.Quality })}
                  title={audioTitle}
                  onclick={() => selectAudioGroup(idx)}
                ></button>
                <span class="cell-audio">{g.Quality}</span>
                <span class="cell-select-wrap">
                  <select
                    class="cell-select"
                    aria-label={t("downloader.audioFormatForAria", { quality: g.Quality })}
                    value={idx === selectedAudioGroupIdx ? selectedAudioFormatIdx : (g.SelectedIndex ?? 0)}
                    onfocus={() => {
                      if (idx !== selectedAudioGroupIdx) selectAudioGroup(idx);
                    }}
                    onclick={() => {
                      if (idx !== selectedAudioGroupIdx) selectAudioGroup(idx);
                    }}
                    onchange={(e) => {
                      selectedAudioGroupIdx = idx;
                      selectedAudioFormatIdx = Number(e.currentTarget.value);
                    }}
                  >
                    {#each g.Formats as f, fIdx (f.FormatId)}
                      <option value={fIdx}>{f.Extension.toUpperCase()}</option>
                    {/each}
                  </select>
                </span>
                <span class="cell-muted tabular">{curFmt?.FileSize || "-"}</span>
                <span class="cell-status">{curFmt?.AudioStatus || curFmt?.AudioCodec || "-"}</span>
                <span class="cell-muted tabular">{curFmt?.Bitrate || "-"}</span>
              </div>
            {/if}
          {/each}
        </div>
      </div>
    {/if}

    {#if downloadTypeIndex === 2 && grouped.SubtitleGroups.length > 0}
      <div class="fmt-section">
        <div class="sec-head">
          <span>{t("extractor.kind.subtitle")}</span>
          <span class="sec-cnt tabular">{grouped.SubtitleGroups.length}</span>
        </div>

        <div class="tbl-head sub-cols">
          <span>{t("downloader.colLang")}</span>
          <span>{t("downloader.colFormat")}</span>
          <span>{t("downloader.colSubTitleSource")}</span>
          <span>{t("downloader.colAuto")}</span>
        </div>

        <div class="tbl-body">
          {#each grouped.SubtitleGroups as sg, idx (sg.LanguageCode)}
            {@const curSub =
              idx === selectedSubGroupIdx
                ? (sg.Formats[selectedSubFormatIdx] ?? sg.Formats[0])
                : (sg.Formats[sg.SelectedIndex ?? 0] ?? sg.Formats[0])}
            {@const subTitle = `${sg.LanguageCode}${curSub?.Name ? ` • ${curSub.Name}` : ""}`}
            <div
              class="tbl-row sub-cols"
              class:selected={idx === selectedSubGroupIdx}
            >
              <button
                type="button"
                class="row-select-btn"
                aria-pressed={idx === selectedSubGroupIdx}
                aria-label={t("downloader.selectSubAria", { lang: sg.LanguageCode })}
                title={subTitle}
                onclick={() => selectSubGroup(idx)}
              ></button>
              <span class="cell-sub">{sg.LanguageCode}</span>
              <span class="cell-select-wrap">
                <select
                  class="cell-select"
                  aria-label={t("downloader.subFormatForAria", { lang: sg.LanguageCode })}
                  value={idx === selectedSubGroupIdx ? selectedSubFormatIdx : (sg.SelectedIndex ?? 0)}
                  onfocus={() => {
                    if (idx !== selectedSubGroupIdx) selectSubGroup(idx);
                  }}
                  onclick={() => {
                    if (idx !== selectedSubGroupIdx) selectSubGroup(idx);
                  }}
                  onchange={(e) => {
                    selectedSubGroupIdx = idx;
                    selectedSubFormatIdx = Number(e.currentTarget.value);
                  }}
                >
                  {#each sg.Formats as sf, sIdx (`${sf.Ext}-${sIdx}`)}
                    <option value={sIdx}>{sf.Ext.toUpperCase()}</option>
                  {/each}
                </select>
              </span>
              <span class="cell-primary">{curSub?.Name || "-"}</span>
              <span class="cell-muted">{curSub?.IsAutoGenerated ? t("downloader.colAuto") : t("downloader.subAuthor")}</span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .empty-formats {
    flex: 1;
    min-height: 0;
    padding: 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 8px;
    border-style: dashed;
  }

  .empty-ico {
    color: var(--text-muted);
    margin-bottom: 4px;
  }

  .empty-title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .empty-sub {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
    max-width: 420px;
  }

  .formats-panel {
    flex: 1;
    min-height: 0;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .fmt-section {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .sec-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 600;
    padding: 0 6px 4px;
  }

  .sec-cnt {
    font-size: 11px;
    color: var(--text-muted);
    background: var(--surface-input);
    padding: 0 6px;
    border-radius: 999px;
  }

  .tbl-head,
  .tbl-row {
    display: grid;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
  }

  .video-cols {
    grid-template-columns: minmax(78px, 1.1fr) 92px minmax(72px, 1fr) minmax(64px, 0.9fr) minmax(72px, 1fr) 44px minmax(64px, 0.9fr);
  }

  .audio-cols {
    grid-template-columns: minmax(110px, 1.4fr) 92px minmax(68px, 0.9fr) minmax(90px, 1.2fr) minmax(68px, 0.9fr);
  }

  .sub-cols {
    grid-template-columns: minmax(78px, 0.9fr) 92px minmax(120px, 2fr) 64px;
  }

  .tbl-head {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
    border-bottom: 1px solid var(--border-subtle);
  }

  .tbl-body {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tbl-sep {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
    padding: 6px 8px 2px;
  }

  .tbl-row {
    position: relative;
    border-radius: var(--radius-sm);
    font-size: 12px;
    border: 1px solid transparent;
  }

  .row-select-btn {
    position: absolute;
    inset: 0;
    z-index: 1;
    border: none;
    border-radius: inherit;
    background: transparent;
    padding: 0;
    cursor: pointer;
  }

  .tbl-row > span:not(.cell-select-wrap) {
    position: relative;
    z-index: 0;
    pointer-events: none;
  }

  .cell-select-wrap {
    position: relative;
    z-index: 2;
  }

  .tbl-row:hover {
    background: var(--surface-hover-accent);
    border-color: transparent;
  }

  .tbl-row.selected {
    background: var(--accent-soft);
    border-color: transparent;
  }

  .tbl-row.selected:hover {
    background: color-mix(in srgb, var(--accent) 22%, var(--surface-hover));
    border-color: transparent;
  }

  .tbl-row span {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cell-quality {
    color: var(--success-ink);
    font-weight: 600;
  }

  .cell-audio {
    color: #82aeb1;
    font-weight: 600;
  }

  .cell-sub {
    color: var(--warning-ink);
    font-weight: 600;
  }

  .cell-fps,
  .cell-status {
    color: #b89b84;
  }

  :root[data-theme="light"] .cell-audio { color: #4c7678; }
  :root[data-theme="light"] .cell-fps,
  :root[data-theme="light"] .cell-status { color: #856851; }

  .cell-primary {
    color: var(--text-primary);
  }

  .cell-muted {
    color: var(--text-secondary);
  }

  .cell-select {
    width: 100%;
    height: 24px;
    padding: 0 4px;
    font-size: 11.5px;
    border-radius: var(--radius-xs);
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
  }

  .cell-select option {
    background: var(--surface-overlay);
    color: var(--text-primary);
  }
</style>
