<script lang="ts">
  import { fly, slide } from "svelte/transition";
  import DropDashedFrame from "./DropDashedFrame.svelte";
  import SvgIcon from "./SvgIcon.svelte";
  import { api } from "../lib/ipc";
  import { prefersReducedMotion } from "../lib/motion";
  import { portal } from "../lib/portal";
  import { t } from "../lib/i18n/index.svelte";
  import type { ExtractorTreeNode, MediaStreamInfo } from "../lib/types";

  let {
    nodes = [],
    osFamily = "windows",
    disabled = false,
    canExtract = true,
    onToggleExpand = (_idx: number) => {},
    onExpandAll = (_expanded: boolean) => {},
    onToggleFile = (_idx: number, _forceState?: boolean) => {},
    onToggleTrack = (_fileIdx: number, _trackIdx: number) => {},
    onSelectOnlyTrack = (_fileIdx: number, _trackIdx: number) => {},
    onSelectTracksByType = (_trackType: string, _selected: boolean) => {},
    onSelectTracksByLanguage = (_language: string, _selected?: boolean) => {},
    onSelectAllTracks = (_selected: boolean) => {},
    onExtractFile = (_node: ExtractorTreeNode) => {},
    onExtractSingleTrack = (_fileIdx: number, _trackIdx: number) => {},
    onRemoveFile = (_path: string) => {},
    onPickFiles = () => {},
    onPickFolder = () => {},
    onClearQueue = () => {},
  }: {
    nodes?: ExtractorTreeNode[];
    osFamily?: string;
    disabled?: boolean;
    canExtract?: boolean;
    onToggleExpand?: (idx: number) => void;
    onExpandAll?: (expanded: boolean) => void;
    onToggleFile?: (idx: number, forceState?: boolean) => void;
    onToggleTrack?: (fileIdx: number, trackIdx: number) => void;
    onSelectOnlyTrack?: (fileIdx: number, trackIdx: number) => void;
    onSelectTracksByType?: (trackType: string, selected: boolean) => void;
    onSelectTracksByLanguage?: (language: string, selected?: boolean) => void;
    onSelectAllTracks?: (selected: boolean) => void;
    onExtractFile?: (node: ExtractorTreeNode) => void;
    onExtractSingleTrack?: (fileIdx: number, trackIdx: number) => void;
    onRemoveFile?: (path: string) => void;
    onPickFiles?: () => void;
    onPickFolder?: () => void;
    onClearQueue?: () => void;
  } = $props();

  type ContextMenuTarget =
    | { kind: "background" }
    | { kind: "file"; node: ExtractorTreeNode; fileIdx: number }
    | { kind: "track"; node: ExtractorTreeNode; fileIdx: number; track: ExtractorTreeNode };

  let menuTarget = $state<ContextMenuTarget | null>(null);
  let menuAnchor = $state({ x: 0, y: 0 });
  let menuPos = $state({ x: 0, y: 0 });
  let menuEl = $state<HTMLDivElement | null>(null);

  let primaryModLabel = $derived(osFamily === "macos" ? "⌘O" : "Ctrl+O");

  let allExpanded = $derived(nodes.length > 0 && nodes.every((n) => n.IsExpanded));
  let allVisibleSelected = $derived.by(() => {
    let visibleCount = 0;
    let checkedCount = 0;
    for (const file of nodes) {
      for (const ch of file.Children) {
        if (!ch.IsVisible) continue;
        visibleCount += 1;
        if (ch.CheckState === true) checkedCount += 1;
      }
    }
    return visibleCount > 0 && checkedCount === visibleCount;
  });

  function trackIcon(trackType: string): string {
    const t = trackType.toLowerCase();
    if (t === "video") return "Video";
    if (t === "audio") return "Audio";
    if (t === "subtitle") return "Subtitle";
    if (t === "attachment") return "Font";
    return "Default";
  }

  function trackKindTitle(trackType: string): string {
    const kind = trackType.toLowerCase();
    if (kind === "video") return t("extractor.kind.video");
    if (kind === "audio") return t("extractor.kind.audio");
    if (kind === "subtitle") return t("extractor.kind.subtitle");
    if (kind === "attachment") return t("extractor.kind.attachment");
    return t("extractor.streamDefault");
  }

  function fileBaseAndExt(path: string): { stem: string; ext: string } {
    const slash = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
    const name = slash >= 0 ? path.slice(slash + 1) : path;
    const dot = name.lastIndexOf(".");
    if (dot <= 0 || dot === name.length - 1) {
      return { stem: name, ext: "" };
    }
    return { stem: name.slice(0, dot), ext: name.slice(dot + 1).toUpperCase() };
  }

  function resolveStreamMeta(
    fileNode: ExtractorTreeNode,
    trackIndex: number,
  ): MediaStreamInfo | undefined {
    return fileNode.KnownStreams?.find((s) => s.Index === trackIndex);
  }

  function resolvePrimaryTrackLabel(
    child: ExtractorTreeNode,
    meta: MediaStreamInfo | undefined,
  ): string {
    const type = child.TrackType.toLowerCase();
    if (type === "attachment") {
      const fromMeta = meta?.Filename?.trim();
      if (fromMeta) return fromMeta;
      const dotPos = child.DisplayText.indexOf("•");
      if (dotPos >= 0) {
        const tail = child.DisplayText.slice(dotPos + 1).trim();
        if (tail) return tail;
      }
      return t("extractor.attachmentFallback", { index: child.TrackIndex });
    }
    const cleanTitle = child.TrackTitle.trim();
    if (cleanTitle) return cleanTitle;
    return trackKindTitle(child.TrackType);
  }

  function resolveAttachmentExt(
    child: ExtractorTreeNode,
    meta: MediaStreamInfo | undefined,
  ): string {
    if (child.Codec.trim()) return child.Codec.trim().toUpperCase();
    const filename = meta?.Filename?.trim() ?? "";
    const dot = filename.lastIndexOf(".");
    if (dot > 0 && dot < filename.length - 1) {
      return filename.slice(dot + 1).toUpperCase();
    }
    return "";
  }

  function showMenuAt(event: MouseEvent, target: ContextMenuTarget) {
    event.preventDefault();
    event.stopPropagation();
    menuTarget = target;
    menuAnchor = { x: event.clientX, y: event.clientY };
    menuPos = { x: event.clientX, y: event.clientY };
  }

  function closeMenu() {
    menuTarget = null;
  }

  $effect(() => {
    if (menuTarget && nodes.length === 0 && menuTarget.kind !== "background") {
      menuTarget = null;
    }
  });

  $effect(() => {
    if (!menuTarget || !menuEl || typeof window === "undefined") return;
    const rect = menuEl.getBoundingClientRect();
    const pad = 8;
    const maxX = Math.max(pad, window.innerWidth - rect.width - pad);
    const maxY = Math.max(pad, window.innerHeight - rect.height - pad);
    menuPos = {
      x: Math.min(Math.max(pad, menuAnchor.x), maxX),
      y: Math.min(Math.max(pad, menuAnchor.y), maxY),
    };
  });
