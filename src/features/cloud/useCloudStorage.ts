import { useEffect, useState } from 'react';

import { useApp } from '../../app/state';
import type { CloudStorageDto, IpcApi } from '../../ipc/types';
import { reasonOf } from '../settings/errors';

// Medir recorre cada carpeta de sincronización: se hace una vez por sesión (por cliente IPC) y se
// repite solo con «Volver a medir».
const measured = new WeakMap<IpcApi, Promise<CloudStorageDto>>();

function measure(api: IpcApi, again: boolean): Promise<CloudStorageDto> {
  const known = measured.get(api);
  if (known !== undefined && !again) return known;
  const next = api.getCloudStorage();
  measured.set(api, next);
  // Un fallo no se queda guardado: la próxima vez se vuelve a intentar.
  next.catch(() => {
    if (measured.get(api) === next) measured.delete(api);
  });
  return next;
}

/** Lo que la nube ocupa en este equipo; `data` y `error` son `null` mientras se mide. */
export function useCloudStorage() {
  const { api } = useApp();
  const [data, setData] = useState<CloudStorageDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  // 0: la medida de la sesión; cada «Volver a medir» la repite.
  const [round, setRound] = useState(0);
  // Last round that answered: while it lags behind, a new measurement is on its way.
  const [answered, setAnswered] = useState(0);

  useEffect(() => {
    let alive = true;
    measure(api, round > 0).then(
      (dto) => {
        if (!alive) return;
        setData(dto);
        setError(null);
        setAnswered(round);
      },
      (e: unknown) => {
        if (!alive) return;
        setError(reasonOf(e));
        setAnswered(round);
      },
    );
    return () => {
      alive = false;
    };
  }, [api, round]);

  const remeasure = () => {
    // The figures stay on screen while they are measured again (REQ-040).
    setError(null);
    setRound((r) => r + 1);
  };
  return { data, error, measuring: answered !== round, remeasure };
}
