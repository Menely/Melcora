<script lang="ts">
  import { fly } from "svelte/transition";
  import { api } from "../lib/ipc";
  import { prefersReducedMotion } from "../lib/motion";
  import { portal } from "../lib/portal";
  import SvgIcon from "./SvgIcon.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import type { FileCategory } from "../lib/types";

  export interface CategoryPathLine {
    path: string;
    count: number;
    showCount: boolean;
  }

  export interface CategorySummaryItem {
    idx: number;
    key: FileCategory;
    label: string;
    icon: string;
    count: number;
    targetFormat: string;
    outputPathLines?: CategoryPathLine[];
    outputPathLabel?: string | null;
    outputPathTitle?: string | null;
    hasCustomPath?: boolean;
    openablePath?: string | null;
  }

  let {
    queueSummary = [],
    activeCategory = 0,
    showOutputPaths = false,
    disabled = false,
    onSelectCategory = (_idx: number) => {},
    onRemoveCategory = (_key: FileCategory) => {},
    onSetCategoryOutputDir = (_key: FileCategory) => {},
    onClearCategoryOutputDir = (_key: FileCategory) => {},
  }: {
    queueSummary?: CategorySummaryItem[];
    activeCategory?: number;
    showOutputPaths?: boolean;
    disabled?: boolean;
    onSelectCategory?: (idx: number) => void;
    onRemoveCategory?: (key: FileCategory) => void;
    onSetCategoryOutputDir?: (key: FileCategory) => void;
    onClearCategoryOutputDir?: (key: FileCategory) => void;
  } = $props();

  let menuOpen = $state(false);
  let menuItem = $state<CategorySummaryItem | null>(null);
  let menuAnchor = $state({ x: 0, y: 0 });
  let menuPos = $state({ x: 0, y: 0 });
  let menuEl = $state<HTMLDivElement | null>(null);

  function openMenu(event: MouseEvent, item: CategorySummaryItem) {
    event.preventDefault();
    event.stopPropagation();
    menuItem = item;
    menuAnchor = { x: event.clientX, y: event.clientY };
    menuPos = menuAnchor;
    menuOpen = true;
  }

  function closeMenu() {
    menuOpen = false;
    menuItem = null;
  }

  function handleWindowPointerDown(event: PointerEvent) {
    if (!menuOpen) return;
    if (menuEl && menuEl.contains(event.target as Node)) return;
    closeMenu();
  }

  $effect(() => {
    if (!menuOpen || !menuEl || typeof window === "undefined") return;
    const rect = menuEl.getBoundingClientRect();
    const pad = 8;
    const maxX = Math.max(pad, window.innerWidth - rect.width - pad);
    const maxY = Math.max(pad, window.innerHeight - rect.height - pad);
    menuPos = {
      x: Math.min(Math.max(pad, menuAnchor.x), maxX),
      y: Math.min(Math.max(pad, menuAnchor.y), maxY),
    };
  });
</script>

<svelte:window
  onpointerdown={handleWindowPointerDown}
  onscrollcapture={closeMenu}
  onresize={closeMenu}
  onblur={closeMenu}
  onkeydown={(e) => {
    if (e.key === "Escape" && menuOpen) {
      e.preventDefault();
      closeMenu();
    }
  }}
/>

