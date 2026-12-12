import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useReducer,
  useState,
} from 'react';
import type { ReactNode } from 'react';

import { scanLiveOf, type ScanLive } from '../features/summary/scan-model';
import { isScanActive, useScan, type ScanControls } from '../features/summary/useScan';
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

/** Datos del último análisis terminado (del evento `scan://finished`); faltan si no se conocen. */
export interface ScanStats {
  scanId: number;
  files: number;
  elapsedMs: number;
  finishedAtMs: number;
}

export interface AppState {
  view: View;
  /** Letra del disco elegido (`C`), o `null` si no hay ninguno. */
  drive: string | null;
  drives: DrivesState;
  sizeMode: SizeMode;
  theme: ThemeChoice;
  /** Id del último escaneo completado de la unidad elegida, o `null` si no hay. */
  scanId: number | null;
  /**
   * Último escaneo terminado de cada unidad que aún tiene resultado. El motor guarda un solo árbol
   * (REQ-041, memoria): al terminar bien el escaneo de otra unidad, esta entrada pasa a `discarded`.
   */
  results: Readonly<Record<string, ScanStats>>;
  /** Unidades cuyo resultado se descartó, con la letra de la unidad cuyo escaneo lo sustituyó. */
  discarded: Readonly<Record<string, string>>;
  /** Archivos, duración y hora del último análisis, para la cabecera del Resumen. */
  scanStats: ScanStats | null;
  /** Candidatos que el usuario añadió a la limpieza desde Explorar (se suman a la selección). */
  queued: readonly number[];
  /** Candidato que Limpieza debe mostrar desplegado al entrar; `null` si ninguno. */
  focusCandidate: number | null;
  /** Recomendaciones que el usuario marcó en el Resumen; `null` si no ha tocado nada (vale la preselección). */
  picked: readonly number[] | null;
  /** Selección del Resumen que Limpieza debe abrir directamente en la revisión; `null` si ninguna. */
  reviewIds: readonly number[] | null;
  /**
   * Lo que ya se limpió sobre el último análisis de la unidad elegida: esos candidatos dejan de
   * ofrecerse y el Resumen avisa de que el reparto es de antes de limpiar. `null` si nada.
   */
  cleaned: CleanedSinceScan | null;
}

/** Candidatos limpiados (ids de `get_recommendations`) y espacio liberado desde un análisis. */
export interface CleanedSinceScan {
  scanId: number;
  ids: readonly number[];
  bytes: number;
}

type Action =
  | { type: 'view'; view: View }
  | { type: 'drive'; letter: string }
  | { type: 'drives-loaded'; drives: DriveDto[] }
  | { type: 'drives-failed' }
  | { type: 'scan-done'; letter: string; scanId: number; stats?: ScanStats }
  | { type: 'size-mode'; mode: SizeMode }
  | { type: 'theme'; theme: ThemeChoice }
  | { type: 'queue-candidate'; id: number }
  | { type: 'focus-handled' }
  | { type: 'pick'; ids: readonly number[] }
  | { type: 'review-selection'; ids: readonly number[] }
  | { type: 'review-handled' }
  | { type: 'cleaned'; scanId: number; ids: readonly number[]; bytes: number };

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
            scanId: state.results[action.letter]?.scanId ?? null,
            queued: [],
            focusCandidate: null,
            picked: null,
            reviewIds: null,
            scanStats: state.results[action.letter] ?? null,
            cleaned: null,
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
        picked: keep ? state.picked : null,
        reviewIds: keep ? state.reviewIds : null,
        scanStats: keep ? state.scanStats : null,
        cleaned: keep ? state.cleaned : null,
      };
    }
    case 'drives-failed':
      return { ...state, drives: { status: 'error' } };
    case 'scan-done': {
      // El motor conserva un solo árbol: el resto de unidades pierde su resultado.
      const discarded: Record<string, string> = { ...state.discarded };
      for (const letter of Object.keys(state.results)) {
        if (letter !== action.letter) discarded[letter] = action.letter;
      }
      delete discarded[action.letter];
      const results: Record<string, ScanStats> = {
        [action.letter]: action.stats ?? {
          scanId: action.scanId,
          files: 0,
          elapsedMs: 0,
          finishedAtMs: 0,
        },
      };
      const base = { ...state, results, discarded };
      if (action.letter !== state.drive) {
        return state.scanId === null
          ? base
          : {
              ...base,
              scanId: null,
              scanStats: null,
              queued: [],
              focusCandidate: null,
              picked: null,
              reviewIds: null,
              cleaned: null,
            };
      }
      return action.scanId === state.scanId
        ? { ...base, scanStats: action.stats ?? state.scanStats }
        : {
            ...base,
            scanId: action.scanId,
            scanStats: action.stats ?? null,
            queued: [],
            focusCandidate: null,
            picked: null,
            reviewIds: null,
            cleaned: null,
          };
    }
    case 'cleaned': {
      if (action.scanId !== state.scanId || action.ids.length === 0) return state;
      const prev = state.cleaned?.scanId === action.scanId ? state.cleaned : null;
      const ids = [...new Set([...(prev?.ids ?? []), ...action.ids])];
      return {
        ...state,
        cleaned: { scanId: action.scanId, ids, bytes: (prev?.bytes ?? 0) + action.bytes },
        // Lo limpiado sale de la selección del Resumen.
        picked: state.picked === null ? null : state.picked.filter((id) => !ids.includes(id)),
        queued: state.queued.filter((id) => !ids.includes(id)),
      };
    }
    case 'pick':
      return { ...state, picked: action.ids };
    case 'review-selection':
      return { ...state, view: 'cleanup', picked: action.ids, reviewIds: action.ids };
    case 'review-handled':
      return state.reviewIds === null ? state : { ...state, reviewIds: null };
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
  results: {},
  discarded: {},
  scanStats: null,
  queued: [],
  focusCandidate: null,
  picked: null,
  reviewIds: null,
  cleaned: null,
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
  setScanId: (letter: string, scanId: number, stats?: ScanStats) => void;
  /** Escaneo de la sesión (una unidad a la vez); sigue aunque se cambie de unidad o de vista. */
  scan: ScanControls;
  /** Unidad, porcentaje y tiempo del escaneo en curso para el riel, o `null` si no hay. */
  scanLive: ScanLive | null;
  /** Explorar añade un candidato a la limpieza: queda marcado y se abre Limpieza con su fila visible. */
  queueCandidate: (id: number) => void;
  /** Limpieza ya mostró la fila pedida. */
  focusHandled: () => void;
  /** El Resumen guarda lo que el usuario marcó. */
  setPicked: (ids: readonly number[]) => void;
  /** «Revisar limpieza» desde el Resumen: abre la revisión con esta selección. */
  reviewSelection: (ids: readonly number[]) => void;
  /** Limpieza ya abrió la revisión pedida. */
  reviewHandled: () => void;
  /** Una limpieza real terminó: se apartan los candidatos limpiados y se relee el espacio libre. */
  markCleaned: (scanId: number, ids: readonly number[], bytes: number) => void;
  /** Vuelve a pedir la lista de discos (espacio libre al día) sin perder la unidad elegida. */
  refreshDrives: () => void;
}

