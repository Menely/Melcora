<script lang="ts">
  import { onMount, untrack } from "svelte";
  import LiquidProgressFill from "./LiquidProgressFill.svelte";
  import { t } from "../lib/i18n/index.svelte";

  /**
   * Output path input field covered by a liquid progress indicator
   * while an operation is active and during a brief 100% completion fade.
   */

  let {
    id,
    value = $bindable(""),
    placeholder = "",
    ariaLabel,
    disabled = false,
    active = false,
    indeterminate = false,
    progress = 0,
    statusText = "",
    displayValueOverride,
    oninput,
  }: {
    /** Input element ID for label association. */
    id?: string;
    /** Target output directory path. */
    value?: string;
    /** Empty field placeholder. */
    placeholder?: string;
    /** Accessible screen-reader label. */
    ariaLabel?: string;
    /** Disables field editing. */
    disabled?: boolean;
    /** Whether a tool operation is running. */
    active?: boolean;
    /** Indeterminate mode for scanning/probing. */
    indeterminate?: boolean;
    /** Execution progress percentage (0..100). */
    progress?: number;
    /** Short status label rendered over the liquid fill. */
    statusText?: string;
    /** Temporary display override (e.g. "alongside original" mode) without mutating value. */
    displayValueOverride?: string;
    /** Manual input handler. */
    oninput?: () => void;
  } = $props();

  let wasActive = false;
  let completedTail = $state(false);
  let fadeTimer: ReturnType<typeof setTimeout> | null = null;

  let clampedProgress = $derived(Math.min(100, Math.max(0, Number.isFinite(progress) ? progress : 0)));
  let showOverlay = $derived(active || completedTail);
  let isCompletedPhase = $derived(!active && completedTail);

  let displayCaption = $derived(
    statusText.trim() ||
      (isCompletedPhase
        ? t("common.ready")
        : indeterminate
          ? t("common.processing")
          : value.trim() || t("common.running")),
  );

  let displayPercent = $derived(
    indeterminate && !isCompletedPhase
      ? "..."
      : `${(isCompletedPhase ? 100 : clampedProgress).toFixed(0)}%`,
  );

  function clearFadeTimer() {
    if (fadeTimer !== null) {
      clearTimeout(fadeTimer);
      fadeTimer = null;
    }
  }

  onMount(() => {
    return () => {
      clearFadeTimer();
    };
  });

  $effect(() => {
    const isNowActive = active;
    if (isNowActive) {
      wasActive = true;
      completedTail = false;
      clearFadeTimer();
      return;
    }

    if (wasActive) {
      wasActive = false;
      const finalPct = untrack(() => clampedProgress);
      if (finalPct >= 99) {
        completedTail = true;
        clearFadeTimer();
        fadeTimer = setTimeout(() => {
          completedTail = false;
          fadeTimer = null;
        }, 1350);
      } else {
        completedTail = false;
        clearFadeTimer();
      }
    }
  });
</script>

<div class="path-progress-wrap">
  <input
    {id}
    class="field path-field-input"
    class:is-hidden={showOverlay}
    value={displayValueOverride !== undefined ? displayValueOverride : value}
    {placeholder}
    aria-label={ariaLabel}
    disabled={disabled || showOverlay}
    tabindex={showOverlay ? -1 : 0}
    aria-hidden={showOverlay}
    oninput={(e) => {
      if (displayValueOverride === undefined) {
        value = e.currentTarget.value;
        oninput?.();
      }
    }}
  />

  {#if showOverlay}
    <div
      class={["path-liquid-overlay", isCompletedPhase && "is-completed"]}
      role="progressbar"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={indeterminate && !isCompletedPhase ? undefined : Math.round(isCompletedPhase ? 100 : clampedProgress)}
      aria-label={displayCaption}
    >
      <LiquidProgressFill
        progress={isCompletedPhase ? 100 : clampedProgress}
        status={isCompletedPhase ? "completed" : "running"}
        indeterminate={indeterminate && !isCompletedPhase}
      />

      <div class="path-liquid-foreground">
        <span class="path-liquid-status" title={displayCaption}>{displayCaption}</span>
        <span class="path-liquid-pct tabular">{displayPercent}</span>
      </div>
    </div>
  {/if}
</div>

<style>
  .path-progress-wrap {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 32px;
  }

  .path-field-input {
    width: 100%;
    height: 100%;
    transition:
      opacity 140ms var(--ease-standard),
      border-color 140ms var(--ease-standard);
  }

  .path-field-input.is-hidden {
    opacity: 0;
    color: transparent;
    border-color: transparent;
  }

  .path-liquid-overlay {
    position: absolute;
    inset: 0;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    border: none;
    overflow: hidden;
    display: flex;
    align-items: center;
    pointer-events: none;
    z-index: 2;
  }

  .path-liquid-overlay.is-completed {
    animation: pathLiquidOverlayFade 500ms cubic-bezier(0.22, 1, 0.36, 1) 850ms forwards;
  }

  .path-liquid-foreground {
    position: relative;
    z-index: 1;
    width: 100%;
    padding: 0 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }

  .path-liquid-status {
    font-size: 12px;
    font-weight: 550;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .path-liquid-pct {
    font-size: 12px;
    font-weight: 700;
    color: var(--text-primary);
    flex-shrink: 0;
  }

  @keyframes pathLiquidOverlayFade {
    0% {
      opacity: 1;
    }
    100% {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .path-liquid-overlay.is-completed {
      animation: none;
    }
  }
</style>
