// Notas de versión (REQ-052): vienen de internet, así que nunca se pintan como HTML. Solo se
// reconoce un subconjunto mínimo del Markdown de CHANGELOG.md (títulos, viñetas, párrafos y
// **negrita**) y se convierte en bloques de texto; los enlaces, imágenes y HTML quedan como texto
// literal. Cada trozo pasa luego por `untrustedText` al pintarse.

export interface Inline {
  text: string;
  strong: boolean;
}

export type NotesBlock =
  | { kind: 'heading'; text: Inline[] }
  | { kind: 'list'; items: Inline[][] }
  | { kind: 'paragraph'; text: Inline[] };

const HEADING = /^#{1,6}\s+(.*)$/;
const BULLET = /^\s{0,3}[-*+]\s+(.*)$/;
const BOLD = /\*\*([^*]+)\*\*/g;

/** Separa `**negrita**` del resto; el resto queda tal cual, sin interpretar nada más. */
export function parseInline(text: string): Inline[] {
  const out: Inline[] = [];
  let last = 0;
  for (const match of text.matchAll(BOLD)) {
    const at = match.index;
    if (at > last) out.push({ text: text.slice(last, at), strong: false });
    out.push({ text: match[1] ?? '', strong: true });
    last = at + match[0].length;
  }
  if (last < text.length) out.push({ text: text.slice(last), strong: false });
  return out;
}

/** Convierte las notas en bloques. Las líneas partidas de una viñeta o un párrafo se unen. */
export function parseReleaseNotes(notes: string): NotesBlock[] {
  const blocks: NotesBlock[] = [];
  // Texto pendiente del bloque abierto: un párrafo o la última viñeta de una lista.
  let open: { kind: 'paragraph'; lines: string[] } | { kind: 'list'; items: string[][] } | null =
    null;
  const close = () => {
    if (open === null) return;
    if (open.kind === 'paragraph') {
      blocks.push({ kind: 'paragraph', text: parseInline(open.lines.join(' ')) });
    } else {
      blocks.push({ kind: 'list', items: open.items.map((l) => parseInline(l.join(' '))) });
    }
    open = null;
  };
  for (const raw of notes.split(/\r\n|\r|\n/)) {
    const line = raw.trimEnd();
    if (line.trim() === '') {
      close();
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading !== null) {
      close();
      blocks.push({ kind: 'heading', text: parseInline((heading[1] ?? '').trim()) });
      continue;
    }
    const bullet = BULLET.exec(line);
    if (bullet !== null) {
      if (open === null || open.kind !== 'list') {
        close();
        open = { kind: 'list', items: [] };
      }
      open.items.push([(bullet[1] ?? '').trim()]);
      continue;
    }
    if (open !== null && open.kind === 'list' && /^\s/.test(line)) {
      open.items[open.items.length - 1]?.push(line.trim());
      continue;
    }
    if (open === null || open.kind !== 'paragraph') {
      close();
      open = { kind: 'paragraph', lines: [] };
    }
    open.lines.push(line.trim());
  }
  close();
  return blocks;
}
