import { useEffect, useRef, useState, type ReactNode } from 'react';

import { useI18n, type MessageKey } from '../../i18n';
import { pressElement, showStep } from './guide-driver';
import { CHAPTERS, type Anchor, type Step } from './script';

/** How long a step waits for its element before it is skipped. */
const WAIT_MS = 3000;

interface Place {
  chapter: number;
  step: number;
  /** Changes when the example has to start again from a known state. */
  run: number;
}

const find = (root: HTMLElement, anchor: Anchor) => {
  for (const element of root.querySelectorAll(`[data-tour="${anchor}"]`)) {
    const box = element.getBoundingClientRect();
    if (box.width > 0 && box.height > 0 && !element.matches(':disabled')) return element;
  }
  return null;
};

async function waitFor(root: HTMLElement, anchor: Anchor, signal: AbortSignal) {
  const end = performance.now() + WAIT_MS;
  while (!signal.aborted && performance.now() < end) {
    const element = find(root, anchor);
    // Two equal looks in a row: a list that is still loading does not move under the message.
    if (element !== null) {
      const before = element.getBoundingClientRect();
      await new Promise((done) => setTimeout(done, 60));
      const after = element.getBoundingClientRect();
      if (element.isConnected && before.top === after.top && before.left === after.left)
        return element;
    } else await new Promise((done) => setTimeout(done, 30));
  }
  return null;
}

const keyOf = (step: Step) => step.text ?? step.anchor;

/** Walks the script over the example app (`children`), chapter by chapter (REQ-004). */
export function TourRunner({
  first,
  last,
  onEnd,
  children,
}: {
  /** First and last chapter to show. */
  first: number;
  last: number;
  onEnd: () => void;
  /** The example app; mounted again with each `run`. */
  children: (run: number) => ReactNode;
}) {
  const { t } = useI18n();
  const root = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<Place>({ chapter: first, step: 0, run: 0 });
  /** The run whose example is already where `place` needs it. */
  const ready = useRef(-1);
  const end = useRef(onEnd);
  useEffect(() => {
    end.current = onEnd;
  }, [onEnd]);

  useEffect(() => {
    const abort = new AbortController();
    const { signal } = abort;
    let hide: (() => void) | undefined;
    const chapter = CHAPTERS[place.chapter];
    const box = root.current;
    const step = chapter?.steps[place.step];
    if (chapter === undefined || box === null || step === undefined) return undefined;

    const toChapter = (index: number) => {
      if (index > last) end.current();
      else setPlace({ chapter: index, step: 0, run: place.run + 1 });
    };
    const forward = () => {
      if (place.step + 1 < chapter.steps.length) setPlace({ ...place, step: place.step + 1 });
      else toChapter(place.chapter + 1);
    };
    const press = async (anchor: Anchor) => {
      const element = await waitFor(box, anchor, signal);
      if (element !== null && !signal.aborted) pressElement(element);
    };
    const show = async () => {
      if (ready.current !== place.run) {
        // A new example: take it to where this step begins.
        if (chapter.scanned || chapter.id !== 'drives') await press('drive');
        if (chapter.scanned) {
          await press('scan');
          await waitFor(box, 'summary-free', signal);
        }
        for (const done of chapter.steps.slice(0, place.step)) {
          if (done.act === 'press') await press(done.anchor);
        }
        if (signal.aborted) return;
        ready.current = place.run;
      }
      const element = await waitFor(box, step.anchor, signal);
      if (signal.aborted) return;
      if (element === null) {
        forward();
        return;
      }
      const name = keyOf(step);
      const isLast = place.chapter === last && place.step === chapter.steps.length - 1;
      hide = showStep({
        element,
        press: step.act === 'press',
        title: t(`tour.step.${name}.title` as MessageKey),
        text: t(`tour.step.${name}.text` as MessageKey),
        progress: t('tour.progress', {
          name: t(`tour.chapter.${chapter.id}` as MessageKey),
          step: place.step + 1,
          total: chapter.steps.length,
        }),
        where: `${place.step + 1}/${chapter.steps.length}`,
        labels: {
          next: t(isLast ? 'tour.done' : 'tour.next'),
          back: t('tour.back'),
          close: t('tour.close'),
          skip: place.chapter < last ? t('tour.skip') : null,
        },
        canGoBack: place.step > 0 || place.chapter > first,
        onNext: forward,
        onBack: () => {
          const before = CHAPTERS[place.chapter - 1];
          if (place.step > 0) setPlace({ ...place, step: place.step - 1, run: place.run + 1 });
          else if (before !== undefined)
            setPlace({
              chapter: place.chapter - 1,
              step: before.steps.length - 1,
              run: place.run + 1,
            });
        },
        onSkip: () => toChapter(place.chapter + 1),
        onClose: () => end.current(),
      });
    };
    void show();
    return () => {
      abort.abort();
      hide?.();
    };
  }, [place, first, last, t]);

  return (
    <div className="stage" ref={root}>
      {children(place.run)}
    </div>
  );
}
