<script lang="ts">
  import { onMount } from "svelte";
  import SvgIcon from "./SvgIcon.svelte";
  import { localizeCategoryTitle, localizeToolTitle, t } from "../lib/i18n/index.svelte";
  import type { ToolCategoryInfo } from "../lib/types";

  let {
    categories = [],
    activeTag = "Home",
    expanded = false,
    onToggleExpanded = () => {},
    onSelectTool = (_tag: string) => {},
  }: {
    categories?: ToolCategoryInfo[];
    activeTag?: string;
    expanded?: boolean;
    onToggleExpanded?: () => void;
    onSelectTool?: (tag: string) => void;
  } = $props();

  let sidebarEl: HTMLElement | undefined = $state();
  let openCategory = $state<ToolCategoryInfo | null>(null);
  let popoverPos = $state<{ left: number; centerY: number }>({ left: 74, centerY: 160 });
  let closeTimer: ReturnType<typeof setTimeout> | null = null;

  function clearCloseTimer() {
    if (closeTimer !== null) {
      clearTimeout(closeTimer);
      closeTimer = null;
    }
  }

  function scheduleClose() {
    clearCloseTimer();
    closeTimer = setTimeout(() => {
      openCategory = null;
      closeTimer = null;
    }, 130);
  }

  function openGroupPopover(cat: ToolCategoryInfo, trigger: HTMLElement) {
    clearCloseTimer();
    const btnRect = trigger.getBoundingClientRect();
    const sidebarRight = sidebarEl?.getBoundingClientRect().right ?? btnRect.right;
    const itemCount = Math.max(1, cat.tools.length);
    const estHeight = 14 + itemCount * 34 + (itemCount - 1) * 2;
    const halfH = estHeight / 2;
    const btnCenterY = btnRect.top + btnRect.height / 2;
    const clampedCenterY = Math.max(
      48 + halfH,
      Math.min(btnCenterY, window.innerHeight - 10 - halfH),
    );
    popoverPos = {
      left: Math.round(sidebarRight + 6),
      centerY: Math.round(clampedCenterY),
    };
    openCategory = cat;
  }

  function pickTool(tag: string) {
    clearCloseTimer();
    openCategory = null;
    onSelectTool(tag);
  }

  function isGroupActive(cat: ToolCategoryInfo): boolean {
    return cat.tools.some((t) => t.tag === activeTag);
  }

  function handleWindowPointerDown(event: PointerEvent) {
    if (!openCategory) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest(".group-popover") || target?.closest(".sidebar-group-btn")) return;
    openCategory = null;
  }

  function handleWindowKeyDown(event: KeyboardEvent) {
    if (event.key === "Escape" && openCategory) {
      openCategory = null;
    }
  }

  onMount(() => {
    return () => {
      clearCloseTimer();
    };
  });
</script>

<svelte:window onpointerdown={handleWindowPointerDown} onkeydown={handleWindowKeyDown} />

