<script lang="ts">
  import SvgIcon from "./SvgIcon.svelte";
  import { t } from "../lib/i18n/index.svelte";

  export interface ExtractorPlanCategoryItem {
    key: "video" | "audio" | "subtitle" | "attachment";
    catClass: "Video" | "Audio" | "Image" | "Document";
    icon: string;
    label: string;
    visible: number;
    selected: number;
    targetLabel: string;
  }

  let {
    categories = [],
    selectedTrackCount = 0,
    disabled = false,
    onClearCategory = (_key: "video" | "audio" | "subtitle" | "attachment") => {},
  }: {
    categories?: readonly ExtractorPlanCategoryItem[];
    selectedTrackCount?: number;
    disabled?: boolean;
    onClearCategory?: (key: "video" | "audio" | "subtitle" | "attachment") => void;
  } = $props();
</script>

{#if categories.length > 0}
  <div class="plan-card panel">
    <div class="plan-head">
      <span>{t("extractor.planTitle")}</span>
      {#if selectedTrackCount > 0}
        <span class="plan-sub tabular">{t("extractor.planSelected", { count: selectedTrackCount })}</span>
      {/if}
    </div>

    <div class="plan-list">
      {#each categories as item (item.key)}
        <div class="plan-row" class:plan-active={item.selected > 0}>
          <span class="plan-ico cat-{item.catClass}">
            <SvgIcon name={item.icon} size={15} strokeWidth={2.1} />
          </span>
          <span class="plan-label">{item.label}</span>
          <span class="plan-count tabular">{item.selected}/{item.visible}</span>
          <span class="plan-arrow" aria-hidden="true">→</span>
          <span class="plan-target">{item.targetLabel}</span>
          {#if item.selected > 0}
            <button
              type="button"
              class="plan-clear"
              title={t("extractor.planClearCatTitle", { label: item.label })}
              aria-label={t("extractor.planClearCatAria", { label: item.label })}
              {disabled}
              onclick={() => onClearCategory(item.key)}
            >
              <SvgIcon name="Close" size={12} strokeWidth={2.2} />
            </button>
          {/if}
        </div>
      {/each}
    </div>
  </div>
{/if}

<style>
  .plan-card {
    flex-shrink: 0;
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .plan-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
    font-weight: 600;
  }

  .plan-sub {
    font-size: 12px;
    font-weight: 600;
    color: var(--accent-ink);
  }

  .plan-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .plan-row {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 6px 9px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .plan-row.plan-active {
    background: var(--surface-queue-card);
    color: var(--text-primary);
  }

  .plan-ico {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
  }

  .cat-Video { color: var(--cat-video, #aba0d4); }
  .cat-Audio { color: var(--cat-audio, #7fb4b6); }
  .cat-Image { color: var(--cat-images, #c9b086); }
  .cat-Document { color: var(--cat-documents, #7fae98); }

  .plan-label {
    font-weight: 600;
    flex: 1;
    min-width: 0;
  }

  .plan-count {
    font-size: 12px;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--surface-elevated);
    color: var(--text-secondary);
  }

  .plan-row.plan-active .plan-count {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .plan-arrow {
    color: var(--text-muted);
    font-size: 12px;
  }

  .plan-target {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    min-width: 34px;
    text-align: right;
  }

  .plan-clear {
    width: 20px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: var(--radius-xs);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }

  .plan-clear:hover:not(:disabled) {
    background: var(--danger-soft);
    color: var(--danger-ink);
  }
</style>
