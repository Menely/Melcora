<script lang="ts">
  import { onDestroy } from "svelte";
  import { flip } from "svelte/animate";
  import { cubicOut } from "svelte/easing";
  import { fly } from "svelte/transition";
  import DropDashedFrame from "./DropDashedFrame.svelte";
  import SvgIcon from "./SvgIcon.svelte";
  import { api, normalizePathKey } from "../lib/ipc";
  import { prefersReducedMotion } from "../lib/motion";
  import { portal } from "../lib/portal";
  import { formatQueueMbLocalized, t } from "../lib/i18n/index.svelte";
  import type { ScannedFileEntry } from "../lib/types";

  export interface FileQueueStatus {
    state: "pending" | "running" | "success" | "error";
    percent?: number;
    outputPath?: string | null;
    errorMessage?: string | null;
  }

  let {
    files = [],
    fileStatuses = {},
    fileOutputDirs = {},
    fileBadges = {},
    customOverrideKeys,
    selectedPaths = $bindable<string[]>([]),
    osFamily = "windows",
    disabled = false,
    emptyTitle,
    emptyHint,
    singleActionLabel,
    selectedActionLabel,
    onRemove = (_path: string) => {},
    onRemoveMany,
    onConvertSingle,
    onConvertSelected,
    onSetFilesOutputDir,
    onClearFilesOutputDir,
    onApplySettingsToSelected,
    onResetSelectedSettings,
    onPickFiles = () => {},
    onPickFolder = () => {},
    onClearQueue = () => {},
    onReorder = (_fromPath: string, _toPath: string) => {},
  }: {
    files?: ScannedFileEntry[];
    fileStatuses?: Record<string, FileQueueStatus>;
    fileOutputDirs?: Record<string, string>;
    fileBadges?: Record<string, string>;
    customOverrideKeys?: ReadonlySet<string>;
    selectedPaths?: string[];
    osFamily?: string;
    disabled?: boolean;
    emptyTitle?: string;
    emptyHint?: string;
    singleActionLabel?: string;
    selectedActionLabel?: string;
    onRemove?: (path: string) => void;
    onRemoveMany?: (paths: string[]) => void;
    onConvertSingle?: (item: ScannedFileEntry) => void;
    onConvertSelected?: (items: ScannedFileEntry[]) => void;
    onSetFilesOutputDir?: (paths: string[]) => void;
    onClearFilesOutputDir?: (paths: string[]) => void;
    onApplySettingsToSelected?: (paths: string[]) => void;
    onResetSelectedSettings?: (paths: string[]) => void;
    onPickFiles?: () => void;
    onPickFolder?: () => void;
    onClearQueue?: () => void;
    onReorder?: (fromPath: string, toPath: string) => void;
  } = $props();

  let menuOpen = $state(false);
  let menuItem: ScannedFileEntry | null = $state(null);
  let menuAnchor = $state({ x: 0, y: 0 });
  let menuPos = $state({ x: 0, y: 0 });
  let menuEl = $state<HTMLDivElement | null>(null);
  let draggingPath = $state<string | null>(null);
  let dragCleanup: (() => void) | null = null;
  let selectionAnchorKey = $state<string | null>(null);

  let CATEGORY_LABELS = $derived<Record<string, { label: string; icon: string }>>({
    Video: { label: t("queue.cat.Video"), icon: "Video" },
    Audio: { label: t("queue.cat.Audio"), icon: "Audio" },
    Image: { label: t("queue.cat.Image"), icon: "Images" },
    Document: { label: t("queue.cat.Document"), icon: "Documents" },
  });
  let resolvedEmptyTitle = $derived(emptyTitle ?? t("queue.emptyTitle"));
  let resolvedEmptyHint = $derived(emptyHint ?? t("queue.emptyHint"));
  let resolvedSingleActionLabel = $derived(singleActionLabel ?? t("queue.convertSingle"));
  let resolvedSelectedActionLabel = $derived(selectedActionLabel ?? t("queue.convertSelected"));

  let primaryModLabel = $derived(osFamily === "macos" ? "⌘O" : "Ctrl+O");
  let selectAllLabel = $derived(osFamily === "macos" ? "⌘A" : "Ctrl+A");
  let animEnabled = $derived(!prefersReducedMotion() && files.length <= 120);
  let selectedKeySet = $derived(new Set(selectedPaths.map((p) => normalizePathKey(p, osFamily))));

  function isPrimaryMod(event: MouseEvent | KeyboardEvent): boolean {
    return osFamily === "macos" ? event.metaKey : event.ctrlKey;
  }

  function removeManyPaths(paths: string[]) {
    if (paths.length === 0) return;
    const removedSet = new Set(paths.map((p) => normalizePathKey(p, osFamily)));
    selectedPaths = selectedPaths.filter((p) => !removedSet.has(normalizePathKey(p, osFamily)));
    if (selectionAnchorKey && removedSet.has(selectionAnchorKey)) {
      selectionAnchorKey = null;
    }
    if (onRemoveMany) {
      onRemoveMany(paths);
    } else {
      for (const path of paths) onRemove(path);
    }
  }

  function selectAllFiles() {
    selectedPaths = files.map((f) => f.path);
    if (files.length > 0) {
      selectionAnchorKey = normalizePathKey(files[0].path, osFamily);
    }
  }

  function clearSelection() {
    selectedPaths = [];
    selectionAnchorKey = null;
  }

  function applyRowSelectionClick(event: MouseEvent | PointerEvent, itemPath: string) {
    const key = normalizePathKey(itemPath, osFamily);
    const currentIdx = files.findIndex((f) => f.path === itemPath);
    if (currentIdx < 0) return;

    if (event.shiftKey && selectionAnchorKey) {
      const anchorIdx = files.findIndex(
        (f) => normalizePathKey(f.path, osFamily) === selectionAnchorKey,
      );
      if (anchorIdx >= 0) {
        const from = Math.min(anchorIdx, currentIdx);
        const to = Math.max(anchorIdx, currentIdx);
        const rangePaths = files.slice(from, to + 1).map((f) => f.path);
        if (isPrimaryMod(event)) {
          const next = new Set(selectedPaths.map((p) => normalizePathKey(p, osFamily)));
          const merged = [...selectedPaths];
          for (const p of rangePaths) {
            const pk = normalizePathKey(p, osFamily);
            if (!next.has(pk)) {
              next.add(pk);
              merged.push(p);
            }
          }
          selectedPaths = merged;
        } else {
          selectedPaths = rangePaths;
        }
        return;
      }
    }

    if (isPrimaryMod(event)) {
      if (selectedKeySet.has(key)) {
        selectedPaths = selectedPaths.filter((p) => normalizePathKey(p, osFamily) !== key);
      } else {
        selectedPaths = [...selectedPaths, itemPath];
      }
      selectionAnchorKey = key;
      return;
    }

    if (selectedPaths.length === 1 && selectedKeySet.has(key)) {
      clearSelection();
    } else {
      selectedPaths = [itemPath];
      selectionAnchorKey = key;
    }
  }

  function stopRowDrag() {
    dragCleanup?.();
    dragCleanup = null;
    draggingPath = null;
  }

  onDestroy(() => {
    stopRowDrag();
  });

  function handleRowPointerDown(event: PointerEvent, itemPath: string) {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest("button, a, input")) return;

    stopRowDrag();
    const startX = event.clientX;
    const startY = event.clientY;
    let activated = false;
    let lastSwapAt = 0;
    const canDrag = !disabled && files.length >= 2;

    const onMove = (moveEvent: PointerEvent) => {
      if ((moveEvent.buttons & 1) === 0) {
        stopRowDrag();
        return;
      }
      if (!activated) {
        if (!canDrag) return;
        const dist = Math.hypot(moveEvent.clientX - startX, moveEvent.clientY - startY);
        if (dist < 6) return;
        activated = true;
        draggingPath = itemPath;
        closeMenu();
      }

      const now = performance.now();
      if (now - lastSwapAt < 85 || typeof document === "undefined") return;
      const el = document.elementFromPoint(moveEvent.clientX, moveEvent.clientY);
      const row = el?.closest<HTMLElement>("[data-file-path]");
      const overPath = row?.dataset.filePath;
      if (overPath && overPath !== itemPath) {
        lastSwapAt = now;
        onReorder(itemPath, overPath);
      }
    };

    const onEnd = (endEvent: PointerEvent) => {
      const wasDrag = activated;
      stopRowDrag();
      if (!wasDrag && endEvent.type === "pointerup" && endEvent.button === 0) {
        applyRowSelectionClick(endEvent, itemPath);
      }
    };
    const onCancel = () => stopRowDrag();

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onEnd);
    window.addEventListener("pointercancel", onEnd);
    window.addEventListener("blur", onCancel);
    dragCleanup = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onEnd);
      window.removeEventListener("pointercancel", onEnd);
      window.removeEventListener("blur", onCancel);
    };
  }

  function moveByOffset(itemPath: string, delta: -1 | 1) {
    const idx = files.findIndex((f) => f.path === itemPath);
    const target = files[idx + delta];
    if (idx >= 0 && target) {
      onReorder(itemPath, target.path);
    }
  }

  function openMenu(event: MouseEvent, item: ScannedFileEntry | null) {
    event.preventDefault();
    event.stopPropagation();
    if (item) {
      const key = normalizePathKey(item.path, osFamily);
      if (!selectedKeySet.has(key)) {
        selectedPaths = [item.path];
        selectionAnchorKey = key;
      }
    }
    menuItem = item;
    menuAnchor = { x: event.clientX, y: event.clientY };
    menuPos = menuAnchor;
    menuOpen = true;
  }

  function formatTotalBytes(items: ScannedFileEntry[]): string {
    const total = items.reduce((sum, item) => sum + item.sizeBytes, 0);
    return formatQueueMbLocalized(total);
  }

  function folderShortLabel(dirPath: string): string {
    const clean = dirPath.replace(/[\\/]+$/, "");
    if (!clean) return dirPath;
    const slash = Math.max(clean.lastIndexOf("\\"), clean.lastIndexOf("/"));
    return slash >= 0 && slash < clean.length - 1 ? clean.slice(slash + 1) : clean;
  }

  function handleQueueKeyDown(event: KeyboardEvent) {
    const target = event.target as HTMLElement | null;
    if (target?.closest("input, textarea, select")) return;

    if (isPrimaryMod(event) && event.key.toLowerCase() === "a") {
      if (files.length > 0) {
        event.preventDefault();
        selectAllFiles();
      }
      return;
    }

    if ((event.key === "Delete" || event.key === "Backspace") && !disabled && selectedPaths.length > 0) {
      event.preventDefault();
      removeManyPaths([...selectedPaths]);
      return;
    }

    if (event.key === "Escape" && !menuOpen && selectedPaths.length > 0) {
      event.preventDefault();
      clearSelection();
    }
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

  function fileExtLabel(name: string): string {
    const dot = name.lastIndexOf(".");
    if (dot <= 0 || dot === name.length - 1) return "";
    return name.slice(dot + 1).toUpperCase();
  }

  function fileStemLabel(name: string): string {
    const dot = name.lastIndexOf(".");
    if (dot <= 0 || dot === name.length - 1) return name;
    return name.slice(0, dot);
  }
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

{#if files.length === 0}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="drop-empty drop-surface" oncontextmenu={(e) => openMenu(e, null)}>
    <DropDashedFrame />
    <div class="drop-icon">
      <SvgIcon name="Upload" size={34} strokeWidth={1.7} />
    </div>
    <div class="drop-title">{resolvedEmptyTitle}</div>
    <p class="drop-hint">{resolvedEmptyHint}</p>
    <div class="drop-btns">
      <button class="btn" {disabled} onclick={onPickFiles}>{t("common.selectFiles")}</button>
      <button class="btn" {disabled} onclick={onPickFolder}>{t("common.selectFolder")}</button>
    </div>
  </div>
{:else}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="queue-shell drop-surface"
    tabindex="0"
    aria-label={t("queue.listAria")}
    onkeydown={handleQueueKeyDown}
    onclick={(e) => {
      if (!(e.target as HTMLElement | null)?.closest("[data-file-path], button")) {
        clearSelection();
      }
    }}
    oncontextmenu={(e) => openMenu(e, null)}
  >
    <DropDashedFrame subtle={true} />
    <div class="queue-list scroll-area">
    {#each files as item, idx (item.path)}
      {@const itemKey = normalizePathKey(item.path, osFamily)}
      {@const meta = CATEGORY_LABELS[item.category] ?? { label: item.category, icon: "Default" }}
      {@const status = fileStatuses[itemKey]}
      {@const customOutDir = fileOutputDirs[itemKey]}
      {@const badgeLabel = fileBadges[itemKey]}
      {@const isSelected = selectedKeySet.has(itemKey)}
      {@const extLabel = fileExtLabel(item.name)}
      {@const stemLabel = fileStemLabel(item.name)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        data-file-path={item.path}
        class="queue-row"
        class:row-draggable={!disabled && files.length > 1}
        class:row-dragging={draggingPath === item.path}
        class:row-selected={isSelected}
        class:row-running={status?.state === "running"}
        class:row-success={status?.state === "success"}
        class:row-error={status?.state === "error"}
        aria-selected={isSelected}
        animate:flip={{ duration: animEnabled ? 230 : 0, easing: cubicOut }}
        in:fly={{ y: 12, duration: animEnabled ? 210 : 0, opacity: 0, easing: cubicOut }}
        out:fly={{ x: -16, duration: animEnabled ? 170 : 0, opacity: 0, easing: cubicOut }}
        onpointerdown={(e) => handleRowPointerDown(e, item.path)}
        oncontextmenu={(e) => openMenu(e, item)}
      >
        <span class="row-num tabular">{idx + 1}</span>
        <span class="cat-icon cat-{item.category}" title={meta.label}>
          <SvgIcon name={meta.icon} size={20} strokeWidth={2.2} />
        </span>
        <div class="file-meta">
          <div class="file-head">
            <span class="file-name" title={item.path}>{stemLabel}</span>
            {#if extLabel}
              <span class="file-ext">{extLabel}</span>
            {/if}
            {#if badgeLabel}
              <span class="file-ext">{badgeLabel}</span>
            {/if}
            {#if customOutDir}
              <span class="file-dir-badge" title={t("queue.outDirBadgeTitle", { dir: customOutDir })}>
                <SvgIcon name="Folder" size={11} strokeWidth={2.2} />
                <span>{folderShortLabel(customOutDir)}</span>
              </span>
            {/if}
          </div>
          {#if status?.state === "error" && status.errorMessage}
            <div class="file-error-note" title={status.errorMessage}>{status.errorMessage}</div>
          {/if}
        </div>
        {#if status}
          <span
            class="row-badge tabular"
            class:badge-running={status.state === "running"}
            class:badge-success={status.state === "success"}
            class:badge-error={status.state === "error"}
            title={status.errorMessage ?? undefined}
          >
            {#if status.state === "running"}
              {Math.round(status.percent ?? 0)}%
            {:else if status.state === "success"}
              {t("common.ready")}
            {:else if status.state === "error"}
              {t("common.error")}
            {:else}
              {t("common.idle")}
            {/if}
          </span>
        {/if}
        <span class="file-size tabular">{item.sizeFormatted}</span>
        <div class="row-actions">
          {#if status?.state === "success" && status.outputPath}
            <button
              type="button"
              class="row-btn"
              title={t("queue.showResultTitle")}
              aria-label={t("queue.showResultAria", { name: item.name })}
              onclick={() => status.outputPath && api.openPathInShell(status.outputPath, true)}
            >
              <SvgIcon name="Folder" size={16} strokeWidth={2.15} />
            </button>
          {:else if onConvertSingle}
            <button
              type="button"
              class="row-btn"
              title={resolvedSingleActionLabel}
              aria-label={`${resolvedSingleActionLabel}: ${item.name}`}
              {disabled}
              onclick={() => onConvertSingle(item)}
            >
              <SvgIcon name="Play" size={16} strokeWidth={2.15} />
            </button>
          {/if}
          <button
            type="button"
            class="row-btn"
            title={t("extractor.mediaInfoTitle")}
            aria-label={t("extractor.mediaInfoAria", { name: item.name })}
            onclick={() => api.openMediaInfoWindow(item.path)}
          >
            <SvgIcon name="Info" size={16} strokeWidth={2.15} />
          </button>
          <button
            type="button"
            class="row-btn row-btn-del"
            title={t("extractor.removeFileTitle")}
            aria-label={t("extractor.removeFileAria", { name: item.name })}
            {disabled}
            onclick={() => removeManyPaths([item.path])}
          >
            <SvgIcon name="Close" size={16} strokeWidth={2.2} />
          </button>
        </div>
        {#if status?.state === "running"}
          <div
            class="row-progress-line"
            style="width: {Math.min(100, Math.max(0, status.percent ?? 0))}%;"
          ></div>
        {/if}
      </div>
    {/each}
    </div>
  </div>
{/if}

{#if menuOpen}
  {@const activeItem = menuItem}
  {@const targetItems = activeItem
    ? (() => {
        const selectedInQueue = files.filter((f) =>
          selectedKeySet.has(normalizePathKey(f.path, osFamily)),
        );
        return selectedInQueue.length > 0 ? selectedInQueue : [activeItem];
      })()
    : files.filter((f) => selectedKeySet.has(normalizePathKey(f.path, osFamily)))}
  {@const hasTargetSelection = targetItems.length > 0}
  {@const singleTarget = targetItems.length === 1 ? targetItems[0] : null}
  {@const singleMeta = singleTarget
    ? (CATEGORY_LABELS[singleTarget.category] ?? { label: singleTarget.category, icon: "Default" })
    : null}
  {@const singleOutput = singleTarget
    ? fileStatuses[normalizePathKey(singleTarget.path, osFamily)]?.outputPath
    : null}
  {@const singleIndex = singleTarget ? files.findIndex((f) => f.path === singleTarget.path) : -1}
  {@const targetPaths = targetItems.map((i) => i.path)}
  {@const hasCustomDirInTarget = targetItems.some(
    (i) => Boolean(fileOutputDirs[normalizePathKey(i.path, osFamily)]),
  )}
  {@const hasCustomOverrideInTarget = Boolean(
    customOverrideKeys &&
      targetItems.some((i) => customOverrideKeys.has(normalizePathKey(i.path, osFamily))),
  )}
  <div
    bind:this={menuEl}
    use:portal
    class="ctx-menu"
    role="menu"
    aria-label={t("queue.contextAria")}
    style="left: {menuPos.x}px; top: {menuPos.y}px;"
    transition:fly={{ y: -4, duration: prefersReducedMotion() ? 0 : 150 }}
  >
    {#if hasTargetSelection}
      {#if singleTarget && singleMeta}
        <div class="ctx-head">
          <span class="ctx-head-icon cat-{singleTarget.category}">
            <SvgIcon name={singleMeta.icon} size={14} strokeWidth={2.1} />
          </span>
          <span class="ctx-head-title" title={singleTarget.name}>{singleTarget.name}</span>
          <span class="ctx-head-meta tabular">{singleTarget.sizeFormatted}</span>
        </div>
      {:else}
        <div class="ctx-head">
          <span class="ctx-head-icon">
            <SvgIcon name="List" size={14} strokeWidth={2.1} />
          </span>
          <span class="ctx-head-title">{t("queue.selectedCount", { count: targetItems.length })}</span>
          <span class="ctx-head-meta tabular">{formatTotalBytes(targetItems)}</span>
        </div>
      {/if}
      <div class="ctx-sep"></div>

      {#if onConvertSingle || onConvertSelected}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          {disabled}
          onclick={() => {
            if (onConvertSelected) {
              onConvertSelected(targetItems);
            } else if (singleTarget && onConvertSingle) {
              onConvertSingle(singleTarget);
            }
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="Play" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">
            {targetItems.length > 1
              ? `${resolvedSelectedActionLabel} (${targetItems.length})`
              : resolvedSingleActionLabel}
          </span>
        </button>
      {/if}

      {#if onSetFilesOutputDir}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          {disabled}
          onclick={() => {
            const paths = [...targetPaths];
            closeMenu();
            onSetFilesOutputDir(paths);
          }}
        >
          <span class="ctx-ico"><SvgIcon name="Folder" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">
            {targetItems.length > 1
              ? t("queue.chooseOutDirCount", { count: targetItems.length })
              : t("queue.chooseOutDir")}
          </span>
        </button>
      {/if}

      {#if hasCustomDirInTarget && onClearFilesOutputDir}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          {disabled}
          onclick={() => {
            onClearFilesOutputDir(targetPaths);
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="Reset" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">{t("queue.resetOutDir")}</span>
        </button>
      {/if}

      {#if onApplySettingsToSelected}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          {disabled}
          onclick={() => {
            const paths = [...targetPaths];
            closeMenu();
            onApplySettingsToSelected(paths);
          }}
        >
          <span class="ctx-ico"><SvgIcon name="Sliders" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">
            {targetItems.length > 1
              ? t("queue.applyCustomCount", { count: targetItems.length })
              : t("queue.applyCustom")}
          </span>
        </button>
      {/if}

      {#if hasCustomOverrideInTarget && onResetSelectedSettings}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          {disabled}
          onclick={() => {
            onResetSelectedSettings(targetPaths);
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="Reset" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">{t("queue.resetCustom")}</span>
        </button>
      {/if}

      {#if singleTarget}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          onclick={() => {
            api.openPathInShell(singleTarget.path, true);
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="Folder" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">{t("queue.openSourceFolder")}</span>
        </button>
        {#if singleOutput}
          <button
            type="button"
            class="ctx-item"
            role="menuitem"
            onclick={() => {
              api.openPathInShell(singleOutput, true);
              closeMenu();
            }}
          >
            <span class="ctx-ico"><SvgIcon name="ArrowUpRight" size={15} strokeWidth={2} /></span>
            <span class="ctx-label">{t("queue.openResultFolder")}</span>
          </button>
        {/if}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          onclick={() => {
            api.openMediaInfoWindow(singleTarget.path);
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="Info" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">{t("extractor.mediaInfoTitle")}</span>
        </button>
        {#if files.length > 1}
          <div class="ctx-sep"></div>
          <button
            type="button"
            class="ctx-item"
            role="menuitem"
            disabled={disabled || singleIndex <= 0}
            onclick={() => {
              moveByOffset(singleTarget.path, -1);
              closeMenu();
            }}
          >
            <span class="ctx-ico"><SvgIcon name="ArrowUp" size={15} strokeWidth={2} /></span>
            <span class="ctx-label">{t("queue.moveUp")}</span>
          </button>
          <button
            type="button"
            class="ctx-item"
            role="menuitem"
            disabled={disabled || singleIndex < 0 || singleIndex >= files.length - 1}
            onclick={() => {
              moveByOffset(singleTarget.path, 1);
              closeMenu();
            }}
          >
            <span class="ctx-ico"><SvgIcon name="ArrowDown" size={15} strokeWidth={2} /></span>
            <span class="ctx-label">{t("queue.moveDown")}</span>
          </button>
        {/if}
      {/if}

      <div class="ctx-sep"></div>
      {#if files.length > 1 && targetItems.length < files.length}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          onclick={() => {
            selectAllFiles();
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="Check" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">{t("queue.selectAll")}</span>
          <span class="ctx-kbd">{selectAllLabel}</span>
        </button>
      {/if}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          clearSelection();
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Close" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("queue.clearSelection")}</span>
        <span class="ctx-kbd">Esc</span>
      </button>

      <div class="ctx-sep"></div>
      <button
        type="button"
        class="ctx-item danger"
        role="menuitem"
        {disabled}
        onclick={() => {
          removeManyPaths(targetPaths);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Trash" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">
          {targetItems.length > 1
            ? t("queue.removeSelected", { count: targetItems.length })
            : t("queue.removeFromQueue")}
        </span>
      </button>
      <div class="ctx-sep"></div>
    {:else}
      <div class="ctx-head">
        <span class="ctx-head-icon"><SvgIcon name="List" size={14} strokeWidth={2.1} /></span>
        <span class="ctx-head-title">{t("queue.queueHeadTitle")}</span>
        {#if files.length > 0}
          <span class="ctx-head-meta tabular">{files.length}</span>
        {/if}
      </div>
      <div class="ctx-sep"></div>
      {#if files.length > 1}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          onclick={() => {
            selectAllFiles();
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="Check" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">{t("queue.selectAll")}</span>
          <span class="ctx-kbd">{selectAllLabel}</span>
        </button>
      {/if}
    {/if}

    <button
      type="button"
      class="ctx-item"
      role="menuitem"
      {disabled}
      onclick={() => {
        closeMenu();
        onPickFiles();
      }}
    >
      <span class="ctx-ico"><SvgIcon name="Plus" size={15} strokeWidth={2.1} /></span>
      <span class="ctx-label">{t("queue.addFiles")}</span>
      <span class="ctx-kbd">{primaryModLabel}</span>
    </button>
    <button
      type="button"
      class="ctx-item"
      role="menuitem"
      {disabled}
      onclick={() => {
        closeMenu();
        onPickFolder();
      }}
    >
      <span class="ctx-ico"><SvgIcon name="Folder" size={15} strokeWidth={2} /></span>
      <span class="ctx-label">{t("queue.addFolder")}</span>
    </button>
    {#if files.length > 0}
      <div class="ctx-sep"></div>
      <button
        type="button"
        class="ctx-item danger"
        role="menuitem"
        {disabled}
        onclick={() => {
          closeMenu();
          onClearQueue();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Eraser" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("queue.clearAll")}</span>
      </button>
    {/if}
  </div>
{/if}

<style>
  .drop-empty {
    flex: 1;
    min-height: 0;
    padding: 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 10px;
  }

  .drop-icon {
    width: 68px;
    height: 68px;
    border-radius: 20px;
    background: var(--accent-soft);
    color: var(--accent-ink);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    margin-bottom: 6px;
  }

  .drop-title {
    font-size: 14.5px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .drop-hint {
    margin: 0;
    font-size: 12px;
    color: var(--text-secondary);
    max-width: 440px;
  }

  .drop-btns {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }

  .queue-shell {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    outline: none;
  }

  .queue-shell.dragging,
  .drop-empty.dragging {
    background: var(--accent-soft);
  }

  .queue-list {
    flex: 1;
    min-height: 0;
    padding: 7px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    overflow-x: hidden;
  }

  .queue-row {
    position: relative;
    overflow: hidden;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
    padding: 7px 10px 7px 11px;
    border-radius: var(--radius-md);
    background: var(--surface-queue-card);
    border: none;
    transition:
      background-color 170ms var(--ease-standard),
      box-shadow 170ms var(--ease-standard);
  }

  .queue-row.row-draggable {
    cursor: grab;
  }

  .queue-row.row-dragging {
    cursor: grabbing;
    user-select: none;
    z-index: 2;
    background: var(--surface-queue-card-hover);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.22);
  }

  .queue-row:hover {
    background: var(--surface-queue-card-hover);
  }

  .queue-row.row-selected {
    background: color-mix(in srgb, var(--accent) 16%, var(--surface-queue-card));
    box-shadow: inset 3px 0 0 var(--accent);
  }

  .queue-row.row-selected:hover {
    background: color-mix(in srgb, var(--accent) 22%, var(--surface-queue-card));
  }

  .queue-row.row-running {
    background: color-mix(in srgb, var(--accent-soft) 30%, var(--surface-queue-card));
  }

  .queue-row.row-success {
    background: color-mix(in srgb, var(--success-soft) 24%, var(--surface-queue-card));
  }

  .queue-row.row-error {
    background: color-mix(in srgb, var(--danger-soft) 28%, var(--surface-queue-card));
  }

  .row-progress-line {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 2px;
    background: var(--accent);
    border-radius: 0 2px 0 0;
    transition: width 180ms var(--ease-standard);
    pointer-events: none;
  }

  .row-num {
    min-width: 26px;
    padding: 0 2px;
    flex-shrink: 0;
    font-size: 14px;
    font-weight: 700;
    line-height: 1;
    color: var(--text-secondary);
    text-align: center;
    letter-spacing: -0.02em;
    transition: color 170ms var(--ease-standard);
  }

  .queue-row:hover .row-num {
    color: var(--text-primary);
  }

  .queue-row.row-running .row-num {
    color: var(--accent-ink);
  }

  .cat-icon {
    width: 24px;
    height: 24px;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .cat-Video { color: var(--cat-video, #aba0d4); }
  .cat-Audio { color: var(--cat-audio, #7fb4b6); }
  .cat-Image { color: var(--cat-images, #c9b086); }
  .cat-Document { color: var(--cat-documents, #7fae98); }

  .file-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .file-head {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .row-badge {
    padding: 2px 7px;
    border-radius: var(--radius-pill);
    font-size: 10.5px;
    font-weight: 600;
    flex-shrink: 0;
    background: var(--surface-card-muted);
    color: var(--text-secondary);
  }

  .row-badge.badge-running {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .row-badge.badge-success {
    background: var(--success-soft);
    color: var(--success-ink);
  }

  .row-badge.badge-error {
    background: var(--danger-soft);
    color: var(--danger-ink);
  }

  .file-name {
    font-size: 13px;
    font-weight: 600;
    line-height: 1.25;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text-primary);
  }

  .file-ext {
    flex-shrink: 0;
    padding: 0 7px;
    height: 19px;
    display: inline-flex;
    align-items: center;
    border-radius: var(--radius-xs);
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.03em;
    background: var(--surface-card-muted);
    color: var(--text-secondary);
  }

  .file-dir-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 150px;
    height: 19px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-size: 10.5px;
    font-weight: 600;
    flex-shrink: 0;
  }

  .file-dir-badge span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .file-error-note {
    font-size: 11px;
    line-height: 1.2;
    color: var(--danger-ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .file-size {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    min-width: 58px;
    text-align: right;
    padding-right: 4px;
    flex-shrink: 0;
  }

  .row-actions {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  .row-btn {
    width: 28px;
    height: 28px;
    border: none;
    border-radius: var(--radius-xs);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    transition:
      background-color 160ms var(--ease-standard),
      color 160ms var(--ease-standard);
  }

  .queue-row:hover .row-btn:not(:disabled) {
    color: var(--text-secondary);
  }

  .row-btn:hover:not(:disabled) {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .row-btn-del:hover:not(:disabled) {
    background: var(--danger-soft);
    color: var(--danger-ink);
  }
</style>
