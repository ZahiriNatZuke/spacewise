import { useEffect, useState } from 'react';

import { useApp } from '../../app/state';
import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';
import { UntrustedText } from '../../lib/UntrustedText';
import type { CandidateDto, DriveDto } from '../../ipc/types';
import { DriveList } from './DriveList';
import { buildSegments, type Segment } from './model';
import { Recommendations } from './Recommendations';
import { ScanProgress } from './ScanProgress';
import { scanLiveOf } from './scan-model';
import { StowBar } from './StowBar';
import { useScan } from './useScan';
import './summary.css';

const ROOT_ID = 0;
const PAGE = 50;

interface Result {
  segments: Segment[];
  items: CandidateDto[];
}

/** Resumen de la unidad elegida: lista de discos, escaneo, barra por categorías y recomendaciones. */
export function SummaryScreen() {
  const { api, state, selectDrive, setScanId, setScanLive } = useApp();
  const { t, bytes } = useI18n();
  const drives = state.drives.status === 'ready' ? state.drives.drives : [];
  const drive: DriveDto | undefined = drives.find((d) => d.letter === state.drive);
  const scan = useScan(api, state.drive, setScanId);
  const [result, setResult] = useState<{ scanId: number; data: Result } | 'error' | null>(null);
  const scanState = scan.state;
  // Al volver a la vista, el escaneo ya terminado sigue en el estado compartido.
  const doneId =
    scanState.status === 'done'
      ? scanState.scanId
      : scanState.status === 'idle'
        ? state.scanId
        : null;
  const { sizeMode } = state;
  const liveProgress = scanState.status === 'scanning' ? scanState.progress : null;
  const scanningNow = scanState.status === 'scanning' || scanState.status === 'starting';
  const driveLetter = drive?.letter;

  // El riel enseña el avance del disco que se escanea, aunque se mire otra pantalla.
  useEffect(() => {
    if (drive === undefined || !scanningNow) {
      setScanLive(null);
      return;
    }
    setScanLive(
      liveProgress === null
        ? { letter: drive.letter, percent: 0, elapsedMs: 0 }
        : scanLiveOf(drive.letter, drive, liveProgress),
    );
  }, [drive, scanningNow, liveProgress, setScanLive]);
  useEffect(() => () => setScanLive(null), [driveLetter, setScanLive]);

  useEffect(() => {
    if (doneId === null || drive === undefined) return;
    let alive = true;
    Promise.all([api.getNode(doneId, ROOT_ID), api.getRecommendations(doneId, 0, PAGE)]).then(
      ([view, page]) => {
        if (!alive) return;
        setResult({
          scanId: doneId,
          data: { segments: buildSegments(view.root, drive, sizeMode), items: page.items },
        });
      },
      () => {
        if (alive) setResult('error');
      },
    );
    return () => {
      alive = false;
    };
  }, [api, doneId, drive, sizeMode]);

  if (state.drives.status !== 'ready') return null;
  const scanning = scanState.status === 'starting' || scanState.status === 'scanning';

  return (
    <div className="summary">
      {drive === undefined ? (
        <>
          <StateMessage title={t('view.selectDrive')} />
          <DriveList drives={drives} selected={state.drive} onSelect={selectDrive} />
        </>
      ) : (
        <>
          <header className="disk-head">
            <div className="disk-id">
              <h2 className="disk-title">
                <UntrustedText value={`${drive.letter}:`} />
              </h2>
              <p className="disk-meta">
                <span>
                  {drive.class === 'removable' ? t('drives.removable') : t('summary.fixed')}
                </span>
                <span className="disk-sep" aria-hidden="true">
                  {'/'}
                </span>
                <span className="num">
                  {t('summary.driveCapacity', {
                    free: bytes(drive.free_bytes),
                    total: bytes(drive.total_bytes),
                  })}
                </span>
              </p>
            </div>
            {scanState.status === 'scanning' ? (
              <button
                type="button"
                className="disk-scan"
                disabled={scanState.cancelling}
                onClick={scan.cancel}
              >
                {scanState.cancelling ? t('summary.cancelling') : t('summary.cancel')}
              </button>
            ) : (
              <button type="button" className="disk-scan" disabled={scanning} onClick={scan.start}>
                {t('summary.scan')}
              </button>
            )}
          </header>
          {scanState.status === 'scanning' && (
            <ScanProgress drive={drive} progress={scanState.progress} />
          )}
          {scanState.status === 'starting' && (
            <StateMessage kind="loading" title={t('summary.starting')} />
          )}
          {scanState.status === 'cancelled' && (
            <p role="status" className="summary-note">
              {t('summary.cancelled')}
            </p>
          )}
          {scanState.status === 'failed' && (
            <StateMessage
              kind="error"
              title={scanState.busy ? t('summary.busy') : t('summary.failed')}
            />
          )}
          {result === 'error' && doneId !== null && (
            <StateMessage kind="error" title={t('summary.resultError')} />
          )}
          {doneId !== null &&
            (result === null || (result !== 'error' && result.scanId !== doneId)) && (
              <StateMessage kind="loading" title={t('cleanup.loading')} />
            )}
          {result !== null && result !== 'error' && result.scanId === doneId && (
            <>
              <StowBar segments={result.data.segments} capacity={drive.total_bytes} />
              <Recommendations items={result.data.items} />
            </>
          )}
        </>
      )}
    </div>
  );
}
