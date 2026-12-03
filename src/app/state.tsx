import { createContext, useCallback, useContext, useEffect, useMemo, useReducer } from 'react';
import type { ReactNode } from 'react';

import type { DriveDto, IpcApi } from '../ipc/types';

export type View = 'summary' | 'explorer' | 'cleanup';
export const VIEWS: readonly View[] = ['summary', 'explorer', 'cleanup'];

export type DrivesState =
  { status: 'loading' } | { status: 'ready'; drives: DriveDto[] } | { status: 'error' };

export interface AppState {
  view: View;
  /** Letra del disco elegido (`C`), o `null` si no hay ninguno. */
  drive: string | null;
  drives: DrivesState;
}

type Action =
  | { type: 'view'; view: View }
  | { type: 'drive'; letter: string }
  | { type: 'drives-loaded'; drives: DriveDto[] }
  | { type: 'drives-failed' };

export function reducer(state: AppState, action: Action): AppState {
  switch (action.type) {
    case 'view':
      return { ...state, view: action.view };
    case 'drive':
      return { ...state, drive: action.letter };
    case 'drives-loaded': {
      const keep = action.drives.some((d) => d.letter === state.drive);
      const first = action.drives[0]?.letter ?? null;
      return {
        ...state,
        drives: { status: 'ready', drives: action.drives },
        drive: keep ? state.drive : first,
      };
    }
    case 'drives-failed':
      return { ...state, drives: { status: 'error' } };
  }
}

export const INITIAL_STATE: AppState = {
  view: 'summary',
  drive: null,
  drives: { status: 'loading' },
};

interface AppContextValue {
  api: IpcApi;
  state: AppState;
  setView: (view: View) => void;
  selectDrive: (letter: string) => void;
}

const AppContext = createContext<AppContextValue | null>(null);

export function AppProvider({ api, children }: { api: IpcApi; children: ReactNode }) {
  const [state, dispatch] = useReducer(reducer, INITIAL_STATE);

  useEffect(() => {
    let cancelled = false;
    api.listDrives().then(
      (drives) => {
        if (!cancelled) dispatch({ type: 'drives-loaded', drives });
      },
      () => {
        if (!cancelled) dispatch({ type: 'drives-failed' });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [api]);

  const setView = useCallback((view: View) => dispatch({ type: 'view', view }), []);
  const selectDrive = useCallback((letter: string) => dispatch({ type: 'drive', letter }), []);
  const value = useMemo<AppContextValue>(
    () => ({ api, state, setView, selectDrive }),
    [api, state, setView, selectDrive],
  );
  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const ctx = useContext(AppContext);
  if (ctx === null) throw new Error('useApp fuera de AppProvider');
  return ctx;
}
