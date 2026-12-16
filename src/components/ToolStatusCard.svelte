<script lang="ts">
  import { onDestroy } from "svelte";
  import SvgIcon from "./SvgIcon.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import type { QueueStatusCounts } from "../lib/toolStatusSummary";

  export type ToolStatusKind = "idle" | "ready" | "running" | "paused" | "success" | "error";

  let {
    statusKind = "idle",
    statusLabel,
    caption = "",
    progressPercent = 0,
    isRunning = false,
    counts,
    sizeText = "",
    extraLabel = "",
    extraValue = "",
    timeText = "",
    errorMessages = [],
    onOpenLogs,
  }: {
    statusKind?: ToolStatusKind;
    statusLabel: string;
    caption?: string;
    progressPercent?: number;
    isRunning?: boolean;
    counts: QueueStatusCounts;
    sizeText?: string;
    extraLabel?: string;
    extraValue?: string;
    timeText?: string;
    errorMessages?: readonly string[];
    onOpenLogs?: () => void;
  } = $props();

  let copyState = $state<"idle" | "copied" | "failed">("idle");
  let copyTimer: ReturnType<typeof setTimeout> | null = null;
  let disposed = false;

  let displayErrors = $derived(Math.max(counts.failed, errorMessages.length));
  let hasErrors = $derived(displayErrors > 0);
  let errorSummary = $derived(errorMessages.join("\n"));
  let copyLabel = $derived(
    copyState === "copied"
      ? t("common.copied")
      : copyState === "failed"
        ? t("statusCard.copyFailed")
        : t("common.copy"),
  );
  let clampedPct = $derived(
    Math.min(100, Math.max(0, Number.isFinite(progressPercent) ? Math.round(progressPercent) : 0)),
  );
  let rightTopText = $derived(
    isRunning
      ? `${clampedPct}%`
      : counts.total > 0
        ? `${counts.done}/${counts.total}`
        : "",
  );
  let hasTime = $derived(Boolean(timeText && timeText !== "--"));
  let hasExtra = $derived(Boolean(extraLabel && extraValue));
  let timeLabel = $derived(isRunning ? t("common.remaining") : t("common.time"));

  function scheduleCopyReset() {
    if (copyTimer !== null) clearTimeout(copyTimer);
    copyTimer = setTimeout(() => {
      copyTimer = null;
      if (!disposed) copyState = "idle";
    }, 1500);
  }

  async function copyErrors() {
    if (errorMessages.length === 0) return;
    try {
      await navigator.clipboard.writeText(errorSummary);
      if (disposed) return;
      copyState = "copied";
      scheduleCopyReset();
    } catch (err) {
      console.warn("Failed to copy tool error messages to clipboard:", err);
      if (disposed) return;
      copyState = "failed";
      scheduleCopyReset();
    }
  }

  onDestroy(() => {
    disposed = true;
    if (copyTimer !== null) {
      clearTimeout(copyTimer);
      copyTimer = null;
    }
  });
</script>