const AppContext = createContext<AppContextValue | null>(null);

export function AppProvider({ api, children }: { api: IpcApi; children: ReactNode }) {
  const [state, dispatch] = useReducer(reducer, INITIAL_STATE, withSavedSizeMode);
  // El resultado se guarda a nombre de la unidad escaneada, se mire la que se mire.
  const scan = useScan(
    api,
    useCallback((letter, event) => {
      dispatch({
        type: 'scan-done',
        letter,
        scanId: event.scan_id,
        stats: {
          scanId: event.scan_id,
          files: event.files,
          elapsedMs: event.elapsed_ms,
          finishedAtMs: event.finished_at_ms,
        },
      });
    }, []),
  );
  const active = isScanActive(scan.state);
  // Reloj propio del frontend: avanza cada segundo aunque el backend no mande progreso.
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return undefined;
    // `now` viejo da un tiempo negativo (se recorta a 0) hasta el primer pulso.
    const first = setTimeout(() => setNow(Date.now()), 0);
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => {
      clearTimeout(first);
      clearInterval(timer);
    };
  }, [active]);
  const scanDrive =
    state.drives.status === 'ready'
      ? state.drives.drives.find((d) => d.letter === scan.letter)
      : undefined;
  const scanLive = useMemo<ScanLive | null>(() => {
    const st = scan.state;
    if (scan.letter === null || scanDrive === undefined) return null;
    if (st.status === 'starting')
      return {
        letter: scan.letter,
        percent: 0,
        indeterminate: true,
        elapsedMs: Math.max(0, now - st.startedAt),
      };
    if (st.status !== 'scanning') return null;
    const elapsedMs = Math.max(0, now - st.startedAt);
    return st.progress === null
      ? { letter: scan.letter, percent: 0, indeterminate: true, elapsedMs }
      : { ...scanLiveOf(scan.letter, scanDrive, st.progress), elapsedMs };
  }, [scan.state, scan.letter, scanDrive, now]);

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

  // Releer los discos no tapa la lista que ya se ve si falla: el espacio libre se queda como estaba.
  const refreshDrives = useCallback(() => {
    api.listDrives().then(
      (drives) => dispatch({ type: 'drives-loaded', drives }),
      () => undefined,
    );
  }, [api]);

  // El espacio libre cambia también fuera de la app: al volver a la ventana se relee.
  useEffect(() => {
    const onFocus = () => refreshDrives();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [refreshDrives]);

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
  const setScanId = useCallback(
    (letter: string, scanId: number, stats?: ScanStats) =>
      dispatch({ type: 'scan-done', letter, scanId, stats }),
    [],
  );
  const setPicked = useCallback((ids: readonly number[]) => dispatch({ type: 'pick', ids }), []);
  const reviewSelection = useCallback(
    (ids: readonly number[]) => dispatch({ type: 'review-selection', ids }),
    [],
  );
  const reviewHandled = useCallback(() => dispatch({ type: 'review-handled' }), []);
  const markCleaned = useCallback(
    (scanId: number, ids: readonly number[], bytes: number) => {
      dispatch({ type: 'cleaned', scanId, ids, bytes });
      refreshDrives();
    },
    [refreshDrives],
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
      scan,
      scanLive,
      queueCandidate,
      focusHandled,
      setPicked,
      reviewSelection,
      reviewHandled,
      markCleaned,
      refreshDrives,
    }),
    [
      api,
      state,
      scan,
      scanLive,
      setView,
      selectDrive,
      setSizeMode,
      setTheme,
      setScanId,
      queueCandidate,
      focusHandled,
      setPicked,
      reviewSelection,
      reviewHandled,
      markCleaned,
      refreshDrives,
    ],
  );
  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const ctx = useContext(AppContext);
  if (ctx === null) throw new Error('useApp fuera de AppProvider');
  return ctx;
}
