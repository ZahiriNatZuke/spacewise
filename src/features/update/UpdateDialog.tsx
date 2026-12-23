import { useEffect, useState } from 'react';

import { useI18n } from '../../i18n';
import { IpcError, type UpdateInfoDto, type UpdateProgressEvent } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { useApp } from '../../app/state';
import { reasonOf } from '../settings/errors';
import { ModalDialog } from '../../components/ModalDialog';
import { ProgressBar } from '../../components/ProgressBar';
import { ReleaseNotes } from './ReleaseNotes';
import '../settings/settings.css';

/**
 * «Hay una versión nueva, ¿instalar?» (REQ-052). Las notas de versión vienen de internet: nunca
 * se pintan como HTML; solo títulos, viñetas y negrita (`ReleaseNotes`). Instalar pide además la
 * confirmación nativa del backend, que decide si algo se descarga. Mientras esa confirmación está
 * abierta este diálogo se oculta, para que no haya dos avisos a la vez; vuelve con el progreso al
 * llegar el primer aviso de descarga (REQ-029).
 *
 * La portable solo enlaza la página de versiones, salvo que la versión traiga el zip portable
 * firmado (REQ-101): entonces también puede descargarlo; el backend comprueba la firma, deja los
 * programas en `update\` y los cambia la próxima vez que se abra.
 */
export function UpdateDialog({ info, onClose }: { info: UpdateInfoDto; onClose: () => void }) {
  const { api } = useApp();
  const { t, number } = useI18n();
  const [busy, setBusy] = useState(false);
  // La confirmación nativa está abierta: este diálogo no se pinta hasta que responda.
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<UpdateProgressEvent | null>(null);
  // La portable dejó la versión nueva preparada para el próximo arranque.
  const [staged, setStaged] = useState(false);
  const canStage = info.portable && info.portable_package;

  useEffect(() => {
    let alive = true;
    let off: (() => void) | undefined;
    api.onUpdateProgress(setProgress).then(
      (unlisten) => {
        if (alive) off = unlisten;
        else unlisten();
      },
      // Without the events the update still runs; only the progress is missing.
      () => undefined,
    );
    return () => {
      alive = false;
      off?.();
    };
  }, [api]);

  const openReleases = () => {
    setError(null);
    void (async () => {
      try {
        await api.openReleasesPage();
      } catch (e) {
        setError(reasonOf(e));
      }
    })();
  };

  const install = () => {
    setBusy(true);
    setConfirming(true);
    setError(null);
    setProgress(null);
    api.installUpdate().then(
      () => {
        if (!canStage) {
          onClose();
          return;
        }
        setBusy(false);
        setConfirming(false);
        setProgress(null);
        setStaged(true);
      },
      (e: unknown) => {
        setBusy(false);
        setConfirming(false);
        setProgress(null);
        // Decir que no en el diálogo nativo cierra este también: la respuesta ya está dada.
        if (e instanceof IpcError && e.code === 'Cancelled') {
          onClose();
          return;
        }
        setError(reasonOf(e));
      },
    );
  };

  if (confirming && progress === null) return null;

  // Only while the order is pending: a late notice must not bring the bar back.
  const running = busy ? progress : null;
  const total = running?.total ?? 0;

  return (
    <ModalDialog
      title={t('update.title')}
      onDismiss={busy ? undefined : onClose}
      actions={
        staged ? (
          <button type="button" onClick={onClose}>
            {t('update.close')}
          </button>
        ) : canStage ? (
          <>
            <button type="button" disabled={busy} onClick={onClose}>
              {t('update.later')}
            </button>
            <button
              type="button"

              disabled={busy}
              onClick={openReleases}
            >
              {t('update.openReleases')}
            </button>
            <button type="button" className="btn-primary" disabled={busy} onClick={install}>
              {busy ? t('update.staging') : t('update.stage')}
            </button>
          </>
        ) : info.portable ? (
          <>
            <button type="button" onClick={onClose}>
              {t('update.close')}
            </button>
            <button type="button" className="btn-primary" onClick={openReleases}>
              {t('update.openReleases')}
            </button>
          </>
        ) : (
          <>
            <button type="button" disabled={busy} onClick={onClose}>
              {t('update.later')}
            </button>
            <button type="button" className="btn-primary" disabled={busy} onClick={install}>
              {busy ? t('update.installing') : t('update.install')}
            </button>
          </>
        )
      }
    >
      <p>
        <UntrustedText value={t('update.body', { version: info.version ?? '' })} />
      </p>
      {running !== null && (
        <>
          <p role="status">
            {t(running.phase === 'installing' ? 'update.installing' : 'update.staging')}
          </p>
          <ProgressBar
            label={t(running.phase === 'installing' ? 'update.installing' : 'update.staging')}
            done={total > 0 ? running.received : 0}
            total={total}
          />
          {total > 0 && (
            <p className="num">{`${number(Math.min(100, (running.received / total) * 100), 0)} %`}</p>
          )}
        </>
      )}
      {staged && (
        <p role="status">
          <UntrustedText value={t('update.staged', { version: info.version ?? '' })} />
        </p>
      )}
      {info.portable && !staged && (
        <>
          <p>{canStage ? t('update.portableStage') : t('update.portable')}</p>
          {info.releases_url !== null && <UntrustedText value={info.releases_url} selectable />}
        </>
      )}
      {info.notes !== null && info.notes !== '' && (
        <>
          <h3>{t('update.notes')}</h3>
          <ReleaseNotes notes={info.notes} />
        </>
      )}
      {error !== null && (
        <p className="settings-error" role="alert">
          <UntrustedText value={t('update.error', { reason: error })} />
        </p>
      )}
    </ModalDialog>
  );
}
