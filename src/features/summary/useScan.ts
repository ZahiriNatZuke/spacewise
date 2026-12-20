import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import type {
  FinishedEvent,
  IpcApi,
  ProgressEvent,
  SavedEvent,
  ScanStarted,
} from '../../ipc/types';

export type ScanState =
  | { status: 'idle' }
  | { status: 'starting'; startedAt: number }
  | {
      status: 'scanning';
      scanId: number;
      /** `Date.now()` al pedir el escaneo: el reloj corre en el frontend aunque no llegue progreso. */
      startedAt: number;
      progress: ProgressEvent | null;
      cancelling: boolean;
    }
  | {
      status: 'done';
      scanId: number;
      event: FinishedEvent;
      /**
       * El escaneo no se pudo guardar en disco (REQ-082). Llega con `scan://saved`, después de
       * `scan://finished`: el guardado va en segundo plano.
       */
      saveError?: SavedEvent['save_error'];
    }
  | { status: 'cancelled' }
  | { status: 'failed'; busy: boolean; driveGone?: boolean };

/** Cómo se pide el escaneo; por defecto, el del disco. */
export type StartScan = (api: IpcApi, letter: string, elevated: boolean) => Promise<ScanStarted>;

const startDisk: StartScan = (api, letter, elevated) =>
  elevated ? api.startScanElevated(letter) : api.startScan(letter);

const IDLE: ScanState = { status: 'idle' };

/** Escaneo de la sesión: una sola unidad a la vez (el backend no admite dos). */
export interface ScanControls {
  /** Unidad del escaneo que `state` describe, o `null` si no hubo ninguno. */
  letter: string | null;
  state: ScanState;
  start: (letter: string, elevated?: boolean) => void;
  cancel: () => void;
}

/** `state` solo si el escaneo es de esta unidad; para las demás, como si no hubiera ninguno. */
export function scanStateFor(scan: Pick<ScanControls, 'letter' | 'state'>, letter: string | null) {
  return letter !== null && scan.letter === letter ? scan.state : IDLE;
}

/** Hay un escaneo arrancando o en marcha. */
export function isScanActive(state: ScanState): boolean {
  return state.status === 'starting' || state.status === 'scanning';
}

/**
 * Escaneo de la sesión: arranca, sigue `scan://progress`, `scan://finished` y `scan://saved` y
 * permite cancelar.
 * Vive en `AppProvider`, no en una pantalla: sigue contando aunque se mire otra unidad o vista.
 */
export function useScan(
  api: IpcApi,
  onDone?: (letter: string, event: FinishedEvent) => void,
  begin: StartScan = startDisk,
): ScanControls {
  const onDoneRef = useRef(onDone);
  useEffect(() => {
    onDoneRef.current = onDone;
  });
  const [held, setHeld] = useState<{ letter: string | null; state: ScanState }>({
    letter: null,
    state: IDLE,
  });
  const scanId = useRef<number | null>(null);
  const scanLetter = useRef<string | null>(null);
  const setState = useCallback((next: ScanState | ((prev: ScanState) => ScanState)) => {
    setHeld((prev) => ({
      letter: scanLetter.current,
      state: typeof next === 'function' ? next(prev.state) : next,
    }));
  }, []);
  // El evento final puede llegar antes de que `startScan` responda: se guarda por id.
  const early = useRef(new Map<number, FinishedEvent>());
  const earlySaved = useRef(new Map<number, SavedEvent>());

  const saved = useCallback(
    (event: SavedEvent) => {
      const saveError = event.save_error;
      if (saveError === undefined) return;
      setState((prev) =>
        prev.status === 'done' && prev.scanId === event.scan_id ? { ...prev, saveError } : prev,
      );
    },
    [setState],
  );

  const finish = useCallback(
    (event: FinishedEvent) => {
      if (event.outcome === 'completed') {
        setState({ status: 'done', scanId: event.scan_id, event });
        if (scanLetter.current !== null) onDoneRef.current?.(scanLetter.current, event);
      } else if (event.outcome === 'cancelled') setState({ status: 'cancelled' });
      else setState({ status: 'failed', busy: false, driveGone: event.reason === 'drive_gone' });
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
    void api
      .onScanSaved((event) => {
        if (!alive) return;
        if (event.scan_id === scanId.current) saved(event);
        else earlySaved.current.set(event.scan_id, event);
      })
      .then((fn) => (alive ? unlisten.push(fn) : fn()));
    return () => {
      alive = false;
      unlisten.forEach((fn) => fn());
    };
  }, [api, finish, saved, setState]);

  const start = useCallback(
    (letter: string, elevated = false) => {
      scanLetter.current = letter;
      scanId.current = null;
      const startedAt = Date.now();
      setState({ status: 'starting', startedAt });
      begin(api, letter, elevated).then(
        ({ scan_id }) => {
          scanId.current = scan_id;
          const done = early.current.get(scan_id);
          early.current.delete(scan_id);
          const doneSaved = earlySaved.current.get(scan_id);
          earlySaved.current.delete(scan_id);
          if (done !== undefined) {
            finish(done);
            if (doneSaved !== undefined) saved(doneSaved);
          } else
            setState({
              status: 'scanning',
              scanId: scan_id,
              startedAt,
              progress: null,
              cancelling: false,
            });
        },
        (error: unknown) => {
          // El usuario canceló el aviso de Windows: no es un fallo.
          if (
            typeof error === 'object' &&
            error !== null &&
            'code' in error &&
            error.code === 'Cancelled'
          ) {
            setState({ status: 'cancelled' });
            return;
          }
          const busy =
            typeof error === 'object' && error !== null && 'code' in error && error.code === 'Busy';
          setState({ status: 'failed', busy });
        },
      );
    },
    [api, begin, finish, saved, setState],
  );

  const cancel = useCallback(() => {
    const id = scanId.current;
    if (id === null) return;
    setState((prev) => (prev.status === 'scanning' ? { ...prev, cancelling: true } : prev));
    api.cancelScan(id).catch(() => {
      // Si ya terminó, `scan://finished` lo dirá.
    });
  }, [api, setState]);

  return useMemo(
    () => ({ letter: held.letter, state: held.state, start, cancel }),
    [held, start, cancel],
  );
}
