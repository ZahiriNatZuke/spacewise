// The guide of `docs/` as the topics of the help panel. The same files are read on GitHub; a test
// keeps the five languages with the same sections, so a topic is the same one in all of them.

import en from '../../../docs/guide.en.md?raw';
import es from '../../../docs/guide.es.md?raw';
import fr from '../../../docs/guide.fr.md?raw';
import it from '../../../docs/guide.it.md?raw';
import pt from '../../../docs/guide.pt.md?raw';
import type { Language } from '../../i18n';
import type { View } from '../../app/state';
import { parseBlocks, plainText, slug, type Block } from './markdown';

/** `5` is section 5 of the guide and `5.7` its seventh subsection: the same in every language. */
export type TopicId = string;

export interface Topic {
  id: TopicId;
  title: string;
  /** Ids of its heading and of those inside it, for the guide's own links. */
  anchors: string[];
  blocks: Block[];
  /** Its subsections, when it has them. */
  children: Topic[];
}

export const GUIDES: Record<Language, string> = { es, en, pt, fr, it };

/** What each screen opens. */
export const VIEW_TOPIC: Record<View, TopicId> = {
  summary: '3',
  explorer: '4',
  duplicates: '4.1',
  cleanup: '5',
  history: '5.7',
  settings: '7',
  about: '10',
};
export const GAP_TOPIC: TopicId = '3.1';
export const SCHEDULE_TOPIC: TopicId = '6';

export function parseGuide(source: string): Topic[] {
  const topics: Topic[] = [];
  let section: Topic | null = null;
  let current: Topic | null = null;
  let lines: string[] = [];
  let fenced = false;
  const close = () => {
    if (current !== null) current.blocks = parseBlocks(lines);
    lines = [];
  };
  for (const line of source.split(/\r?\n/)) {
    if (line.startsWith('```')) fenced = !fenced;
    const head = fenced ? null : /^(##|###)\s+(.*)$/.exec(line);
    if (head === null) {
      lines.push(line);
      continue;
    }
    close();
    const text = (head[2] ?? '').trim();
    const numbered = /^(\d+)\.\s+(.*)$/.exec(text);
    if (head[1] === '##') {
      // Only the numbered sections are topics: the list of contents is what the panel replaces.
      section =
        numbered === null
          ? null
          : {
              id: numbered[1] ?? '',
              title: numbered[2] ?? '',
              anchors: [slug(text)],
              blocks: [],
              children: [],
            };
      if (section !== null) topics.push(section);
      current = section;
    } else if (section !== null) {
      current = {
        id: `${section.id}.${section.children.length + 1}`,
        title: text,
        anchors: [slug(text)],
        blocks: [],
        children: [],
      };
      section.children.push(current);
    }
  }
  close();
  return topics;
}

const PARSED = new Map<Language, Topic[]>();

export function guideTopics(lang: Language): Topic[] {
  let topics = PARSED.get(lang);
  if (topics === undefined) {
    topics = parseGuide(GUIDES[lang]);
    PARSED.set(lang, topics);
  }
  return topics;
}

export function flatTopics(topics: readonly Topic[]): Topic[] {
  return topics.flatMap((topic) => [topic, ...topic.children]);
}

/** Without accents or capitals: «analisis» finds «Análisis». */
export function fold(text: string): string {
  return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
}

/** Topics with every word of the query, those that have them in the title first. */
export function searchGuide(topics: readonly Topic[], query: string): Topic[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  const all = flatTopics(topics).map((topic) => ({
    topic,
    title: fold(topic.title),
    body: fold(plainText(topic.blocks)),
  }));
  const has = (text: string) => words.every((word) => text.includes(word));
  const byTitle = all.filter((t) => has(t.title));
  const byBody = all.filter((t) => !byTitle.includes(t) && has(`${t.title} ${t.body}`));
  return [...byTitle, ...byBody].map((t) => t.topic);
}
