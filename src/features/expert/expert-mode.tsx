// Modo experto (REQ-090): vive solo en el backend y en memoria. La UI lo lee al montar y lo cambia
// con `set_expert_mode`; encenderlo abre una confirmación nativa que la UI no puede pulsar.
import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import type { ReactNode } from 'react';

import { IpcError, type IpcApi } from '../../ipc/types';

export type ExpertError = { kind: 'cancelled' } | { kind: 'failed'; reason: string };

export interface ExpertMode {
  on: boolean;
  pending: boolean;
  error: ExpertError | null;
  setOn: (on: boolean) => Promise<void>;
}

const ExpertContext = createContext<ExpertMode | null>(null);

export function ExpertModeProvider({ api, children }: { api: IpcApi; children: ReactNode }) {
  const [on, setOnState] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<ExpertError | null>(null);

  // Al arrancar la app el backend lo tiene apagado; si la ventana se recarga, manda lo que diga él.
  useEffect(() => {
    let alive = true;
    api.getExpertMode().then(
      (value) => {
        if (alive) setOnState(value);
      },
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api]);

  const setOn = useCallback(
    async (wanted: boolean) => {
      setPending(true);
      setError(null);
      try {
        setOnState(await api.setExpertMode(wanted));
      } catch (e) {
        if (e instanceof IpcError && e.code === 'Cancelled') setError({ kind: 'cancelled' });
        else setError({ kind: 'failed', reason: e instanceof IpcError ? e.message : '' });
        // Ante la duda, apagado: así lo deja el backend cuando no se confirma.
        if (wanted) setOnState(false);
      } finally {
        setPending(false);
      }
    },
    [api],
  );

  const value = useMemo<ExpertMode>(
    () => ({ on, pending, error, setOn }),
    [on, pending, error, setOn],
  );
  return <ExpertContext.Provider value={value}>{children}</ExpertContext.Provider>;
}

/** El modo experto, o `null` fuera del proveedor (entonces no se ofrece nada). */
export function useExpertMode(): ExpertMode | null {
  return useContext(ExpertContext);
}
