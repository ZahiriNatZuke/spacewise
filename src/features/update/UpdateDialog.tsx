import { useState } from 'react';

import { useI18n } from '../../i18n';
import { IpcError, type UpdateInfoDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { useApp } from '../../app/state';
import { reasonOf } from '../settings/errors';
import { ModalDialog } from '../../components/ModalDialog';
import '../settings/settings.css';

/**
 * «Hay una versión nueva, ¿instalar?» (REQ-052). Las notas de versión vienen de internet: se
 * pintan siempre como texto plano, nunca como HTML ni Markdown. Instalar pide además la
 * confirmación nativa del backend, que decide si algo se descarga.
 */
export function UpdateDialog({ info, onClose }: { info: UpdateInfoDto; onClose: () => void }) {
  const { api } = useApp();
  const { t } = useI18n();
  const [busy, setBusy] = useState(false);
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
    setError(null);
    api.installUpdate().then(
      () => onClose(),
      (e: unknown) => {
        setBusy(false);
        // Decir que no en el diálogo nativo no es un error.
        if (e instanceof IpcError && e.code === 'Cancelled') return;
        setError(reasonOf(e));
      },
    );
  };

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
          <div className="settings-notes">
            <UntrustedText value={info.notes} />
          </div>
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
