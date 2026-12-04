<script lang="ts">
  import { fly, slide } from "svelte/transition";
  import DropDashedFrame from "./DropDashedFrame.svelte";
  import SvgIcon from "./SvgIcon.svelte";
  import { api } from "../lib/ipc";
  import { animateList } from "../lib/motion";
  import type { ExtractorTreeNode } from "../lib/types";

  let {
    nodes = [],
    viewMode = "tree",
    disabled = false,
    onToggleExpand = (_idx: number) => {},
    onToggleFile = (_idx: number) => {},
    onToggleTrack = (_fileIdx: number, _trackIdx: number) => {},
    onRemoveFile = (_path: string) => {},
    onPickFiles = () => {},
    onPickFolder = () => {},
  }: {
    nodes?: ExtractorTreeNode[];
    viewMode?: "files" | "tree";
    disabled?: boolean;
    onToggleExpand?: (idx: number) => void;
    onToggleFile?: (idx: number) => void;
    onToggleTrack?: (fileIdx: number, trackIdx: number) => void;
    onRemoveFile?: (path: string) => void;
    onPickFiles?: () => void;
    onPickFolder?: () => void;
  } = $props();

  let menuNode: ExtractorTreeNode | null = $state(null);
  let menuPos = $state({ x: 0, y: 0 });

  function setIndeterminate(el: HTMLInputElement, value: boolean | null) {
    el.indeterminate = value === null;
    return {
      update(next: boolean | null) {
        el.indeterminate = next === null;
      },
    };
  }

  function trackIcon(trackType: string): string {
    const t = trackType.toLowerCase();
    if (t === "video") return "Video";
    if (t === "audio") return "Audio";
    if (t === "subtitle") return "Subtitle";
    if (t === "attachment") return "Font";
    return "Default";
  }

  function openMenu(event: MouseEvent, node: ExtractorTreeNode) {
    event.preventDefault();
    menuNode = node;
    menuPos = { x: event.clientX, y: event.clientY };
  }
</script>

<svelte:window
  onclick={() => (menuNode = null)}
  onkeydown={(e) => {
    if (e.key === "Escape" && menuNode) {
      e.preventDefault();
      menuNode = null;
    }
  }}
/>

