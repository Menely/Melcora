<script lang="ts">
  import { fly } from "svelte/transition";
  import SvgIcon from "./SvgIcon.svelte";
  import { prefersReducedMotion } from "../lib/motion";
  import { portal } from "../lib/portal";
  import { t } from "../lib/i18n/index.svelte";
  import type { FilterRuleInput, FilterRuleMap } from "../lib/types";

  let {
    activeTab = "tracks",
    availableOptions = {},
    selectedRules = [],
    extractVideo = $bindable(true),
    extractAudio = $bindable(true),
    extractSubtitles = $bindable(true),
    extractFonts = $bindable(true),
    packToContainers = $bindable(false),
    createSubfolder = $bindable(true),
    saveAlongsideOriginal = $bindable(false),
    disabled = false,
    onTypeFlagChange = () => {},
    onOptionFlagChange = () => {},
    onToggleRule = (_trackType: string, _property: string, _value: string) => {},
    onResetFilters = () => {},
  }: {
    activeTab?: "tracks" | "special";
    availableOptions?: FilterRuleMap;
    selectedRules?: FilterRuleInput[];
    extractVideo?: boolean;
    extractAudio?: boolean;
    extractSubtitles?: boolean;
    extractFonts?: boolean;
    packToContainers?: boolean;
    createSubfolder?: boolean;
    saveAlongsideOriginal?: boolean;
    disabled?: boolean;
    onTypeFlagChange?: () => void;
    onOptionFlagChange?: () => void;
    onToggleRule?: (trackType: string, property: string, value: string) => void;
    onResetFilters?: () => void;
  } = $props();

  let PROPS = $derived<[string, string][]>([
    ["Language", t("extractor.prop.Language")],
    ["Codec", t("extractor.prop.Codec")],
    ["Title", t("extractor.prop.Title")],
  ]);

  interface ActivePopover {
    key: string;
    trackType: string;
    property: string;
    vals: string[];
    left: number;
    top: number;
    maxHeight: number;
  }

  let activePopover = $state<ActivePopover | null>(null);
  let popoverEl = $state<HTMLDivElement | null>(null);
  let activeTriggerEl: HTMLElement | null = null;

  function countFor(trackType: string, property: string): number {
    return selectedRules.filter(
      (r) => r.trackType === trackType && r.property === property,
    ).length;
  }

  function isRuleActive(trackType: string, property: string, value: string): boolean {
    return selectedRules.some(
      (r) =>
        r.trackType === trackType &&
        r.property === property &&
        r.value.toLowerCase() === value.toLowerCase(),
    );
  }

  function togglePopover(
    key: string,
    trackType: string,
    property: string,
    vals: string[],
    trigger: HTMLElement,
  ) {
    if (activePopover?.key === key) {
      activePopover = null;
      activeTriggerEl = null;
      return;
    }
    const rect = trigger.getBoundingClientRect();
    const pad = 8;
    const estWidth = 180;
    const spaceBelow = window.innerHeight - rect.bottom - pad;
    const spaceAbove = rect.top - pad;
    const openUp = spaceBelow < 180 && spaceAbove > spaceBelow;
    const maxHeight = Math.max(120, Math.min(240, openUp ? spaceAbove - 6 : spaceBelow - 6));
    const estHeight = Math.min(maxHeight, vals.length * 30 + 14);
    const top = openUp
      ? Math.max(pad, rect.top - estHeight - 6)
      : Math.min(window.innerHeight - estHeight - pad, rect.bottom + 6);
    const left = Math.min(Math.max(pad, rect.left), window.innerWidth - estWidth - pad);

    activeTriggerEl = trigger;
    activePopover = { key, trackType, property, vals, left, top, maxHeight };
  }

  function closePopover() {
    activePopover = null;
    activeTriggerEl = null;
  }

  $effect(() => {
    if (activePopover && Object.keys(availableOptions).length === 0) {
      closePopover();
    }
  });

  function handleWindowPointerDown(event: PointerEvent) {
    if (!activePopover) return;
    const target = event.target as Node | null;
    if (!target) return;
    if (popoverEl?.contains(target) || activeTriggerEl?.contains(target)) return;
    closePopover();
  }

  function handleWindowScroll(event: Event) {
    if (!activePopover) return;
    const target = event.target as Node | null;
    if (target && popoverEl?.contains(target)) return;
    closePopover();
  }

  function handleWindowKeyDown(event: KeyboardEvent) {
    if (event.key === "Escape" && activePopover) {
      event.preventDefault();
      closePopover();
    }
  }
</script>

<svelte:window
  onpointerdown={handleWindowPointerDown}
  onscrollcapture={handleWindowScroll}
  onresize={closePopover}
  onblur={closePopover}
  onkeydown={handleWindowKeyDown}
/>

