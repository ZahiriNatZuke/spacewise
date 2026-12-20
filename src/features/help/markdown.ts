// The small part of Markdown the guide uses, as data. The panel paints it with React elements, so
// nothing in the guide ever reaches the page as HTML.

export type Inline =
  { kind: 'text' | 'strong' | 'code'; text: string } | { kind: 'link'; text: string; href: string };

export type Block =
  | { kind: 'heading'; text: string; id: string }
  | { kind: 'paragraph'; content: Inline[] }
  | { kind: 'list'; ordered: boolean; items: Block[][] }
  | { kind: 'code'; text: string }
  | { kind: 'table'; head: Inline[][]; rows: Inline[][][] };

/** The id GitHub gives a heading: the guide's own links use it. */
export function slug(heading: string): string {
  return heading
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, '')
    .trim()
    .replace(/\s/g, '-');
}

/** Strong text, code and links. An opening mark without its closing one stays as plain text. */
export function parseInline(source: string): Inline[] {
  const out: Inline[] = [];
  let plain = '';
  const flush = () => {
    if (plain !== '') out.push({ kind: 'text', text: plain });
    plain = '';
  };
  let at = 0;
  while (at < source.length) {
    if (source.startsWith('**', at)) {
      const end = source.indexOf('**', at + 2);
      if (end > at + 2) {
        flush();
        // A link or code inside strong text keeps being a link or code.
        for (const piece of parseInline(source.slice(at + 2, end))) {
          out.push(piece.kind === 'text' ? { kind: 'strong', text: piece.text } : piece);
        }
        at = end + 2;
        continue;
      }
    } else if (source[at] === '`') {
      const end = source.indexOf('`', at + 1);
      if (end > at) {
        flush();
        out.push({ kind: 'code', text: source.slice(at + 1, end) });
        at = end + 1;
        continue;
      }
    } else if (source[at] === '[') {
      const middle = source.indexOf('](', at);
      const end = middle < 0 ? -1 : source.indexOf(')', middle);
      if (end > 0) {
        flush();
        out.push({
          kind: 'link',
          text: source.slice(at + 1, middle).replaceAll('`', ''),
          href: source.slice(middle + 2, end),
        });
        at = end + 1;
        continue;
      }
    }
    plain += source[at];
    at += 1;
  }
  flush();
  return out;
}

const BULLET = /^(\s*)(?:[-*]|(\d+)\.)\s+(.*)$/;
const indentOf = (line: string) => line.length - line.trimStart().length;

function cells(line: string): Inline[][] {
  return line
    .trim()
    .replace(/^\|/, '')
    .replace(/\|$/, '')
    .split('|')
    .map((cell) => parseInline(cell.trim()));
}

function parseList(lines: string[], from: number): { block: Block; next: number } {
  const first = BULLET.exec(lines[from] ?? '');
  const indent = first?.[1]?.length ?? 0;
  const items: Block[][] = [];
  let at = from;
  while (at < lines.length) {
    const mark = BULLET.exec(lines[at] ?? '');
    if (mark === null || (mark[1]?.length ?? 0) !== indent) break;
    const body = [mark[3] ?? ''];
    at += 1;
    while (at < lines.length) {
      const line = lines[at] ?? '';
      if (line.trim() === '') {
        // A blank line ends the item unless what follows is still indented under it.
        const after = lines[at + 1];
        if (after === undefined || after.trim() === '' || indentOf(after) <= indent) break;
      } else if (indentOf(line) <= indent) break;
      body.push(line.slice(Math.min(indentOf(line), indent + 2)));
      at += 1;
    }
    items.push(parseBlocks(body));
    if ((lines[at] ?? '').trim() === '' && BULLET.test(lines[at + 1] ?? '')) at += 1;
  }
  return { block: { kind: 'list', ordered: first?.[2] !== undefined, items }, next: at };
}

export function parseBlocks(lines: string[]): Block[] {
  const out: Block[] = [];
  let at = 0;
  while (at < lines.length) {
    const line = lines[at] ?? '';
    if (line.trim() === '') {
      at += 1;
    } else if (line.startsWith('```')) {
      const end = lines.findIndex((l, i) => i > at && l.startsWith('```'));
      const stop = end < 0 ? lines.length : end;
      out.push({ kind: 'code', text: lines.slice(at + 1, stop).join('\n') });
      at = stop + 1;
    } else if (/^#{2,6}\s/.test(line)) {
      const text = line.replace(/^#+\s+/, '').trim();
      out.push({ kind: 'heading', text, id: slug(text) });
      at += 1;
    } else if (line.startsWith('|')) {
      const rows: string[] = [];
      while ((lines[at] ?? '').startsWith('|')) {
        rows.push(lines[at] ?? '');
        at += 1;
      }
      out.push({ kind: 'table', head: cells(rows[0] ?? ''), rows: rows.slice(2).map(cells) });
    } else if (BULLET.test(line)) {
      const { block, next } = parseList(lines, at);
      out.push(block);
      at = next;
    } else {
      const text: string[] = [];
      while (at < lines.length) {
        const next = lines[at] ?? '';
        if (next.trim() === '' || (text.length > 0 && /^(```|\||#{2,6}\s)/.test(next))) break;
        if (text.length > 0 && BULLET.test(next)) break;
        text.push(next.trim());
        at += 1;
      }
      out.push({ kind: 'paragraph', content: parseInline(text.join(' ')) });
    }
  }
  return out;
}

/** Everything readable in some blocks, for the search. */
export function plainText(blocks: readonly Block[]): string {
  const inline = (content: readonly Inline[]) => content.map((i) => i.text).join('');
  return blocks
    .map((block) => {
      switch (block.kind) {
        case 'heading':
        case 'code':
          return block.text;
        case 'paragraph':
          return inline(block.content);
        case 'list':
          return block.items.map(plainText).join(' ');
        case 'table':
          return [block.head, ...block.rows].flat().map(inline).join(' ');
      }
    })
    .join(' ');
}
