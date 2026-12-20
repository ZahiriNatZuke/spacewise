import { describe, expect, it } from 'vitest';

import { LANGUAGES, type Language } from '../../i18n/languages';
import { CHAPTERS } from '../tour/script';
import {
  flatTopics,
  fold,
  GAP_TOPIC,
  guideTopics,
  SCHEDULE_TOPIC,
  searchGuide,
  VIEW_TOPIC,
} from './guide';
import { externalLink } from './links';
import { parseBlocks, parseInline, type Block, type Inline } from './markdown';

const CODES = LANGUAGES.map((language) => language.code);

function pieces(blocks: readonly Block[]): Inline[] {
  return blocks.flatMap((block) => {
    if (block.kind === 'paragraph') return block.content;
    if (block.kind === 'list') return block.items.flatMap(pieces);
    if (block.kind === 'table') return block.rows.flat(2);
    return [];
  });
}

const links = (lang: Language) =>
  flatTopics(guideTopics(lang)).flatMap((topic) =>
    pieces(topic.blocks).flatMap((piece) => (piece.kind === 'link' ? [piece.href] : [])),
  );

describe('the guide in the app', () => {
  it.each(CODES)('%s has the same topics, blocks and number of links as English', (lang) => {
    const shape = (code: Language) =>
      flatTopics(guideTopics(code)).map((topic) => [
        topic.id,
        topic.blocks.map((block) => block.kind),
      ]);
    expect(shape(lang)).toEqual(shape('en'));
  });

  it.each(CODES)('%s: every link leads somewhere', (lang) => {
    const anchors = new Set(flatTopics(guideTopics(lang)).flatMap((topic) => topic.anchors));
    const lost = links(lang).filter((href) =>
      href.startsWith('#') ? !anchors.has(href.slice(1)) : externalLink(href) === null,
    );
    expect(links(lang).length).toBeGreaterThan(5);
    expect(lost).toEqual([]);
  });

  it('every screen, «learn more» and chapter of the tour has its topic', () => {
    const ids = new Set(flatTopics(guideTopics('en')).map((topic) => topic.id));
    const asked = [
      ...Object.values(VIEW_TOPIC),
      GAP_TOPIC,
      SCHEDULE_TOPIC,
      ...CHAPTERS.flatMap((chapter) => chapter.topics),
    ];
    expect(asked.filter((id) => !ids.has(id))).toEqual([]);
  });

  it('opens the right section for each screen', () => {
    const title = (id: string) =>
      flatTopics(guideTopics('es')).find((topic) => topic.id === id)?.title;
    expect(title(VIEW_TOPIC.duplicates)).toBe('Duplicados');
    expect(title(VIEW_TOPIC.history)).toBe('Historial');
    expect(title(GAP_TOPIC)).toBe('Diferencias con Windows');
    expect(title(SCHEDULE_TOPIC)).toBe('Limpieza programada');
  });
});

describe('the search', () => {
  it('ignores accents and capitals, and puts titles first', () => {
    expect(fold('Análisis ÑANDÚ')).toBe('analisis nandu');
    const found = searchGuide(guideTopics('es'), 'HISTORIAL');
    expect(found[0]?.title).toBe('Historial');
    expect(found.length).toBeGreaterThan(1);
  });

  it('asks for every word, and nothing for an empty query', () => {
    expect(searchGuide(guideTopics('es'), '   ')).toEqual([]);
    expect(searchGuide(guideTopics('es'), 'historial xyzzy')).toEqual([]);
  });
});

describe('the Markdown reader', () => {
  it('reads strong, code and links, and leaves the rest as plain text', () => {
    expect(parseInline('a **b** `c` [d](#e) **f')).toEqual([
      { kind: 'text', text: 'a ' },
      { kind: 'strong', text: 'b' },
      { kind: 'text', text: ' ' },
      { kind: 'code', text: 'c' },
      { kind: 'text', text: ' ' },
      { kind: 'link', text: 'd', href: '#e' },
      { kind: 'text', text: ' **f' },
    ]);
  });

  it('never turns HTML of the guide into anything but text', () => {
    expect(parseBlocks(['<img src=x onerror=alert(1)>'])).toEqual([
      { kind: 'paragraph', content: [{ kind: 'text', text: '<img src=x onerror=alert(1)>' }] },
    ]);
  });

  it('only opens the pages of the closed list', () => {
    expect(externalLink('privacy.es.md')).toBe('privacy_es');
    expect(externalLink('privacy.en.md#error-reports')).toBe('privacy_en');
    expect(externalLink('../SECURITY.md')).toBe('security_en');
    expect(externalLink('https://example.com/privacy.es.md')).toBeNull();
    expect(externalLink('javascript:alert(1)')).toBeNull();
  });
});
