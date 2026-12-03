import { createContext, useCallback, useContext, useEffect, useMemo, useReducer } from 'react';
import type { ReactNode } from 'react';

import type { ScanLive } from '../features/summary/scan-model';
import type { DriveDto, IpcApi, Settings } from '../ipc/types';

export type View = 'summary' | 'explorer' | 'cleanup' | 'history' | 'settings';
export const VIEWS: readonly View[] = ['summary', 'explorer', 'cleanup', 'history', 'settings'];

/** Tamaño que usan totales y barras: en disco (por defecto) o lógico (REQ-007). */
export type SizeMode = 'disk' | 'logical';

/** Tema elegido: seguir a Windows (por defecto) o forzar claro u oscuro (REQ-017). */
export type ThemeChoice = Settings['theme'];
export const SIZE_MODE_KEY = 'spacewise.sizeMode';

export type DrivesState =
  { status: 'loading' } | { status: 'ready'; drives: DriveDto[] } | { status: 'error' };

export interface AppState {
  view: View;
  /** Letra del disco elegido (`C`), o `null` si no hay ninguno. */
  drive: string | null;
  drives: DrivesState;
  sizeMode: SizeMode;
  theme: ThemeChoice;
  /** Id del último escaneo completado de la unidad elegida, o `null` si no hay. */
  scanId: number | null;
  /** Escaneo en curso (unidad, porcentaje y tiempo) para el riel, o `null` si no hay. */
  scanLive: ScanLive | null;
  /** Candidatos que el usuario añadió a la limpieza desde Explorar (se suman a la selección). */
  queued: readonly number[];
  /** Candidato que Limpieza debe mostrar desplegado al entrar; `null` si ninguno. */
  focusCandidate: number | null;
}

type Action =
  | { type: 'view'; view: View }
  | { type: 'drive'; letter: string }
  | { type: 'drives-loaded'; drives: DriveDto[] }
  | { type: 'drives-failed' }
  | { type: 'scan-done'; scanId: number }
  | { type: 'scan-live'; live: ScanLive | null }
  | { type: 'size-mode'; mode: SizeMode }
  | { type: 'theme'; theme: ThemeChoice }
  | { type: 'queue-candidate'; id: number }
  | { type: 'focus-handled' };

export function reducer(state: AppState, action: Action): AppState {
  switch (action.type) {
    case 'view':
      return { ...state, view: action.view };
    case 'drive':
      // Pulsar un disco del riel lleva siempre a su Resumen, también desde Ajustes y aunque sea el ya elegido.
      return action.letter === state.drive
        ? state.view === 'summary'
          ? state
          : { ...state, view: 'summary' }
        : {
            ...state,
            view: 'summary',
            drive: action.letter,
            scanId: null,
            queued: [],
            focusCandidate: null,
          };
    case 'drives-loaded': {
      const keep = action.drives.some((d) => d.letter === state.drive);
      const first = action.drives[0]?.letter ?? null;
      return {
        ...state,
        drives: { status: 'ready', drives: action.drives },
        drive: keep ? state.drive : first,
        scanId: keep ? state.scanId : null,
        queued: keep ? state.queued : [],
        focusCandidate: keep ? state.focusCandidate : null,
      };
    }
    case 'drives-failed':
      return { ...state, drives: { status: 'error' } };
    case 'scan-done':
      return action.scanId === state.scanId
        ? state
        : { ...state, scanId: action.scanId, queued: [], focusCandidate: null };
    case 'scan-live':
      return { ...state, scanLive: action.live };
    case 'queue-candidate':
      return {
        ...state,
        view: 'cleanup',
        queued: state.queued.includes(action.id) ? state.queued : [...state.queued, action.id],
        focusCandidate: action.id,
      };
    case 'focus-handled':
      return state.focusCandidate === null ? state : { ...state, focusCandidate: null };
    case 'size-mode':
      return { ...state, sizeMode: action.mode };
    case 'theme':
      return state.theme === action.theme ? state : { ...state, theme: action.theme };
  }
}

