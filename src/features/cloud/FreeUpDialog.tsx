import { useEffect, useState } from 'react';

import { useApp } from '../../app/state';
import { ModalDialog } from '../../components/ModalDialog';
import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';
import { IpcError, type FreeUpDto, type FreeUpReportDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { reasonOf } from '../settings/errors';

/**
 * «Liberar espacio (sigue en la nube)» (REQ-088). La lista sale del análisis vivo y la guarda el
 * backend: aquí solo se eligen carpetas por su id. El backend pide la confirmación nativa, quita
 * la marca «siempre en este equipo» de cada archivo y mide lo que el disco liberó de verdad.
 */
export function FreeUpDialog({ scanId, onClose }: { scanId: number; onClose: () => void }) {
  const { api } = useApp();
  const { t, bytes, number } = useI18n();
  const [list, setList] = useState<FreeUpDto | 'error' | null>(null);
  const [loadError, setLoadError] = useState('');
  const [chosen, setChosen] = useState<ReadonlySet<number>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<FreeUpReportDto | null>(null);

  useEffect(() => {
    let alive = true;
    api.getFreeUp(scanId).then(
      (dto) => {
        if (alive) setList(dto);
      },
      (e: unknown) => {
        if (!alive) return;
        setLoadError(reasonOf(e));
        setList('error');
      },
    );
    return () => {
      alive = false;
    };
  }, [api, scanId]);

  const groups = list !== null && list !== 'error' ? list.groups : [];
  const picked = groups.filter((g) => chosen.has(g.id));
  const pickedBytes = picked.reduce((sum, g) => sum + g.bytes, 0);
  const toggle = (id: number) =>
    setChosen((current) => {
      const next = new Set(current);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const run = () => {
    setBusy(true);
    setError(null);
    api
      .runFreeUp(
        scanId,
        picked.map((g) => g.id),
      )
      .then(
        (done) => {
          setBusy(false);
          setReport(done);
        },
        (e: unknown) => {
          setBusy(false);
          // «Cancelar» en la confirmación nativa: no se tocó nada.
          if (e instanceof IpcError && e.code === 'Cancelled') return;
          setError(reasonOf(e));
        },
      );
  };

  if (report !== null) {
    return (
      <ModalDialog
        title={t('cloud.reportTitle')}
        onDismiss={onClose}
        actions={
          <button type="button" className="settings-button" onClick={onClose}>
            {t('cloud.close')}
          </button>
        }
      >
        <p>
          {t('cloud.reportFreed', {
            size: bytes(report.freed_bytes),
            requested: bytes(report.requested_bytes),
          })}
        </p>
        <p>{t('cloud.reportRequested', { count: number(report.requested, 0) })}</p>
        {report.pending > 0 && (
          <p>{t('cloud.reportPending', { count: number(report.pending, 0) })}</p>
        )}
        {report.skipped > 0 && (
          <p>{t('cloud.reportSkipped', { count: number(report.skipped, 0) })}</p>
        )}
        {report.failed > 0 && (
          <p role="alert">{t('cloud.reportFailed', { count: number(report.failed, 0) })}</p>
        )}
      </ModalDialog>
    );
  }

  return (
    <ModalDialog
      title={t('cloud.freeUpTitle')}
      onDismiss={busy ? undefined : onClose}
      step={
        picked.length > 0
          ? t('cloud.freeUpSelected', { size: bytes(pickedBytes), count: picked.length })
          : undefined
      }
      actions={
        <>
          <button type="button" className="settings-button" disabled={busy} onClick={onClose}>
            {t('cloud.cancel')}
          </button>
          <button
            type="button"
            className="settings-button settings-button-primary"
            disabled={busy || picked.length === 0}
            onClick={run}
          >
            {busy ? t('cloud.freeUpWorking') : t('cloud.freeUpRun')}
          </button>
        </>
      }
    >
      {list === null && <StateMessage kind="loading" title={t('cloud.freeUpLoading')} />}
      {list === 'error' && (
        <p role="alert" className="settings-error">
          <UntrustedText value={t('cloud.freeUpError', { reason: loadError })} />
        </p>
      )}
      {list !== null && list !== 'error' && (
        <>
          <p>{t('cloud.freeUpIntro')}</p>
          {groups.length === 0 ? (
            <p>{t('cloud.freeUpEmpty')}</p>
          ) : (
            <>
              <button
                type="button"
                className="link-btn"
                disabled={busy}
                onClick={() => setChosen(new Set(groups.map((g) => g.id)))}
              >
                {t('cloud.selectAll')}
              </button>
              <ul className="free-up-list">
                {groups.map((g) => (
                  <li key={g.id}>
                    <label>
                      <input
                        type="checkbox"
                        checked={chosen.has(g.id)}
                        disabled={busy}
                        onChange={() => toggle(g.id)}
                      />
                      <span className="free-up-folder">
                        <UntrustedText value={g.folder} />
                      </span>
                      <span className="free-up-size num">
                        {t('cloud.freeUpFolder', {
                          files: number(g.files, 0),
                          size: bytes(g.bytes),
                        })}
                      </span>
                    </label>
                  </li>
                ))}
              </ul>
              {list.truncated && <p>{t('cloud.freeUpTruncated')}</p>}
            </>
          )}
        </>
      )}
      {error !== null && (
        <p role="alert" className="settings-error">
          <UntrustedText value={t('cloud.freeUpError', { reason: error })} />
        </p>
      )}
    </ModalDialog>
  );
}
