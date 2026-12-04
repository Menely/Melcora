<script lang="ts">
  import SvgIcon from "./SvgIcon.svelte";
  import type { FilterRuleInput, FilterRuleMap } from "../lib/types";

  let {
    availableOptions = {},
    selectedRules = [],
    extractVideo = $bindable(true),
    extractAudio = $bindable(true),
    extractSubtitles = $bindable(true),
    extractFonts = $bindable(true),
    packToContainers = $bindable(false),
    createSubfolder = $bindable(true),
    disabled = false,
    onTypeFlagChange = () => {},
    onOptionFlagChange = () => {},
    onToggleRule = (_trackType: string, _property: string, _value: string) => {},
    onResetFilters = () => {},
  }: {
    availableOptions?: FilterRuleMap;
    selectedRules?: FilterRuleInput[];
    extractVideo?: boolean;
    extractAudio?: boolean;
    extractSubtitles?: boolean;
    extractFonts?: boolean;
    packToContainers?: boolean;
    createSubfolder?: boolean;
    disabled?: boolean;
    onTypeFlagChange?: () => void;
    onOptionFlagChange?: () => void;
    onToggleRule?: (trackType: string, property: string, value: string) => void;
    onResetFilters?: () => void;
  } = $props();

  const PROPS: [string, string][] = [
    ["Language", "Язык"],
    ["Codec", "Кодек"],
    ["Title", "Имя"],
  ];

  let openPopoverKey = $state<string | null>(null);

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

  function togglePopover(key: string) {
    openPopoverKey = openPopoverKey === key ? null : key;
  }

  function handleWindowClick(event: MouseEvent) {
    const target = event.target as HTMLElement | null;
    if (!target?.closest(".dd-wrap")) {
      openPopoverKey = null;
    }
  }

  function handleWindowKeyDown(event: KeyboardEvent) {
    if (event.key === "Escape" && openPopoverKey) {
      event.preventDefault();
      openPopoverKey = null;
    }
  }
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleWindowKeyDown} />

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
          aria-expanded={openPopoverKey === key}
          aria-haspopup="true"
          disabled={disabled || vals.length === 0}
          onclick={() => togglePopover(key)}
        >
          <span>{label}</span>
          {#if cnt > 0}
            <span class="dd-badge tabular">{cnt}</span>
          {/if}
          <SvgIcon name="ChevronDown" size={11} />
        </button>
        {#if openPopoverKey === key && vals.length > 0}
          <div class="dd-popover panel">
            {#each vals as val (val)}
              <label class="dd-option">
                <input
                  type="checkbox"
                  checked={isRuleActive(trackType, prop, val)}
                  onchange={() => onToggleRule(trackType, prop, val)}
                />
                <span>{val}</span>
              </label>
            {/each}
          </div>
        {/if}
      </div>
    {/each}
  </div>
{/snippet}

<div class="ext-settings-stack">
  <div class="ext-card ext-card-main panel scroll-area">
    <div class="card-head">
      <span>Настройки извлечения</span>
      {#if selectedRules.length > 0}
        <button
          type="button"
          class="btn btn-icon reset-filters-btn"
          title={`Сбросить фильтры (${selectedRules.length})`}
          aria-label={`Сбросить фильтры (${selectedRules.length})`}
          {disabled}
          onclick={onResetFilters}
        >
          <SvgIcon name="Reset" size={16} strokeWidth={2.25} />
        </button>
      {/if}
    </div>

    <!-- 1. Видеопотоки -->
    <div class="stream-block">
      <div class="switch-row">
        <span class="row-ico"><SvgIcon name="Video" size={15} /></span>
        <div class="row-text">
          <div class="row-title">Видеопотоки</div>
          <div class="row-sub">Извлекать видеопотоки из файлов</div>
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

    <!-- 2. Аудиодорожки -->
    <div class="stream-block">
      <div class="switch-row">
        <span class="row-ico"><SvgIcon name="Audio" size={15} /></span>
        <div class="row-text">
          <div class="row-title">Аудиодорожки</div>
          <div class="row-sub">Извлекать звуковые дорожки</div>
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

    <!-- 3. Субтитры -->
    <div class="stream-block">
      <div class="switch-row">
        <span class="row-ico"><SvgIcon name="Subtitle" size={15} /></span>
        <div class="row-text">
          <div class="row-title">Субтитры</div>
          <div class="row-sub">Извлекать встроенные субтитры</div>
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

    <!-- 4. Вложения (шрифты) -->
    <div class="stream-block">
      <div class="switch-row">
        <span class="row-ico"><SvgIcon name="Font" size={15} /></span>
        <div class="row-text">
          <div class="row-title">Вложения (шрифты)</div>
          <div class="row-sub">Извлекать прикреплённые шрифты и картинки</div>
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
  </div>

  <!-- Карточка 2: Дополнительно -->
  <div class="ext-card ext-card-bottom panel">
    <div class="card-head">
      <span>Дополнительно</span>
    </div>

    <div class="switch-row">
      <span class="row-ico"><SvgIcon name="Package" size={15} /></span>
      <div class="row-text">
        <div class="row-title">Упаковать потоки</div>
        <div class="row-sub">Запаковать видео в MP4, аудио AAC в M4A</div>
      </div>
      <label class="switch">
        <input type="checkbox" bind:checked={packToContainers} {disabled} onchange={onOptionFlagChange} />
        <span class="switch-track"></span>
      </label>
    </div>

    <div class="switch-row">
      <span class="row-ico"><SvgIcon name="Folder" size={15} /></span>
      <div class="row-text">
        <div class="row-title">Создать подпапки</div>
        <div class="row-sub">Отдельная папка результатов для каждого файла</div>
      </div>
      <label class="switch">
        <input type="checkbox" bind:checked={createSubfolder} {disabled} onchange={onOptionFlagChange} />
        <span class="switch-track"></span>
      </label>
    </div>
  </div>
</div>

<style>
  .ext-settings-stack {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--card-gap);
  }

  .ext-card {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .ext-card-main {
    flex: 0 1 auto;
    min-height: 0;
  }

  .ext-card-bottom {
    margin-top: auto;
    min-height: var(--bottom-card-height);
    justify-content: space-between;
    flex-shrink: 0;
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
    position: absolute;
    top: 30px;
    left: 0;
    min-width: 150px;
    max-width: 220px;
    max-height: 220px;
    overflow: auto;
    padding: 6px;
    border-radius: 14px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    background: var(--surface-overlay);
    border: none;
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.24);
    z-index: 60;
  }

  .dd-option {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 4px 7px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    cursor: pointer;
    white-space: nowrap;
  }

  .dd-option:hover {
    background: var(--surface-hover-accent);
  }
</style>
