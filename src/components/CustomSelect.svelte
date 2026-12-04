<script lang="ts">
  import { prefersReducedMotion } from "../lib/motion";
  import { fly } from "svelte/transition";
  import { portal } from "../lib/portal";
  import SvgIcon from "./SvgIcon.svelte";

  export interface SelectOption {
    value: number;
    label: string;
    note?: string;
  }

  let {
    id,
    ariaLabel,
    value = $bindable(0),
    options = [],
    disabled = false,
    width = "148px",
    onchange,
  }: {
    id?: string;
    ariaLabel?: string;
    value?: number;
    options?: SelectOption[];
    disabled?: boolean;
    width?: string;
    onchange?: (value: number) => void;
  } = $props();

  let isOpen = $state(false);
  let openUpward = $state(false);
  let menuStyle = $state("");
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);
  let highlightedIndex = $state(0);

  let selectedOption = $derived(
    options.find((opt) => opt.value === value) ?? options[0] ?? { value: 0, label: "-" },
  );

  function updateMenuPosition() {
    if (!triggerEl || typeof window === "undefined") {
      openUpward = false;
      menuStyle = "";
      return;
    }

    const rect = triggerEl.getBoundingClientRect();
    const spaceBelow = window.innerHeight - rect.bottom;
    const estimatedHeight = Math.min(320, options.length * 32 + 12);
    const upward = spaceBelow < estimatedHeight && rect.top > estimatedHeight;
    openUpward = upward;

    if (upward) {
      menuStyle = `left: ${rect.left}px; width: ${rect.width}px; bottom: ${window.innerHeight - rect.top + 4}px;`;
    } else {
      menuStyle = `left: ${rect.left}px; width: ${rect.width}px; top: ${rect.bottom + 4}px;`;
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
    isOpen = true;
  }

  function selectOption(opt: SelectOption) {
    value = opt.value;
    isOpen = false;
    triggerEl?.focus();
    onchange?.(opt.value);
  }

  function handleWindowPointerDown(event: PointerEvent) {
    if (!isOpen) return;
    const target = event.target as Node | null;
    if (!target) return;
    if (triggerEl?.contains(target) || menuEl?.contains(target)) return;
    isOpen = false;
  }

  function handleWindowScroll(event: Event) {
    if (!isOpen) return;
    const target = event.target as Node | null;
    if (target && menuEl?.contains(target)) return;
    isOpen = false;
  }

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

<svelte:window
  onpointerdown={handleWindowPointerDown}
  onscrollcapture={handleWindowScroll}
  onresize={() => (isOpen = false)}
  onblur={() => (isOpen = false)}
/>

<div class="custom-select" style:width={width}>
  <button
    bind:this={triggerEl}
    {id}
    type="button"
    class="select-trigger"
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
    font-size: 11px;
    opacity: 0.72;
  }
</style>