</script>

<svelte:window
  onpointerdown={(e) => {
    if (!menuTarget) return;
    if (menuEl && menuEl.contains(e.target as Node)) return;
    closeMenu();
  }}
  onscrollcapture={closeMenu}
  onresize={closeMenu}
  onblur={closeMenu}
  onkeydown={(e) => {
    if (e.key === "Escape" && menuTarget) {
      e.preventDefault();
      closeMenu();
    }
  }}
/>

{#if nodes.length === 0}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="drop-empty drop-surface"
    oncontextmenu={(e) => showMenuAt(e, { kind: "background" })}
  >
    <DropDashedFrame />
    <div class="drop-icon">
      <SvgIcon name="Upload" size={34} strokeWidth={1.7} />
    </div>
    <div class="drop-title">{t("extractor.emptyTitle")}</div>
    <p class="drop-hint">
      {t("extractor.emptyHint")}
    </p>
    <div class="drop-btns">
      <button class="btn" {disabled} onclick={onPickFiles}>{t("common.selectFiles")}</button>
      <button class="btn" {disabled} onclick={onPickFolder}>{t("common.selectFolder")}</button>
    </div>
  </div>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="tree-shell drop-surface"
    oncontextmenu={(e) => showMenuAt(e, { kind: "background" })}
  >
    <DropDashedFrame subtle={true} />

    <div class="tree-toolbar">
      <div class="toolbar-hint">{t("extractor.treeHint")}</div>
      <div class="toolbar-actions">
        <button
          type="button"
          class="toolbar-btn"
          {disabled}
          onclick={() => onSelectAllTracks(!allVisibleSelected)}
        >
          <SvgIcon name="Check" size={13} strokeWidth={2.2} />
          <span>{allVisibleSelected ? t("extractor.deselectAll") : t("extractor.selectAll")}</span>
        </button>
        {#if nodes.length > 1}
          <button
            type="button"
            class="toolbar-btn"
            onclick={() => onExpandAll(!allExpanded)}
          >
            <SvgIcon name={allExpanded ? "ArrowUp" : "ArrowDown"} size={13} strokeWidth={2.1} />
            <span>{allExpanded ? t("extractor.collapseAll") : t("extractor.expandAll")}</span>
          </button>
        {/if}
      </div>
    </div>

    <div class="tree-list scroll-area">
      {#each nodes as fileNode, fIdx (fileNode.FilePath)}
        {@const visibleChildren = fileNode.Children.filter((c) => c.IsVisible)}
        {@const selectedInFile = visibleChildren.filter((c) => c.CheckState === true).length}
        {@const nameParts = fileBaseAndExt(fileNode.FilePath)}
        <div class="file-branch" class:has-selected={selectedInFile > 0}>
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="file-node-row"
            oncontextmenu={(e) => showMenuAt(e, { kind: "file", node: fileNode, fileIdx: fIdx })}
          >
            <button
              type="button"
              class="expand-btn"
              class:expanded={fileNode.IsExpanded}
              title={fileNode.IsExpanded ? t("extractor.collapse") : t("extractor.expand")}
              aria-label={t("extractor.expandFileAria", {
                action: fileNode.IsExpanded ? t("extractor.collapse") : t("extractor.expand"),
                name: nameParts.stem,
              })}
              aria-expanded={fileNode.IsExpanded}
              onclick={() => onToggleExpand(fIdx)}
            >
              <SvgIcon name="ChevronRight" size={14} strokeWidth={2.3} />
            </button>

            <button
              type="button"
              role="checkbox"
              aria-checked={fileNode.CheckState === null ? "mixed" : fileNode.CheckState === true}
              aria-label={t("extractor.selectVisibleAria", { name: nameParts.stem })}
              class="custom-check"
              class:is-checked={fileNode.CheckState === true}
              class:is-mixed={fileNode.CheckState === null}
              {disabled}
              onclick={() => onToggleFile(fIdx)}
            >
              {#if fileNode.CheckState === true}
                <SvgIcon name="Check" size={12} strokeWidth={2.8} />
              {:else if fileNode.CheckState === null}
                <span class="check-dash"></span>
              {/if}
            </button>

            <span class="file-icon">
              <SvgIcon name="Video" size={18} strokeWidth={2.15} />
            </span>

            <button
              type="button"
              class="file-caption-btn"
              title={fileNode.FilePath}
              onclick={() => onToggleExpand(fIdx)}
            >
              <span class="file-caption">{nameParts.stem}</span>
              {#if nameParts.ext}
                <span class="file-ext">{nameParts.ext}</span>
              {/if}
            </button>

            <span
              class="track-count tabular"
              class:active={selectedInFile > 0}
              title={t("extractor.tracksRatioTitle")}
            >
              {selectedInFile} / {visibleChildren.length}
            </span>

            {#if fileNode.FileSizeStr}
              <span class="file-size tabular">{fileNode.FileSizeStr}</span>
            {/if}

            <div class="row-actions">
              <button
                type="button"
                class="row-btn"
                title={t("extractor.mediaInfoTitle")}
                aria-label={t("extractor.mediaInfoAria", { name: nameParts.stem })}
                onclick={() => api.openMediaInfoWindow(fileNode.FilePath)}
              >
                <SvgIcon name="Info" size={15} strokeWidth={2.15} />
              </button>
              <button
                type="button"
                class="row-btn row-btn-del"
                title={t("extractor.removeFileTitle")}
                aria-label={t("extractor.removeFileAria", { name: nameParts.stem })}
                {disabled}
                onclick={() => onRemoveFile(fileNode.FilePath)}
              >
                <SvgIcon name="Close" size={15} strokeWidth={2.2} />
              </button>
            </div>
          </div>

          {#if fileNode.IsExpanded}
            <div class="children-col" transition:slide={{ duration: prefersReducedMotion() ? 0 : 200 }}>
              {#if visibleChildren.length === 0}
                <div class="no-tracks">{t("extractor.noMatchingTracks")}</div>
              {:else}
                {#each visibleChildren as child (`${fileNode.FilePath}-${child.TrackIndex}`)}
                  {@const streamMeta = resolveStreamMeta(fileNode, child.TrackIndex)}
                  {@const trackTypeLower = child.TrackType.toLowerCase()}
                  {@const isChecked = child.CheckState === true}
                  {@const primaryLabel = resolvePrimaryTrackLabel(child, streamMeta)}
                  {@const langTag =
                    trackTypeLower !== "video" &&
                    trackTypeLower !== "attachment" &&
                    child.Language.trim()
                      ? child.Language.trim().toUpperCase()
                      : ""}
                  {@const codecTag =
                    trackTypeLower === "attachment"
                      ? resolveAttachmentExt(child, streamMeta)
                      : child.Codec.trim().toUpperCase()}
                  {@const resolutionTag =
                    trackTypeLower === "video" && streamMeta && streamMeta.Width > 0 && streamMeta.Height > 0
                      ? `${streamMeta.Width}×${streamMeta.Height}`
                      : trackTypeLower === "audio" && streamMeta && streamMeta.Channels > 0
                        ? `${streamMeta.Channels} ch`
                        : ""}
                  <button
                    type="button"
                    role="checkbox"
                    aria-checked={isChecked}
                    class="track-row"
                    class:selected={isChecked}
                    {disabled}
                    onclick={() => onToggleTrack(fIdx, child.TrackIndex)}
                    oncontextmenu={(e) =>
                      showMenuAt(e, { kind: "track", node: fileNode, fileIdx: fIdx, track: child })}
                  >
                    <span
                      class="custom-check custom-check-sm"
                      class:is-checked={isChecked}
                      aria-hidden="true"
                    >
                      {#if isChecked}
                        <SvgIcon name="Check" size={11} strokeWidth={2.8} />
                      {/if}
                    </span>

                    <span class="track-ico cat-{trackTypeLower}">
                      <SvgIcon name={trackIcon(child.TrackType)} size={13} strokeWidth={2.2} />
                    </span>

                    <span class="track-idx tabular">#{child.TrackIndex}</span>

                    <span class="track-title" title={child.DisplayText}>{primaryLabel}</span>

                    <span class="track-chips">
                      {#if resolutionTag}
                        <span class="chip chip-muted tabular">{resolutionTag}</span>
                      {/if}
                      {#if langTag}
                        <span
                          class="chip chip-lang"
                          class:chip-lang-ru={langTag === "RUS" || langTag === "RU"}
                        >
                          {langTag}
                        </span>
                      {/if}
                      {#if codecTag}
                        <span class="chip chip-codec">{codecTag}</span>
                      {/if}
                    </span>
                  </button>
                {/each}
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  </div>
{/if}

{#if menuTarget}
  <div
    bind:this={menuEl}
    use:portal
    class="ctx-menu"
    role="menu"
    aria-label={menuTarget.kind === "file"
      ? t("extractor.treeContextAria")
      : menuTarget.kind === "track"
        ? t("extractor.ctxTrackMenuAria")
        : t("extractor.ctxTreeMenuAria")}
    style="left: {menuPos.x}px; top: {menuPos.y}px;"
    transition:fly={{ y: -4, duration: prefersReducedMotion() ? 0 : 150 }}
  >
    {#if menuTarget.kind === "file"}
      {@const activeNode = menuTarget.node}
      {@const activeIdx = menuTarget.fileIdx}
      {@const nameInfo = fileBaseAndExt(activeNode.FilePath)}
      {@const hasSelectedTracks = activeNode.Children.some((c) => c.IsVisible && c.CheckState === true)}
      <div class="ctx-head">
        <span class="ctx-head-icon"><SvgIcon name="Video" size={14} strokeWidth={2.1} /></span>
        <span class="ctx-head-title" title={activeNode.FilePath}>{nameInfo.stem}</span>
        {#if activeNode.FileSizeStr}
          <span class="ctx-head-meta tabular">{activeNode.FileSizeStr}</span>
        {/if}
      </div>
      <div class="ctx-sep"></div>

      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        disabled={disabled || !canExtract || !hasSelectedTracks}
        onclick={() => {
          onExtractFile(activeNode);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Play" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.extractSingle")}</span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          onToggleExpand(activeIdx);
          closeMenu();
        }}
      >
        <span class="ctx-ico">
          <SvgIcon name={activeNode.IsExpanded ? "ArrowUp" : "ArrowDown"} size={15} strokeWidth={2} />
        </span>
        <span class="ctx-label">
          {activeNode.IsExpanded ? t("extractor.ctxCollapseFile") : t("extractor.ctxExpandFile")}
        </span>
      </button>

      <div class="ctx-sep"></div>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        {disabled}
        onclick={() => {
          onToggleFile(activeIdx, true);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Check" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.ctxSelectAllTracks")}</span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        {disabled}
        onclick={() => {
          onToggleFile(activeIdx, false);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Close" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.ctxDeselectAllTracks")}</span>
      </button>

      <div class="ctx-sep"></div>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          api.openPathInShell(activeNode.FilePath, true);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Folder" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.ctxOpenInFolder")}</span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          api.openMediaInfoWindow(activeNode.FilePath);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Info" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.mediaInfoTitle")}</span>
      </button>

      <div class="ctx-sep"></div>
      <button
        type="button"
        class="ctx-item danger"
        role="menuitem"
        {disabled}
        onclick={() => {
          const path = activeNode.FilePath;
          closeMenu();
          onRemoveFile(path);
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Trash" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.removeFileTitle")}</span>
      </button>
    {:else if menuTarget.kind === "track"}
      {@const activeNode = menuTarget.node}
      {@const activeIdx = menuTarget.fileIdx}
      {@const activeTrack = menuTarget.track}
      {@const trackMeta = resolveStreamMeta(activeNode, activeTrack.TrackIndex)}
      {@const trackTitle = resolvePrimaryTrackLabel(activeTrack, trackMeta)}
      {@const trackChecked = activeTrack.CheckState === true}
      {@const kindLabel = trackKindTitle(activeTrack.TrackType)}
      {@const trackTypeLower = activeTrack.TrackType.toLowerCase()}
      {@const trackLang =
        trackTypeLower !== "video" && trackTypeLower !== "attachment" && activeTrack.Language.trim()
          ? activeTrack.Language.trim().toUpperCase()
          : ""}
      <div class="ctx-head">
        <span class="ctx-head-icon cat-{trackTypeLower}">
          <SvgIcon name={trackIcon(activeTrack.TrackType)} size={14} strokeWidth={2.1} />
        </span>
        <span class="ctx-head-title" title={activeTrack.DisplayText}>
          #{activeTrack.TrackIndex} {trackTitle}
        </span>
        {#if trackLang || activeTrack.Codec.trim()}
          <span class="ctx-head-meta tabular">{trackLang || activeTrack.Codec.trim().toUpperCase()}</span>
        {/if}
      </div>
      <div class="ctx-sep"></div>

      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        {disabled}
        onclick={() => {
          onToggleTrack(activeIdx, activeTrack.TrackIndex);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name={trackChecked ? "Close" : "Check"} size={15} strokeWidth={2} /></span>
        <span class="ctx-label">
          {trackChecked ? t("extractor.ctxDeselectTrack") : t("extractor.ctxSelectTrack")}
        </span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        {disabled}
        onclick={() => {
          onSelectOnlyTrack(activeIdx, activeTrack.TrackIndex);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Sliders" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.ctxOnlyThisTrack")}</span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        disabled={disabled || !canExtract}
        onclick={() => {
          onExtractSingleTrack(activeIdx, activeTrack.TrackIndex);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Play" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.ctxExtractTrack")}</span>
      </button>

      <div class="ctx-sep"></div>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        {disabled}
        onclick={() => {
          onSelectTracksByType(activeTrack.TrackType, true);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Check" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.ctxSelectAllKind", { kind: kindLabel })}</span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        {disabled}
        onclick={() => {
          onSelectTracksByType(activeTrack.TrackType, false);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Close" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.ctxDeselectAllKind", { kind: kindLabel })}</span>
      </button>
      {#if trackLang}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          {disabled}
          onclick={() => {
            onSelectTracksByLanguage(activeTrack.Language, true);
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name="Check" size={15} strokeWidth={2} /></span>
          <span class="ctx-label">{t("extractor.ctxSelectAllLang", { lang: trackLang })}</span>
        </button>
      {/if}

      <div class="ctx-sep"></div>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          api.openPathInShell(activeNode.FilePath, true);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Folder" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.ctxOpenInFolder")}</span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          api.openMediaInfoWindow(activeNode.FilePath);
          closeMenu();
        }}
      >
        <span class="ctx-ico"><SvgIcon name="Info" size={15} strokeWidth={2} /></span>
        <span class="ctx-label">{t("extractor.mediaInfoTitle")}</span>
      </button>
    {:else}
      <div class="ctx-head">
        <span class="ctx-head-icon"><SvgIcon name="Tree" size={14} strokeWidth={2.1} /></span>
        <span class="ctx-head-title">{t("extractor.tabTree")}</span>
        {#if nodes.length > 0}
          <span class="ctx-head-meta tabular">{nodes.length}</span>
        {/if}
      </div>
      <div class="ctx-sep"></div>

      {#if nodes.length > 0}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          {disabled}
          onclick={() => {
            onSelectAllTracks(!allVisibleSelected);
            closeMenu();
          }}
        >
          <span class="ctx-ico"><SvgIcon name={allVisibleSelected ? "Close" : "Check"} size={15} strokeWidth={2} /></span>
          <span class="ctx-label">
            {allVisibleSelected ? t("extractor.deselectAll") : t("extractor.selectAll")}
          </span>
        </button>
        {#if nodes.length > 1}
          <button
            type="button"
            class="ctx-item"
            role="menuitem"
            onclick={() => {
              onExpandAll(!allExpanded);
              closeMenu();
            }}
          >
            <span class="ctx-ico">
              <SvgIcon name={allExpanded ? "ArrowUp" : "ArrowDown"} size={15} strokeWidth={2} />
            </span>
            <span class="ctx-label">
              {allExpanded ? t("extractor.collapseAll") : t("extractor.expandAll")}
            </span>
          </button>
        {/if}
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
      {#if nodes.length > 0}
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
          <span class="ctx-label">{t("extractor.clearList")}</span>
        </button>
      {/if}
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

  .tree-shell {
    position: relative;
    flex: 1;
    min-height: 0;
    padding: 9px;
    border-radius: var(--radius-lg);
    background: var(--surface-panel);
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .tree-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 0 4px;
    min-height: 24px;
    flex-shrink: 0;
  }

  .toolbar-hint {
    font-size: 11px;
    color: var(--text-muted);
  }

  .toolbar-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .toolbar-btn {
    height: 24px;
    padding: 0 9px;
    border-radius: var(--radius-sm);
    background: var(--surface-elevated);
    color: var(--text-secondary);
    font-size: 11.5px;
    font-weight: 500;
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .toolbar-btn:hover:not(:disabled) {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .tree-list {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .file-branch {
    border-radius: var(--radius-md);
    background: var(--surface-queue-card);
    border: 1px solid transparent;
    padding: 7px 10px;
    transition: border-color 180ms var(--ease-standard), background-color 180ms var(--ease-standard);
  }

  .file-branch.has-selected {
    border-color: transparent;
  }

  .file-node-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 30px;
  }

  .expand-btn {
    width: 22px;
    height: 22px;
    border: none;
    border-radius: var(--radius-xs);
    color: var(--text-secondary);
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition:
      transform 180ms var(--ease-standard),
      background-color 160ms var(--ease-standard),
      color 160ms var(--ease-standard);
  }

  .expand-btn.expanded {
    transform: rotate(90deg);
  }

  .expand-btn:hover:not(:disabled) {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .custom-check {
    width: 18px;
    height: 18px;
    padding: 0;
    border-radius: 5px;
    border: 1.5px solid var(--border-strong);
    background: var(--surface-input);
    color: var(--accent-text);
    line-height: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition:
      background-color 150ms var(--ease-standard),
      border-color 150ms var(--ease-standard),
      transform 120ms var(--ease-standard);
  }

  .custom-check :global(svg) {
    display: block;
  }

  .custom-check-sm {
    width: 16px;
    height: 16px;
    border-radius: 5px;
  }

  .custom-check:hover:not(:disabled) {
    border-color: var(--accent);
  }

  .custom-check:active:not(:disabled) {
    transform: scale(0.92);
  }

  .custom-check.is-checked {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-text);
  }

  .custom-check.is-mixed {
    background: var(--accent-soft);
    border-color: var(--accent);
  }

  .check-dash {
    width: 8px;
    height: 2px;
    border-radius: 999px;
    background: var(--accent-ink);
  }

  .file-icon {
    width: 22px;
    height: 22px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--cat-video, var(--accent-ink));
    flex-shrink: 0;
  }

  .file-caption-btn {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 0;
    border: none;
    text-align: left;
  }

  .file-caption {
    min-width: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .file-ext {
    flex-shrink: 0;
    padding: 1px 6px;
    border-radius: var(--radius-xs);
    background: var(--surface-elevated);
    color: var(--text-secondary);
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.03em;
  }

  .track-count {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--surface-input);
    flex-shrink: 0;
  }

  .track-count.active {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .file-size {
    font-size: 12px;
    color: var(--text-secondary);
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
    border-radius: var(--radius-sm);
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

  .row-btn-del:hover:not(:disabled) {
    background: var(--danger-soft);
    color: var(--danger-ink);
  }

  .children-col {
    margin: 6px 0 2px 10px;
    padding-left: 14px;
    border-left: 1.5px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .no-tracks {
    font-size: 11.5px;
    color: var(--text-muted);
    padding: 6px 4px;
  }

  .track-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    font-size: 12px;
    color: var(--text-secondary);
    text-align: left;
    transition:
      background-color 140ms var(--ease-standard),
      border-color 140ms var(--ease-standard),
      color 140ms var(--ease-standard);
  }

  .track-row:hover:not(:disabled) {
    background: var(--surface-queue-card-hover);
    color: var(--text-primary);
  }

  .track-row.selected {
    background: color-mix(in srgb, var(--accent-soft) 52%, transparent);
    border-color: transparent;
    color: var(--text-primary);
  }

  .track-row.selected:hover:not(:disabled) {
    background: color-mix(in srgb, var(--accent-soft) 66%, transparent);
  }

  .track-ico {
    width: 20px;
    height: 20px;
    border-radius: 6px;
    background: var(--surface-input);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .cat-video { color: var(--cat-video, #aba0d4); }
  .cat-audio { color: var(--cat-audio, #7fb4b6); }
  .cat-subtitle { color: var(--cat-images, #c9b086); }
  .cat-attachment { color: var(--cat-documents, #7fae98); }

  .track-idx {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    min-width: 24px;
    flex-shrink: 0;
  }

  .track-title {
    flex: 1;
    min-width: 0;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .track-chips {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .chip {
    padding: 1px 6px;
    border-radius: var(--radius-xs);
    font-size: 10.5px;
    font-weight: 600;
    line-height: 1.35;
  }

  .chip-muted {
    background: var(--surface-elevated);
    color: var(--text-secondary);
  }

  .chip-lang {
    background: var(--surface-elevated);
    color: var(--text-primary);
  }

  .chip-lang-ru {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }

  .chip-codec {
    background: var(--surface-elevated);
    color: var(--text-secondary);
    font-family: var(--font-mono);
    font-size: 10px;
  }

  .ctx-head {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 5px 8px 6px;
    min-width: 0;
  }

  .ctx-head-icon {
    display: inline-flex;
    align-items: center;
    color: var(--cat-video, var(--accent-ink));
    flex-shrink: 0;
  }

  .ctx-head-title {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ctx-head-meta {
    font-size: 11px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  @media (prefers-reduced-motion: reduce) {
    .expand-btn,
    .custom-check,
    .track-row,
    .file-branch {
      transition: none;
    }
  }
</style>
