<script lang="ts">
  import SvgIcon from "./SvgIcon.svelte";
  import {
    groupMarkdownSections,
    parseMarkdown,
    type InlineToken,
    type MarkdownBlock,
  } from "../lib/markdown";

  let {
    content,
    collapsibleHeadings = false,
    defaultExpanded = true,
  }: {
    content: string;
    collapsibleHeadings?: boolean;
    defaultExpanded?: boolean;
  } = $props();

  let blocks = $derived(parseMarkdown(content));
  let doc = $derived(groupMarkdownSections(blocks));
  let openState = $state<Record<string, boolean>>({});

  function isOpen(id: string): boolean {
    return openState[id] ?? defaultExpanded;
  }

  function toggleSection(id: string) {
    openState = { ...openState, [id]: !isOpen(id) };
  }
</script>

{#snippet renderTokens(tokens: InlineToken[])}
  {#each tokens as token, idx (`${idx}-${token.kind}`)}
    {#if token.kind === "code"}
      <code>{token.text}</code>
    {:else if token.kind === "bold"}
      <strong>{token.text}</strong>
    {:else if token.kind === "italic"}
      <em>{token.text}</em>
    {:else}
      {token.text}
    {/if}
  {/each}
{/snippet}

{#snippet renderBlocks(items: MarkdownBlock[])}
  {#each items as block, bIdx (`${bIdx}-${block.kind}`)}
    {#if block.kind === "heading"}
      {#if block.level === 1}
        <h1>{@render renderTokens(block.tokens)}</h1>
      {:else if block.level === 2}
        <h2>{@render renderTokens(block.tokens)}</h2>
      {:else}
        <h3>{@render renderTokens(block.tokens)}</h3>
      {/if}
    {:else if block.kind === "paragraph"}
      <p>{@render renderTokens(block.tokens)}</p>
    {:else if block.kind === "blockquote"}
      <blockquote>{@render renderTokens(block.tokens)}</blockquote>
    {:else if block.kind === "hr"}
      <hr />
    {:else if block.kind === "table"}
      <div class="md-table-wrap">
        <table>
          <thead>
            <tr>
              {#each block.headers as header, hIdx (hIdx)}
                <th>{@render renderTokens(header)}</th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each block.rows as row, rIdx (rIdx)}
              <tr>
                {#each row as cell, cIdx (cIdx)}
                  <td>{@render renderTokens(cell)}</td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else if block.kind === "list"}
      {#if block.ordered}
        <ol>
          {#each block.items as item, iIdx (iIdx)}
            <li>
              {@render renderTokens(item.tokens)}
              {#if item.children.length > 0}
                <ul>
                  {#each item.children as child, cIdx (cIdx)}
                    <li>{@render renderTokens(child.tokens)}</li>
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ol>
      {:else}
        <ul>
          {#each block.items as item, iIdx (iIdx)}
            <li>
              {@render renderTokens(item.tokens)}
              {#if item.children.length > 0}
                <ul>
                  {#each item.children as child, cIdx (cIdx)}
                    <li>{@render renderTokens(child.tokens)}</li>
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  {/each}
{/snippet}

<div class="md-panel panel scroll-area">
  <article class="md-body">
    {#if !collapsibleHeadings || doc.sections.length === 0}
      {@render renderBlocks(blocks)}
    {:else}
      {@render renderBlocks(doc.intro)}

      <div class="md-sections">
        {#each doc.sections as section (section.id)}
          {@const expanded = isOpen(section.id)}
          <section class="md-section" class:expanded>
            <button
              type="button"
              class="md-fold-btn"
              aria-expanded={expanded}
              onclick={() => toggleSection(section.id)}
            >
              <span class="md-chevron" class:open={expanded}>
                <SvgIcon name="ChevronRight" size={16} strokeWidth={2.25} />
              </span>
              <span class="md-fold-title">{@render renderTokens(section.tokens)}</span>
            </button>

            {#if expanded}
              <div class="md-fold-body">
                {@render renderBlocks(section.blocks)}

                {#if section.subsections.length > 0}
                  <div class="md-subsections">
                    {#each section.subsections as sub (sub.id)}
                      {@const subExpanded = isOpen(sub.id)}
                      <div class="md-subsection" class:expanded={subExpanded}>
                        <button
                          type="button"
                          class="md-subfold-btn"
                          aria-expanded={subExpanded}
                          onclick={() => toggleSection(sub.id)}
                        >
                          <span class="md-chevron" class:open={subExpanded}>
                            <SvgIcon name="ChevronRight" size={14} strokeWidth={2.25} />
                          </span>
                          <span class="md-subfold-title">{@render renderTokens(sub.tokens)}</span>
                        </button>

                        {#if subExpanded}
                          <div class="md-subfold-body">
                            {@render renderBlocks(sub.blocks)}
                          </div>
                        {/if}
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}
          </section>
        {/each}
      </div>
    {/if}
  </article>
</div>

<style>
  .md-panel {
    flex: 1;
    min-height: 0;
    padding: 16px 20px;
    overflow-y: auto;
    user-select: text;
  }

  .md-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: 13px;
    line-height: 1.55;
    color: var(--text-primary);
  }

  .md-body h1 {
    margin: 0 0 2px;
    font-size: 18px;
    font-weight: 700;
    letter-spacing: -0.015em;
    color: var(--text-primary);
  }

  .md-body h2 {
    margin: 6px 0 0;
    font-size: 15px;
    font-weight: 700;
    color: var(--accent-ink);
  }

  .md-body h3 {
    margin: 4px 0 0;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .md-body p {
    margin: 0;
    color: var(--text-secondary);
  }

  .md-body blockquote {
    margin: 2px 0;
    padding: 8px 12px;
    border-left: 3px solid var(--accent);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
    background: color-mix(in srgb, var(--accent-soft) 55%, transparent);
    color: var(--text-primary);
    font-size: 12.5px;
  }

  .md-body hr {
    border: none;
    border-top: 1px solid var(--border-subtle);
    margin: 4px 0;
  }

  .md-sections {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 4px;
  }

  .md-section {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: color-mix(in srgb, var(--surface-input) 42%, transparent);
    overflow: hidden;
  }

  .md-fold-btn {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    background: transparent;
    border: none;
    text-align: left;
    color: var(--text-primary);
    cursor: pointer;
    transition: background-color 140ms var(--ease-standard);
  }

  .md-fold-btn:hover {
    background: var(--surface-hover-accent);
  }

  .md-fold-title {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--accent-ink);
  }

  .md-fold-body {
    padding: 2px 14px 12px;
    display: flex;
    flex-direction: column;
    gap: 9px;
    border-top: 1px solid var(--border-subtle);
  }

  .md-subsections {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 2px;
  }

  .md-subsection {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--surface-elevated) 50%, transparent);
    overflow: hidden;
  }

  .md-subfold-btn {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 8px 10px;
    background: transparent;
    border: none;
    text-align: left;
    color: var(--text-primary);
    cursor: pointer;
    transition: background-color 140ms var(--ease-standard);
  }

  .md-subfold-btn:hover {
    background: var(--surface-hover-accent);
  }

  .md-subfold-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .md-subfold-body {
    padding: 6px 12px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .md-chevron {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    transition: transform 180ms var(--ease-standard), color 140ms var(--ease-standard);
    flex-shrink: 0;
  }

  .md-chevron.open {
    transform: rotate(90deg);
    color: var(--accent-ink);
  }

  @media (prefers-reduced-motion: reduce) {
    .md-chevron {
      transition: none;
    }
  }

  .md-body ul,
  .md-body ol {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    color: var(--text-secondary);
  }

  .md-body ul ul {
    margin-top: 4px;
    padding-left: 16px;
    gap: 3px;
  }

  .md-body li strong {
    color: var(--text-primary);
  }

  .md-body code {
    padding: 1px 5px;
    border-radius: var(--radius-xs);
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--accent-ink);
  }

  .md-table-wrap {
    overflow-x: auto;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-input) 45%, transparent);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12.5px;
  }

  th,
  td {
    padding: 7px 10px;
    text-align: left;
    border-bottom: 1px solid var(--border-subtle);
    vertical-align: top;
  }

  th {
    font-weight: 600;
    color: var(--text-primary);
    background: color-mix(in srgb, var(--surface-input) 75%, transparent);
  }

  tbody tr:last-child td {
    border-bottom: none;
  }

  td {
    color: var(--text-secondary);
  }
</style>
