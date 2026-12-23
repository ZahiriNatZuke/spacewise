import { useEffect, useState } from 'react';

import type { IpcApi, ScanHistoryDto } from '../../ipc/types';

/**
 * El extracto de cada análisis (REQ-086), siempre al día; `null` mientras se lee. Con otro `mapId`
 * se relee: dónde está cada carpeta que cambió depende del análisis que haya en memoria.
 */
export function useScanHistory(
  api: IpcApi,
  mapId: number | null = null,
): { history: ScanHistoryDto | null; failed: boolean; retry: () => void } {
  const [history, setHistory] = useState<ScanHistoryDto | null>(null);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let alive = true;
    const unlisten: (() => void)[] = [];
    const read = () => {
      api.getScanHistory().then(
        (value) => {
          if (!alive) return;
          setHistory(value);
          setFailed(false);
        },
        () => {
          if (alive) setFailed(true);
        },
      );
    };
    read();
    // El extracto de un escaneo se escribe en segundo plano, después de avisar del fin: se relee
    // cuando `scan://saved` dice que ya está.
    try {
      void api
        .onScanSaved(() => {
          if (alive) read();
        })
        .then(
          (fn) => {
            if (!alive) {
              fn();
              return;
            }
            unlisten.push(fn);
            // Lo que se guardó antes de quedar a la escucha no avisó: se relee.
            read();
          },
          () => undefined,
        );
    } catch {
      // Sin el evento, el historial se relee al volver a la vista.
    }
    return () => {
      alive = false;
      unlisten.forEach((fn) => fn());
    };
  }, [api, mapId, attempt]);

  const retry = () => {
    setFailed(false);
    setAttempt((n) => n + 1);
  };
  return { history, failed, retry };
}
