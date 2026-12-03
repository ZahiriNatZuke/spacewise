import { useCallback, useEffect, useRef, useState } from 'react';

import type { FinishedEvent, IpcApi, ProgressEvent } from '../../ipc/types';

export type ScanState =
  | { status: 'idle' }
  | { status: 'starting' }
  | { status: 'scanning'; scanId: number; progress: ProgressEvent | null; cancelling: boolean }
  | { status: 'done'; scanId: number }
  | { status: 'cancelled' }
  | { status: 'failed'; busy: boolean };

const IDLE: ScanState = { status: 'idle' };

export interface ScanControls {
  state: ScanState;
  start: () => void;
  cancel: () => void;
}

/** Escaneo de una unidad: arranca, sigue `scan://progress` y `scan://finished` y permite cancelar. */
export function useScan(
  api: IpcApi,
  letter: string | null,
  onDone?: (scanId: number, event: FinishedEvent) => void,
): ScanControls {
  const onDoneRef = useRef(onDone);
  useEffect(() => {
    onDoneRef.current = onDone;
  });
  const [held, setHeld] = useState<{ letter: string | null; state: ScanState }>({
    letter: null,
    state: { status: 'idle' },
  });
  const scanId = useRef<number | null>(null);
  const scanLetter = useRef<string | null>(null);
  // El estado guardado es de una unidad; al cambiar de unidad se ve como si no hubiera escaneo.
  const state: ScanState = held.letter === letter ? held.state : IDLE;
  const setState = useCallback((next: ScanState | ((prev: ScanState) => ScanState)) => {
    setHeld((prev) => {
      if (typeof next !== 'function') return { letter: scanLetter.current, state: next };
      // Un evento de un escaneo de otra unidad no toca el estado de la actual.
      if (prev.letter !== scanLetter.current) return prev;
      return { letter: prev.letter, state: next(prev.state) };
    });
  }, []);
  // El evento final puede llegar antes de que `startScan` responda: se guarda por id.
  const early = useRef(new Map<number, FinishedEvent>());

  const finish = useCallback(
    (event: FinishedEvent) => {
      if (event.outcome === 'completed') {
        setState({ status: 'done', scanId: event.scan_id });
        onDoneRef.current?.(event.scan_id, event);
      } else if (event.outcome === 'cancelled') setState({ status: 'cancelled' });
      else setState({ status: 'failed', busy: false });
    },
    [setState],
  );

  useEffect(() => {
    let alive = true;
    const unlisten: (() => void)[] = [];
    void api
      .onScanProgress((event) => {
        if (!alive || event.scan_id !== scanId.current) return;
        setState((prev) => (prev.status === 'scanning' ? { ...prev, progress: event } : prev));
      })
      .then((fn) => (alive ? unlisten.push(fn) : fn()));
    void api
      .onScanFinished((event) => {
        if (!alive) return;
        if (event.scan_id === scanId.current) finish(event);
        else early.current.set(event.scan_id, event);
      })
      .then((fn) => (alive ? unlisten.push(fn) : fn()));
    return () => {
      alive = false;
      unlisten.forEach((fn) => fn());
    };
  }, [api, finish, setState]);

  const start = useCallback(() => {
    if (letter === null) return;
    scanLetter.current = letter;
    scanId.current = null;
    setState({ status: 'starting' });
    api.startScan(letter).then(
      ({ scan_id }) => {
        scanId.current = scan_id;
        const done = early.current.get(scan_id);
        early.current.delete(scan_id);
        if (done !== undefined) finish(done);
        else setState({ status: 'scanning', scanId: scan_id, progress: null, cancelling: false });
      },
      (error: unknown) => {
        const busy =
          typeof error === 'object' && error !== null && 'code' in error && error.code === 'Busy';
        setState({ status: 'failed', busy });
      },
    );
  }, [api, letter, finish, setState]);

  const cancel = useCallback(() => {
    const id = scanId.current;
    if (id === null) return;
    setState((prev) => (prev.status === 'scanning' ? { ...prev, cancelling: true } : prev));
    api.cancelScan(id).catch(() => {
      // Si ya terminó, `scan://finished` lo dirá.
    });
  }, [api, setState]);

  return { state, start, cancel };
}