<aside bind:this={sidebarEl} class="sidebar-col" class:expanded>
  <!-- Card 1: navigation toggle and Home button -->
  <div class="sidebar-card sidebar-card-top">
    <button
      type="button"
      class="nav-item toggle-btn"
      title={expanded ? t("nav.collapseMenu") : t("nav.expandMenu")}
      aria-label={expanded ? t("nav.collapseAria") : t("nav.expandAria")}
      aria-expanded={expanded}
      onclick={onToggleExpanded}
    >
      <span class="nav-icon"><SvgIcon name="Menu" size={19} strokeWidth={2.45} /></span>
      {#if expanded}
        <span class="nav-label muted">{t("nav.navigation")}</span>
      {/if}
    </button>

    <button
      type="button"
      class="nav-item"
      class:active={activeTag === "Home"}
      title={t("nav.home")}
      aria-label={t("nav.home")}
      onmouseenter={() => (openCategory = null)}
      onclick={() => pickTool("Home")}
    >
      <span class="nav-icon"><SvgIcon name="Home" size={19} strokeWidth={2.45} /></span>
      {#if expanded}
        <span class="nav-label">{t("nav.home")}</span>
      {/if}
    </button>
  </div>

  <!-- Card 2: tool category groups -->
  <div class="sidebar-card sidebar-card-tools">
    <div class="sidebar-scroll">
      {#each categories as cat (cat.tag)}
        {@const active = isGroupActive(cat)}
        {@const popoverOpen = openCategory?.tag === cat.tag}
        {@const catLabel = localizeCategoryTitle(cat.tag, cat.title)}
        <button
          type="button"
          class="nav-item sidebar-group-btn"
          class:active
          class:popover-open={popoverOpen && !active}
          aria-label={catLabel}
          aria-haspopup="menu"
          aria-expanded={popoverOpen}
          onmouseenter={(e) => openGroupPopover(cat, e.currentTarget)}
          onmouseleave={scheduleClose}
          onclick={(e) => {
            if (popoverOpen) {
              openCategory = null;
            } else {
              openGroupPopover(cat, e.currentTarget);
            }
          }}
        >
          <span class="nav-icon"><SvgIcon name={cat.tag} size={19} strokeWidth={2.45} /></span>
          {#if expanded}
            <span class="nav-label">{catLabel}</span>
            <span class="group-arrow"><SvgIcon name="ChevronRight" size={13} strokeWidth={2.25} /></span>
          {/if}
        </button>
      {/each}
    </div>
  </div>

  <!-- Card 3: analytics, logs, and settings -->
  <div class="sidebar-card sidebar-card-bottom">
    <button
      type="button"
      class="nav-item"
      class:active={activeTag === "Analytics"}
      title={t("nav.analytics")}
      aria-label={t("nav.analytics")}
      onmouseenter={() => (openCategory = null)}
      onclick={() => pickTool("Analytics")}
    >
      <span class="nav-icon"><SvgIcon name="Analytics" size={19} strokeWidth={2.45} /></span>
      {#if expanded}
        <span class="nav-label">{t("nav.analytics")}</span>
      {/if}
    </button>

    <button
      type="button"
      class="nav-item"
      class:active={activeTag === "GlobalLogs"}
      title={t("nav.logs")}
      aria-label={t("nav.logsAria")}
      onmouseenter={() => (openCategory = null)}
      onclick={() => pickTool("GlobalLogs")}
    >
      <span class="nav-icon"><SvgIcon name="GlobalLogs" size={19} strokeWidth={2.45} /></span>
      {#if expanded}
        <span class="nav-label">{t("nav.logs")}</span>
      {/if}
    </button>

    <button
      type="button"
      class="nav-item"
      class:active={activeTag === "Settings"}
      title={t("nav.settings")}
      aria-label={t("nav.settings")}
      onmouseenter={() => (openCategory = null)}
      onclick={() => pickTool("Settings")}
    >
      <span class="nav-icon"><SvgIcon name="Settings" size={19} strokeWidth={2.45} /></span>
      {#if expanded}
        <span class="nav-label">{t("nav.settings")}</span>
      {/if}
    </button>
  </div>
</aside>

{#if openCategory}
  <div
    class="group-popover panel"
    style="left: {popoverPos.left}px; top: {popoverPos.centerY}px;"
    role="menu"
    aria-label={localizeCategoryTitle(openCategory.tag, openCategory.title)}
    tabindex="-1"
    onmouseenter={clearCloseTimer}
    onmouseleave={scheduleClose}
  >
    <div class="popover-list">
      {#each openCategory.tools as tool (tool.tag)}
        <button
          type="button"
          class="popover-tool"
          class:active={activeTag === tool.tag}
          class:stub={!tool.isAvailable}
          role="menuitem"
          onclick={() => pickTool(tool.tag)}
        >
          <span class="popover-tool-ico"><SvgIcon name={tool.tag} size={16} strokeWidth={2.2} /></span>
          <span class="popover-tool-title">{localizeToolTitle(tool.tag, tool.title)}</span>
          {#if !tool.isAvailable}
            <span class="popover-soon">{t("common.soon")}</span>
          {/if}
        </button>
      {/each}
    </div>
  </div>
{/if}

<style>
  .sidebar-col {
    width: 60px;
    margin: var(--layout-top) 0 var(--layout-inset) var(--layout-inset);
    display: flex;
    flex-direction: column;
    gap: var(--card-gap);
    flex-shrink: 0;
    transition: width 300ms var(--ease-standard);
  }

  .sidebar-col.expanded {
    width: 230px;
  }

  .sidebar-card {
    width: 100%;
    border-radius: var(--radius-xl);
    background: var(--surface-panel);
    border: 1px solid var(--border-subtle);
    padding: 9px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }

  .sidebar-col.expanded .sidebar-card {
    align-items: stretch;
  }

  .sidebar-card-top {
    height: var(--hero-strip-height);
    padding: 5px 9px;
    gap: 2px;
    justify-content: center;
    flex-shrink: 0;
  }

  .sidebar-card-bottom {
    height: var(--bottom-card-height);
    padding: 6px 9px;
    gap: 3px;
    justify-content: center;
    flex-shrink: 0;
  }

  .sidebar-card-top .nav-item,
  .sidebar-card-bottom .nav-item {
    height: 30px;
  }

  .sidebar-card-tools {
    flex: 1;
    min-height: 0;
  }

  .sidebar-scroll {
    flex: 1;
    min-height: 0;
    width: 100%;
    overflow-y: auto;
    overflow-x: hidden;
    scrollbar-width: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }

  .sidebar-col.expanded .sidebar-scroll {
    align-items: stretch;
  }

  .sidebar-scroll::-webkit-scrollbar {
    display: none;
    width: 0;
    height: 0;
  }

  .nav-item {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 36px;
    padding: 0;
    margin: 0 auto;
    gap: 10px;
    border: none;
    border-radius: 9px;
    color: var(--text-secondary);
    position: relative;
    text-align: left;
    flex-shrink: 0;
  }

  .sidebar-col.expanded .nav-item {
    width: 100%;
    padding: 0 11px;
    margin: 0;
    justify-content: flex-start;
  }

  .nav-item:hover:not(.active),
  .nav-item.popover-open {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .nav-item:active {
    transform: scale(0.955);
  }

  .nav-item.active {
    background: var(--accent);
    color: var(--accent-text);
  }

  .nav-item.active:hover {
    background: var(--accent-hover);
  }

  .nav-item.active .nav-icon,
  .nav-item.active .group-arrow {
    color: var(--accent-text);
  }

  .nav-icon {
    width: 20px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .nav-label {
    font-size: 12.5px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .group-arrow {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .muted {
    color: var(--text-muted);
    font-weight: 600;
    font-size: 11.5px;
  }

  /* Hover popover menu for grouped tools (vertically centered on the icon) */
  .group-popover {
    position: fixed;
    transform: translateY(-50%);
    min-width: 184px;
    max-width: 248px;
    padding: 6px;
    border-radius: 14px;
    background: var(--surface-overlay);
    border: 1px solid var(--border-strong);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.22);
    display: flex;
    flex-direction: column;
    z-index: 120;
    transition: top 230ms var(--ease-standard);
    animation: popover-in 240ms var(--ease-standard);
  }

  /* Invisible left bridge so the cursor keeps hover focus while moving into the popover */
  .group-popover::before {
    content: "";
    position: absolute;
    left: -12px;
    top: 0;
    bottom: 0;
    width: 12px;
  }

  @keyframes popover-in {
    from {
      opacity: 0;
      transform: translate(-6px, -50%) scale(0.97);
    }
    to {
      opacity: 1;
      transform: translate(0, -50%) scale(1);
    }
  }

  .popover-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .popover-tool {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 7px 9px;
    border-radius: var(--radius-sm);
    border: none;
    text-align: left;
    color: var(--text-primary);
    font-size: 12.5px;
    font-weight: 500;
  }

  .popover-tool:hover:not(.active) {
    background: var(--surface-hover-accent);
  }

  .popover-tool.active {
    background: var(--accent);
    border-color: transparent;
    color: var(--accent-text);
  }

  .popover-tool.active:hover {
    background: var(--accent-hover);
  }

  .popover-tool.active .popover-tool-ico,
  .popover-tool.active .popover-soon {
    color: var(--accent-text);
  }

  .popover-tool.active .popover-soon {
    background: transparent;
    border: 1px solid currentColor;
    opacity: 0.85;
  }

  .popover-tool.stub:not(.active) {
    color: var(--text-secondary);
  }

  .popover-tool-ico {
    width: 18px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .popover-tool-title {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .popover-soon {
    margin-left: auto;
    font-size: 10.5px;
    color: var(--text-muted);
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--surface-input);
    flex-shrink: 0;
  }

  @media (prefers-reduced-motion: reduce) {
    .group-popover {
      animation: none;
    }
  }
</style>
