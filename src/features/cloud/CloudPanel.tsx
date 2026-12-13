import { useEffect, useState } from 'react';

import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';
import type { CloudStorageDto, IpcApi } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { reasonOf } from '../settings/errors';
import { drivefsDisplay, drivefsTextKey, PROVIDER_LABEL, rootsOnDrive } from './cloud-model';
import { FreeUpDialog } from './FreeUpDialog';
import './cloud.css';

// Medir recorre cada carpeta de sincronización: se hace una vez por sesión (por cliente IPC) y se
// repite solo con «Volver a medir».
const measured = new WeakMap<IpcApi, Promise<CloudStorageDto>>();

function measure(api: IpcApi, again: boolean): Promise<CloudStorageDto> {
  const known = measured.get(api);
  if (known !== undefined && !again) return known;
  const next = api.getCloudStorage();
  measured.set(api, next);
  // Un fallo no se queda guardado: la próxima vez se vuelve a intentar.
  next.catch(() => {
    if (measured.get(api) === next) measured.delete(api);
  });
  return next;
}

interface Props {
  /** Unidad que se está mirando. */
  letter: string;
  /** Análisis vivo de esa unidad: sin él no se ofrece liberar espacio (REQ-088). */
  scanId: number | null;
  /** La unidad es la virtual de Google Drive: se enseña siempre su caché (REQ-087). */
  cloudDrive?: boolean;
}

/**
 * Carpetas de la nube de esta unidad (REQ-087): lo que ocupa en el equipo, lo que está solo en la
 * nube y lo que está marcado para quedarse. Con OneDrive ofrece «Liberar espacio» (REQ-088). La
 * caché de Google Drive para ordenadores se mide y se explica cómo reducirla; nunca se toca.
 */
export function CloudPanel({ letter, scanId, cloudDrive = false }: Props) {
  const { api } = useApp();
  const { t, bytes, number } = useI18n();
  const [data, setData] = useState<CloudStorageDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [freeUp, setFreeUp] = useState(false);

  // 0: la medida de la sesión; cada «Volver a medir» la repite.
  const [round, setRound] = useState(0);

  useEffect(() => {
    let alive = true;
    measure(api, round > 0).then(
      (dto) => {
        if (!alive) return;
        setData(dto);
        setError(null);
      },
      (e: unknown) => {
        if (alive) setError(reasonOf(e));
      },
    );
    return () => {
      alive = false;
    };
  }, [api, round]);

  const remeasure = () => {
    setData(null);
    setError(null);
    setRound((r) => r + 1);
  };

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
  if (data === null) {
    return cloudDrive ? (
      <section className="cloud-panel" aria-labelledby="cloud-title" aria-busy="true">
        <h2 id="cloud-title" className="cloud-title">
          {t('cloud.title')}
        </h2>
        <p className="cloud-note">{t('cloud.loading')}</p>
      </section>
    ) : null;
  }

  const roots = rootsOnDrive(data.roots, letter);
  // Una caché pequeña en una unidad física no justifica la sección: como mucho, una línea.
  const display = drivefsDisplay(data.drivefs, letter, cloudDrive);
  const drivefs = display === 'full' ? data.drivefs : undefined;
  const drivefsLine = display === 'line' && roots.length > 0 ? data.drivefs : undefined;
  if (roots.length === 0 && drivefs === undefined && !cloudDrive) return null;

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
      {roots.length === 0 && drivefs === undefined && (
        <p className="cloud-note">{t('cloud.none')}</p>
      )}
      <ul className="cloud-roots">
        {roots.map((root) => (
          <li key={root.id} className="cloud-root">
            <p className="cloud-root-name">
              <UntrustedText value={root.name} />
              <span className="tag">{t(PROVIDER_LABEL[root.provider])}</span>
            </p>
            <p className="cloud-root-path">
              <UntrustedText value={root.path} />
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
                    count: number(root.files, 0),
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
            {t(drivefsTextKey(drivefs, letter), {
              drive: drivefs.drive.toUpperCase(),
              cache: bytes(drivefs.content_cache_bytes),
              total: bytes(drivefs.total_bytes),
              accounts:
                drivefs.accounts === 1
                  ? t('cloud.drivefsAccountsOne')
                  : t('cloud.drivefsAccountsMany', { count: number(drivefs.accounts, 0) }),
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
