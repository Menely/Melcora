<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onDestroy } from "svelte";
  import { flip } from "svelte/animate";
  import { cubicOut } from "svelte/easing";
  import { fade, fly } from "svelte/transition";
  import BrandMark from "./BrandMark.svelte";
  import SvgIcon from "./SvgIcon.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { prefersReducedMotion } from "../lib/motion";
  import { portal } from "../lib/portal";
  import { slidingPill } from "../lib/slidingPill";

  export interface OpenTab {
    id: string;
    tag: string;
    title: string;
    isClosable: boolean;
  }

  let {
    appName = "Melcora",
    tabs = [],
    activeTabId = "",
    detachedTag = null,
    detachedTitle = "",
    canReattach = false,
    onSelectTab = (_id: string) => {},
    onCloseTab = (_id: string) => {},
    onDetachTab = (_tab: OpenTab) => {},
    onReorderTabs = (_fromId: string, _toId: string) => {},
    onReattach = () => {},
    onMinimize = () => {},
    onToggleMaximize = () => {},
    onCloseWindow = () => {},
  }: {
    appName?: string;
    tabs?: OpenTab[];
    activeTabId?: string;
    detachedTag?: string | null;
    detachedTitle?: string;
    canReattach?: boolean;
    onSelectTab?: (id: string) => void;
    onCloseTab?: (id: string) => void;
    onDetachTab?: (tab: OpenTab) => void;
    onReorderTabs?: (fromId: string, toId: string) => void;
    onReattach?: () => void;
    onMinimize?: () => void;
    onToggleMaximize?: () => void;
    onCloseWindow?: () => void;
  } = $props();

  let contextMenuTab: OpenTab | null = $state(null);
  let contextMenuAnchor = $state({ x: 0, y: 0 });
  let contextMenuPos = $state({ x: 0, y: 0 });
  let contextMenuEl = $state<HTMLDivElement | null>(null);
  let tabsStripEl = $state<HTMLDivElement | null>(null);
  let draggedTabId = $state<string | null>(null);
  let suppressTabClick = false;
  let dragCleanup: (() => void) | null = null;
  let tabReorderCleanup: (() => void) | null = null;

  function isInteractiveHeaderTarget(target: HTMLElement | null): boolean {
    return Boolean(
      target?.closest(
        "button, a, input, select, [role='tab'], .tab-item, .context-menu, .window-controls",
      ),
    );
  }

  function clearPendingDrag() {
    dragCleanup?.();
    dragCleanup = null;
  }

  function stopTabReorder() {
    tabReorderCleanup?.();
    tabReorderCleanup = null;
    draggedTabId = null;
  }

  onDestroy(() => {
    clearPendingDrag();
    stopTabReorder();
  });

  function handleTabPointerDown(event: PointerEvent, tab: OpenTab) {
    if (event.button !== 0 || !tab.isClosable || tabs.length < 2) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest(".tab-close")) return;

    stopTabReorder();
    const startX = event.clientX;
    let activated = false;
    let lastSwapAt = 0;

    const onMove = (moveEvent: PointerEvent) => {
      if ((moveEvent.buttons & 1) === 0) {
        stopTabReorder();
        return;
      }
      if (!activated) {
        if (Math.abs(moveEvent.clientX - startX) < 6) return;
        activated = true;
        suppressTabClick = true;
        draggedTabId = tab.id;
        contextMenuTab = null;
        if (tab.id !== activeTabId) onSelectTab(tab.id);
      }

      const now = performance.now();
      if (now - lastSwapAt < 85 || typeof document === "undefined") return;
      const el = document.elementFromPoint(moveEvent.clientX, moveEvent.clientY);
      const tabNode = el?.closest<HTMLElement>("[data-tab-id]");
      const overId = tabNode?.dataset.tabId;
      if (overId && overId !== tab.id) {
        const overTab = tabs.find((t) => t.id === overId);
        if (overTab?.isClosable) {
          lastSwapAt = now;
          onReorderTabs(tab.id, overId);
        }
      }
    };

    const onEnd = () => {
      stopTabReorder();
      if (activated) {
        setTimeout(() => {
          suppressTabClick = false;
        }, 0);
      }
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onEnd);
    window.addEventListener("pointercancel", onEnd);
    window.addEventListener("blur", onEnd);
    tabReorderCleanup = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onEnd);
      window.removeEventListener("pointercancel", onEnd);
      window.removeEventListener("blur", onEnd);
    };
  }

  $effect(() => {
    if (!tabsStripEl) return;
    void activeTabId;
    const activeNode = tabsStripEl.querySelector<HTMLElement>(".tab-item.active");
    activeNode?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  $effect(() => {
    if (!contextMenuTab || !contextMenuEl || typeof window === "undefined") return;
    const rect = contextMenuEl.getBoundingClientRect();
    const pad = 8;
    const maxX = Math.max(pad, window.innerWidth - rect.width - pad);
    const maxY = Math.max(pad, window.innerHeight - rect.height - pad);
    contextMenuPos = {
      x: Math.min(Math.max(pad, contextMenuAnchor.x), maxX),
      y: Math.min(Math.max(pad, contextMenuAnchor.y), maxY),
    };
  });

  function handleHeaderMouseDown(event: MouseEvent) {
    if (event.button !== 0 || event.buttons !== 1) return;
    if (isInteractiveHeaderTarget(event.target as HTMLElement | null)) return;

    clearPendingDrag();
    const startX = event.screenX;
    const startY = event.screenY;

    const onMove = (moveEvent: MouseEvent) => {
      if ((moveEvent.buttons & 1) === 0) {
        clearPendingDrag();
        return;
      }
      if (Math.abs(moveEvent.screenX - startX) > 4 || Math.abs(moveEvent.screenY - startY) > 4) {
        clearPendingDrag();
        getCurrentWindow()
          .startDragging()
          .catch(() => {});
      }
    };

    const onEnd = () => clearPendingDrag();

    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onEnd);
    window.addEventListener("blur", onEnd);
    dragCleanup = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onEnd);
      window.removeEventListener("blur", onEnd);
    };
  }

  function handleHeaderDoubleClick(event: MouseEvent) {
    if (isInteractiveHeaderTarget(event.target as HTMLElement | null)) return;
    clearPendingDrag();
    onToggleMaximize();
  }

  function handleTabContext(event: MouseEvent, tab: OpenTab) {
    event.preventDefault();
    event.stopPropagation();
    contextMenuTab = tab;
    contextMenuAnchor = { x: event.clientX, y: event.clientY };
    contextMenuPos = contextMenuAnchor;
  }

  function handleTabAuxClick(event: MouseEvent, tab: OpenTab) {
    if (event.button === 1 && tab.isClosable) {
      event.preventDefault();
      onCloseTab(tab.id);
    }
  }
