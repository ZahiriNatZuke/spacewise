// Estado de la búsqueda de duplicados. Vive en el armazón y no en la pantalla: se puede ir a otra
// sección mientras busca y volver sin perder la búsqueda ni lo marcado (REQ-004 de la 0.5).
import { useCallback, useEffect, useRef, useState } from 'react';

import {
  IpcError,
  type DuplicatesDto,
  type DuplicatesProgressEvent,
  type IpcApi,
  type ManualReportDto,
} from '../../ipc/types';
import { isInRecycleBin } from '../cleanup/cleanup-model';
import { DEFAULT_MIN_SIZE, copyKey, selections, type CopyKey } from './duplicates-model';

/** Grupos que se pintan de cada vez. */
export const PAGE = 100;

type Search =
  | { status: 'idle' }
  | { status: 'searching'; progress: DuplicatesProgressEvent | null }
  | { status: 'done'; result: DuplicatesDto }
  | { status: 'error'; reason: string };

type Sending =
  | { status: 'idle' }
  | { status: 'working' }
  | { status: 'done'; moved: number; leftAlone: number; bytes: number }
  | { status: 'cancelled' }
  | { status: 'error'; reason: string };

interface State {
  /** Análisis al que pertenece todo lo demás. */
  scanId: number | null;
  search: Search;
  picked: ReadonlySet<CopyKey>;
  removed: ReadonlySet<CopyKey>;
  sending: Sending;
  shown: number;
}

const fresh = (scanId: number | null): State => ({
  scanId,
  search: { status: 'idle' },
  picked: new Set(),
  removed: new Set(),
  sending: { status: 'idle' },
  shown: PAGE,
});

const moved = (item: ManualReportDto['items'][number]) => isInRecycleBin(item.result);
const reasonOf = (e: unknown) => (e instanceof IpcError ? e.message : '');

export interface Duplicates extends Omit<State, 'scanId'> {
  minSize: number;
  setMinSize: (bytes: number) => void;
  /** Searching or sending to the Recycle Bin, whatever the drive. */
  busy: boolean;
  /** Hay una búsqueda en marcha en otro disco: hasta que acabe no se puede empezar otra. */
  elsewhere: boolean;
  start: () => Promise<void>;
  cancel: () => void;
  send: (result: DuplicatesDto) => Promise<void>;
  toggle: (key: CopyKey) => void;
  showMore: () => void;
}

/** `onMoved`: alguna copia del análisis `scanId` se fue a la Papelera. */
export function useDuplicates(
  api: IpcApi,
  scanId: number | null,
  onMoved?: (scanId: number) => void,
): Duplicates {
  const [minSize, setMinSize] = useState(DEFAULT_MIN_SIZE);
  const [state, setState] = useState<State>(() => fresh(null));
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  /** Cambia el estado solo si sigue siendo el de ese análisis. */
  const update = useCallback((of: number, change: (s: State) => Partial<State>) => {
    if (!alive.current) return;
    setState((s) => (s.scanId === of ? { ...s, ...change(s) } : s));
  }, []);

  const mine = scanId !== null && state.scanId === scanId;
  const view = mine ? state : fresh(scanId);
  const busy = state.search.status === 'searching' || state.sending.status === 'working';

  const start = async () => {
    if (scanId === null || busy) return;
    const of = scanId;
    setState({ ...fresh(of), search: { status: 'searching', progress: null } });
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await api.onDuplicatesProgress((progress) => {
        if (progress.scan_id !== of) return;
        update(of, (s) =>
          s.search.status === 'searching' ? { search: { status: 'searching', progress } } : {},
        );
      });
      const result = await api.findDuplicates(of, minSize);
      update(of, () => ({ search: { status: 'done', result } }));
    } catch (e) {
      update(of, () => ({ search: { status: 'error', reason: reasonOf(e) } }));
    } finally {
      unlisten?.();
    }
  };

  const send = async (result: DuplicatesDto) => {
    if (scanId === null || !mine || busy) return;
    const of = scanId;
    const order = selections(state.picked);
    update(of, () => ({ sending: { status: 'working' } }));
    try {
      const report = await api.recycleDuplicates(of, result.search_id, order);
      const byNode = new Map<number, CopyKey>();
      for (const { group, copies } of order) {
        for (const c of copies) {
          const copy = result.groups[group]?.copies[c];
          if (copy !== undefined) byNode.set(copy.node_id, copyKey(group, c));
        }
      }
      const gone = report.items.filter(moved);
      if (gone.length > 0) onMoved?.(of);
      update(of, (s) => {
        const removed = new Set(s.removed);
        for (const item of gone) {
          const key = byNode.get(item.node_id);
          if (key !== undefined) removed.add(key);
        }
        return {
          removed,
          picked: new Set(),
          sending: {
            status: 'done',
            moved: gone.length,
            leftAlone: report.items.length - gone.length,
            bytes: report.moved_to_recycle_bin_bytes,
          },
        };
      });
    } catch (e) {
      const cancelled = e instanceof IpcError && e.code === 'Cancelled';
      update(of, () => ({
        sending: cancelled ? { status: 'cancelled' } : { status: 'error', reason: reasonOf(e) },
      }));
    }
  };

  const toggle = (key: CopyKey) => {
    if (scanId === null) return;
    update(scanId, (s) => {
      const picked = new Set(s.picked);
      if (!picked.delete(key)) picked.add(key);
      return { picked };
    });
  };

  return {
    search: view.search,
    picked: view.picked,
    removed: view.removed,
    sending: view.sending,
    shown: view.shown,
    minSize,
    setMinSize,
    busy,
    elsewhere: busy && !mine,
    start,
    cancel: () => {
      api.cancelDuplicates().catch(() => undefined);
    },
    send,
    toggle,
    showMore: () => {
      if (scanId !== null) update(scanId, (s) => ({ shown: s.shown + PAGE }));
    },
  };
}
