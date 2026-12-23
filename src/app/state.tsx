import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
} from 'react';
import type { ReactNode } from 'react';

import { useProfile, type Profile } from '../lib/profile-storage';
import { progressId, withOutput } from '../features/cleanup/session';
import type {
  BinOutcome,
  CleanupNotice,
  CleanupPlan,
  CleanupRun,
} from '../features/cleanup/session';
import {
  useCleanup,
  type CleanupAction,
  type CleanupActions,
} from '../features/cleanup/useCleanup';
import { scanLiveOf, type ScanLive } from '../features/summary/scan-model';
import {
  isScanActive,
  useScan,
  type ScanControls,
  type StartScan,
} from '../features/summary/useScan';
import type {
  CleanedSinceDto,
  DriveDto,
  IpcApi,
  LoadedScanDto,
  RecycleBinDto,
  SavedScanDto,
  Settings,
} from '../ipc/types';
import { removeFolderMaps } from './migrations';

export type View =
  'summary' | 'explorer' | 'cleanup' | 'duplicates' | 'history' | 'settings' | 'about';
export const VIEWS: readonly View[] = [
  'summary',
  'explorer',
  'cleanup',
  'duplicates',
  'history',
  'settings',
  'about',
];

/** Lo que es de la app y no de un disco. */
export const APP_VIEWS: ReadonlySet<View> = new Set<View>(['settings', 'about']);

/** Tamaño que usan totales y barras: en disco (por defecto) o lógico (REQ-007). */
export type SizeMode = 'disk' | 'logical';

/** Tema elegido: seguir a Windows (por defecto) o forzar claro u oscuro (REQ-017). */
export type ThemeChoice = Settings['theme'];
export type AccentChoice = Settings['accent'];
export const SIZE_MODE_KEY = 'spacewise.sizeMode';

export type DrivesState =
  { status: 'loading' } | { status: 'ready'; drives: DriveDto[] } | { status: 'error' };

