import { createContext, useContext } from 'react';

import { useApp } from '../../app/state';
import { isScanActive } from '../summary/useScan';
import type { ChapterId } from './script';

export type TourRequest = ChapterId | 'all';

export const TourContext = createContext<(request: TourRequest) => void>(() => undefined);

/** `blocked`: a scan or a cleanup is running, and the tour would hide how it is going. */
export function useTour(): { start: (request: TourRequest) => void; blocked: boolean } {
  const start = useContext(TourContext);
  const { state, scan, cloudScan } = useApp();
  const cleaning =
    (state.run !== null && state.run.report === null) ||
    state.emptying !== null ||
    state.duplicatesBusy;
  return {
    start,
    blocked: cleaning || isScanActive(scan.state) || isScanActive(cloudScan.state),
  };
}
