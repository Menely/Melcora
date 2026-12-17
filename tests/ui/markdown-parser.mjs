import { readFile } from 'node:fs/promises';
import assert from 'node:assert/strict';
import ts from 'typescript';

const source = await readFile(new URL('../../src/lib/markdown.ts', import.meta.url), 'utf8');
const js = ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
}).outputText;
const { parseMarkdown, groupMarkdownSections } = await import('data:text/javascript;base64,' + Buffer.from(js).toString('base64'));

const sample = `
# Title
> Note with \`code\` and **bold**

## Section One
Intro body

### Card A
- Item 1

| Mode | Effect |
|---|---|
| \`CRF\` | Quality |

- Parent **item**
  - Nested *child*
`;

const blocks = parseMarkdown(sample);
assert.equal(blocks[0].kind, 'heading');
assert.equal(blocks[0].level, 1);
assert.equal(blocks[1].kind, 'blockquote');
const grouped = groupMarkdownSections(blocks);
assert.equal(grouped.intro.length, 2);
assert.equal(grouped.sections.length, 1);
assert.equal(grouped.sections[0].blocks.length, 1);
assert.equal(grouped.sections[0].subsections.length, 1);
assert.equal(grouped.sections[0].subsections[0].blocks[0].kind, 'list');
assert.equal(grouped.sections[0].subsections[0].blocks[1].kind, 'table');
assert.equal(grouped.sections[0].subsections[0].blocks[2].items[0].children.length, 1);

const guides = [
  '../../src/content/transcoder-guide.ru.md',
  '../../src/content/transcoder-guide.en.md',
  '../../src/content/converter-guide.ru.md',
  '../../src/content/converter-guide.en.md',
  '../../src/content/extractor-guide.ru.md',
  '../../src/content/extractor-guide.en.md',
  '../../src/content/photo-master-guide.ru.md',
  '../../src/content/photo-master-guide.en.md',
  '../../src/content/background-remover-guide.ru.md',
  '../../src/content/background-remover-guide.en.md',
  '../../src/content/downloader-guide.ru.md',
  '../../src/content/downloader-guide.en.md',
];
for (const rel of guides) {
  const guide = await readFile(new URL(rel, import.meta.url), 'utf8');
  assert.ok(groupMarkdownSections(parseMarkdown(guide)).sections.length >= 3, `Expected >=3 sections in ${rel}`);
}

process.stdout.write('Markdown parser: headings, sections, blockquotes, tables, nested lists and all tool guides verified.\n');
