<script lang="ts">
  import { fly } from "svelte/transition";
  import BrandMark from "../components/BrandMark.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import { categoryAccent, formatTicksAsDuration } from "../lib/icons";
  import { localizeCategoryTitle, localizeToolDescription, localizeToolTitle, t } from "../lib/i18n/index.svelte";
  import type {
    StatisticsData,
    ToolCategoryInfo,
    ToolDefinition,
  } from "../lib/types";

  let {
    appName = "Melcora",
    categories = [],
    statistics,
    brandReady = true,
    onOpenTool = (_tag: string) => {},
    onDetachTool = (_tool: ToolDefinition) => {},
  }: {
    appName?: string;
    categories?: ToolCategoryInfo[];
    statistics: StatisticsData;
    brandReady?: boolean;
    onOpenTool?: (tag: string) => void;
    onDetachTool?: (tool: ToolDefinition) => void;
  } = $props();

  let menuTool: ToolDefinition | null = $state(null);
  let menuPos = $state({ x: 0, y: 0 });

  let allTools = $derived(categories.flatMap((cat) => cat.tools));
  let availableCount = $derived(allTools.filter((t) => t.isAvailable).length);
  let totalCount = $derived(allTools.length);

  function openContext(event: MouseEvent, tool: ToolDefinition) {
    event.preventDefault();
    menuTool = tool;
    menuPos = { x: event.clientX, y: event.clientY };
  }
</script>

<svelte:window
  onclick={() => (menuTool = null)}
  onkeydown={(e) => {
    if (e.key === "Escape" && menuTool) {
      e.preventDefault();
      menuTool = null;
    }
  }}
/>