/** Datos del último análisis terminado (del evento `scan://finished`); faltan si no se conocen. */
export interface ScanStats {
  scanId: number;
  files: number;
  elapsedMs: number;
  finishedAtMs: number;
  /** Leído con permisos de administrador: repetirlo así no enseñaría nada más. */
  elevated?: boolean;
  /** Espacio usado del disco al terminar: con él se compara el mapa, y no con el de ahora. */
  usedBytes?: number;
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
  /** Unidades virtuales de la nube: van aparte, no son discos (REQ-028). */
  clouds: readonly DriveDto[];
  /** Unidad de la nube que se está mirando, o `null` si se mira un disco. `drive` no cambia. */
  cloud: string | null;
  /** Mapa de la unidad de la nube: solo se mira, y el análisis del disco sigue aparte (REQ-029). */
  cloudMap: { letter: string; scanId: number } | null;
  sizeMode: SizeMode;
  theme: ThemeChoice;
  accent: AccentChoice;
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
  /** Lo marcado en Limpieza; `null` si no se ha tocado nada (vale la preselección). */
  picked: readonly number[] | null;
  /** Plan preparado que se está confirmando, del análisis que se mira; `null` si se está eligiendo. */
  plan: CleanupPlan | null;
  /** Se está preparando el plan. */
  preparing: boolean;
  /** Lo último que hay que decir de la limpieza; `null` si nada. */
  notice: CleanupNotice | null;
  /** Limpieza en marcha o su resultado, del disco que sea: sigue a la vista hasta que se cierra. */
  run: CleanupRun | null;
  /** Lo que hay en la Papelera de cada disco; `null` si no tiene o no se pudo leer. */
  bins: Readonly<Record<string, RecycleBinDto | null>>;
  /** Disco cuya Papelera se está vaciando. */
  emptying: string | null;
  /** Duplicates are being searched or sent to the Recycle Bin. */
  duplicatesBusy: boolean;
  /** Discos analizados en esta sesión: al volver a uno se recupera su análisis (0.4.2). */
  analyzed: readonly string[];
  /** Cómo acabó el último vaciado. */
  binOutcome: BinOutcome | null;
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
  | { type: 'duplicates-busy'; busy: boolean }
  | CleanupAction
  | { type: 'view'; view: View }
  | { type: 'drive'; letter: string }
  | { type: 'cloud'; letter: string }
  | { type: 'cloud-mapped'; letter: string; scanId: number }
  | { type: 'drives-loaded'; drives: DriveDto[] }
  | { type: 'drives-failed' }
  /** El motor ya no tiene ese análisis en memoria. */
  | { type: 'scan-gone'; scanId: number }
  | { type: 'scan-done'; letter: string; scanId: number; stats?: ScanStats }
  | { type: 'size-mode'; mode: SizeMode }
  | { type: 'theme'; theme: ThemeChoice }
  | { type: 'accent'; accent: AccentChoice }
  | { type: 'queue-candidate'; id: number }
  | { type: 'focus-handled' }
  | { type: 'pick'; ids: readonly number[] }
  | { type: 'cleaned'; scanId: number; ids: readonly number[]; bytes: number }
  | { type: 'cleaned-known'; since: CleanedSinceDto }
  | { type: 'saved-listed'; scans: readonly SavedScanDto[] }
  | { type: 'saved-loading'; letter: string }
  | { type: 'saved-failed'; letter: string }
  /** `stay`: se recuperó al volver al disco, no para explorarlo; la vista no cambia. */
  | { type: 'saved-loaded'; letter: string; loaded: LoadedScanDto; stay?: boolean }
  | { type: 'saved-forgotten' }
  | { type: 'recommendations-changed'; scanId: number; ids: readonly (number | null)[] };

/** Lo que se reinicia al cambiar el análisis que se mira. */
const FRESH_SELECTION = {
  queued: [],
  focusCandidate: null,
  picked: null,
  plan: null,
  preparing: false,
  cleaned: null,
} as const;

/** El análisis o la lista cambiaron con un plan abierto: se vuelve a elegir y se dice (REQ-001). */
function planLost(state: AppState): CleanupNotice | null {
  return state.plan !== null || state.preparing ? { kind: 'changed' } : state.notice;
}

/**
 * Letters that no longer hold what they held: gone, or another capacity or label (REQ-037). The free
 * space changes on its own and does not count.
 */
function replacedLetters(state: AppState, drives: readonly DriveDto[]): Set<string> {
  if (state.drives.status !== 'ready') return new Set();
  return new Set(
    state.drives.drives
      .filter(
        (old) =>
          !drives.some(
            (d) =>
              d.letter === old.letter &&
              d.total_bytes === old.total_bytes &&
              d.label === old.label,
          ),
      )
      .map((old) => old.letter),
  );
}

/** What was noted by letter, without the replaced ones: it was another volume's (REQ-037). */
function dropLetters(state: AppState, lost: ReadonlySet<string>): AppState {
  if (lost.size === 0) return state;
  const without = <T,>(byLetter: Readonly<Record<string, T>>) =>
    Object.fromEntries(Object.entries(byLetter).filter(([letter]) => !lost.has(letter)));
  const base = {
    ...state,
    results: without(state.results),
    saved: without(state.saved),
    analyzed: state.analyzed.filter((letter) => !lost.has(letter)),
    readOnly: state.readOnly !== null && lost.has(state.readOnly.letter) ? null : state.readOnly,
  };
  return state.drive !== null && lost.has(state.drive)
    ? { ...base, scanId: null, scanStats: null, ...FRESH_SELECTION, notice: planLost(state) }
    : base;
}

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

/** Id del análisis en memoria del disco elegido según lo que sabe la interfaz, o `null`. */
export function memoryScanId(state: AppState): number | null {
  if (state.drive === null) return null;
  return state.readOnly?.letter === state.drive
    ? state.readOnly.scanId
    : (state.results[state.drive]?.scanId ?? null);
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
    view:
      action.stay !== true &&
      next.drive === action.letter &&
      next.view === 'summary' &&
      next.cloud === null
        ? 'explorer'
        : next.view,
    loadingSaved: next.loadingSaved === action.letter ? null : next.loadingSaved,
  };
}

