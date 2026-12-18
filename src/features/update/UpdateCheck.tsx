import { useState } from 'react';

import { useI18n, type MessageKey } from '../../i18n';
import type { IpcApi, UpdateInfoDto } from '../../ipc/types';
import { UpdateDialog } from './UpdateDialog';

type Status = 'idle' | 'checking' | 'upToDate' | 'disabled' | 'failed';
const MESSAGE: Partial<Record<Status, MessageKey>> = {
  checking: 'settings.updates.checking',
  upToDate: 'settings.updates.upToDate',
  disabled: 'settings.updates.disabled',
  failed: 'settings.updates.failed',
};

/** Buscar una versión nueva a mano: el botón y lo que pasó, para Ajustes y «Acerca de». */
export function useUpdateCheck(api: IpcApi, label: MessageKey = 'settings.updates.checkNow') {
  const { t } = useI18n();
  const [status, setStatus] = useState<Status>('idle');
  const [update, setUpdate] = useState<UpdateInfoDto | null>(null);

  const check = () => {
    setStatus('checking');
    api.checkForUpdate().then(
      (info) => {
        if (info.status === 'available') {
          setStatus('idle');
          setUpdate(info);
        } else if (info.status === 'disabled' || info.status === 'failed') setStatus(info.status);
        else setStatus('upToDate');
      },
      () => setStatus('failed'),
    );
  };
  const message = MESSAGE[status];

  return {
    button: (
      <button type="button" disabled={status === 'checking'} onClick={check}>
        {t(label)}
      </button>
    ),
    result: (
      <>
        {message !== undefined && <p role="status">{t(message)}</p>}
        {update !== null && <UpdateDialog info={update} onClose={() => setUpdate(null)} />}
      </>
    ),
  };
}