<div class="plan-card panel">
  <div class="plan-head">{t("converter.planTitle")}</div>
  <div class="plan-chips">
    {#each queueSummary as item (item.key)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="plan-chip"
        class:active={item.idx === activeCategory}
        oncontextmenu={(e) => openMenu(e, item)}
      >
        <div class="plan-chip-top">
          <button
            type="button"
            class="plan-chip-main"
            title={t("converter.planRowTitle")}
            onclick={() => onSelectCategory(item.idx)}
          >
            <span class="chip-icon cat-{item.key}">
              <SvgIcon name={item.icon} size={19} strokeWidth={2.35} />
            </span>
            <span class="chip-cat">{item.label}</span>
            <span class="chip-cnt tabular">{item.count}</span>
            <span class="chip-arrow" aria-hidden="true">
              <span class="chip-arrow-shaft"></span>
              <svg class="chip-arrow-head" viewBox="0 0 8 12" width="8" height="12">
                <path
                  d="M1.5 1.5 L6.5 6 L1.5 10.5"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2.1"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
            </span>
            <span class="chip-fmt">{item.targetFormat}</span>
          </button>
          <button
            type="button"
            class="plan-chip-del"
            {disabled}
            title={t("converter.planRemoveCatTitle", { label: item.label })}
            aria-label={t("converter.planRemoveCatAria", { label: item.label })}
            onclick={() => onRemoveCategory(item.key)}
          >
            <SvgIcon name="Close" size={16} strokeWidth={2.3} />
          </button>
        </div>

        {#if showOutputPaths && item.outputPathLines && item.outputPathLines.length > 0}
          <div class="plan-chip-paths">
            {#each item.outputPathLines.slice(0, 3) as line (line.path)}
              <div class="plan-chip-path" title={line.path}>
                <span class="plan-path-ico"><SvgIcon name="Folder" size={12} strokeWidth={2.1} /></span>
                <span class="plan-path-text">{line.path}</span>
                {#if line.showCount}
                  <span class="plan-path-cnt tabular">{line.count}</span>
                {/if}
              </div>
            {/each}
            {#if item.outputPathLines.length > 3}
              <div class="plan-chip-path" title={item.outputPathTitle ?? undefined}>
                <span class="plan-path-text">{t("converter.planMoreFolders", { count: item.outputPathLines.length - 3 })}</span>
              </div>
            {/if}
          </div>
        {:else if showOutputPaths && item.outputPathLabel}
          <div class="plan-chip-paths">
            <div class="plan-chip-path" title={item.outputPathTitle ?? item.outputPathLabel}>
              <span class="plan-path-ico"><SvgIcon name="Folder" size={12} strokeWidth={2.1} /></span>
              <span class="plan-path-text">{item.outputPathLabel}</span>
            </div>
          </div>
        {/if}
      </div>
    {/each}
  </div>
</div>

{#if menuOpen && menuItem}
  {@const activeCat = queueSummary.find((c) => c.key === menuItem?.key) ?? menuItem}
  <div
    bind:this={menuEl}
    use:portal
    class="ctx-menu"
    role="menu"
    aria-label={t("converter.planActionsAria", { label: activeCat.label })}
    style="left: {menuPos.x}px; top: {menuPos.y}px;"
    transition:fly={{ y: -4, duration: prefersReducedMotion() ? 0 : 150 }}
  >
    <div class="ctx-head">
      <span class="ctx-head-icon cat-{activeCat.key}">
        <SvgIcon name={activeCat.icon} size={14} strokeWidth={2.2} />
      </span>
      <span class="ctx-head-title">{activeCat.label} → {activeCat.targetFormat}</span>
      <span class="ctx-head-meta tabular">{activeCat.count}</span>
    </div>
    {#if activeCat.outputPathLabel}
      <div class="ctx-subpath" title={activeCat.outputPathTitle ?? activeCat.outputPathLabel}>
        {activeCat.outputPathLabel}
      </div>
    {/if}
    <div class="ctx-sep"></div>

    <button
      type="button"
      class="ctx-item"
      role="menuitem"
      {disabled}
      onclick={() => {
        const catKey = activeCat.key;
        closeMenu();
        onSetCategoryOutputDir(catKey);
      }}
    >
      <span class="ctx-ico"><SvgIcon name="Folder" size={15} strokeWidth={2} /></span>
      <span class="ctx-label">{t("converter.planChooseFolder")}</span>
    </button>

    {#if activeCat.hasCustomPath}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        {disabled}
        onclick={() => {
          onClearCategoryOutputDir(activeCat.key);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Reset" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("converter.planResetFolder")}</span>
      </button>
    {/if}

    {#if activeCat.openablePath}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          if (activeCat.openablePath) {
            api.openPathInShell(activeCat.openablePath, false);
          }
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="ArrowUpRight" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("converter.planOpenFolder")}</span>
      </button>
    {/if}

    <div class="ctx-sep"></div>
    <button
      type="button"
      class="ctx-item"
      role="menuitem"
      onclick={() => {
        onSelectCategory(activeCat.idx);
        closeMenu();
      }}
    >
      <span class="ctx-ico"><SvgIcon name="Settings" size={15} strokeWidth={2} /></span>
      <span class="ctx-label">{t("converter.planCategorySettings")}</span>
    </button>

    <button
      type="button"
      class="ctx-item danger"
      role="menuitem"
      {disabled}
      onclick={() => {
        onRemoveCategory(activeCat.key);
        closeMenu();
      }}
    >
      <span class="ctx-ico"><SvgIcon name="Trash" size={15} strokeWidth={2} /></span>
      <span class="ctx-label">{t("converter.planRemoveCategory")}</span>
    </button>
  </div>
{/if}

<style>
  .plan-card {
    flex-shrink: 0;
    padding: 12px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .plan-head {
    font-size: 13px;
    font-weight: 700;
    color: var(--text-primary);
    padding-bottom: 6px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .plan-chips {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .plan-chip {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px 6px 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    border: none;
    transition:
      background-color 190ms var(--ease-standard),
      color 190ms var(--ease-standard);
  }

  .plan-chip-top {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .plan-chip-paths {
    display: flex;
    flex-direction: column;
    gap: 3px;
    border-top: 1px solid color-mix(in srgb, var(--border-subtle) 65%, transparent);
    padding-top: 4px;
  }

  .plan-chip-path {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 1px 4px 1px 2px;
    min-width: 0;
    font-size: 11px;
    line-height: 1.25;
    color: var(--text-muted);
  }

  .plan-path-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    opacity: 0.85;
  }

  .plan-path-text {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .plan-path-cnt {
    flex-shrink: 0;
    padding: 0 5px;
    border-radius: var(--radius-pill);
    font-size: 10px;
    font-weight: 600;
    background: var(--surface-elevated);
    color: var(--text-secondary);
  }

  .plan-chip.active .plan-chip-paths {
    border-top-color: color-mix(in srgb, var(--accent-text) 20%, transparent);
  }

  .plan-chip.active .plan-chip-path {
    color: var(--accent-text);
    opacity: 0.88;
  }

  .plan-chip.active .plan-path-cnt {
    background: color-mix(in srgb, var(--accent-text) 18%, transparent);
    color: var(--accent-text);
  }

  .plan-chip:hover:not(.active) {
    background: var(--surface-hover-accent);
  }

  .plan-chip.active {
    background: var(--accent);
    color: var(--accent-text);
  }

  .plan-chip.active:hover {
    background: var(--accent-hover);
  }

  .plan-chip-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 2px;
    font-size: 13.5px;
    text-align: left;
  }

  .chip-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .cat-Video { color: var(--cat-video, #aba0d4); }
  .cat-Audio { color: var(--cat-audio, #7fb4b6); }
  .cat-Image { color: var(--cat-images, #c9b086); }
  .cat-Document { color: var(--cat-documents, #7fae98); }

  .chip-cat {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--text-primary);
    flex-shrink: 0;
  }

  .chip-cnt {
    padding: 1px 8px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 700;
    background: var(--surface-elevated);
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .chip-arrow {
    flex: 1;
    min-width: 18px;
    display: inline-flex;
    align-items: center;
    margin: 0 2px;
    color: var(--text-muted);
    opacity: 0.72;
  }

  .chip-arrow-shaft {
    flex: 1;
    height: 2px;
    border-radius: 2px 0 0 2px;
    background: currentColor;
    margin-right: -2px;
  }

  .chip-arrow-head {
    flex-shrink: 0;
    display: block;
  }

  .chip-fmt {
    flex-shrink: 0;
    font-size: 13.5px;
    font-weight: 700;
    letter-spacing: 0.02em;
    color: var(--accent-ink);
  }

  .plan-chip.active .chip-icon,
  .plan-chip.active .chip-cat,
  .plan-chip.active .chip-arrow,
  .plan-chip.active .chip-fmt {
    color: var(--accent-text);
  }

  .plan-chip.active .chip-arrow {
    opacity: 0.88;
  }

  .plan-chip.active .chip-cnt {
    background: color-mix(in srgb, var(--accent-text) 18%, transparent);
    color: var(--accent-text);
  }

  .plan-chip-del {
    width: 26px;
    height: 26px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    border-radius: var(--radius-xs);
    flex-shrink: 0;
    transition:
      background-color 160ms var(--ease-standard),
      color 160ms var(--ease-standard);
  }

  .plan-chip.active .plan-chip-del {
    color: var(--accent-text);
    opacity: 0.85;
  }

  .plan-chip-del:hover:not(:disabled) {
    color: var(--danger-ink);
    background: var(--danger-soft);
  }

  .plan-chip.active .plan-chip-del:hover:not(:disabled) {
    opacity: 1;
    color: var(--accent-text);
    background: color-mix(in srgb, var(--accent-text) 20%, transparent);
  }
</style>
