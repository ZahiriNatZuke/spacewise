import { useEffect, useState } from 'react';

import { useI18n } from '../../i18n';
import type { IpcApi } from '../../ipc/types';

/**
 * Aviso al abrir la portable (REQ-100): hay tareas programadas que apuntan a un
 * `spacewise-cli.exe` que ya no está, porque la carpeta se movió. Windows no puede arrancarlas,
 * así que no hacen nada; se avisa una vez por sesión. Si la consulta falla, no se dice nada.
 */
export function StaleTasksNotice({ api }: { api: IpcApi }) {
  const { t, number } = useI18n();
  const [count, setCount] = useState(0);

  useEffect(() => {
    let alive = true;
    api.getStaleTasks().then(
      (dto) => {
        if (alive) setCount(dto.count);
      },
      () => {},
    );
    return () => {
      alive = false;
    };
  }, [api]);

  if (count === 0) return null;
  return (
    <p role="status" className="summary-strip" data-tone="error">
      {t('app.staleTasks', { count: number(count, 0) })}{' '}
      <button type="button" className="link-btn" onClick={() => setCount(0)}>
        {t('app.staleDismiss')}
      </button>
    </p>
  );
}
