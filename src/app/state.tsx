import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
} from 'react';
import type { ReactNode } from 'react';

import { scanLiveOf, type ScanLive } from '../features/summary/scan-model';
import { isScanActive, useScan, type ScanControls } from '../features/summary/useScan';
import type {
  CleanedSinceDto,
  DriveDto,
  IpcApi,
  LoadedScanDto,
  SavedScanDto,
  Settings,
} from '../ipc/types';
import { removeFolderMaps } from './migrations';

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

/**
 * Escaneo guardado de una unidad cargado en memoria (REQ-083): se explora y da recomendaciones
 * estimadas, pero no se limpia nada sobre él (REQ-084).
 */
export interface ReadOnlyScan {
  letter: string;
  scanId: number;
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
   * Escaneo vivo de esta sesión que sigue en memoria. El motor guarda un solo árbol (REQ-041): al
   * terminar el escaneo de otra unidad o al cargar un escaneo guardado, esta entrada se va (su
   * escaneo sigue guardado en disco, REQ-080).
   */
  results: Readonly<Record<string, ScanStats>>;
  /** Último escaneo guardado en disco de cada unidad montada (REQ-083), por letra. */
  saved: Readonly<Record<string, SavedScanDto>>;
  /** Escaneo guardado cargado en memoria, o `null` si el árbol en memoria es uno vivo (o ninguno). */
  readOnly: ReadOnlyScan | null;
  /** Unidad cuyo escaneo guardado se está abriendo; todas las vistas lo enseñan. */
  loadingSaved: string | null;
  /** Unidad cuyo escaneo guardado no se pudo abrir en el último intento. */
  savedError: string | null;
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
  /**
   * Sube cada vez que el motor recalculó las recomendaciones del árbol en memoria porque cambiaron
   * las exclusiones (REQ-097): las vistas que las muestran las vuelven a pedir.
   */
  recommendationsRevision: number;
}

