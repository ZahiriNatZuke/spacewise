import { useEffect, useState } from 'react';

import { useApp } from '../../app/state';
import type { UpdateInfoDto } from '../../ipc/types';
import { UpdateDialog } from './UpdateDialog';

/**
 * Al abrir la app comprueba en segundo plano si hay versión nueva (REQ-052). Un fallo o
 * «sin novedades» no muestra nada; solo «available» abre el diálogo.
 */
export function UpdateGate() {
  const { api } = useApp();
  const [info, setInfo] = useState<UpdateInfoDto | null>(null);

  useEffect(() => {
    let cancelled = false;
    api.checkForUpdate().then(
      (found) => {
        if (!cancelled && found.status === 'available') setInfo(found);
      },
      () => {
        // Un fallo de la comprobación no es un error bloqueante.
      },
    );
    return () => {
      cancelled = true;
    };
  }, [api]);

  return info === null ? null : <UpdateDialog info={info} onClose={() => setInfo(null)} />;
}
