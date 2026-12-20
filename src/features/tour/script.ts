// The steps of the tour. The reasoned version, with what each one explains, is in
// `design/tour-script.md`: change both together. One focus per click.

export type ChapterId =
  | 'drives'
  | 'scan'
  | 'summary'
  | 'explorer'
  | 'cleanup'
  | 'duplicates'
  | 'schedule'
  | 'history'
  | 'settings';

/** The `data-tour` of the element a step points at. */
export type Anchor =
  | 'drive'
  | 'scan'
  | 'scan-menu'
  | 'summary-bar'
  | 'summary-legend'
  | 'summary-free'
  | 'nav-explorer'
  | 'map-block'
  | 'map-enter'
  | 'map-up'
  | 'nav-cleanup'
  | 'clean-check'
  | 'clean-open'
  | 'clean-next'
  | 'clean-details'
  | 'clean-simulate'
  | 'clean-go'
  | 'clean-bin'
  | 'nav-duplicates'
  | 'dup-search'
  | 'dup-group'
  | 'dup-check'
  | 'dup-send'
  | 'schedule'
  | 'schedule-new'
  | 'schedule-mode'
  | 'nav-history'
  | 'history-run'
  | 'history-bin'
  | 'nav-settings'
  | 'settings-keep'
  | 'help';

export interface Step {
  anchor: Anchor;
  /** `press`: the step ends by pressing the element. `look`: the element does not react. */
  act: 'press' | 'look';
  /** Text of the step, when the same element is explained in two chapters. */
  text?: 'schedule-nav';
}

export interface Chapter {
  id: ChapterId;
  /** Topics of the guide that offer this chapter. */
  topics: readonly string[];
  /** The chapter starts with the example drive already scanned. */
  scanned: boolean;
  steps: readonly Step[];
}

const press = (anchor: Anchor): Step => ({ anchor, act: 'press' });
const look = (anchor: Anchor): Step => ({ anchor, act: 'look' });

export const CHAPTERS: readonly Chapter[] = [
  { id: 'drives', topics: [], scanned: false, steps: [press('drive')] },
  { id: 'scan', topics: ['3.3'], scanned: false, steps: [press('scan'), look('scan-menu')] },
  {
    id: 'summary',
    topics: ['3'],
    scanned: true,
    steps: [look('summary-bar'), look('summary-legend'), look('summary-free')],
  },
  {
    id: 'explorer',
    topics: ['4'],
    scanned: true,
    steps: [press('nav-explorer'), press('map-block'), press('map-enter'), press('map-up')],
  },
  {
    id: 'cleanup',
    topics: ['5', '5.1', '5.2', '5.3'],
    scanned: true,
    steps: [
      press('nav-cleanup'),
      look('clean-check'),
      press('clean-open'),
      press('clean-next'),
      press('clean-details'),
      look('clean-simulate'),
      press('clean-go'),
      look('clean-bin'),
    ],
  },
  {
    id: 'duplicates',
    topics: ['4.1'],
    scanned: true,
    steps: [
      press('nav-duplicates'),
      press('dup-search'),
      press('dup-group'),
      press('dup-check'),
      look('dup-send'),
    ],
  },
  {
    id: 'schedule',
    topics: ['6'],
    scanned: true,
    steps: [
      { anchor: 'nav-cleanup', act: 'press', text: 'schedule-nav' },
      press('schedule'),
      press('schedule-new'),
      look('schedule-mode'),
    ],
  },
  {
    id: 'history',
    topics: ['5.7'],
    scanned: true,
    steps: [press('nav-history'), press('history-run'), look('history-bin')],
  },
  {
    id: 'settings',
    topics: ['7'],
    scanned: true,
    steps: [press('nav-settings'), look('settings-keep'), look('help')],
  },
];

export function chapterOfTopic(topic: string): ChapterId | null {
  return CHAPTERS.find((chapter) => chapter.topics.includes(topic))?.id ?? null;
}
