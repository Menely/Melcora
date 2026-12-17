<script module lang="ts">
  export interface SelectOption<V extends string | number = number> {
    value: V;
    label: string;
    note?: string;
  }
</script>

<script lang="ts" generics="T extends string | number = number">
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import { bindFloatingDismiss, computeAnchoredPlacement } from "../lib/floatingMenu";
  import { prefersReducedMotion } from "../lib/motion";
  import { portal } from "../lib/portal";
  import SvgIcon from "./SvgIcon.svelte";

  let {
    id,
    ariaLabel,
    value = $bindable<T>(),
    options = [],
    disabled = false,
    compact = false,
    width = "148px",
    onopen,
    onchange,
  }: {
    id?: string;
    ariaLabel?: string;
    value?: T;
    options?: readonly SelectOption<T>[];
    disabled?: boolean;
    compact?: boolean;
    width?: string;
    onopen?: () => void;
    onchange?: (value: T) => void;
  } = $props();

  let isOpen = $state(false);
  let openUpward = $state(false);
  let menuStyle = $state("");
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);
  let highlightedIndex = $state(0);

  let selectedOption = $derived(
    options.find((opt) => opt.value === value) ?? options[0] ?? ({ value: 0 as T, label: "-" }),
  );

  function updateMenuPosition() {
    if (!triggerEl || typeof window === "undefined") {
      openUpward = false;
      menuStyle = "";
      return;
    }

    const rect = triggerEl.getBoundingClientRect();
    const minMenuWidth = Math.max(rect.width, compact ? 132 : rect.width);
    const placement = computeAnchoredPlacement(rect, options.length, {
      estimatedWidth: minMenuWidth,
      rowHeight: compact ? 28 : 32,
    });
    openUpward = placement.openUp;

    const widthRule = compact ? `min-width: ${minMenuWidth}px;` : `width: ${rect.width}px;`;
    if (placement.openUp && placement.bottom !== undefined) {
      menuStyle = `left: ${placement.left}px; ${widthRule} bottom: ${placement.bottom}px; max-height: ${placement.maxHeight}px;`;
    } else {
      menuStyle = `left: ${placement.left}px; ${widthRule} top: ${placement.top ?? rect.bottom + 4}px; max-height: ${placement.maxHeight}px;`;
    }
  }

  function toggleMenu() {
    if (disabled || options.length === 0) return;
    if (isOpen) {
      isOpen = false;
      return;
    }

    updateMenuPosition();
    const activeIdx = options.findIndex((opt) => opt.value === value);
    highlightedIndex = activeIdx >= 0 ? activeIdx : 0;
    onopen?.();
    isOpen = true;
  }

  function selectOption(opt: SelectOption<T>) {
    value = opt.value;
    isOpen = false;
    triggerEl?.focus();
    onchange?.(opt.value);
  }

  onMount(() =>
    bindFloatingDismiss({
      isOpen: () => isOpen,
      getElements: () => [triggerEl, menuEl],
      getScrollContainer: () => menuEl,
      onClose: () => {
        isOpen = false;
      },
    }),
  );

  function handleKeyDown(event: KeyboardEvent) {
    if (disabled || options.length === 0) return;

    if (!isOpen) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp" || event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        toggleMenu();
      }
      return;
    }

    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      isOpen = false;
      triggerEl?.focus();
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      highlightedIndex = (highlightedIndex + 1) % options.length;
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      highlightedIndex = (highlightedIndex - 1 + options.length) % options.length;
    } else if (event.key === "Home") {
      event.preventDefault();
      highlightedIndex = 0;
    } else if (event.key === "End") {
      event.preventDefault();
      highlightedIndex = options.length - 1;
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      const target = options[highlightedIndex];
      if (target) selectOption(target);
    } else if (event.key === "Tab") {
      isOpen = false;
    }
  }
</script>

<div class="custom-select" class:compact style:width={width}>
  <button
    bind:this={triggerEl}
    {id}
    type="button"
    class="select-trigger"
    class:compact
    class:open={isOpen}
    {disabled}
    aria-label={ariaLabel}
    aria-haspopup="listbox"
    aria-expanded={isOpen}
    onclick={toggleMenu}
    onkeydown={handleKeyDown}
  >
    <span class="trigger-label">{selectedOption.label}</span>
    <span class="trigger-chevron" class:rotated={isOpen}>
      <SvgIcon name="ChevronDown" size={13} />
    </span>
  </button>

  {#if isOpen}
    <div
      bind:this={menuEl}
      use:portal
      class="select-menu"
      class:upward={openUpward}
      style={menuStyle}
      role="listbox"
      aria-label={ariaLabel}
      transition:fly={{ y: openUpward ? 4 : -4, duration: prefersReducedMotion() ? 0 : 150 }}
    >
      {#each options as opt, idx (opt.value)}
        {@const isSelected = opt.value === value}
        <button
          type="button"
          class="select-option"
          class:selected={isSelected}
          class:highlighted={idx === highlightedIndex}
          role="option"
          aria-selected={isSelected}
          onmouseenter={() => (highlightedIndex = idx)}
          onclick={() => selectOption(opt)}
        >
          <span class="opt-label">{opt.label}</span>
          {#if opt.note}
            <span class="opt-note">{opt.note}</span>
          {/if}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .custom-select {
    position: relative;
    flex-shrink: 0;
  }

  .select-trigger {
    width: 100%;
    height: 32px;
    padding: 0 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    background: var(--surface-input);
    border: none;
    border-radius: var(--radius-sm);
    font-size: 12.5px;
    color: var(--text-primary);
    text-align: left;
  }

  .select-trigger.compact {
    height: 26px;
    padding: 0 7px;
    gap: 4px;
    font-size: 12px;
  }

  .select-trigger:hover:not(:disabled),
  .select-trigger.open:not(:disabled) {
    background: var(--surface-hover-accent);
  }

  .trigger-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .trigger-chevron {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    flex-shrink: 0;
    transition: transform 180ms var(--ease-standard);
  }

  .trigger-chevron.rotated {
    transform: rotate(180deg);
    color: var(--accent-ink);
  }

  .select-menu {
    position: fixed;
    max-height: 320px;
    overflow-y: auto;
    padding: 5px;
    border-radius: 14px;
    background: var(--surface-overlay);
    border: none;
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.24);
    display: flex;
    flex-direction: column;
    gap: 2px;
    z-index: 200;
    scrollbar-width: none;
  }

  .select-menu::-webkit-scrollbar {
    width: 0;
    height: 0;
    display: none;
  }

  .select-option {
    width: 100%;
    padding: 6px 9px;
    border-radius: var(--radius-sm);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12.5px;
    color: var(--text-primary);
    text-align: left;
    border: none;
    white-space: nowrap;
  }

  .select-option.highlighted:not(.selected) {
    background: var(--surface-hover-accent);
  }

  .select-option.selected {
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 500;
  }

  .select-option.selected:hover {
    background: var(--accent-hover);
  }

  .opt-note {
    font-size: 12px;
    opacity: 0.72;
  }
</style>
