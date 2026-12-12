import { useState } from 'react';

import { useI18n } from '../../i18n';
import { IpcError, type UpdateInfoDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { useApp } from '../../app/state';
import { reasonOf } from '../settings/errors';
import { ModalDialog } from '../../components/ModalDialog';
import { ReleaseNotes } from './ReleaseNotes';
import '../settings/settings.css';

/**
 * «Hay una versión nueva, ¿instalar?» (REQ-052). Las notas de versión vienen de internet: nunca
 * se pintan como HTML; solo títulos, viñetas y negrita (`ReleaseNotes`). Instalar pide además la
 * confirmación nativa del backend, que decide si algo se descarga. Mientras esa confirmación está
 * abierta este diálogo se oculta, para que no haya dos avisos a la vez.
 */
export function UpdateDialog({ info, onClose }: { info: UpdateInfoDto; onClose: () => void }) {
  const { api } = useApp();
  const { t } = useI18n();
  const [busy, setBusy] = useState(false);
  // La confirmación nativa está abierta: este diálogo no se pinta hasta que responda.
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState<string | null>(null);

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
    api.installUpdate().then(
      () => onClose(),
      (e: unknown) => {
        setBusy(false);
        setConfirming(false);
        // Decir que no en el diálogo nativo cierra este también: la respuesta ya está dada.
        if (e instanceof IpcError && e.code === 'Cancelled') {
          onClose();
          return;
        }
        setError(reasonOf(e));
      },
    );
  };

  if (confirming) return null;

  return (
    <ModalDialog
      title={t('update.title')}
      onDismiss={busy ? undefined : onClose}
      actions={
        info.portable ? (
          <>
            <button type="button" className="settings-button" onClick={onClose}>
              {t('update.close')}
            </button>
            <button
              type="button"
              className="settings-button settings-button-primary"
              onClick={openReleases}
            >
              {t('update.openReleases')}
            </button>
          </>
        ) : (
          <>
            <button type="button" className="settings-button" disabled={busy} onClick={onClose}>
              {t('update.later')}
            </button>
            <button
              type="button"
              className="settings-button settings-button-primary"
              disabled={busy}
              onClick={install}
            >
              {busy ? t('update.installing') : t('update.install')}
            </button>
          </>
        )
      }
    >
      <p>
        <UntrustedText value={t('update.body', { version: info.version ?? '' })} />
      </p>
      {info.portable && (
        <>
          <p>{t('update.portable')}</p>
          {info.releases_url !== null && <UntrustedText value={info.releases_url} />}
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