{#if nodes.length === 0}
  <div class="drop-empty drop-surface">
    <DropDashedFrame />
    <div class="drop-icon">
      <SvgIcon name="Upload" size={34} strokeWidth={1.7} />
    </div>
    <div class="drop-title">Перетащите видеофайлы или контейнеры сюда</div>
    <p class="drop-hint">
      Анализ потоков выполняется через ffprobe. Поддерживаются MKV, MP4, MOV, AVI, WebM и аудиоконтейнеры.
    </p>
    <div class="drop-btns">
      <button class="btn" {disabled} onclick={onPickFiles}>Выбрать файлы</button>
      <button class="btn" {disabled} onclick={onPickFolder}>Выбрать папку</button>
    </div>
  </div>
{:else if viewMode === "files"}
  <div class="list-box module-card scroll-area" use:animateList={{ duration: 240, enabled: nodes.length <= 80 }}>
    {#each nodes as fileNode, idx (fileNode.FilePath)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="simple-row" oncontextmenu={(e) => openMenu(e, fileNode)}>
        <span class="row-num tabular">{idx + 1}</span>
        <span class="file-icon">
          <SvgIcon name="Video" size={19} />
        </span>
        <div class="file-info">
          <div class="file-title" title={fileNode.FilePath}>{fileNode.DisplayText}</div>
          <div class="file-meta">
            <span>{fileNode.FileSizeStr || "Размер неизвестен"}</span>
            <span>• Потоков: {fileNode.Children.length}</span>
          </div>
        </div>
        <button
          type="button"
          class="row-btn"
          title="Анализ MediaInfo"
          aria-label={`Анализ MediaInfo для ${fileNode.DisplayText}`}
          onclick={() => api.openMediaInfoWindow(fileNode.FilePath)}
        >
          <SvgIcon name="Info" size={14} />
        </button>
        <button
          type="button"
          class="row-btn"
          title="Удалить из списка"
          aria-label={`Удалить ${fileNode.DisplayText} из списка`}
          {disabled}
          onclick={() => onRemoveFile(fileNode.FilePath)}
        >
          <SvgIcon name="Close" size={14} />
        </button>
      </div>
    {/each}
  </div>
{:else}
  <div class="tree-box module-card scroll-area" use:animateList={{ duration: 240, enabled: nodes.length <= 80 }}>
    {#each nodes as fileNode, fIdx (fileNode.FilePath)}
      {@const visibleChildren = fileNode.Children.filter((c) => c.IsVisible)}
      <div class="file-branch">
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="file-node-row" oncontextmenu={(e) => openMenu(e, fileNode)}>
          <button
            type="button"
            class="expand-btn"
            title={fileNode.IsExpanded ? "Свернуть" : "Развернуть"}
            aria-label={`${fileNode.IsExpanded ? "Свернуть" : "Развернуть"} потоки файла ${fileNode.DisplayText}`}
            aria-expanded={fileNode.IsExpanded}
            onclick={() => onToggleExpand(fIdx)}
          >
            {fileNode.IsExpanded ? "▾" : "▸"}
          </button>
          <input
            type="checkbox"
            checked={fileNode.CheckState === true}
            aria-label={`Выбрать потоки файла ${fileNode.DisplayText}`}
            use:setIndeterminate={fileNode.CheckState}
            {disabled}
            onchange={() => onToggleFile(fIdx)}
          />
          <span class="file-icon">
            <SvgIcon name="Video" size={17} />
          </span>
          <span class="file-caption" title={fileNode.FilePath}>{fileNode.DisplayText}</span>
          <span class="track-count tabular">{visibleChildren.length}</span>
          <button
            type="button"
            class="row-btn"
            title="Анализ MediaInfo"
            aria-label={`Анализ MediaInfo для ${fileNode.DisplayText}`}
            onclick={() => api.openMediaInfoWindow(fileNode.FilePath)}
          >
            <SvgIcon name="Info" size={14} />
          </button>
          <button
            type="button"
            class="row-btn"
            title="Удалить файл"
            aria-label={`Удалить файл ${fileNode.DisplayText}`}
            {disabled}
            onclick={() => onRemoveFile(fileNode.FilePath)}
          >
            <SvgIcon name="Close" size={14} />
          </button>
        </div>

        {#if fileNode.IsExpanded}
          <div class="children-col" transition:slide={{ duration: 220 }}>
            {#if visibleChildren.length === 0}
              <div class="no-tracks">Нет потоков, подходящих под выбранные фильтры.</div>
            {:else}
              {#each visibleChildren as child (`${fileNode.FilePath}-${child.TrackIndex}`)}
                <label class="track-row">
                  <input
                    type="checkbox"
                    checked={child.CheckState === true}
                    {disabled}
                    onchange={() => onToggleTrack(fIdx, child.TrackIndex)}
                  />
                  <span class="track-ico cat-{child.TrackType.toLowerCase()}">
                    <SvgIcon name={trackIcon(child.TrackType)} size={13} />
                  </span>
                  <span class="track-text">{child.DisplayText}</span>
                </label>
              {/each}
            {/if}
          </div>
        {/if}
      </div>
    {/each}
  </div>
{/if}

{#if menuNode}
  <div
    class="ctx-menu module-card"
    style="left: {menuPos.x}px; top: {menuPos.y}px;"
    transition:fly={{ y: -4, duration: 180 }}
  >
    <button
      class="ctx-item"
      onclick={() => {
        if (menuNode) api.openPathInShell(menuNode.FilePath, true);
        menuNode = null;
      }}
    >
      <SvgIcon name="Folder" size={14} />
      <span>Открыть в проводнике</span>
    </button>
    <button
      class="ctx-item"
      onclick={() => {
        if (menuNode) api.openMediaInfoWindow(menuNode.FilePath);
        menuNode = null;
      }}
    >
      <SvgIcon name="Info" size={14} />
      <span>Анализ MediaInfo</span>
    </button>
    <div class="ctx-sep"></div>
    <button
      class="ctx-item danger"
      {disabled}
      onclick={() => {
        if (menuNode) onRemoveFile(menuNode.FilePath);
        menuNode = null;
      }}
    >
      <SvgIcon name="Trash" size={14} />
      <span>Удалить файл</span>
    </button>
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

  .list-box,
  .tree-box {
    flex: 1;
    min-height: 0;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .simple-row {
    display: grid;
    grid-template-columns: 24px 26px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
  }

  .simple-row:hover {
    background: var(--surface-elevated);
  }

  .row-num {
    font-size: 11.5px;
    color: var(--text-muted);
    text-align: center;
  }

  .file-icon {
    width: 24px;
    height: 24px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--cat-video, var(--accent-ink));
  }

  .file-info {
    min-width: 0;
  }

  .file-title {
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .file-meta {
    display: flex;
    gap: 6px;
    font-size: 11px;
    color: var(--text-muted);
  }

  .file-branch {
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    padding: 6px 8px;
  }

  .file-node-row {
    display: flex;
    align-items: center;
    gap: 7px;
    font-weight: 600;
    min-height: 28px;
  }

  .expand-btn {
    width: 20px;
    height: 22px;
    border: none;
    color: var(--text-secondary);
    padding: 0;
  }

  .expand-btn:hover:not(:disabled) {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .file-caption {
    flex: 1;
    min-width: 0;
    font-size: 12.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .track-count {
    font-size: 11px;
    color: var(--text-muted);
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--surface-elevated);
  }

  .row-btn {
    width: 26px;
    height: 26px;
    border: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .row-btn:hover:not(:disabled) {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .children-col {
    padding: 6px 0 2px 26px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .no-tracks {
    font-size: 11.5px;
    color: var(--text-muted);
    padding: 4px 2px;
  }

  .track-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 6px;
    border-radius: var(--radius-xs);
    font-size: 12px;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .track-row:hover {
    background: var(--surface-panel);
    color: var(--text-primary);
  }

  .track-ico {
    display: inline-flex;
    align-items: center;
  }

  .cat-video { color: var(--cat-video, #aba0d4); }
  .cat-audio { color: var(--cat-audio, #7fb4b6); }
  .cat-subtitle { color: var(--cat-images, #c9b086); }
  .cat-attachment { color: var(--cat-documents, #7fae98); }

  .track-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ctx-menu {
    position: fixed;
    min-width: 190px;
    padding: 6px;
    border-radius: 14px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    background: var(--surface-overlay);
    border: none;
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.24);
    z-index: 120;
  }

  .ctx-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border: none;
    font-size: 12px;
    text-align: left;
  }

  .ctx-item:hover:not(:disabled) {
    background: var(--surface-hover-accent);
  }

  .ctx-item.danger {
    color: var(--danger-ink);
  }

  .ctx-sep {
    height: 1px;
    background: var(--border-subtle);
    margin: 3px 4px;
  }
</style>
