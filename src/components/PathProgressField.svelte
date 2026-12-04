<script lang="ts">
  import { onMount, untrack } from "svelte";
  import LiquidProgressFill from "./LiquidProgressFill.svelte";

  /**
   * Поле ввода пути сохранения, которое при запуске задачи плавно накрывается
   * жидким индикатором прогресса на время выполнения и короткого затухания на 100%.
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
    /** Идентификатор input-элемента для связи с label. */
    id?: string;
    /** Текущий путь к папке назначения. */
    value?: string;
    /** Подсказка пустого поля ввода. */
    placeholder?: string;
    /** Доступная метка для скринридера. */
    ariaLabel?: string;
    /** Блокировка редактирования поля ввода. */
    disabled?: boolean;
    /** Идёт ли сейчас операция инструмента. */
    active?: boolean;
    /** Режим без известного процента (анализ/сканирование). */
    indeterminate?: boolean;
    /** Прогресс выполнения (0..100). */
    progress?: number;
    /** Краткий статус выполнения, отображаемый поверх жидкости. */
    statusText?: string;
    /** Временный заменяющий текст (например, режим «рядом с оригиналом»), не меняющий value. */
    displayValueOverride?: string;
    /** Обработчик ручного ввода пути пользователем. */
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
        ? "Готово"
        : indeterminate
          ? "Обработка..."
          : value.trim() || "Выполнение..."),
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
