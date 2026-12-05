export interface InlineToken {
  kind: "text" | "bold" | "italic" | "code";
  text: string;
}

export interface ListEntry {
  tokens: InlineToken[];
  children: ListEntry[];
}

export type MarkdownBlock =
  | { kind: "heading"; level: 1 | 2 | 3; tokens: InlineToken[] }
  | { kind: "paragraph"; tokens: InlineToken[] }
  | { kind: "blockquote"; tokens: InlineToken[] }
  | { kind: "hr" }
  | { kind: "list"; ordered: boolean; items: ListEntry[] }
  | { kind: "table"; headers: InlineToken[][]; rows: InlineToken[][][] };

/** Split inline Markdown spans (`code`, **bold**, *italic*) into typed tokens. */
export function parseInlineTokens(text: string): InlineToken[] {
  const tokens: InlineToken[] = [];
  const pattern = /(`[^`]+`|\*\*[^*]+\*\*|\*[^*]+\*)/g;
  let lastIndex = 0;

  for (const match of text.matchAll(pattern)) {
    const start = match.index ?? 0;
    if (start > lastIndex) {
      tokens.push({ kind: "text", text: text.slice(lastIndex, start) });
    }
    const raw = match[0];
    if (raw.startsWith("`") && raw.endsWith("`")) {
      tokens.push({ kind: "code", text: raw.slice(1, -1) });
    } else if (raw.startsWith("**") && raw.endsWith("**")) {
      tokens.push({ kind: "bold", text: raw.slice(2, -2) });
    } else if (raw.startsWith("*") && raw.endsWith("*")) {
      tokens.push({ kind: "italic", text: raw.slice(1, -1) });
    }
    lastIndex = start + raw.length;
  }

  if (lastIndex < text.length) {
    tokens.push({ kind: "text", text: text.slice(lastIndex) });
  }
  return tokens.length > 0 ? tokens : [{ kind: "text", text }];
}

function splitTableRow(line: string): string[] {
  const trimmed = line.trim().replace(/^\|/, "").replace(/\|$/, "");
  return trimmed.split("|").map((cell) => cell.trim());
}

function isTableSeparator(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes("|") || !trimmed.includes("-")) return false;
  return splitTableRow(trimmed).every((cell) => /^:?-{3,}:?$/.test(cell));
}

function matchListLine(line: string): { indent: number; ordered: boolean; text: string } | null {
  const unordered = line.match(/^(\s*)[-*]\s+(.*)$/);
  if (unordered) {
    return {
      indent: unordered[1].length,
      ordered: false,
      text: unordered[2].trim(),
    };
  }
  const ordered = line.match(/^(\s*)\d+\.\s+(.*)$/);
  if (ordered) {
    return {
      indent: ordered[1].length,
      ordered: true,
      text: ordered[2].trim(),
    };
  }
  return null;
}

/** Parse a subset of CommonMark + GFM tables into safe declarative blocks. */
export function parseMarkdown(source: string): MarkdownBlock[] {
  const lines = source.replace(/\r\n/g, "\n").split("\n");
  const blocks: MarkdownBlock[] = [];
  let index = 0;

  while (index < lines.length) {
    const line = lines[index];
    const trimmed = line.trim();

    if (!trimmed) {
      index++;
      continue;
    }

    if (/^-{3,}$/.test(trimmed) || /^\*{3,}$/.test(trimmed)) {
      blocks.push({ kind: "hr" });
      index++;
      continue;
    }

    const headingMatch = trimmed.match(/^(#{1,3})\s+(.*)$/);
    if (headingMatch) {
      const level = headingMatch[1].length as 1 | 2 | 3;
      blocks.push({
        kind: "heading",
        level,
        tokens: parseInlineTokens(headingMatch[2].trim()),
      });
      index++;
      continue;
    }

    if (trimmed.startsWith(">")) {
      const quoteLines: string[] = [];
      while (index < lines.length && lines[index].trim().startsWith(">")) {
        quoteLines.push(lines[index].trim().replace(/^>\s?/, ""));
        index++;
      }
      blocks.push({
        kind: "blockquote",
        tokens: parseInlineTokens(quoteLines.join(" ").trim()),
      });
      continue;
    }

    if (
      trimmed.startsWith("|") &&
      index + 1 < lines.length &&
      isTableSeparator(lines[index + 1])
    ) {
      const headers = splitTableRow(trimmed).map(parseInlineTokens);
      index += 2;
      const rows: InlineToken[][][] = [];
      while (index < lines.length && lines[index].trim().startsWith("|")) {
        rows.push(splitTableRow(lines[index]).map(parseInlineTokens));
        index++;
      }
      blocks.push({ kind: "table", headers, rows });
      continue;
    }

    const firstList = matchListLine(line);
    if (firstList) {
      const items: ListEntry[] = [];
      const ordered = firstList.ordered;
      while (index < lines.length) {
        const parsed = matchListLine(lines[index]);
        if (!parsed) break;
        if (parsed.indent > firstList.indent && items.length > 0) {
          items[items.length - 1].children.push({
            tokens: parseInlineTokens(parsed.text),
            children: [],
          });
        } else {
          items.push({
            tokens: parseInlineTokens(parsed.text),
            children: [],
          });
        }
        index++;
      }
      blocks.push({ kind: "list", ordered, items });
      continue;
    }

    const paraLines: string[] = [];
    while (index < lines.length) {
      const current = lines[index];
      const currentTrimmed = current.trim();
      if (
        !currentTrimmed ||
        /^#{1,3}\s+/.test(currentTrimmed) ||
        /^-{3,}$/.test(currentTrimmed) ||
        currentTrimmed.startsWith(">") ||
        matchListLine(current) !== null ||
        (currentTrimmed.startsWith("|") &&
          index + 1 < lines.length &&
          isTableSeparator(lines[index + 1]))
      ) {
        break;
      }
      paraLines.push(currentTrimmed);
      index++;
    }
    blocks.push({ kind: "paragraph", tokens: parseInlineTokens(paraLines.join(" ")) });
  }

  return blocks;
}

export interface MarkdownSubsection {
  id: string;
  tokens: InlineToken[];
  blocks: MarkdownBlock[];
}

export interface MarkdownSection {
  id: string;
  tokens: InlineToken[];
  blocks: MarkdownBlock[];
  subsections: MarkdownSubsection[];
}

export interface MarkdownDocument {
  intro: MarkdownBlock[];
  sections: MarkdownSection[];
}

/** Group flat Markdown blocks into collapsible level-2 sections and level-3 subsections. */
export function groupMarkdownSections(blocks: readonly MarkdownBlock[]): MarkdownDocument {
  const intro: MarkdownBlock[] = [];
  const sections: MarkdownSection[] = [];
  let activeSection: MarkdownSection | null = null;
  let activeSubsection: MarkdownSubsection | null = null;

  for (const block of blocks) {
    if (block.kind === "hr") {
      if (!activeSection) continue;
      if (activeSubsection) activeSubsection.blocks.push(block);
      else activeSection.blocks.push(block);
      continue;
    }

    if (block.kind === "heading" && block.level === 2) {
      activeSubsection = null;
      activeSection = {
        id: `s-${sections.length}`,
        tokens: block.tokens,
        blocks: [],
        subsections: [],
      };
      sections.push(activeSection);
      continue;
    }

    if (block.kind === "heading" && block.level === 3 && activeSection) {
      activeSubsection = {
        id: `${activeSection.id}-${activeSection.subsections.length}`,
        tokens: block.tokens,
        blocks: [],
      };
      activeSection.subsections.push(activeSubsection);
      continue;
    }

    if (!activeSection) {
      intro.push(block);
    } else if (activeSubsection) {
      activeSubsection.blocks.push(block);
    } else {
      activeSection.blocks.push(block);
    }
  }

  return { intro, sections };
}
