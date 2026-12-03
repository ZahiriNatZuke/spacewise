import { useCallback, useEffect, useMemo, useState } from 'react';

import { useApp } from '../../app/state';
import { StateMessage } from '../../components/StateMessage';
import { useI18n, type MessageKey } from '../../i18n';
import { localeOf } from '../../i18n/format';
import { UntrustedText } from '../../lib/UntrustedText';
import type { CandidateDto, DriveDto, FinishedEvent, ProtectedZoneDto } from '../../ipc/types';
import { defaultSelection, isExecutable } from '../cleanup/cleanup-model';
import { DriveList } from './DriveList';
import { buildSegments, type Segment, type SegmentKey } from './model';
import { Recommendations } from './Recommendations';
import { ScanProgress } from './ScanProgress';
import { scanLiveOf } from './scan-model';
import { StowBar, StowEmpty } from './StowBar';
import { useScan } from './useScan';
import './summary.css';

const ROOT_ID = 0;
const PAGE = 50;

interface Result {
  segments: Segment[];
  items: CandidateDto[];
  zones: readonly ProtectedZoneDto[];
}

const MEDIA_LABEL: Partial<Record<NonNullable<DriveDto['media']>, MessageKey>> = {
  nvme: 'summary.mediaNvme',
  ssd: 'summary.mediaSsd',
  hdd: 'summary.mediaHdd',
};

function mediaKey(drive: DriveDto): MessageKey {
  if (drive.media === 'removable' || (drive.media === undefined && drive.class === 'removable'))
    return 'drives.removable';
  return MEDIA_LABEL[drive.media ?? 'unknown'] ?? 'summary.fixed';
}

/** `38 s` o `2 min 5 s`: la duración del análisis, sin decimales. */
export function formatDuration(ms: number): string {
  const total = Math.max(1, Math.round(ms / 1000));
  const m = Math.floor(total / 60);
  return m === 0 ? `${total} s` : `${m} min ${total % 60} s`;
}

function RescanIcon() {
  return (
    <svg className="btn-icon" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M13 8a5 5 0 1 1-1.6-3.7M13 2.5v3h-3" />
    </svg>
  );
}

/** Resumen de la unidad elegida: lista de discos, escaneo, barra por categorías y recomendaciones. */
export function SummaryScreen() {
  const { api, state, selectDrive, setScanId, setScanLive, setPicked, reviewSelection } = useApp();
  const { t, bytes, lang, date, number } = useI18n();
  const drives = state.drives.status === 'ready' ? state.drives.drives : [];
  const drive: DriveDto | undefined = drives.find((d) => d.letter === state.drive);
  const onScanDone = useCallback(
    (scanId: number, event: FinishedEvent) =>
      setScanId(scanId, {
        scanId,
        files: event.files,
        elapsedMs: event.elapsed_ms,
        finishedAtMs: event.finished_at_ms,
      }),
    [setScanId],
  );
  const scan = useScan(api, state.drive, onScanDone);
  const [active, setActive] = useState<SegmentKey | null>(null);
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
          data: {
            segments: buildSegments(view.root, drive, sizeMode),
            items: page.items,
            zones: page.protected_zones ?? [],
          },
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

  const resultData =
    result !== null && result !== 'error' && result.scanId === doneId ? result.data : null;
  const items = resultData?.items;
  const selected = useMemo(() => {
    const executable = new Set((items ?? []).filter(isExecutable).map((c) => c.id));
    const base = state.picked ?? [...defaultSelection(items ?? [])];
    return new Set(base.filter((id) => executable.has(id)));
  }, [items, state.picked]);
  const chosen = (items ?? []).filter((c) => selected.has(c.id));
  const chosenBytes = chosen.reduce((sum, c) => sum + c.freeable_bytes, 0);
  const toggle = (id: number) => {
    const next = new Set(selected);
    if (!next.delete(id)) next.add(id);
    setPicked([...next]);
  };

  if (state.drives.status !== 'ready') return null;
  const scanning = scanState.status === 'starting' || scanState.status === 'scanning';
  const stats = doneId !== null && state.scanStats?.scanId === doneId ? state.scanStats : null;
  const finished = stats === null ? null : new Date(stats.finishedAtMs);
  const sameDay = finished !== null && finished.toDateString() === new Date().toDateString();
  const time =
    finished === null
      ? ''
      : new Intl.DateTimeFormat(localeOf(lang), { timeStyle: 'short' }).format(finished);
  const duration = stats === null ? '' : formatDuration(stats.elapsedMs);
  const showEmpty = doneId === null && !scanning;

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
                <UntrustedText
                  value={
                    drive.label === undefined || drive.label === ''
                      ? `${drive.letter}:`
                      : `${drive.label} (${drive.letter}:)`
                  }
                />
              </h2>
              <p className="disk-meta">
                <span>
                  {t(mediaKey(drive))}
                  {drive.filesystem !== undefined && drive.filesystem !== '' && (
                    <>
                      {' · '}
                      <UntrustedText value={drive.filesystem} />
                    </>
                  )}
                </span>
                {stats !== null && (
                  <>
                    <span className="disk-sep" aria-hidden="true">
                      {'/'}
                    </span>
                    <span>
                      {sameDay
                        ? t('summary.analyzedToday', { time, duration })
                        : t('summary.analyzedOn', {
                            date: date(stats.finishedAtMs),
                            time,
                            duration,
                          })}
                    </span>
                    <span className="disk-sep" aria-hidden="true">
                      {'/'}
                    </span>
                    <span className="num">
                      {t('summary.scanFiles', { count: number(stats.files, 0) })}
                    </span>
                  </>
                )}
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
            ) : doneId !== null ? (
              <button type="button" className="disk-scan" disabled={scanning} onClick={scan.start}>
                <RescanIcon />
                {t('summary.rescan')}
              </button>
            ) : (
              <button
                type="button"
                className="disk-scan btn-primary"
                disabled={scanning}
                onClick={scan.start}
              >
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
          {showEmpty && (
            <>
              <StowEmpty capacity={drive.total_bytes} free={drive.free_bytes} />
              <StateMessage title={t('summary.emptyTitle')} text={t('summary.emptyText')} />
            </>
          )}
          {resultData !== null && (
            <>
              <StowBar
                segments={resultData.segments}
                capacity={drive.total_bytes}
                active={active}
                onActive={setActive}
                animate={scanState.status === 'done'}
              />
              <Recommendations
                items={resultData.items}
                zones={resultData.zones}
                selected={selected}
                onToggle={toggle}
                active={active}
                onActive={setActive}
              />
              <div className="summary-dock">
                <p className="summary-dock-sum">
                  {chosen.length === 0 ? (
                    t('summary.selectedNone')
                  ) : (
                    <>
                      <b className="num">{bytes(chosenBytes)}</b>{' '}
                      {chosen.length === 1
                        ? t('summary.selectedOne')
                        : t('summary.selectedMany', { count: chosen.length })}
                    </>
                  )}
                </p>
                <button
                  type="button"
                  className="btn-primary"
                  disabled={chosen.length === 0}
                  onClick={() => reviewSelection(chosen.map((c) => c.id))}
                >
                  {t('summary.reviewButton')}{' '}
                  {chosen.length > 0 && <span className="num">{bytes(chosenBytes)}</span>}
                </button>
              </div>
            </>
          )}
        </>
      )}
    </div>
  );
}
