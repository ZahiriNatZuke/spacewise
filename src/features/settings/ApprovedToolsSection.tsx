import { FocusNote } from '../../components/FocusNote';
import { Loader } from '../../components/Loader';
import { useEffect, useRef, useState } from 'react';

import { useI18n } from '../../i18n';
import type { ApprovedToolDto, IpcApi } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { reasonOf } from './errors';
import { SettingRow } from './SettingRow';

type Load =
  { status: 'loading' } | { status: 'error' } | { status: 'ready'; tools: ApprovedToolDto[] };

/** Lo que se enseña del identificador de un permiso sin datos: basta para distinguirlos. */
const SHORT_ID = 12;

/** Nombre del archivo, para reconocer la herramienta de un vistazo. */
function fileName(path: string): string {
  return path.split(/[\\/]/).at(-1) || path;
}

/**
 * Herramientas que el usuario permitió (REQ-013). Retirar un permiso no borra nada: la herramienta
 * vuelve a pedirlo. Si la lista no se puede leer se dice; nunca se enseña como vacía.
 */
export function ApprovedToolsSection({
  api,
  epoch = 0,
}: {
  api: IpcApi;
  /** Changes when something else may have revoked permissions (deleting the local data). */
  epoch?: number;
}) {
  const { t, date } = useI18n();
  const [load, setLoad] = useState<Load>({ status: 'loading' });
  const [attempt, setAttempt] = useState(0);
  const [working, setWorking] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  const doneRef = useRef<HTMLParagraphElement>(null);

  useEffect(() => {
    let alive = true;
    api.listApprovedTools().then(
      (tools) => {
        if (alive) setLoad({ status: 'ready', tools });
      },
      () => {
        if (alive) setLoad({ status: 'error' });
      },
    );
    return () => {
      alive = false;
    };
  }, [api, attempt, epoch]);

  // El botón pulsado ya no existe: el foco pasa al aviso.
  useEffect(() => {
    if (done) doneRef.current?.focus();
  }, [done]);

  const revoke = async (id: string) => {
    setWorking(id);
    setError(null);
    setDone(false);
    try {
      await api.revokeApprovedTool(id);
      setDone(true);
    } catch (e) {
      setError(reasonOf(e));
    }
    setWorking(null);
    setAttempt((n) => n + 1);
  };

  return (
    <SettingRow
      id="settings-tools"
      title={t('settings.tools.heading')}
      hint={t('settings.tools.hint')}
    >
      {load.status === 'loading' && (
        <>
          <p className="settings-hint" aria-busy="true">
            {t('settings.tools.loading')}
          </p>
          <Loader />
        </>
      )}
      {load.status === 'error' && (
        <div className="settings-row">
          <p role="alert" className="settings-error">
            {t('settings.tools.loadError')}
          </p>
          <button type="button" onClick={() => setAttempt((n) => n + 1)}>
            {t('state.retry')}
          </button>
        </div>
      )}
      {load.status === 'ready' && load.tools.length === 0 && (
        <p className="settings-hint">{t('settings.tools.empty')}</p>
      )}
      {load.status === 'ready' && load.tools.length > 0 && (
        <ul className="settings-list" aria-label={t('settings.tools.heading')}>
          {load.tools.map((tool) => {
            const name = tool.path === undefined ? tool.id.slice(0, SHORT_ID) : fileName(tool.path);
            return (
              <li key={tool.id}>
                <div>
                  <p>
                    {tool.path === undefined ? (
                      t('settings.tools.noData')
                    ) : (
                      <UntrustedText value={name} />
                    )}
                    <span className="settings-hint">
                      {' · '}
                      {tool.approved_at_ms === undefined
                        ? t('settings.tools.before')
                        : t('settings.tools.allowed', { date: date(tool.approved_at_ms) })}
                    </span>
                  </p>
                  <code className="settings-path">
                    <UntrustedText value={tool.path ?? name} />
                  </code>
                </div>
                <button
                  type="button"
                  className="link-btn"
                  aria-label={`${t('settings.tools.revoke')} ${untrustedLabel(name)}`}
                  disabled={working !== null}
                  onClick={() => void revoke(tool.id)}
                >
                  {t('settings.tools.revoke')}
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {done && <FocusNote ref={doneRef}>{t('settings.tools.revoked')}</FocusNote>}
      {error !== null && (
        <p role="alert" className="settings-error">
          <UntrustedText value={t('settings.tools.error', { reason: error })} />
        </p>
      )}
    </SettingRow>
  );
}