function reduce(state: AppState, action: Action): AppState {
  switch (action.type) {
    case 'view':
      return { ...state, view: action.view, cloud: null };
    case 'cloud':
      return { ...state, cloud: action.letter };
    case 'cloud-mapped':
      return { ...state, cloudMap: { letter: action.letter, scanId: action.scanId } };
    case 'drive':
      // Elegir un disco conserva la vista, también si ya era el elegido (0.4.2): al alternar entre
      // dos, un clic de más no debe sacar de Limpieza. Solo desde Ajustes, que no es de ningún
      // disco, el ya elegido lleva a su Resumen.
      return action.letter === state.drive
        ? state.cloud === null && !APP_VIEWS.has(state.view)
          ? state
          : { ...state, view: APP_VIEWS.has(state.view) ? 'summary' : state.view, cloud: null }
        : {
            ...state,
            cloud: null,
            drive: action.letter,
            scanId:
              state.results[action.letter]?.scanId ??
              (state.readOnly?.letter === action.letter ? state.readOnly.scanId : null),
            scanStats: state.results[action.letter] ?? null,
            ...FRESH_SELECTION,
            notice: null,
          };
    case 'drives-loaded': {
      // La unidad virtual de la nube no es un disco: no se analiza ni se limpia, y su caché local ya
      // sale en la unidad que la guarda.
      const drives = action.drives.filter((d) => d.cloud === undefined);
      const clouds = action.drives.filter((d) => d.cloud !== undefined);
      const keep = drives.some((d) => d.letter === state.drive);
      const first = drives[0]?.letter ?? null;
      const kept = dropLetters(state, replacedLetters(state, drives));
      return {
        ...kept,
        drives: { status: 'ready', drives },
        clouds,
        cloud: clouds.some((d) => d.letter === state.cloud) ? state.cloud : null,
        drive: keep ? state.drive : first,
        ...(keep ? {} : { scanId: null, scanStats: null, ...FRESH_SELECTION, notice: null }),
      };
    }
    case 'drives-failed':
      return { ...state, drives: { status: 'error' } };
    case 'scan-done': {
      // Cada disco conserva su análisis (0.4.2). Si el motor soltó alguno por memoria, `scan-gone`
      // lo quita y se vuelve a abrir el guardado.
      const scanned =
        state.drives.status === 'ready'
          ? state.drives.drives.find((d) => d.letter === action.letter)
          : undefined;
      const before = state.results[action.letter];
      const results: Record<string, ScanStats> = {
        ...state.results,
        [action.letter]: {
          ...(action.stats ?? {
            scanId: action.scanId,
            files: 0,
            elapsedMs: 0,
            finishedAtMs: 0,
          }),
          ...(before?.scanId === action.scanId
            ? { usedBytes: before.usedBytes }
            : scanned !== undefined && {
                usedBytes: scanned.total_bytes - scanned.free_bytes,
              }),
        },
      };
      const stats = results[action.letter]!;
      const base = {
        ...state,
        results,
        analyzed: state.analyzed.includes(action.letter)
          ? state.analyzed
          : [...state.analyzed, action.letter],
        readOnly: state.readOnly?.letter === action.letter ? null : state.readOnly,
        // El análisis nuevo deja atrás el guardado que no se pudo abrir.
        savedError: state.savedError === action.letter ? null : state.savedError,
      };
      if (action.letter !== state.drive) return base;
      return action.scanId === state.scanId
        ? { ...base, scanStats: action.stats === undefined ? state.scanStats : stats }
        : {
            ...base,
            scanId: action.scanId,
            scanStats: action.stats === undefined ? null : stats,
            ...FRESH_SELECTION,
            notice: planLost(state),
          };
    }
    case 'scan-gone': {
      const results = Object.fromEntries(
        Object.entries(state.results).filter(([, stats]) => stats.scanId !== action.scanId),
      );
      const readOnly = state.readOnly?.scanId === action.scanId ? null : state.readOnly;
      return state.scanId === action.scanId
        ? {
            ...state,
            results,
            readOnly,
            scanId: null,
            scanStats: null,
            ...FRESH_SELECTION,
            notice: planLost(state),
          }
        : { ...state, results, readOnly };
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
          elevated: loaded.elevated,
        };
        return {
          ...state,
          results: { ...state.results, [letter]: stats },
          readOnly: state.readOnly?.letter === letter ? null : state.readOnly,
          ...(state.drive === letter
            ? {
                scanId: loaded.scan_id,
                scanStats: stats,
                ...FRESH_SELECTION,
                notice: planLost(state),
              }
            : {}),
        };
      }
      const readOnly = { letter, scanId: loaded.scan_id, finishedAtMs: loaded.finished_at_ms };
      if (state.readOnly?.scanId === loaded.scan_id) {
        return state.drive === letter && state.scanId !== loaded.scan_id
          ? { ...state, scanId: loaded.scan_id }
          : state;
      }
      const results = Object.fromEntries(
        Object.entries(state.results).filter(([other]) => other !== letter),
      );
      // Se abrió mientras se miraba otro disco: lo que se ve no cambia.
      if (state.drive !== letter) {
        const shown = state.scanId !== null && state.scanId === state.readOnly?.scanId;
        return shown ? state : { ...state, results, readOnly };
      }
      return {
        ...state,
        results,
        readOnly,
        scanId: loaded.scan_id,
        scanStats: null,
        ...FRESH_SELECTION,
        notice: planLost(state),
      };
    }
    case 'saved-forgotten':
      if (state.readOnly === null) return state;
      return state.scanId === state.readOnly.scanId
        ? {
            ...state,
            readOnly: null,
            scanId: null,
            scanStats: null,
            ...FRESH_SELECTION,
            notice: planLost(state),
          }
        : { ...state, readOnly: null };
    case 'recommendations-changed': {
      const revision = state.recommendationsRevision + 1;
      // Los ids guardados son del análisis elegido: los de otro no se tocan.
      if (action.scanId !== state.scanId) {
        return {
          ...state,
          recommendationsRevision: revision,
          plan: state.plan?.scanId === action.scanId ? null : state.plan,
        };
      }
      const { ids } = action;
      const focus = state.focusCandidate === null ? null : (ids[state.focusCandidate] ?? null);
      return {
        ...state,
        recommendationsRevision: revision,
        queued: remapIds(state.queued, ids),
        focusCandidate: focus,
        picked: state.picked === null ? null : remapIds(state.picked, ids),
        // Los ids y las cifras del plan eran de la lista anterior: el motor ya lo anuló.
        plan: null,
        preparing: false,
        notice: planLost(state),
        cleaned:
          state.cleaned === null || state.cleaned.scanId !== action.scanId
            ? state.cleaned
            : { ...state.cleaned, ids: remapIds(state.cleaned.ids, ids) },
      };
    }
    case 'pick':
      // Lo que se desmarca deja de estar añadido desde Explorar.
      return {
        ...state,
        picked: action.ids,
        queued: state.queued.filter((id) => action.ids.includes(id)),
        notice: null,
      };
    case 'queue-candidate':
      return {
        ...state,
        view: 'cleanup',
        cloud: null,
        queued: state.queued.includes(action.id) ? state.queued : [...state.queued, action.id],
        focusCandidate: action.id,
        // Se añade a la lista: un plan ya preparado no la llevaba.
        plan: null,
      };
    case 'plan-preparing':
      return { ...state, preparing: true, notice: null };
    case 'plan-ready':
      // Mientras se preparaba, el análisis o las exclusiones pudieron cambiar.
      return action.plan.scanId === state.scanId &&
        action.revision === state.recommendationsRevision
        ? {
            ...state,
            plan: action.plan,
            preparing: false,
            notice: action.notice,
            run: null,
            binOutcome: null,
          }
        : { ...state, preparing: false };
    case 'plan-failed':
      return { ...state, preparing: false, notice: action.notice };
    case 'plan-permanent': {
      if (state.plan === null) return state;
      const ids = new Set(state.plan.permanent);
      for (const id of action.ids) {
        if (action.on) ids.add(id);
        else ids.delete(id);
      }
      return { ...state, plan: { ...state.plan, permanent: [...ids] } };
    }
    case 'plan-closed':
      return { ...state, plan: null, preparing: false, notice: null };
    case 'run-started':
      return {
        ...state,
        run: action.run,
        plan: null,
        preparing: false,
        notice: null,
        binOutcome: null,
      };
    case 'run-progress': {
      const { run } = state;
      if (run === null || progressId(run) !== action.event.plan_id) return state;
      const rule = action.event.rule_id;
      return {
        ...state,
        run: {
          ...run,
          progress: action.event,
          started: run.started.includes(rule) ? run.started : [...run.started, rule],
          finished:
            action.event.finished === undefined
              ? run.finished
              : [...run.finished, action.event.finished],
          stepSince: Date.now(),
          since: run.since ?? Date.now(),
        },
      };
    }
    case 'run-output': {
      const { run } = state;
      if (run === null || progressId(run) !== action.event.plan_id) return state;
      return { ...state, run: { ...run, outputs: withOutput(run.outputs, action.event) } };
    }
    case 'run-stopping':
      return state.run === null ? state : { ...state, run: { ...state.run, stopping: true } };
    case 'run-finished':
      return {
        ...state,
        run: {
          ...action.run,
          took: state.run?.since == null ? null : Date.now() - state.run.since,
        },
      };
    case 'run-failed': {
      const { run } = state;
      // Cancelar el diálogo de Windows, o que hubiera otra limpieza, deja el plan como estaba.
      const back =
        run?.kind === 'plan' &&
        run.plan.scanId === state.scanId &&
        run.plan.revision === state.recommendationsRevision &&
        (action.notice.kind === 'cancelled' || action.notice.kind === 'busy');
      return {
        ...state,
        run: null,
        plan: back ? run.plan : state.plan,
        notice: action.notice,
      };
    }
    case 'run-dismissed':
      return { ...state, run: null, binOutcome: null, preparing: false };
    case 'bin-read':
      return { ...state, bins: { ...state.bins, [action.letter]: action.bin } };
    case 'bin-emptying':
      return { ...state, emptying: action.letter, binOutcome: null };
    case 'duplicates-busy':
      return { ...state, duplicatesBusy: action.busy };
    case 'bin-done':
      return { ...state, emptying: null, binOutcome: action.outcome };
    case 'focus-handled':
      return state.focusCandidate === null ? state : { ...state, focusCandidate: null };
    case 'size-mode':
      return { ...state, sizeMode: action.mode };
    case 'theme':
      return state.theme === action.theme ? state : { ...state, theme: action.theme };
    case 'accent':
      return state.accent === action.accent ? state : { ...state, accent: action.accent };
  }
}

