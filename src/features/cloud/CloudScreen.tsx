import { useEffect, useRef, useState } from 'react';

import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';
import type { DriveDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { Explorer } from '../explorer/Explorer';
import { reasonOf } from '../settings/errors';
import { SettingRow } from '../settings/SettingRow';
import { driveDisplayName } from '../../lib/drive-label';
import { isScanActive, scanStateFor } from '../summary/useScan';
import { cloudDriveName } from './cloud-model';
import { useCloudStorage } from './useCloudStorage';
import './cloud.css';

/** Nodo raíz del mapa. */
const ROOT_ID = 0;

/**
 * La unidad virtual de la nube (REQ-028): cuánto ocupa en este equipo, cómo reducirlo, dónde se
 * mira la cuenta y su mapa. El mapa solo se mira (REQ-029): lee nombres y tamaños, no se limpia
 * nada desde él y el análisis del disco sigue como estaba.
 */
export function CloudScreen({ drive }: { drive: DriveDto }) {
  const { api, state, cloudScan } = useApp();
  const { t, bytes, number } = useI18n();
  const { data, error, remeasure } = useCloudStorage();
  const [showMap, setShowMap] = useState(false);
  const [openError, setOpenError] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  const name = cloudDriveName(drive);
  const map = state.cloudMap?.letter === drive.letter ? state.cloudMap : null;
  const scan = scanStateFor(cloudScan, drive.letter);
  const scanning = isScanActive(scan);
  const mapping = showMap && map !== null;

  // Al entrar en el mapa o salir de él, el foco va al título.
  const before = useRef(mapping);
  useEffect(() => {
    if (before.current === mapping) return;
    before.current = mapping;
    ref.current?.querySelector('h1')?.focus();
  }, [mapping]);

  const viewMap = () => {
    setShowMap(true);
    cloudScan.start(drive.letter);
  };
  const openAccount = () => {
    setOpenError(null);
    api.openCloudStorage(drive.letter).catch((e: unknown) => setOpenError(reasonOf(e)));
  };

  const progress = scanning && (
    <div className="settings-row">
      <p role="status">
        {t('cloud.map.reading')}
        {scan.status === 'scanning' &&
          scan.progress !== null &&
          ` ${t('cloud.map.found', { count: number(scan.progress.entries, 0) })}`}
      </p>
      <button type="button" onClick={cloudScan.cancel}>
        {t('cloud.cancel')}
      </button>
    </div>
  );

  if (mapping) {
    return (
      <div ref={ref}>
        <header className="clean-head cloud-map-head">
          <div>
            <h1 tabIndex={-1}>{t('cloud.map.title', { name: untrustedLabel(name) })}</h1>
            <p className="clean-meta">{t('cloud.map.only')}</p>
          </div>
          <button type="button" onClick={() => setShowMap(false)}>
            {t('cloud.map.back')}
          </button>
        </header>
        {progress}
        <Explorer
          key={map.scanId}
          api={api}
          scanId={map.scanId}
          rootId={ROOT_ID}
          sizeMode="logical"
          canOpen={false}
        />
      </div>
    );
  }

  const cache = data?.drivefs;
  const home =
    cache === undefined || state.drives.status !== 'ready'
      ? undefined
      : state.drives.drives.find((d) => d.letter === cache.drive.toUpperCase());
  const where = home === undefined ? `${cache?.drive ?? ''}:` : driveDisplayName(home);
  return (
    <div className="cloud-screen" ref={ref}>
      <header>
        <h1 tabIndex={-1}>
          <UntrustedText value={name} />
        </h1>
        <p className="cloud-note">{t('cloud.screen.about')}</p>
      </header>

      <section className="cloud-here" aria-label={t('cloud.screen.here')} aria-busy={data === null}>
        {error !== null ? (
          <p role="alert">
            <UntrustedText value={t('cloud.error', { reason: error })} />
          </p>
        ) : data === null ? (
          <p>{t('cloud.screen.measuring')}</p>
        ) : cache === undefined ? (
          <p>{t('cloud.screen.unknown')}</p>
        ) : (
          <>
            <p className="cloud-here-size">
              {t('cloud.screen.uses', { size: bytes(cache.total_bytes) })}
            </p>
            <p>
              {t('cloud.screen.copies', { size: bytes(cache.content_cache_bytes) })}{' '}
              {cache.drive !== '' && (
                <UntrustedText value={t('cloud.screen.where', { drive: where })} />
              )}
            </p>
          </>
        )}
        {(error !== null || data !== null) && (
          <button type="button" className="link-btn" onClick={remeasure}>
            {t('cloud.remeasure')}
          </button>
        )}
      </section>

      <div className="settings-lines">
        <SettingRow
          id="cloud-less"
          title={t('cloud.screen.lessTitle')}
          hint={t('cloud.drivefsGuidance')}
        />
        <SettingRow
          id="cloud-account"
          title={t('cloud.screen.accountTitle')}
          hint={t('cloud.screen.accountHint')}
          control={
            <button type="button" onClick={openAccount}>
              {t('cloud.screen.accountOpen')}
            </button>
          }
        >
          {openError !== null && (
            <p role="alert" className="settings-error">
              <UntrustedText value={t('cloud.screen.accountError', { reason: openError })} />
            </p>
          )}
        </SettingRow>
        <SettingRow
          id="cloud-map"
          title={t('cloud.map.heading')}
          hint={t('cloud.map.hint')}
          control={
            !scanning && (
              <button type="button" onClick={viewMap}>
                {t('cloud.map.view')}
              </button>
            )
          }
        >
          {progress}
          {scan.status === 'failed' && (
            <p role="alert" className="settings-error">
              {t(scan.busy ? 'cloud.map.busy' : 'cloud.map.failed')}
            </p>
          )}
        </SettingRow>
      </div>
    </div>
  );
}