</script>

<svelte:window
  onpointerdown={(event) => {
    if (!contextMenuTab) return;
    if (contextMenuEl && contextMenuEl.contains(event.target as Node)) return;
    contextMenuTab = null;
  }}
  onresize={() => (contextMenuTab = null)}
  onblur={() => (contextMenuTab = null)}
  onkeydown={(e) => {
    if (e.key === "Escape" && contextMenuTab) {
      e.preventDefault();
      contextMenuTab = null;
    }
  }}
/>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<header class="titlebar" onmousedown={handleHeaderMouseDown} ondblclick={handleHeaderDoubleClick}>
  <div class="brand">
    <BrandMark variant="mark" height={22} label={appName} />
  </div>

  {#if detachedTag}
    <div class="detached-caption">
      <span class="detached-icon"><SvgIcon name={detachedTag} size={14} /></span>
      <span class="detached-label">{detachedTitle}</span>
      {#if canReattach}
        <button class="reattach-btn" onclick={onReattach} title={t("titlebar.reattachTitle")}>
          <SvgIcon name="Reattach" size={13} />
          <span>{t("titlebar.reattach")}</span>
        </button>
      {/if}
    </div>
  {:else}
    <div
      bind:this={tabsStripEl}
      class="tabs-strip"
      role="tablist"
      use:slidingPill={{
        key: `${activeTabId}:${tabs.map((t) => t.id).join(",")}`,
        selector: ".tab-item.active",
        sliderClass: "tab-slider",
      }}
    >
      {#each tabs as tab (tab.id)}
        <div
          data-tab-id={tab.id}
          class="tab-item"
          class:active={tab.id === activeTabId}
          class:dragging={draggedTabId === tab.id}
          role="presentation"
          animate:flip={{ duration: prefersReducedMotion() ? 0 : 190, easing: cubicOut }}
          in:fade={{ duration: prefersReducedMotion() ? 0 : 130 }}
          onpointerdown={(e) => handleTabPointerDown(e, tab)}
          oncontextmenu={(e) => handleTabContext(e, tab)}
          onauxclick={(e) => handleTabAuxClick(e, tab)}
        >
          <button
            class="tab-main"
            role="tab"
            aria-selected={tab.id === activeTabId}
            onclick={() => {
              if (!suppressTabClick) onSelectTab(tab.id);
            }}
          >
            {#if tab.tag !== "Home"}
              <span class="tab-icon">
                <SvgIcon name={tab.tag} size={13} />
              </span>
            {/if}
            <span class="tab-title">{tab.title}</span>
          </button>
          {#if tab.isClosable}
            <button
              type="button"
              class="tab-close"
              title={t("titlebar.closeTabShortcut")}
              aria-label={t("titlebar.closeTabAria", { title: tab.title })}
              onclick={() => onCloseTab(tab.id)}
            >
              <SvgIcon name="Close" size={11} />
            </button>
          {/if}
        </div>
      {/each}
    </div>
  {/if}

  <div class="drag-spacer" role="presentation"></div>

  <div class="window-controls">
    <button type="button" class="win-btn" title={t("titlebar.minimize")} aria-label={t("titlebar.minimizeAria")} onclick={onMinimize}>
      <SvgIcon name="Minimize" size={16} strokeWidth={1.9} />
    </button>
    <button
      type="button"
      class="win-btn"
      title={t("titlebar.maximize")}
      aria-label={t("titlebar.maximizeAria")}
      onclick={onToggleMaximize}
    >
      <SvgIcon name="Maximize" size={14} strokeWidth={1.9} />
    </button>
    <button type="button" class="win-btn win-close" title={t("common.close")} aria-label={t("titlebar.closeAria")} onclick={onCloseWindow}>
      <SvgIcon name="Close" size={16} strokeWidth={1.9} />
    </button>
  </div>
</header>

{#if contextMenuTab}
  <div
    bind:this={contextMenuEl}
    use:portal
    class="context-menu"
    style="left: {contextMenuPos.x}px; top: {contextMenuPos.y}px;"
    transition:fly={{ y: -4, duration: prefersReducedMotion() ? 0 : 150 }}
  >
    <button
      class="quick-menu-item"
      disabled={!contextMenuTab.isClosable}
      onclick={() => {
        if (contextMenuTab) onDetachTab(contextMenuTab);
        contextMenuTab = null;
      }}
    >
      <SvgIcon name="Detach" size={14} />
      <span>{t("titlebar.detachWindow")}</span>
    </button>
    <button
      class="quick-menu-item"
      disabled={!contextMenuTab.isClosable}
      onclick={() => {
        if (contextMenuTab) onCloseTab(contextMenuTab.id);
        contextMenuTab = null;
      }}
    >
      <SvgIcon name="Close" size={14} />
      <span>{t("common.close")}</span>
    </button>
  </div>
{/if}

<style>
  .titlebar {
    height: 44px;
    display: flex;
    align-items: center;
    padding: 0 8px;
    flex-shrink: 0;
    position: relative;
    z-index: 30;
    cursor: default;
  }

  .brand {
    width: 60px;
    display: flex;
    align-items: center;
    justify-content: center;
    margin-right: var(--card-gap);
    color: var(--text-primary);
    flex-shrink: 0;
    pointer-events: none;
  }

  .detached-caption {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 500;
    font-size: 12.5px;
  }

  .detached-icon,
  .detached-label {
    pointer-events: none;
    display: inline-flex;
    align-items: center;
  }

  .reattach-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    font-size: 12px;
    background: var(--surface-panel);
    border: none;
  }

  .reattach-btn:hover {
    background: var(--surface-hover-accent);
  }

  .tabs-strip {
    position: relative;
    display: flex;
    align-items: center;
    gap: 5px;
    height: 100%;
    overflow-x: auto;
    scrollbar-width: none;
    min-width: 0;
  }

  .tabs-strip :global(.tab-slider) {
    position: absolute;
    top: 7px;
    height: 30px;
    left: 0;
    border-radius: 10px;
    background: var(--accent);
    pointer-events: none;
    z-index: 0;
    opacity: 0;
    transition:
      transform 260ms cubic-bezier(0.22, 1, 0.36, 1),
      width 260ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 160ms var(--ease-standard),
      background-color 200ms var(--ease-standard);
  }

  .tabs-strip::-webkit-scrollbar {
    display: none;
  }

  .tab-item {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 30px;
    padding: 3px;
    border-radius: 10px;
    background: transparent;
    border: none;
    color: var(--text-secondary);
    flex-shrink: 0;
    max-width: 196px;
    position: relative;
    z-index: 1;
    transition:
      background-color 200ms var(--ease-standard),
      color 200ms var(--ease-standard);
  }

  .tab-item.dragging {
    cursor: grabbing;
    user-select: none;
  }

  .tab-main:active {
    transform: scale(0.98);
  }

  .tab-main {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 100%;
    padding: 0 9px;
    min-width: 0;
    border: none;
    border-radius: 7px;
  }

  .tab-icon {
    display: inline-flex;
    align-items: center;
    color: var(--text-muted);
    transition: color 130ms ease;
  }

  .tab-item.active .tab-icon,
  .tab-item.active .tab-close {
    color: var(--accent-text);
  }

  .tab-item:hover:not(.active) {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .tab-item:hover:not(.active) .tab-icon {
    color: var(--text-primary);
  }

  .tab-item.active {
    background: var(--accent);
    color: var(--accent-text);
  }

  .tabs-strip:global(.has-slider) .tab-item.active,
  .tabs-strip:global(.has-slider) .tab-item.active:hover {
    background: transparent;
  }

  .tab-item.active .tab-title {
    font-weight: 550;
  }

  .tab-item.active:hover {
    background: var(--accent-hover);
  }

  .tab-title {
    font-size: 12px;
    font-weight: 550;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tab-close {
    width: 18px;
    height: 18px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: none;
    border-radius: 6px;
    color: var(--text-muted);
    opacity: 0.65;
    margin-right: 2px;
    padding: 0;
    transition:
      background-color 130ms ease,
      color 130ms ease,
      opacity 130ms ease;
  }

  .tab-item:hover .tab-close {
    opacity: 1;
    color: var(--text-secondary);
  }

  .tab-close:hover {
    background: color-mix(in srgb, var(--text-primary) 12%, transparent);
    color: var(--text-primary);
    opacity: 1;
  }

  .tab-item.active .tab-close {
    opacity: 0.82;
  }

  .tab-item.active .tab-close:hover {
    background: color-mix(in srgb, var(--accent-text) 18%, transparent);
    color: var(--accent-text);
    opacity: 1;
  }

  .drag-spacer {
    flex: 1;
    height: 100%;
    min-width: 64px;
  }

  .window-controls {
    display: flex;
    align-items: center;
    gap: 3px;
    height: 100%;
    flex-shrink: 0;
  }

  .win-btn {
    width: 42px;
    height: 34px;
    border: none;
    border-radius: 9px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-secondary);
    transition:
      background-color 210ms var(--ease-standard),
      color 210ms var(--ease-standard),
      transform 180ms var(--ease-standard);
  }

  .win-btn:hover {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .win-btn:active {
    background: var(--border-subtle);
    transform: scale(0.93);
  }

  .win-close:hover {
    background: #c42b1c;
    color: #ffffff;
  }

  .win-close:active {
    background: #a92418;
    color: #ffffff;
  }

  .context-menu {
    position: fixed;
    min-width: 196px;
    padding: 6px;
    border-radius: 14px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    background: var(--surface-overlay);
    backdrop-filter: blur(16px);
    border: 1px solid var(--border-subtle);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.28);
    z-index: 220;
  }

  .quick-menu-item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 10px;
    border: none;
    border-radius: var(--radius-sm);
    text-align: left;
    font-size: 12px;
    color: var(--text-primary);
  }

  .quick-menu-item:hover:not(:disabled) {
    background: var(--surface-hover-accent);
  }
</style>
