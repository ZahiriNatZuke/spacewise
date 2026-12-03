import { useEffect, useState } from 'react';

import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';
import type { CandidateDto, DriveDto } from '../../ipc/types';
import { DriveList } from './DriveList';
import { buildSegments, type Segment } from './model';
import { Recommendations } from './Recommendations';
import { ScanProgress } from './ScanProgress';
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
  const { api, state, selectDrive, setScanId } = useApp();
  const { t } = useI18n();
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
    <>
      <DriveList drives={drives} selected={state.drive} onSelect={selectDrive} />
      {drive === undefined ? (
        <p>{t('view.selectDrive')}</p>
      ) : (
        <>
          <p>
            <button
              type="button"
              className="btn btn-primary"
              disabled={scanning}
              onClick={scan.start}
            >
              {t('summary.scan')}
            </button>
          </p>
          {scanState.status === 'scanning' && (
            <ScanProgress
              progress={scanState.progress}
              cancelling={scanState.cancelling}
              onCancel={scan.cancel}
            />
          )}
          {scanState.status === 'starting' && <p role="status">{t('summary.starting')}</p>}
          {scanState.status === 'cancelled' && <p role="status">{t('summary.cancelled')}</p>}
          {scanState.status === 'failed' && (
            <p role="alert">{scanState.busy ? t('summary.busy') : t('summary.failed')}</p>
          )}
          {result === 'error' && doneId !== null && <p role="alert">{t('summary.resultError')}</p>}
          {result !== null && result !== 'error' && result.scanId === doneId && (
            <>
              <StowBar segments={result.data.segments} />
              <Recommendations items={result.data.items} />
            </>
          )}
        </>
      )}
    </>
  );
}
