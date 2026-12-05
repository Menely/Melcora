<script lang="ts">
  import BrandMark from "./BrandMark.svelte";
  import SvgIcon from "./SvgIcon.svelte";
  import { categoryAccent, categoryLabel } from "../lib/icons";
  import {
    localizePlannedEngine,
    localizeToolDescription,
    localizeToolTitle,
    t,
  } from "../lib/i18n/index.svelte";
  import type { ToolDefinition } from "../lib/types";

  let { tool }: { tool: ToolDefinition } = $props();
</script>

<div class="stub-wrap">
  <div class="stub-card module-card" style="--cat-accent: {categoryAccent(tool.category)};">
    <div class="stub-head">
      <div class="stub-icon">
        <SvgIcon name={tool.tag} size={40} strokeWidth={1.65} />
      </div>
      <div class="stub-status">{t("stub.inDevelopment")}</div>
    </div>

    <h2>{localizeToolTitle(tool.tag, tool.title)}</h2>
    <p class="stub-desc">{localizeToolDescription(tool.tag, tool.description)}</p>

    <div class="stub-meta">
      <div class="meta-cell">
        <span class="meta-key">{t("stub.category")}</span>
        <span class="meta-val">{categoryLabel(tool.category)}</span>
      </div>
      <div class="meta-cell">
        <span class="meta-key">{t("stub.targetEngine")}</span>
        <span class="meta-val">{localizePlannedEngine(tool.tag)}</span>
      </div>
      <div class="meta-cell">
        <span class="meta-key">{t("stub.logChannel")}</span>
        <span class="meta-val mono">Source="{tool.tag}" · src/lib/toolRegistry.ts</span>
      </div>
    </div>

    <div class="stub-brand">
      <BrandMark variant="mark" height={12} />
      <span>{t("stub.ecosystemFooter")}</span>
    </div>
  </div>
</div>

<style>
  .stub-wrap {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--layout-top) var(--layout-inset) var(--layout-inset);
  }

  .stub-card {
    max-width: 520px;
    width: 100%;
    padding: 28px;
    border-radius: var(--radius-xl);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .stub-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .stub-icon {
    width: 42px;
    height: 42px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--cat-accent);
  }

  .stub-status {
    padding: 4px 10px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background: var(--surface-input);
    color: var(--text-secondary);
    border: 1px solid var(--border-subtle);
  }

  h2 {
    margin: 0;
    font-size: 20px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .stub-desc {
    margin: 0;
    font-size: 13px;
    color: var(--text-secondary);
    line-height: 1.5;
  }

  .stub-meta {
    margin-top: 4px;
    display: grid;
    grid-template-columns: 1fr;
    gap: 8px;
  }

  .meta-cell {
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .meta-key {
    font-size: 11px;
    color: var(--text-muted);
  }

  .meta-val {
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .stub-brand {
    margin-top: 2px;
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 11.5px;
    color: var(--text-muted);
    opacity: 0.85;
  }
</style>
