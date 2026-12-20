import { Suspense, lazy, useCallback, useRef, useState, type ReactNode } from 'react';

import { StageContext } from '../../app/stage';
import type { IpcApi } from '../../ipc/types';
import { CHAPTERS } from './script';
import { TourContext, type TourRequest } from './tour-context';

/** Only who takes the tour loads the example data and driver.js. */
const DemoTour = lazy(() => import('./DemoTour'));

/** The real app and, during the tour, the example in its place (REQ-004). */
export function TourStage({ api, children }: { api: IpcApi; children: ReactNode }) {
  const [chapters, setChapters] = useState<{ first: number; last: number } | null>(null);
  const before = useRef<HTMLElement | null>(null);
  const start = useCallback((request: TourRequest) => {
    before.current = document.activeElement as HTMLElement | null;
    const at = CHAPTERS.findIndex((chapter) => chapter.id === request);
    setChapters(at < 0 ? { first: 0, last: CHAPTERS.length - 1 } : { first: at, last: at });
  }, []);
  const end = useCallback(() => {
    setChapters(null);
    // Once the app is back in sight.
    requestAnimationFrame(() => before.current?.focus());
  }, []);
  return (
    <TourContext.Provider value={start}>
      <StageContext.Provider value={chapters === null ? 'live' : 'away'}>
        <div className="stage" hidden={chapters !== null}>
          {children}
        </div>
      </StageContext.Provider>
      {chapters !== null && (
        <Suspense fallback={null}>
          <DemoTour api={api} first={chapters.first} last={chapters.last} onEnd={end} />
        </Suspense>
      )}
    </TourContext.Provider>
  );
}