export const INITIAL_STATE: AppState = {
  analyzed: [],
  view: 'summary',
  drive: null,
  drives: { status: 'loading' },
  clouds: [],
  cloud: null,
  cloudMap: null,
  sizeMode: 'disk',
  theme: 'system',
  accent: 'spacewise',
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
  plan: null,
  preparing: false,
  notice: null,
  run: null,
  bins: {},
  emptying: null,
  duplicatesBusy: false,
  binOutcome: null,
  cleaned: null,
  recommendationsRevision: 0,
};

function withSavedSizeMode(profile: Profile): AppState {
  const initial = INITIAL_STATE;
  try {
    const saved = profile.get(SIZE_MODE_KEY);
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
  /** Mira una unidad de la nube; elegir un disco o una sección vuelve a lo de antes. */
  selectCloud: (letter: string) => void;
  /** Lectura de nombres y tamaños de la unidad de la nube, aparte del análisis del disco. */
  cloudScan: ScanControls;
  setSizeMode: (mode: SizeMode) => void;
  /** Cambia el tema al momento; Ajustes lo guarda en el backend. */
  setTheme: (theme: ThemeChoice) => void;
  /** Lo mismo con el color de acento. */
  setAccent: (accent: AccentChoice) => void;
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
  setDuplicatesBusy: (busy: boolean) => void;
  /** Guarda lo marcado en Limpieza. */
  setPicked: (ids: readonly number[]) => void;
  /** Órdenes de la limpieza: preparar, limpiar, detener, vaciar la Papelera. */
  cleanup: CleanupActions;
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
  loadSaved: (letter: string, stay?: boolean) => void;
  /** El motor ya no tiene ese análisis: se olvida, y se vuelve a abrir el guardado si lo hay. */
  scanGone: (scanId: number) => void;
  /** Los escaneos guardados se borraron (Ajustes): un guardado en memoria se fue con ellos. */
  forgetSaved: () => void;
}

const startCloudScan: StartScan = (api, letter) => api.startCloudScan(letter);

const AppContext = createContext<AppContextValue | null>(null);

export function AppProvider({ api, children }: { api: IpcApi; children: ReactNode }) {
  const profile = useProfile();
  const [state, dispatch] = useReducer(reducer, profile, withSavedSizeMode);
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
          elevated: event.elevated,
        },
      });
    }, []),
  );
  const cloudScan = useScan(
    api,
    useCallback((letter, event) => {
      dispatch({ type: 'cloud-mapped', letter, scanId: event.scan_id });
    }, []),
    startCloudScan,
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

  // Readings of the drive list still waiting for an answer.
  const readingDrives = useRef(0);
  const readDrives = useCallback(() => {
    readingDrives.current += 1;
    return api.listDrives().finally(() => {
      readingDrives.current -= 1;
    });
  }, [api]);

  useEffect(() => {
    let cancelled = false;
    readDrives().then(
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
  }, [readDrives]);

  // Releer los discos no tapa la lista que ya se ve si falla: el espacio libre se queda como estaba.
  const refreshDrives = useCallback(() => {
    readDrives().then(
      (drives) => dispatch({ type: 'drives-loaded', drives }),
      () => undefined,
    );
  }, [readDrives]);

  // Another volume under a letter: the saved scans are read again too (REQ-037).
  const volumes =
    state.drives.status === 'ready'
      ? state.drives.drives.map((d) => `${d.letter}:${d.total_bytes}:${d.label ?? ''}`).join('|')
      : null;
  const knownVolumes = useRef<string | null>(null);
  useEffect(() => {
    if (volumes === null) return;
    if (knownVolumes.current !== null && knownVolumes.current !== volumes) refreshSaved();
    knownVolumes.current = volumes;
  }, [volumes, refreshSaved]);

  // El espacio libre cambia también fuera de la app: al volver a la ventana se relee.
  useEffect(() => {
    // With an unreachable network drive a reading can take long: they are not piled up (REQ-025).
    const onFocus = () => {
      if (readingDrives.current === 0) refreshDrives();
    };
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [refreshDrives]);

  // El tema vive en los ajustes del backend: se lee al arrancar y se aplica sin esperar a Ajustes.
  useEffect(() => {
    let cancelled = false;
    try {
      void api.getSettings().then(
        (dto) => {
          if (cancelled) return;
          dispatch({ type: 'theme', theme: dto.settings.theme });
          dispatch({ type: 'accent', accent: dto.settings.accent });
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
  const setAccent = useCallback((accent: AccentChoice) => dispatch({ type: 'accent', accent }), []);
  const scanGone = useCallback((gone: number) => dispatch({ type: 'scan-gone', scanId: gone }), []);
  const setView = useCallback((view: View) => dispatch({ type: 'view', view }), []);
  const selectDrive = useCallback((letter: string) => dispatch({ type: 'drive', letter }), []);
  const selectCloud = useCallback((letter: string) => dispatch({ type: 'cloud', letter }), []);
  const setScanId = useCallback(
    (letter: string, scanId: number, stats?: ScanStats) =>
      dispatch({ type: 'scan-done', letter, scanId, stats }),
    [],
  );
  const setPicked = useCallback((ids: readonly number[]) => dispatch({ type: 'pick', ids }), []);
  const markCleaned = useCallback(
    (scanId: number, ids: readonly number[], bytes: number) => {
      dispatch({ type: 'cleaned', scanId, ids, bytes });
      setCleanups((n) => n + 1);
      refreshDrives();
      refreshSaved();
    },
    [refreshDrives, refreshSaved],
  );
  const revision = useRef(state.recommendationsRevision);
  useLayoutEffect(() => {
    revision.current = state.recommendationsRevision;
  }, [state.recommendationsRevision]);
  const currentRevision = useCallback(() => revision.current, []);
  const cleanup = useCleanup(api, dispatch, markCleaned, refreshDrives, currentRevision);
  // La Papelera del disco elegido se lee al elegirlo, cada vez que se releen los discos, al
  // entrar en Limpieza y al volver a la ventana: se llena también desde fuera de la app.
  const binDrive =
    state.drives.status === 'ready'
      ? state.drives.drives.find((d) => d.letter === state.drive)
      : undefined;
  // Al volver a la ventana se releen los discos (más arriba), y con ellos esta lectura.
  const inCleanup = state.view === 'cleanup';
  useEffect(() => {
    if (binDrive === undefined || binDrive.class === 'network') return undefined;
    const { letter } = binDrive;
    let alive = true;
    try {
      api.getRecycleBin(letter).then(
        (bin) => {
          if (alive) dispatch({ type: 'bin-read', letter, bin });
        },
        () => {
          if (alive) dispatch({ type: 'bin-read', letter, bin: null });
        },
      );
    } catch {
      // Sin respuesta no se enseña la fila: nunca un «0 B» falso.
    }
    return () => {
      alive = false;
    };
  }, [api, binDrive, inCleanup]);
  const openingSaved = useRef<Promise<void>>(Promise.resolve());
  const loadSaved = useCallback(
    (letter: string, stay = false) => {
      dispatch({ type: 'saved-loading', letter });
      // El motor abre uno a la vez: el de otra unidad espera su turno.
      openingSaved.current = openingSaved.current.then(async () => {
        try {
          const loaded = await api.loadSavedScan(letter);
          dispatch({ type: 'saved-loaded', letter, loaded, stay });
        } catch {
          // Un fichero que no pasó la validación ya no está: la lista se pone al día.
          dispatch({ type: 'saved-failed', letter });
          refreshSaved();
        }
      });
    },
    [api, refreshSaved],
  );
  // Un disco sin análisis guardado en la lista: quizá no se pudo leer la última vez (0.4.2).
  const unlisted = state.drive !== null && state.saved[state.drive] === undefined;
  useEffect(() => {
    if (unlisted) refreshSaved();
  }, [unlisted, state.drive, refreshSaved]);
  const forgetSaved = useCallback(() => {
    dispatch({ type: 'saved-forgotten' });
    refreshSaved();
  }, [refreshSaved]);
  const queueCandidate = useCallback((id: number) => dispatch({ type: 'queue-candidate', id }), []);
  const setDuplicatesBusy = useCallback(
    (busy: boolean) => dispatch({ type: 'duplicates-busy', busy }),
    [],
  );
  const focusHandled = useCallback(() => dispatch({ type: 'focus-handled' }), []);
  const setSizeMode = useCallback(
    (mode: SizeMode) => {
      dispatch({ type: 'size-mode', mode });
      try {
        profile.set(SIZE_MODE_KEY, mode);
      } catch {
        // Se aplica igual en esta sesión.
      }
    },
    [profile],
  );
  const value = useMemo<AppContextValue>(
    () => ({
      api,
      state,
      setView,
      selectDrive,
      selectCloud,
      cloudScan,
      setSizeMode,
      setTheme,
      setAccent,
      setScanId,
      scan,
      scanLive,
      queueCandidate,
      focusHandled,
      setDuplicatesBusy,
      setPicked,
      cleanup,
      markCleaned,
      refreshDrives,
      refreshSaved,
      loadSaved,
      scanGone,
      forgetSaved,
    }),
    [
      api,
      state,
      scan,
      scanLive,
      setView,
      selectDrive,
      selectCloud,
      cloudScan,
      setSizeMode,
      setTheme,
      setAccent,
      setScanId,
      queueCandidate,
      focusHandled,
      setDuplicatesBusy,
      setPicked,
      cleanup,
      markCleaned,
      refreshDrives,
      refreshSaved,
      loadSaved,
      scanGone,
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