export const INITIAL_STATE: AppState = {
  view: 'summary',
  drive: null,
  drives: { status: 'loading' },
  sizeMode: 'disk',
  theme: 'system',
  scanId: null,
  scanLive: null,
  queued: [],
  focusCandidate: null,
};

function withSavedSizeMode(initial: AppState): AppState {
  try {
    const saved = window.localStorage.getItem(SIZE_MODE_KEY);
    if (saved === 'disk' || saved === 'logical') return { ...initial, sizeMode: saved };
  } catch {
    // Sin almacenamiento: se queda el tamaño en disco.
  }
  return initial;
}

interface AppContextValue {
  api: IpcApi;
  state: AppState;
  setView: (view: View) => void;
  selectDrive: (letter: string) => void;
  setSizeMode: (mode: SizeMode) => void;
  /** Cambia el tema al momento; Ajustes lo guarda en el backend. */
  setTheme: (theme: ThemeChoice) => void;
  /** Un escaneo de la unidad elegida terminó bien: lo usan explorador, limpieza y programación. */
  setScanId: (scanId: number) => void;
  /** El resumen publica el avance del escaneo en curso (o `null` al terminar) para el riel. */
  setScanLive: (live: ScanLive | null) => void;
  /** Explorar añade un candidato a la limpieza: queda marcado y se abre Limpieza con su fila visible. */
  queueCandidate: (id: number) => void;
  /** Limpieza ya mostró la fila pedida. */
  focusHandled: () => void;
}

const AppContext = createContext<AppContextValue | null>(null);

export function AppProvider({ api, children }: { api: IpcApi; children: ReactNode }) {
  const [state, dispatch] = useReducer(reducer, INITIAL_STATE, withSavedSizeMode);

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

  // El tema vive en los ajustes del backend: se lee al arrancar y se aplica sin esperar a Ajustes.
  useEffect(() => {
    let cancelled = false;
    try {
      void api.getSettings().then(
        (dto) => {
          if (!cancelled) dispatch({ type: 'theme', theme: dto.settings.theme });
        },
        () => undefined,
      );
    } catch {
      // Sin ajustes legibles se queda el tema de Windows.
    }
    return () => {
      cancelled = true;
    };
  }, [api]);

  const setTheme = useCallback((theme: ThemeChoice) => dispatch({ type: 'theme', theme }), []);
  const setView = useCallback((view: View) => dispatch({ type: 'view', view }), []);
  const selectDrive = useCallback((letter: string) => dispatch({ type: 'drive', letter }), []);
  const setScanId = useCallback((scanId: number) => dispatch({ type: 'scan-done', scanId }), []);
  const setScanLive = useCallback(
    (live: ScanLive | null) => dispatch({ type: 'scan-live', live }),
    [],
  );
  const queueCandidate = useCallback((id: number) => dispatch({ type: 'queue-candidate', id }), []);
  const focusHandled = useCallback(() => dispatch({ type: 'focus-handled' }), []);
  const setSizeMode = useCallback((mode: SizeMode) => {
    dispatch({ type: 'size-mode', mode });
    try {
      window.localStorage.setItem(SIZE_MODE_KEY, mode);
    } catch {
      // Se aplica igual en esta sesión.
    }
  }, []);
  const value = useMemo<AppContextValue>(
    () => ({
      api,
      state,
      setView,
      selectDrive,
      setSizeMode,
      setTheme,
      setScanId,
      setScanLive,
      queueCandidate,
      focusHandled,
    }),
    [
      api,
      state,
      setView,
      selectDrive,
      setSizeMode,
      setTheme,
      setScanId,
      setScanLive,
      queueCandidate,
      focusHandled,
    ],
  );
  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const ctx = useContext(AppContext);
  if (ctx === null) throw new Error('useApp fuera de AppProvider');
  return ctx;
}
