<script lang="ts">
  import { flip } from "svelte/animate";
  import { cubicOut } from "svelte/easing";
  import { fly } from "svelte/transition";
  import { prefersReducedMotion } from "../lib/motion";
  import SvgIcon from "./SvgIcon.svelte";
  import type { FileCategory } from "../lib/types";

  export interface CategorySummaryItem {
    idx: number;
    key: FileCategory;
    label: string;
    icon: string;
    count: number;
    targetFormat: string;
  }

  let {
    queueSummary = [],
    activeCategory = 0,
    disabled = false,
    onSelectCategory = (_idx: number) => {},
    onRemoveCategory = (_key: FileCategory) => {},
  }: {
    queueSummary?: CategorySummaryItem[];
    activeCategory?: number;
    disabled?: boolean;
    onSelectCategory?: (idx: number) => void;
    onRemoveCategory?: (key: FileCategory) => void;
  } = $props();
</script>

<div
  class="plan-card panel"
  transition:fly={{ y: 6, duration: prefersReducedMotion() ? 0 : 180, easing: cubicOut }}
>
  <div class="plan-head">План по очереди</div>
  <div class="plan-chips">
    {#each queueSummary as item (item.key)}
      <div
        class="plan-chip"
        class:active={item.idx === activeCategory}
        animate:flip={{ duration: prefersReducedMotion() ? 0 : 200, easing: cubicOut }}
      >
        <button
          type="button"
          class="plan-chip-main"
          onclick={() => onSelectCategory(item.idx)}
        >
          <span class="chip-icon cat-{item.key}">
            <SvgIcon name={item.icon} size={15} strokeWidth={2.1} />
          </span>
          <span class="chip-cat">{item.label}</span>
          <span class="chip-cnt tabular">{item.count}</span>
          <span class="chip-fmt">→ {item.targetFormat}</span>
        </button>
        <button
          type="button"
          class="plan-chip-del"
          {disabled}
          title={`Убрать все файлы категории «${item.label}»`}
          aria-label={`Удалить категорию ${item.label} из очереди`}
          onclick={() => onRemoveCategory(item.key)}
        >
          <SvgIcon name="Close" size={12} strokeWidth={2.2} />
        </button>
      </div>
    {/each}
  </div>
</div>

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
    gap: 5px;
  }

  .plan-chip {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px 4px 3px 6px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    border: none;
    transition:
      background-color 190ms var(--ease-standard),
      color 190ms var(--ease-standard);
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
    gap: 6px;
    padding: 3px 4px;
    font-size: 12px;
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
    font-weight: 550;
    color: var(--text-primary);
  }

  .chip-cnt {
    padding: 0 6px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    background: var(--surface-elevated);
    color: var(--text-secondary);
  }

  .chip-fmt {
    margin-left: auto;
    font-weight: 600;
    color: var(--accent-ink);
  }

  .plan-chip.active .chip-icon,
  .plan-chip.active .chip-cat,
  .plan-chip.active .chip-fmt {
    color: var(--accent-text);
  }

  .plan-chip.active .chip-cnt {
    background: color-mix(in srgb, var(--accent-text) 18%, transparent);
    color: var(--accent-text);
  }

  .plan-chip-del {
    width: 24px;
    height: 24px;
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