{#snippet filterBar(trackType: "video" | "audio" | "subtitle" | "attachment")}
  <div class="filter-bar">
    {#each PROPS as [prop, label] (prop)}
      {@const key = `${trackType}-${prop}`}
      {@const cnt = countFor(trackType, prop)}
      {@const vals = Object.values(availableOptions[trackType]?.[prop] ?? {})}
      <div class="dd-wrap">
        <button
          type="button"
          class="dd-btn"
          class:has-active={cnt > 0}
          aria-expanded={activePopover?.key === key}
          aria-haspopup="true"
          disabled={disabled || vals.length === 0}
          onclick={(e) => togglePopover(key, trackType, prop, vals, e.currentTarget)}
        >
          <span>{label}</span>
          {#if cnt > 0}
            <span class="dd-badge tabular">{cnt}</span>
          {/if}
          <SvgIcon name="ChevronDown" size={11} />
        </button>
      </div>
    {/each}
  </div>
{/snippet}

<div class="ext-settings-panel panel scroll-area">
  {#if activeTab === "tracks"}
    <div class="card-head">
      <span>{t("extractor.rightTabTracks")}</span>
      {#if selectedRules.length > 0}
        <button
          type="button"
          class="btn btn-icon reset-filters-btn"
          title={t("extractor.resetFilters", { count: selectedRules.length })}
          aria-label={t("extractor.resetFilters", { count: selectedRules.length })}
          {disabled}
          onclick={onResetFilters}
        >
          <SvgIcon name="Reset" size={16} strokeWidth={2.25} />
        </button>
      {/if}
    </div>

    <!-- 1. Video streams -->
    <div class="stream-block">
      <div class="switch-row">
        <span class="row-ico cat-video"><SvgIcon name="Video" size={15} /></span>
        <div class="row-text">
          <div class="row-title">{t("extractor.videoStreamsTitle")}</div>
          <div class="row-sub">{t("extractor.videoStreamsSub")}</div>
        </div>
        <label class="switch">
          <input type="checkbox" bind:checked={extractVideo} {disabled} onchange={onTypeFlagChange} />
          <span class="switch-track"></span>
        </label>
      </div>

      {#if extractVideo}
        {@render filterBar("video")}
      {/if}
    </div>

    <!-- 2. Audio tracks -->
    <div class="stream-block">
      <div class="switch-row">
        <span class="row-ico cat-audio"><SvgIcon name="Audio" size={15} /></span>
        <div class="row-text">
          <div class="row-title">{t("extractor.audioStreamsTitle")}</div>
          <div class="row-sub">{t("extractor.audioStreamsSub")}</div>
        </div>
        <label class="switch">
          <input type="checkbox" bind:checked={extractAudio} {disabled} onchange={onTypeFlagChange} />
          <span class="switch-track"></span>
        </label>
      </div>

      {#if extractAudio}
        {@render filterBar("audio")}
      {/if}
    </div>

    <!-- 3. Subtitles -->
    <div class="stream-block">
      <div class="switch-row">
        <span class="row-ico cat-subtitle"><SvgIcon name="Subtitle" size={15} /></span>
        <div class="row-text">
          <div class="row-title">{t("extractor.subtitlesTitle")}</div>
          <div class="row-sub">{t("extractor.subtitlesSub")}</div>
        </div>
        <label class="switch">
          <input type="checkbox" bind:checked={extractSubtitles} {disabled} onchange={onTypeFlagChange} />
          <span class="switch-track"></span>
        </label>
      </div>

      {#if extractSubtitles}
        {@render filterBar("subtitle")}
      {/if}
    </div>

    <!-- 4. Attachments (fonts) -->
    <div class="stream-block">
      <div class="switch-row">
        <span class="row-ico cat-attachment"><SvgIcon name="Font" size={15} /></span>
        <div class="row-text">
          <div class="row-title">{t("extractor.fontsTitle")}</div>
          <div class="row-sub">{t("extractor.fontsSub")}</div>
        </div>
        <label class="switch">
          <input type="checkbox" bind:checked={extractFonts} {disabled} onchange={onTypeFlagChange} />
          <span class="switch-track"></span>
        </label>
      </div>

      {#if extractFonts}
        {@render filterBar("attachment")}
      {/if}
    </div>
  {:else}
    <div class="card-head">
      <span>{t("extractor.rightTabSpecial")}</span>
    </div>

    <div class="switch-row">
      <span class="row-ico"><SvgIcon name="Package" size={15} /></span>
      <div class="row-text">
        <div class="row-title">{t("extractor.packTitle")}</div>
        <div class="row-sub">{t("extractor.packSub")}</div>
      </div>
      <label class="switch">
        <input type="checkbox" bind:checked={packToContainers} {disabled} onchange={onOptionFlagChange} />
        <span class="switch-track"></span>
      </label>
    </div>

    <div class="switch-row">
      <span class="row-ico"><SvgIcon name="Folder" size={15} /></span>
      <div class="row-text">
        <div class="row-title">{t("extractor.subfolderTitle")}</div>
        <div class="row-sub">{t("extractor.subfolderSub")}</div>
      </div>
      <label class="switch">
        <input type="checkbox" bind:checked={createSubfolder} {disabled} onchange={onOptionFlagChange} />
        <span class="switch-track"></span>
      </label>
    </div>

    <div class="switch-row">
      <span class="row-ico"><SvgIcon name="FolderOpen" size={15} /></span>
      <div class="row-text">
        <div class="row-title">{t("extractor.alongsideTitle")}</div>
        <div class="row-sub">{t("extractor.alongsideSub")}</div>
      </div>
      <label class="switch">
        <input
          type="checkbox"
          bind:checked={saveAlongsideOriginal}
          {disabled}
          onchange={onOptionFlagChange}
        />
        <span class="switch-track"></span>
      </label>
    </div>
  {/if}
</div>

{#if activePopover}
  {@const pop = activePopover}
  {@const currentVals = Object.values(availableOptions[pop.trackType]?.[pop.property] ?? {})}
  {#if currentVals.length > 0}
    <div
      bind:this={popoverEl}
      use:portal
      class="dd-popover scroll-area"
      style="left: {pop.left}px; top: {pop.top}px; max-height: {pop.maxHeight}px;"
      transition:fly={{ y: -4, duration: prefersReducedMotion() ? 0 : 140 }}
    >
      {#each currentVals as val (val)}
        {@const checked = isRuleActive(pop.trackType, pop.property, val)}
        <button
          type="button"
          role="checkbox"
          aria-checked={checked}
          class="dd-option"
          class:selected={checked}
          onclick={() => onToggleRule(pop.trackType, pop.property, val)}
        >
          <span class="dd-check" class:is-checked={checked} aria-hidden="true">
            {#if checked}
              <SvgIcon name="Check" size={11} strokeWidth={2.8} />
            {/if}
          </span>
          <span class="dd-val">{val}</span>
        </button>
      {/each}
    </div>
  {/if}
{/if}

<style>
  .ext-settings-panel {
    flex-shrink: 0;
    padding: 12px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
    font-weight: 600;
  }

  .reset-filters-btn {
    width: 28px;
    height: 28px;
    color: var(--text-secondary);
  }

  .reset-filters-btn:hover:not(:disabled) {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .stream-block {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .switch-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .row-ico {
    width: 18px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .row-ico.cat-video { color: var(--cat-video, #aba0d4); }
  .row-ico.cat-audio { color: var(--cat-audio, #7fb4b6); }
  .row-ico.cat-subtitle { color: var(--cat-images, #c9b086); }
  .row-ico.cat-attachment { color: var(--cat-documents, #7fae98); }

  .row-text {
    flex: 1;
    min-width: 0;
  }

  .row-title {
    font-size: 12.5px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .row-sub {
    font-size: 11px;
    color: var(--text-secondary);
    line-height: 1.3;
  }

  .filter-bar {
    display: flex;
    gap: 6px;
    padding-left: 28px;
    flex-wrap: wrap;
  }

  .dd-wrap {
    position: relative;
  }

  .dd-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 8px;
    font-size: 11.5px;
    background: var(--surface-elevated);
    border: none;
    color: var(--text-secondary);
    border-radius: var(--radius-sm);
  }

  .dd-btn:hover:not(:disabled):not(.has-active) {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .dd-btn.has-active {
    background: var(--accent);
    border: none;
    color: var(--accent-text);
  }

  .dd-btn.has-active:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .dd-badge {
    min-width: 15px;
    height: 15px;
    padding: 0 4px;
    border-radius: 999px;
    background: var(--accent-text);
    color: var(--accent);
    font-size: 10px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .dd-popover {
    position: fixed;
    min-width: 168px;
    max-width: 250px;
    overflow: auto;
    padding: 5px;
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    gap: 2px;
    background: var(--surface-overlay);
    border: 1px solid var(--border-subtle);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.28);
    z-index: 220;
  }

  .dd-option {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border: none;
    border-radius: var(--radius-sm);
    font-size: 12px;
    color: var(--text-primary);
    text-align: left;
    white-space: nowrap;
  }

  .dd-option:hover {
    background: var(--surface-hover-accent);
  }

  .dd-option.selected {
    background: color-mix(in srgb, var(--accent-soft) 45%, transparent);
    font-weight: 500;
  }

  .dd-check {
    width: 16px;
    height: 16px;
    border-radius: 5px;
    border: 1.5px solid var(--border-strong);
    background: var(--surface-input);
    color: var(--accent-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition:
      background-color 140ms var(--ease-standard),
      border-color 140ms var(--ease-standard);
  }

  .dd-check.is-checked {
    background: var(--accent);
    border-color: var(--accent);
  }

  .dd-val {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
