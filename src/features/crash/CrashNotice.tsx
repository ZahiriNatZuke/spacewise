import { useEffect, useState, type ReactNode } from 'react';

import { ModalDialog } from '../../components/ModalDialog';
import { useI18n } from '../../i18n';
import type { CrashAnswer, CrashReportsDto, IpcApi } from '../../ipc/types';
import './crash.css';

const ANSWERS: readonly CrashAnswer[] = ['never', 'once', 'always'];

/**
 * Aviso de un error fatal (REQ-013): lo cuenta, enseña lo que saldría y pregunta. Cerrarlo sin elegir
 * deja el informe para el próximo arranque. Lo de dentro espera a saber si hay algo que preguntar.
 */
export function CrashNotice({ api, children }: { api: IpcApi; children?: ReactNode }) {
  const { t } = useI18n();
  const [asking, setAsking] = useState<CrashReportsDto['reports']>([]);
  const [released, setReleased] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const [sessionOnly, setSessionOnly] = useState(false);

  useEffect(() => {
    let alive = true;
    let stop: (() => void) | null = null;
    const adopt = (dto: CrashReportsDto) => {
      if (!alive) return;
      const ask = dto.available && dto.permission === 'ask' ? dto.reports : [];
      setAsking(ask);
      if (ask.length === 0) setReleased(true);
    };
    api.onCrashPending(adopt).then(
      (fn) => {
        if (alive) stop = fn;
        else fn();
      },
      () => undefined,
    );
    api.getCrashReports().then(adopt, () => {
      if (alive) setReleased(true);
    });
    return () => {
      alive = false;
      stop?.();
    };
  }, [api]);

  const close = () => {
    setAsking([]);
    setReleased(true);
  };
  const answer = (choice: CrashAnswer) => {
    setBusy(true);
    setFailed(false);
    api
      .answerCrashReports(
        choice,
        asking.map((report) => report.id),
      )
      .then(
        (dto) => {
          close();
          setSessionOnly(choice !== 'once' && !dto.saved);
        },
        () => setFailed(true),
      )
      .finally(() => setBusy(false));
  };

  return (
    <>
      {released && children}
      {asking.length > 0 && (
        <ModalDialog
          title={t('crash.title')}
          onDismiss={busy ? undefined : close}
          actions={ANSWERS.map((choice) => (
            <button key={choice} type="button" disabled={busy} onClick={() => answer(choice)}>
              {t(`crash.${choice}`)}
            </button>
          ))}
        >
          <p>{t('crash.ask')}</p>
          <p className="crash-note">{t('crash.public')}</p>
          <details className="crash-payload">
            <summary>{t('crash.show')}</summary>
            {asking.map((report) => (
              <pre key={report.id}>{report.payload}</pre>
            ))}
          </details>
          <p className="crash-note">{t('crash.change')}</p>
          {failed && (
            <p role="alert" className="crash-error">
              {t('crash.failed')}
            </p>
          )}
        </ModalDialog>
      )}
      {sessionOnly && asking.length === 0 && (
        <ModalDialog
          title={t('crash.session_title')}
          onDismiss={() => setSessionOnly(false)}
          actions={
            <button type="button" onClick={() => setSessionOnly(false)}>
              {t('crash.session_ok')}
            </button>
          }
        >
          <p>{t('settings.crash.session')}</p>
        </ModalDialog>
      )}
    </>
  );
}