<div class="home-shell">
  <!-- Top bar: brand wordmark on the left and usage summary on the right -->
  <header class="hero-strip">
    <div class="hero-brand">
      <div class="hero-title-row">
        {#if appName.trim().toLowerCase() === "melcora"}
          <h1 class="hero-wordmark" aria-label={appName}>
            <BrandMark variant="wordmark" height={48} animateDraw={true} paused={!brandReady} />
          </h1>
        {:else}
          <BrandMark variant="mark" height={34} />
          <h1>{appName}</h1>
        {/if}
      </div>
    </div>

    <div class="stats-strip tabular">
      <div class="stat-item">
        <span class="stat-value">{statistics.TotalToolLaunches}</span>
        <span class="stat-label">{t("home.statLaunches")}</span>
      </div>
      <div class="stat-item">
        <span class="stat-value">{statistics.TotalProcessedFiles}</span>
        <span class="stat-label">{t("home.statFiles")}</span>
      </div>
      <div class="stat-item">
        <span class="stat-value">{formatTicksAsDuration(statistics.TotalTimeInAppTicks)}</span>
        <span class="stat-label">{t("home.statTime")}</span>
      </div>
      <div class="stat-item">
        <span class="stat-value">
          {availableCount} <span class="stat-total">/ {totalCount}</span>
        </span>
        <span class="stat-label">{t("home.statTools")}</span>
      </div>
    </div>
  </header>

  <!-- Main board container hosting categorized tool cards -->
  <section class="tools-board panel">
    <div class="categories-grid">
      {#each categories as category (category.tag)}
        {@const readyInCat = category.tools.filter((t) => t.isAvailable).length}
        <div class="cat-column" style="--cat-accent: {categoryAccent(category.tag)};">
          <div class="cat-header">
            <span class="cat-icon">
              <SvgIcon name={category.tag} size={14} />
            </span>
            <h2>{localizeCategoryTitle(category.tag, category.title)}</h2>
            <span class="cat-counter tabular">{readyInCat} / {category.tools.length}</span>
          </div>

          <div class="cat-cards">
            {#each category.tools as tool (tool.tag)}
              <button
                class="tool-item"
                class:ready={tool.isAvailable}
                class:stub={!tool.isAvailable}
                type="button"
                onclick={() => onOpenTool(tool.tag)}
                oncontextmenu={(e) => openContext(e, tool)}
              >
                <span class="card-icon">
                  <SvgIcon name={tool.tag} size={32} strokeWidth={1.7} />
                </span>
                <div class="card-body">
                  <div class="card-title-row">
                    <span class="card-title">{localizeToolTitle(tool.tag, tool.title)}</span>
                  </div>
                  <div class="card-desc">{localizeToolDescription(tool.tag, tool.description)}</div>
                </div>
              </button>
            {/each}
          </div>
        </div>
      {/each}
    </div>
  </section>
</div>

{#if menuTool}
  <div
    class="card-menu panel"
    style="left: {menuPos.x}px; top: {menuPos.y}px;"
    transition:fly={{ y: -4, duration: 180 }}
  >
    <button
      class="card-menu-item"
      onclick={() => {
        if (menuTool) onOpenTool(menuTool.tag);
        menuTool = null;
      }}
    >
      <SvgIcon name={menuTool.tag} size={14} />
      <span>{t("home.openInTab")}</span>
    </button>
    <button
      class="card-menu-item"
      onclick={() => {
        if (menuTool) onDetachTool(menuTool);
        menuTool = null;
      }}
    >
      <SvgIcon name="Detach" size={14} />
      <span>{t("home.openDetached")}</span>
    </button>
  </div>
{/if}

<style>
  .home-shell {
    height: 100%;
    max-width: 1640px;
    margin: 0 auto;
    padding: var(--layout-top) var(--layout-inset) var(--layout-inset);
    display: flex;
    flex-direction: column;
    gap: var(--card-gap);
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    scrollbar-width: none;
  }

  .home-shell::-webkit-scrollbar {
    display: none;
    width: 0;
    height: 0;
  }

  .hero-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    height: var(--hero-strip-height);
    min-height: var(--hero-strip-height);
    padding: 0 8px;
    flex-shrink: 0;
  }

  .hero-brand {
    display: flex;
    align-items: center;
    min-width: 0;
  }

  .hero-title-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 700;
    line-height: 1.1;
    letter-spacing: -0.025em;
  }

  .hero-wordmark {
    display: inline-flex;
    align-items: center;
    line-height: 1;
    color: var(--text-primary);
  }

  /* Application KPI strip aligned on the right side of the header */
  .stats-strip {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 22px;
    flex-shrink: 0;
  }

  .stat-item {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
  }

  .stat-value {
    font-size: 16px;
    font-weight: 700;
    line-height: 1.2;
    color: var(--text-primary);
  }

  .stat-total {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .stat-label {
    font-size: 11px;
    color: var(--text-muted);
    line-height: 1.25;
    white-space: nowrap;
  }

  .tools-board {
    flex: 1 0 auto;
    border-radius: var(--radius-xl);
    padding: 16px;
    container-type: inline-size;
    overflow: visible;
  }

  .categories-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(305px, 1fr));
    column-gap: 12px;
    row-gap: 14px;
    align-items: start;
  }

  @container (max-width: 720px) {
    .categories-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 960px) {
    .hero-strip {
      height: auto;
      flex-wrap: wrap;
      padding: 8px;
    }

    .stats-strip {
      gap: 18px;
      flex-wrap: wrap;
      justify-content: flex-start;
    }
  }

  .cat-column {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }

  .cat-header {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 0 3px;
  }

  .cat-icon {
    display: inline-flex;
    align-items: center;
    color: var(--cat-accent);
  }

  h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .cat-counter {
    margin-left: auto;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .cat-cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(250px, 1fr));
    grid-auto-rows: 98px;
    gap: 8px;
  }

  .tool-item {
    position: relative;
    overflow: hidden;
    display: flex;
    align-items: center;
    gap: 14px;
    height: 100%;
    padding: 10px 15px;
    text-align: left;
    width: 100%;
    border-radius: var(--radius-md);
    border: 1px solid transparent;
    transition:
      background-color 260ms var(--ease-standard),
      transform 220ms var(--ease-standard),
      opacity 240ms var(--ease-standard);
  }

  .tool-item:active {
    transform: scale(0.988);
  }

  /* Soft category-colored radial glow behind the card icon (spotlight effect) */
  .tool-item::before {
    content: "";
    position: absolute;
    left: 35px;
    top: 50%;
    width: 146px;
    height: 146px;
    transform: translate(-50%, -50%);
    border-radius: 50%;
    pointer-events: none;
    background: radial-gradient(
      circle,
      color-mix(in srgb, var(--cat-accent) 22%, transparent) 0%,
      color-mix(in srgb, var(--cat-accent) 10%, transparent) 34%,
      color-mix(in srgb, var(--cat-accent) 3%, transparent) 58%,
      transparent 74%
    );
    opacity: 0.9;
    transition:
      opacity 320ms var(--ease-standard),
      transform 360ms var(--ease-standard);
  }

  .tool-item.stub::before {
    opacity: 0.52;
  }

  :global([data-theme="light"]) .tool-item::before {
    opacity: 0.72;
  }

  :global([data-theme="light"]) .tool-item.stub::before {
    opacity: 0.42;
  }

  .tool-item:hover::before {
    opacity: 1;
    transform: translate(-50%, -50%) scale(1.08);
  }

  .tool-item.ready {
    background: var(--tool-ready-bg);
  }

  .tool-item.stub {
    background: var(--tool-stub-bg);
  }

  .tool-item:hover {
    background: var(--tool-hover-bg);
    opacity: 1;
  }

  .card-icon {
    position: relative;
    z-index: 1;
    width: 40px;
    height: 40px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: var(--cat-accent);
    transition: transform 280ms var(--ease-standard);
  }

  .tool-item:hover .card-icon {
    transform: scale(1.045);
  }

  .card-body {
    position: relative;
    z-index: 1;
    min-width: 0;
    flex: 1;
    align-self: stretch;
    display: flex;
    flex-direction: column;
    justify-content: flex-start;
    padding-top: 4px;
    gap: 3px;
  }

  .card-title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .card-title {
    font-size: 17px;
    font-weight: 700;
    line-height: 1.15;
    letter-spacing: -0.02em;
    color: var(--text-primary);
  }

  .card-desc {
    font-size: 11.5px;
    color: var(--text-secondary);
    line-height: 1.32;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .card-menu {
    position: fixed;
    min-width: 196px;
    padding: 6px;
    border-radius: 14px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    background: var(--surface-overlay);
    border: none;
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.24);
    z-index: 100;
  }

  .card-menu-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border: none;
    font-size: 12px;
    color: var(--text-primary);
    text-align: left;
  }

  .card-menu-item:hover {
    background: var(--surface-hover-accent);
  }
</style>