/** Candidatos limpiados (ids de `get_recommendations`) y espacio liberado desde un análisis. */
export interface CleanedSinceScan {
  scanId: number;
  ids: readonly number[];
  bytes: number;
  /** Bytes borrados por categoría, en el orden de la barra; falta hasta que responde el backend. */
  freed?: readonly number[];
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
  | { type: 'cleaned'; scanId: number; ids: readonly number[]; bytes: number }
  | { type: 'cleaned-known'; since: CleanedSinceDto }
  | { type: 'saved-listed'; scans: readonly SavedScanDto[] }
  | { type: 'saved-loading'; letter: string }
  | { type: 'saved-failed'; letter: string }
  | { type: 'saved-loaded'; letter: string; loaded: LoadedScanDto }
  | { type: 'saved-forgotten' }
  | { type: 'recommendations-changed'; scanId: number; ids: readonly (number | null)[] };

/** Lo que se reinicia al cambiar el análisis que se mira. */
const FRESH_SELECTION = {
  queued: [],
  focusCandidate: null,
  picked: null,
  reviewIds: null,
  cleaned: null,
} as const;

/**
 * Lleva los ids de candidatos al recálculo: `ids[viejo]` es el nuevo, `null` si salió de la lista
 * (quedó excluido). Lo que ya no está se quita.
 */
function remapIds(list: readonly number[], ids: readonly (number | null)[]): number[] {
  const out: number[] = [];
  for (const id of list) {
    const next = ids[id];
    if (next !== undefined && next !== null) out.push(next);
  }
  return out;
}

/** Id del árbol que el motor tiene en memoria según lo que sabe la interfaz, o `null`. */
export function memoryScanId(state: AppState): number | null {
  return state.readOnly?.scanId ?? Object.values(state.results)[0]?.scanId ?? null;
}

/**
 * Un escaneo guardado terminó de abrirse. Quien lo pidió quería explorarlo: si sigue en el Resumen de
 * esa unidad pasa a Explorar; si se fue a otra unidad o a otra vista, se queda donde está.
 */
export function reducer(state: AppState, action: Action): AppState {
  if (action.type !== 'saved-loaded') return reduce(state, action);
  const next = reduce(state, action);
  return {
    ...next,
    view: next.drive === action.letter && next.view === 'summary' ? 'explorer' : next.view,
    loadingSaved: next.loadingSaved === action.letter ? null : next.loadingSaved,
  };
}

function reduce(state: AppState, action: Action): AppState {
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
            scanId:
              state.results[action.letter]?.scanId ??
              (state.readOnly?.letter === action.letter ? state.readOnly.scanId : null),
            queued: [],
            focusCandidate: null,
            picked: null,
            reviewIds: null,
            scanStats: state.results[action.letter] ?? null,
            cleaned: null,
          };
    case 'drives-loaded': {
      // La unidad virtual de la nube no es un disco: no se analiza ni se limpia, y su caché local ya
      // sale en la unidad que la guarda.
      const drives = action.drives.filter((d) => d.cloud === undefined);
      const keep = drives.some((d) => d.letter === state.drive);
      const first = drives[0]?.letter ?? null;
      return {
        ...state,
        drives: { status: 'ready', drives },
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
      // El motor conserva un solo árbol: el resto de unidades (y un guardado cargado) sale de
      // memoria; su último escaneo sigue guardado en disco.
      const results: Record<string, ScanStats> = {
        [action.letter]: action.stats ?? {
          scanId: action.scanId,
          files: 0,
          elapsedMs: 0,
          finishedAtMs: 0,
        },
      };
      const base = {
        ...state,
        results,
        readOnly: null,
        // El análisis nuevo deja atrás el guardado que no se pudo abrir.
        savedError: state.savedError === action.letter ? null : state.savedError,
      };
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
        cleaned: {
          scanId: action.scanId,
          ids,
          bytes: (prev?.bytes ?? 0) + action.bytes,
          ...(prev?.freed === undefined ? {} : { freed: prev.freed }),
        },
        // Lo limpiado sale de la selección del Resumen.
        picked: state.picked === null ? null : state.picked.filter((id) => !ids.includes(id)),
        queued: state.queued.filter((id) => !ids.includes(id)),
      };
    }
    case 'cleaned-known': {
      // El registro de operaciones manda: también sabe lo que se limpió antes de cambiar de disco,
      // en otra sesión o en una tarea programada.
      const { since } = action;
      if (since.scan_id !== state.scanId) return state;
      // Sin nada apuntado vale lo que se limpió en esta vista: el registro pudo no escribirse.
      if (since.ids.length === 0 && since.bytes === 0) return state;
      const gone = new Set(since.ids);
      return {
        ...state,
        cleaned: {
          scanId: since.scan_id,
          ids: since.ids,
          bytes: since.bytes,
          freed: since.freed_by_category,
        },
        picked: state.picked === null ? null : state.picked.filter((id) => !gone.has(id)),
        queued: state.queued.filter((id) => !gone.has(id)),
      };
    }
    case 'saved-listed':
      return {
        ...state,
        saved: Object.fromEntries(action.scans.map((scan) => [scan.letter, scan])),
      };
    case 'saved-loading':
      return { ...state, loadingSaved: action.letter, savedError: null };
    case 'saved-failed':
      return {
        ...state,
        loadingSaved: state.loadingSaved === action.letter ? null : state.loadingSaved,
        savedError: action.letter,
      };
    case 'saved-loaded': {
      const { letter, loaded } = action;
      // El escaneo vivo de esa unidad ya estaba en memoria: se sigue usando, se puede limpiar.
      if (!loaded.read_only) {
        if (state.results[letter]?.scanId === loaded.scan_id) return state;
        const stats = {
          scanId: loaded.scan_id,
          files: 0,
          elapsedMs: 0,
          finishedAtMs: loaded.finished_at_ms,
        };
        return {
          ...state,
          results: { [letter]: stats },
          readOnly: null,
          ...(state.drive === letter
            ? { scanId: loaded.scan_id, scanStats: stats, ...FRESH_SELECTION }
            : {}),
        };
      }
      const readOnly = { letter, scanId: loaded.scan_id, finishedAtMs: loaded.finished_at_ms };
      if (state.readOnly?.scanId === loaded.scan_id) {
        return state.drive === letter && state.scanId !== loaded.scan_id
          ? { ...state, scanId: loaded.scan_id }
          : state;
      }
      return {
        ...state,
        results: {},
        readOnly,
        scanId: state.drive === letter ? loaded.scan_id : null,
        scanStats: null,
        ...FRESH_SELECTION,
      };
    }
    case 'saved-forgotten':
      if (state.readOnly === null) return state;
      return state.scanId === state.readOnly.scanId
        ? { ...state, readOnly: null, scanId: null, scanStats: null, ...FRESH_SELECTION }
        : { ...state, readOnly: null };
    case 'recommendations-changed': {
      const revision = state.recommendationsRevision + 1;
      // Los ids guardados son del análisis elegido: los de otro no se tocan.
      if (action.scanId !== state.scanId) return { ...state, recommendationsRevision: revision };
      const { ids } = action;
      const focus = state.focusCandidate === null ? null : (ids[state.focusCandidate] ?? null);
      return {
        ...state,
        recommendationsRevision: revision,
        queued: remapIds(state.queued, ids),
        focusCandidate: focus,
        picked: state.picked === null ? null : remapIds(state.picked, ids),
        reviewIds: state.reviewIds === null ? null : remapIds(state.reviewIds, ids),
        cleaned:
          state.cleaned === null || state.cleaned.scanId !== action.scanId
            ? state.cleaned
            : { ...state.cleaned, ids: remapIds(state.cleaned.ids, ids) },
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
  saved: {},
  readOnly: null,
  loadingSaved: null,
  savedError: null,
  scanStats: null,
  queued: [],
  focusCandidate: null,
  picked: null,
  reviewIds: null,
  cleaned: null,
  recommendationsRevision: 0,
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
  /** Vuelve a leer los escaneos guardados de cada unidad. */
  refreshSaved: () => void;
  /**
   * Abre el escaneo guardado de una unidad (REQ-083) para explorarlo. Mientras tanto
   * `state.loadingSaved` dice cuál, y `state.savedError` si no se pudo (p. ej. el fichero no pasó la
   * validación y se descartó).
   */
  loadSaved: (letter: string) => void;
  /** Los escaneos guardados se borraron (Ajustes): un guardado en memoria se fue con ellos. */
  forgetSaved: () => void;
}

const AppContext = createContext<AppContextValue | null>(null);

export function AppProvider({ api, children }: { api: IpcApi; children: ReactNode }) {
  const [state, dispatch] = useReducer(reducer, INITIAL_STATE, withSavedSizeMode);
  // Los escaneos guardados se leen al arrancar, cuando un escaneo termina de guardarse
  // (`scan://saved`, después de `scan://finished`) y tras borrarlos.
  const refreshSaved = useCallback(() => {
    try {
      api.listSavedScans().then(
        (scans) => dispatch({ type: 'saved-listed', scans }),
        () => undefined,
      );
    } catch {
      // Sin lista se muestra lo de siempre: sin escaneo guardado.
    }
  }, [api]);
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
  // El guardado va en segundo plano tras avisar del fin: la lista se pone al día cuando acaba.
  useEffect(() => {
    let alive = true;
    const unlisten: (() => void)[] = [];
    try {
      void api
        .onScanSaved(() => {
          if (alive) refreshSaved();
        })
        .then(
          (fn) => (alive ? unlisten.push(fn) : fn()),
          () => undefined,
        );
    } catch {
      // Sin el evento, la lista se relee al volver a arrancar.
    }
    return () => {
      alive = false;
      unlisten.forEach((fn) => fn());
    };
  }, [api, refreshSaved]);
  // REQ-097: con otras exclusiones el motor recalcula las recomendaciones sin volver a escanear y
  // sus ids cambian; lo marcado y lo ya limpiado se lleva a los ids nuevos.
  useEffect(() => {
    let alive = true;
    const unlisten: (() => void)[] = [];
    try {
      void api
        .onRecommendationsChanged((event) => {
          if (alive) {
            dispatch({ type: 'recommendations-changed', scanId: event.scan_id, ids: event.ids });
          }
        })
        .then(
          (fn) => (alive ? unlisten.push(fn) : fn()),
          () => undefined,
        );
    } catch {
      // Sin el evento, las vistas releen la lista al volver a mostrarse.
    }
    return () => {
      alive = false;
      unlisten.forEach((fn) => fn());
    };
  }, [api]);
  // Lo ya limpiado desde el análisis que se mira: se pregunta al elegirlo, al terminar una limpieza
  // y cuando cambian los ids de las recomendaciones.
  const [cleanups, setCleanups] = useState(0);
  const { scanId: shownScan, recommendationsRevision } = state;
  useEffect(() => {
    if (shownScan === null) return undefined;
    let alive = true;
    try {
      api.getCleanedSince(shownScan).then(
        (since) => {
          if (alive) dispatch({ type: 'cleaned-known', since });
        },
        () => undefined,
      );
    } catch {
      // Sin respuesta vale lo que se limpió en esta vista.
    }
    return () => {
      alive = false;
    };
  }, [api, shownScan, recommendationsRevision, cleanups]);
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

  // La 0.2.1 guardaba un mapa de carpetas en el almacenamiento local; el escaneo guardado lo
  // sustituye (REQ-085) y se borra al arrancar.
  useEffect(() => {
    removeFolderMaps();
    refreshSaved();
  }, [refreshSaved]);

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
      setCleanups((n) => n + 1);
      refreshDrives();
      refreshSaved();
    },
    [refreshDrives, refreshSaved],
  );
  const openingSaved = useRef<Promise<void>>(Promise.resolve());
  const loadSaved = useCallback(
    (letter: string) => {
      dispatch({ type: 'saved-loading', letter });
      // El motor abre uno a la vez: el de otra unidad espera su turno.
      openingSaved.current = openingSaved.current.then(async () => {
        try {
          const loaded = await api.loadSavedScan(letter);
          dispatch({ type: 'saved-loaded', letter, loaded });
        } catch {
          // Un fichero que no pasó la validación ya no está: la lista se pone al día.
          dispatch({ type: 'saved-failed', letter });
          refreshSaved();
        }
      });
    },
    [api, refreshSaved],
  );
  const forgetSaved = useCallback(() => {
    dispatch({ type: 'saved-forgotten' });
    refreshSaved();
  }, [refreshSaved]);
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
      refreshSaved,
      loadSaved,
      forgetSaved,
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
      refreshSaved,
      loadSaved,
      forgetSaved,
    ],
  );
  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const ctx = useContext(AppContext);
  if (ctx === null) throw new Error('useApp fuera de AppProvider');
  return ctx;
}
