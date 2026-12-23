import { useState } from 'react';

import { useI18n } from '../../i18n';
import { UntrustedText } from '../../lib/UntrustedText';
import { drivefsDisplay, PROVIDER_LABEL, rootsOnDrive } from './cloud-model';
import { FreeUpDialog } from './FreeUpDialog';
import { useCloudStorage } from './useCloudStorage';
import './cloud.css';

interface Props {
  /** Unidad que se está mirando. */
  letter: string;
  /** Análisis vivo de esa unidad: sin él no se ofrece liberar espacio (REQ-088). */
  scanId: number | null;
}

/**
 * Carpetas de la nube de esta unidad (REQ-087): lo que ocupa en el equipo, lo que está solo en la
 * nube y lo que está marcado para quedarse. Con OneDrive ofrece «Liberar espacio» (REQ-088). La
 * caché de Google Drive para ordenadores se mide y se explica cómo reducirla; nunca se toca.
 */
export function CloudPanel({ letter, scanId }: Props) {
  const { t, bytes, number } = useI18n();
  const { data, error, measuring, remeasure } = useCloudStorage();
  const [freeUp, setFreeUp] = useState(false);

  if (error !== null) {
    return (
      <section className="cloud-panel" aria-labelledby="cloud-title">
        <h2 id="cloud-title" className="cloud-title">
          {t('cloud.title')}
        </h2>
        <p role="alert" className="cloud-note">
          <UntrustedText value={t('cloud.error', { reason: error })} />
        </p>
      </section>
    );
  }
  if (data === null) return null;

  const roots = rootsOnDrive(data.roots, letter);
  // Una caché pequeña en una unidad física no justifica la sección: como mucho, una línea.
  const display = drivefsDisplay(data.drivefs, letter);
  const drivefs = display === 'full' ? data.drivefs : undefined;
  const drivefsLine = display === 'line' && roots.length > 0 ? data.drivefs : undefined;
  if (roots.length === 0 && drivefs === undefined) return null;

  return (
    <section className="cloud-panel" aria-labelledby="cloud-title">
      <header className="cloud-head">
        <h2 id="cloud-title" className="cloud-title">
          {t('cloud.title')}
        </h2>
        <button type="button" className="link-btn" onClick={remeasure}>
          {t('cloud.remeasure')}
        </button>
      </header>
      {measuring && (
        <p role="status" className="cloud-note">
          {t('cloud.screen.measuring')}
        </p>
      )}
      <ul className="cloud-roots">
        {roots.map((root) => (
          <li key={root.id} className="cloud-root">
            <p className="cloud-root-name">
              <UntrustedText value={root.name} />
              <span className="tag">{t(PROVIDER_LABEL[root.provider])}</span>
            </p>
            <p className="cloud-root-path">
              <UntrustedText value={root.path} selectable />
            </p>
            {root.measured ? (
              <>
                <dl className="cloud-sizes">
                  <div>
                    <dt>{t('cloud.local')}</dt>
                    <dd className="num">{bytes(root.local_bytes)}</dd>
                  </div>
                  <div>
                    <dt>{t('cloud.online')}</dt>
                    <dd className="num">{bytes(root.online_only_bytes)}</dd>
                  </div>
                  <div>
                    <dt>{t('cloud.pinned')}</dt>
                    <dd className="num">{bytes(root.pinned_bytes)}</dd>
                  </div>
                </dl>
                <p className="cloud-note">
                  {t('cloud.files', {
                    count: root.files,
                    online: number(root.online_only_files, 0),
                  })}
                </p>
              </>
            ) : (
              <p className="cloud-note">{t('cloud.notMeasured')}</p>
            )}
            {root.can_free_up ? (
              <div className="cloud-action">
                <button
                  type="button"
                  className="btn-primary"
                  disabled={scanId === null}
                  onClick={() => setFreeUp(true)}
                >
                  {t('cloud.freeUp')}
                </button>
                {scanId === null && <p className="cloud-note">{t('cloud.freeUpNeedsScan')}</p>}
              </div>
            ) : (
              <p className="cloud-note">{t('cloud.measureOnly')}</p>
            )}
          </li>
        ))}
      </ul>
      {drivefs !== undefined && (
        <div className="cloud-drivefs">
          <h3>{t('cloud.drivefsTitle')}</h3>
          <p>
            {t('cloud.drivefsText', {
              drive: drivefs.drive.toUpperCase(),
              cache: bytes(drivefs.content_cache_bytes),
              total: bytes(drivefs.total_bytes),
              accounts: t('cloud.drivefsAccounts', { count: drivefs.accounts }),
            })}
          </p>
          <p className="cloud-note">{t('cloud.drivefsGuidance')}</p>
        </div>
      )}
      {drivefsLine !== undefined && (
        <p className="cloud-note">
          {t('cloud.drivefsLine', {
            drive: drivefsLine.drive.toUpperCase(),
            cache: bytes(drivefsLine.content_cache_bytes),
          })}
        </p>
      )}
      {freeUp && scanId !== null && (
        <FreeUpDialog
          scanId={scanId}
          onClose={() => {
            setFreeUp(false);
            remeasure();
          }}
        />
      )}
    </section>
  );
}