<div class={["tool-status-card panel", hasErrors && "has-errors"]}>
  <div class="tsc-top" role="status" aria-live="polite">
    <div class="tsc-title-group">
      <span class={["tsc-badge", `tsc-badge-${statusKind}`]}>{statusLabel}</span>
      <span class="tsc-caption" title={caption}>{caption}</span>
    </div>
    {#if rightTopText}
      <span class="tsc-pct tabular">{rightTopText}</span>
    {/if}
  </div>

  <div class="tsc-grid tabular">
    <div class="tsc-cell">
      <span class="tsc-k">{t("statusCard.total")}</span>
      <strong class="tsc-v">{counts.total}</strong>
    </div>
    <div class={["tsc-cell", counts.running > 0 && "is-active"]}>
      <span class="tsc-k">{t("statusCard.active")}</span>
      <strong class="tsc-v">{counts.running}</strong>
    </div>
    <div class="tsc-cell">
      <span class="tsc-k">{t("statusCard.pending")}</span>
      <strong class="tsc-v">{counts.pending}</strong>
    </div>
    <div class={["tsc-cell", counts.done > 0 && "is-done"]}>
      <span class="tsc-k">{t("statusCard.done")}</span>
      <strong class="tsc-v">{counts.done}</strong>
    </div>
  </div>

  <div class="tsc-foot tabular">
    {#if hasErrors}
      <div class="tsc-foot-left tsc-err-wrap">
        <span
          class="tsc-err-count"
          title={errorSummary}
          aria-label={errorSummary
            ? `${t("statusCard.errorsCount", { count: displayErrors })}. ${errorSummary}`
            : t("statusCard.errorsCount", { count: displayErrors })}
        >
          {t("statusCard.errorsCount", { count: displayErrors })}
        </span>
        {#if errorMessages.length > 0}
          <button
            type="button"
            class={["tsc-err-btn", copyState === "failed" && "is-copy-failed"]}
            title={copyLabel}
            aria-label={copyLabel}
            onclick={copyErrors}
          >
            <SvgIcon
              name={copyState === "copied" ? "Check" : copyState === "failed" ? "Close" : "Copy"}
              size={11}
            />
          </button>
        {/if}
        {#if onOpenLogs}
          <button
            type="button"
            class="tsc-err-btn"
            onclick={onOpenLogs}
          >
            <SvgIcon name="Logs" size={11} />
            <span>{t("common.logs")}</span>
          </button>
        {/if}
      </div>
      <div class="tsc-foot-right">
        {#if hasTime}
          <span class="tsc-meta" title={timeLabel}>
            <span class="tsc-meta-k">{timeLabel}:</span>
            <strong class="tsc-meta-v">{timeText}</strong>
          </span>
        {:else if sizeText}
          <span class="tsc-meta" title={t("common.size")}>
            <strong class="tsc-meta-v">{sizeText}</strong>
          </span>
        {/if}
      </div>
    {:else}
      <div class="tsc-foot-left">
        {#if sizeText}
          <span class="tsc-meta" title={t("common.size")}>
            {#if !hasExtra}
              <span class="tsc-meta-k">{t("common.size")}:</span>
            {/if}
            <strong class="tsc-meta-v">{sizeText}</strong>
          </span>
        {/if}
        {#if hasExtra}
          <span class="tsc-dot" aria-hidden="true">·</span>
          <span class="tsc-meta">
            <span class="tsc-meta-k">{extraLabel}:</span>
            <strong class="tsc-meta-v">{extraValue}</strong>
          </span>
        {/if}
      </div>
      <div class="tsc-foot-right">
        {#if hasTime}
          <span class="tsc-meta">
            <span class="tsc-meta-k">{timeLabel}:</span>
            <strong class="tsc-meta-v">{timeText}</strong>
          </span>
        {:else}
          <span class="tsc-meta">
            <span class="tsc-meta-k">{t("statusCard.errorsCount", { count: 0 })}</span>
          </span>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .tool-status-card {
    margin-top: auto;
    flex-shrink: 0;
    height: var(--bottom-card-height);
    min-height: var(--bottom-card-height);
    max-height: var(--bottom-card-height);
    padding: 8px 14px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 5px;
    overflow: hidden;
    transition: border-color 220ms var(--ease-standard);
  }

  .tool-status-card.has-errors {
    border-color: var(--danger-border);
  }

  .tsc-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 20px;
    line-height: 1.1;
    min-width: 0;
    flex-shrink: 0;
  }

  .tsc-title-group {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    flex: 1;
  }

  .tsc-badge {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 7px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 600;
    line-height: 1.1;
    letter-spacing: 0.01em;
    white-space: nowrap;
    flex-shrink: 0;
    background: var(--surface-input);
    color: var(--text-secondary);
  }

  .tsc-badge-ready {
    background: color-mix(in srgb, var(--surface-input) 88%, var(--accent-soft));
    color: var(--text-primary);
  }

  .tsc-badge-running {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .tsc-badge-paused {
    background: var(--warning-soft);
    color: var(--warning-ink);
  }

  .tsc-badge-success {
    background: color-mix(in srgb, var(--success) 16%, transparent);
    color: var(--success-ink);
  }

  .tsc-badge-error {
    background: var(--danger-soft);
    color: var(--danger-ink);
  }

  .tsc-caption {
    font-size: 12px;
    font-weight: 500;
    line-height: 1.15;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .tsc-pct {
    font-size: 12px;
    font-weight: 700;
    color: var(--accent-ink);
    flex-shrink: 0;
    line-height: 1.1;
  }

  .tsc-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
    min-width: 0;
    flex-shrink: 0;
  }

  .tsc-cell {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 1px;
    padding: 3px 7px;
    border-radius: var(--radius-xs);
    background: color-mix(in srgb, var(--surface-input) 62%, transparent);
    min-width: 0;
    overflow: hidden;
  }

  .tsc-k {
    font-size: 12px;
    line-height: 1.15;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }

  .tsc-v {
    font-size: 13px;
    font-weight: 700;
    line-height: 1.15;
    color: var(--text-primary);
    white-space: nowrap;
  }

  .tsc-cell.is-active .tsc-v {
    color: var(--accent-ink);
  }

  .tsc-cell.is-done .tsc-v {
    color: var(--success-ink);
  }

  .tsc-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 20px;
    min-width: 0;
    flex-shrink: 0;
    font-size: 12px;
    line-height: 1.15;
  }

  .tsc-foot-left,
  .tsc-foot-right {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }

  .tsc-foot-left {
    flex: 1;
    overflow: hidden;
  }

  .tsc-foot-right {
    flex-shrink: 0;
  }

  .tsc-meta {
    display: inline-flex;
    align-items: baseline;
    gap: 4px;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tsc-meta-k {
    color: var(--text-muted);
    font-weight: 400;
  }

  .tsc-meta-v {
    color: var(--text-primary);
    font-weight: 600;
  }

  .tsc-dot {
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .tsc-err-wrap {
    gap: 5px;
  }

  .tsc-err-count {
    color: var(--danger-ink);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tsc-err-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 3px;
    height: 20px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    background: color-mix(in srgb, var(--danger) 14%, transparent);
    color: var(--danger-ink);
    font-size: 12px;
    font-weight: 600;
    line-height: 1.1;
    flex-shrink: 0;
  }

  .tsc-err-btn:hover {
    background: color-mix(in srgb, var(--danger) 24%, transparent);
  }

  .tsc-err-btn.is-copy-failed {
    background: var(--danger-soft);
    outline: 1px solid var(--danger-border);
  }
</style>
