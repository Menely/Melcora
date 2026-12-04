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
    osFamily = "windows",
    disabled = false,
    onRemove = (_path: string) => {},
    onConvertSingle = (_item: ScannedFileEntry) => {},
    onPickFiles = () => {},
    onPickFolder = () => {},
    onClearQueue = () => {},
    onReorder = (_fromPath: string, _toPath: string) => {},
  }: {
    files?: ScannedFileEntry[];
    fileStatuses?: Record<string, FileQueueStatus>;
    osFamily?: string;
    disabled?: boolean;
    onRemove?: (path: string) => void;
    onConvertSingle?: (item: ScannedFileEntry) => void;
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

  const CATEGORY_LABELS: Record<string, { label: string; icon: string }> = {
    Video: { label: "Видео", icon: "Video" },
    Audio: { label: "Аудио", icon: "Audio" },
    Image: { label: "Фото", icon: "Images" },
    Document: { label: "Документ", icon: "Documents" },
  };

  let primaryModLabel = $derived(osFamily === "macos" ? "⌘O" : "Ctrl+O");
  let animEnabled = $derived(!prefersReducedMotion() && files.length <= 120);

  function stopRowDrag() {
    dragCleanup?.();
    dragCleanup = null;
    draggingPath = null;
  }

  onDestroy(() => {
    stopRowDrag();
  });

  function handleRowPointerDown(event: PointerEvent, itemPath: string) {
    if (disabled || event.button !== 0 || files.length < 2) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest("button, a, input")) return;

    stopRowDrag();
    const startY = event.clientY;
    let activated = false;
    let lastSwapAt = 0;

    const onMove = (moveEvent: PointerEvent) => {
      if ((moveEvent.buttons & 1) === 0) {
        stopRowDrag();
        return;
      }
      if (!activated) {
        if (Math.abs(moveEvent.clientY - startY) < 6) return;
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

    const onEnd = () => stopRowDrag();
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onEnd);
    window.addEventListener("pointercancel", onEnd);
    window.addEventListener("blur", onEnd);
    dragCleanup = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onEnd);
      window.removeEventListener("pointercancel", onEnd);
      window.removeEventListener("blur", onEnd);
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
    menuItem = item;
    menuAnchor = { x: event.clientX, y: event.clientY };
    menuPos = menuAnchor;
    menuOpen = true;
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

  function fileDirLabel(fullPath: string): string {
    const slash = Math.max(fullPath.lastIndexOf("\\"), fullPath.lastIndexOf("/"));
    if (slash < 0) return "";
    if (slash === 0) return "/";
    if (slash === 2 && fullPath[1] === ":") return fullPath.slice(0, 3);
    return fullPath.slice(0, slash);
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
    <div class="drop-title">Перетащите медиа или документы сюда</div>
    <p class="drop-hint">
      Поддерживаются видео (MP4, MKV, WebM), аудио (WAV, FLAC, MP3), фото (PNG, WEBP, JPG) и документы (DOCX, PDF)
    </p>
    <div class="drop-btns">
      <button class="btn" {disabled} onclick={onPickFiles}>Выбрать файлы</button>
      <button class="btn" {disabled} onclick={onPickFolder}>Выбрать папку</button>
    </div>
  </div>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="queue-shell drop-surface" oncontextmenu={(e) => openMenu(e, null)}>
    <DropDashedFrame subtle={true} />
    <div class="queue-list scroll-area">
    {#each files as item, idx (item.path)}
      {@const meta = CATEGORY_LABELS[item.category] ?? { label: item.category, icon: "Default" }}
      {@const status = fileStatuses[normalizePathKey(item.path, osFamily)]}
      {@const extLabel = fileExtLabel(item.name)}
      {@const stemLabel = fileStemLabel(item.name)}
      {@const dirLabel = fileDirLabel(item.path)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        data-file-path={item.path}
        class="queue-row"
        class:row-draggable={!disabled && files.length > 1}
        class:row-dragging={draggingPath === item.path}
        class:row-running={status?.state === "running"}
        class:row-success={status?.state === "success"}
        class:row-error={status?.state === "error"}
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
          </div>
          <div class="file-path" title={status?.state === "error" && status.errorMessage ? status.errorMessage : item.path}>
            {status?.state === "error" && status.errorMessage ? status.errorMessage : (dirLabel || item.path)}
          </div>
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
              Готово
            {:else if status.state === "error"}
              Ошибка
            {:else}
              Ожидание
            {/if}
          </span>
        {/if}
        <span class="file-size tabular">{item.sizeFormatted}</span>
        <div class="row-actions">
          {#if status?.state === "success" && status.outputPath}
            <button
              type="button"
              class="row-btn"
              title="Показать результат в папке"
              aria-label={`Показать результат для ${item.name}`}
              onclick={() => status.outputPath && api.openPathInShell(status.outputPath, true)}
            >
              <SvgIcon name="Folder" size={16} strokeWidth={2.15} />
            </button>
          {:else}
            <button
              type="button"
              class="row-btn"
              title="Конвертировать этот файл"
              aria-label={`Конвертировать файл ${item.name}`}
              {disabled}
              onclick={() => onConvertSingle(item)}
            >
              <SvgIcon name="Play" size={16} strokeWidth={2.15} />
            </button>
          {/if}
          <button
            type="button"
            class="row-btn"
            title="Анализ MediaInfo"
            aria-label={`Анализ MediaInfo для ${item.name}`}
            onclick={() => api.openMediaInfoWindow(item.path)}
          >
            <SvgIcon name="Info" size={16} strokeWidth={2.15} />
          </button>
          <button
            type="button"
            class="row-btn row-btn-del"
            title="Удалить файл"
            aria-label={`Удалить файл ${item.name}`}
            {disabled}
            onclick={() => onRemove(item.path)}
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
  {@const activeMeta = activeItem
    ? (CATEGORY_LABELS[activeItem.category] ?? { label: activeItem.category, icon: "Default" })
    : null}
  {@const activeOutput = activeItem
    ? fileStatuses[normalizePathKey(activeItem.path, osFamily)]?.outputPath
    : null}
  {@const activeIndex = activeItem ? files.findIndex((f) => f.path === activeItem.path) : -1}
  <div
    bind:this={menuEl}
    use:portal
    class="ctx-menu"
    role="menu"
    aria-label="Действия с очередью файлов"
    style="left: {menuPos.x}px; top: {menuPos.y}px;"
    transition:fly={{ y: -4, duration: prefersReducedMotion() ? 0 : 150 }}
  >
    {#if activeItem && activeMeta}
      <div class="ctx-head">
        <span class="ctx-head-icon cat-{activeItem.category}">
          <SvgIcon name={activeMeta.icon} size={14} strokeWidth={2.1} />
        </span>
        <span class="ctx-head-title" title={activeItem.name}>{activeItem.name}</span>
      </div>
      <div class="ctx-sep"></div>

      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        {disabled}
        onclick={() => {
          onConvertSingle(activeItem);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Play" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">Конвертировать файл</span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          api.openPathInShell(activeItem.path, true);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Folder" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">Открыть исходник в папке</span>
      </button>
      {#if activeOutput}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          onclick={() => {
            api.openPathInShell(activeOutput, true);
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="ArrowUpRight" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">Открыть результат в папке</span>
        </button>
      {/if}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          api.openMediaInfoWindow(activeItem.path);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Info" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">Анализ MediaInfo</span>
      </button>
      {#if files.length > 1}
        <div class="ctx-sep"></div>
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          disabled={disabled || activeIndex <= 0}
          onclick={() => {
            moveByOffset(activeItem.path, -1);
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="ArrowUp" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">Поднять выше</span>
        </button>
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          disabled={disabled || activeIndex < 0 || activeIndex >= files.length - 1}
          onclick={() => {
            moveByOffset(activeItem.path, 1);
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="ArrowDown" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">Опустить ниже</span>
        </button>
      {/if}
      <div class="ctx-sep"></div>
      <button
        type="button"
        class="ctx-item danger"
        role="menuitem"
        {disabled}
        onclick={() => {
          onRemove(activeItem.path);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Trash" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">Удалить из очереди</span>
      </button>
      <div class="ctx-sep"></div>
    {:else}
      <div class="ctx-head">
        <span class="ctx-head-icon"><SvgIcon name="List" size={14} strokeWidth={2.1} /></span>
        <span class="ctx-head-title">Очередь файлов</span>
        {#if files.length > 0}
          <span class="ctx-head-meta tabular">{files.length}</span>
        {/if}
      </div>
      <div class="ctx-sep"></div>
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
      <span class="ctx-label">Добавить файлы</span>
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
      <span class="ctx-label">Добавить папку</span>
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
        <span class="ctx-label">Очистить очередь</span>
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
  }

  .queue-list {
    flex: 1;
    min-height: 0;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    overflow-x: hidden;
  }

  .queue-row {
    position: relative;
    overflow: hidden;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 42px;
    padding: 5px 8px;
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--surface-input) 82%, transparent);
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
    background: var(--surface-hover-accent);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.22);
  }

  .queue-row:hover {
    background: var(--surface-hover-accent);
  }

  .queue-row.row-running {
    background: color-mix(in srgb, var(--accent-soft) 30%, var(--surface-input));
  }

  .queue-row.row-success {
    background: color-mix(in srgb, var(--success-soft) 24%, var(--surface-input));
  }

  .queue-row.row-error {
    background: color-mix(in srgb, var(--danger-soft) 28%, var(--surface-input));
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
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.25;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text-primary);
  }

  .file-ext {
    flex-shrink: 0;
    padding: 0 5px;
    height: 16px;
    display: inline-flex;
    align-items: center;
    border-radius: var(--radius-xs);
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.02em;
    background: var(--surface-card-muted);
    color: var(--text-secondary);
  }

  .file-path {
    font-size: 11px;
    line-height: 1.2;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .queue-row.row-error .file-path {
    color: var(--danger-ink);
  }

  .file-size {
    font-size: 11px;
    color: var(--text-muted);
    min-width: 52px;
    text-align: right;
    padding-right: 2px;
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

  .ctx-menu {
    position: fixed;
    min-width: 236px;
    max-width: 280px;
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

  .ctx-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px 6px;
    min-width: 0;
  }

  .ctx-head-icon {
    width: 16px;
    height: 16px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: var(--text-secondary);
  }

  .ctx-head-icon.cat-Video { color: var(--cat-video, #aba0d4); }
  .ctx-head-icon.cat-Audio { color: var(--cat-audio, #7fb4b6); }
  .ctx-head-icon.cat-Image { color: var(--cat-images, #c9b086); }
  .ctx-head-icon.cat-Document { color: var(--cat-documents, #7fae98); }

  .ctx-head-title {
    flex: 1;
    min-width: 0;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ctx-head-meta {
    flex-shrink: 0;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    font-size: 10.5px;
    font-weight: 600;
    background: var(--surface-input);
    color: var(--text-muted);
  }

  .ctx-item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 7px 9px;
    border: none;
    border-radius: var(--radius-sm);
    font-size: 12.5px;
    color: var(--text-primary);
    text-align: left;
    white-space: nowrap;
    transition:
      background-color 150ms var(--ease-standard),
      color 150ms var(--ease-standard);
  }

  .ctx-ico {
    width: 16px;
    height: 16px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: var(--text-secondary);
  }

  .ctx-label {
    flex: 1;
    min-width: 0;
  }

  .ctx-kbd {
    font-size: 10.5px;
    color: var(--text-muted);
    padding: 1px 5px;
    border-radius: var(--radius-xs);
    background: var(--surface-input);
  }

  .ctx-item:hover:not(:disabled) {
    background: var(--surface-hover-accent);
  }

  .ctx-item:hover:not(:disabled) .ctx-ico {
    color: var(--text-primary);
  }

  .ctx-item.danger {
    color: var(--danger-ink);
  }

  .ctx-item.danger .ctx-ico {
    color: var(--danger-ink);
  }

  .ctx-item.danger:hover:not(:disabled) {
    background: var(--danger-soft);
  }

  .ctx-sep {
    height: 1px;
    background: var(--border-subtle);
    margin: 3px 6px;
  }
</style>
