import { createContext, useContext } from 'react';

/**
 * Which copy of the app a component is in. While the tour runs there are two: the real one, kept
 * mounted but out of sight (`away`) so nothing it holds is lost, and the `demo`, on example data.
 * Only the visible one listens to the window; only the real one dresses `<html>`.
 */
export type Stage = 'live' | 'away' | 'demo';

export const StageContext = createContext<Stage>('live');
export const useStage = (): Stage => useContext(StageContext);
