import { useEffect, useMemo, useState } from 'react';

import { memoryScanId, useApp } from '../../app/state';
import { StateMessage } from '../../components/StateMessage';
import { useI18n, type MessageKey } from '../../i18n';
import { localeOf } from '../../i18n/format';
import { UntrustedText } from '../../lib/UntrustedText';
import type {
  CandidateDto,
  DriveDto,
  NodeView,
  ProtectedZoneDto,
  SavedScanDto,
} from '../../ipc/types';
import { SavedScanNotice } from '../cleanup/SavedScanNotice';
import { defaultSelection, isExecutable } from '../cleanup/cleanup-model';
import { CloudPanel } from '../cloud/CloudPanel';
import { CLOUD_DRIVE_NAME, canScan, DriveList, unsupportedFormat } from './DriveList';
import { buildSegments, type Segment, type SegmentKey } from './model';
import { ElevatedScan } from './ElevatedScan';
import { Recommendations } from './Recommendations';
import { ScanProgress } from './ScanProgress';
import { StowBar, StowEmpty } from './StowBar';
import { loadLastScan, saveLastScan, type SavedScan } from './last-scan';
import { isScanActive, scanStateFor } from './useScan';
import './summary.css';

const ROOT_ID = 0;
const PAGE = 50;

interface Result {
  segments: Segment[];
  items: CandidateDto[];
  zones: readonly ProtectedZoneDto[];
  /** Lo recuperable de todo el análisis, no solo de la primera página. */
  freeable: number;
}

const MEDIA_LABEL: Partial<Record<NonNullable<DriveDto['media']>, MessageKey>> = {
  nvme: 'summary.mediaNvme',
  ssd: 'summary.mediaSsd',
  hdd: 'summary.mediaHdd',
};

function mediaKey(drive: DriveDto): MessageKey {
  if (drive.media === 'removable' || (drive.media === undefined && drive.class === 'removable'))
    return 'drives.removable';
  if (drive.media === 'network' || drive.class === 'network') return 'drives.network';
  return MEDIA_LABEL[drive.media ?? 'unknown'] ?? 'summary.fixed';
}

/** La barra de un escaneo guardado, con el disco tal como estaba al escanearlo. */
function savedSegments(saved: SavedScanDto, drive: DriveDto, mode: 'disk' | 'logical'): Segment[] {
  const root: NodeView = {
    id: ROOT_ID,
    name: `${saved.letter}:\\`,
    kind: 'dir',
    category: 'other',
    logical: saved.logical_bytes,
    on_disk: saved.allocated_bytes,
    protected: false,
  };
  return buildSegments(
    root,
    { ...drive, total_bytes: saved.total_bytes, free_bytes: saved.free_bytes },
    mode,
    saved.category_bytes,
  );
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

/** Motivo por el que no se puede escanear esta unidad: otra se está escaneando, con enlace a ella. */
function ScanElsewhere({ letter, onGo }: { letter: string; onGo: (letter: string) => void }) {
  const { t } = useI18n();
  return (
    <p role="status" className="scan-elsewhere">
      {t('summary.scanElsewhereBefore')}
      <button type="button" className="link-btn" onClick={() => onGo(letter)}>
        {`${letter}:`}
      </button>
      {t('summary.scanElsewhereAfter')}
    </p>
  );
}

/** Resumen de la unidad elegida: lista de discos, escaneo, barra por categorías y recomendaciones. */
export function SummaryScreen() {
  const {
    api,
    state,
    selectDrive,
    setScanId,
    scan,
    scanLive,
    setPicked,
    reviewSelection,
    loadSaved,
    setView,
  } = useApp();
  const { t, bytes, lang, date, number } = useI18n();
  const drives = state.drives.status === 'ready' ? state.drives.drives : [];
  const drive: DriveDto | undefined = drives.find((d) => d.letter === state.drive);
  const [active, setActive] = useState<SegmentKey | null>(null);
  // Categoría elegida con un clic: vale solo para el análisis en el que se eligió.
  const [filterBy, setFilterBy] = useState<{ scanId: number; key: SegmentKey } | null>(null);
  const [result, setResult] = useState<{ scanId: number; data: Result } | 'error' | null>(null);
  // El escaneo vive en el estado de la app: aquí solo se ve el de esta unidad. Si otra se está
  // escaneando, esta no puede empezar (el backend hace uno a la vez).
  const scanState = scanStateFor(scan, state.drive);
  const otherScan =
    scan.letter !== null && scan.letter !== state.drive && isScanActive(scan.state)
      ? scan.letter
      : null;
  // Al volver a la vista, el escaneo ya terminado sigue en el estado compartido. Si después se
  // cargó un escaneo guardado, ese árbol ya no está en memoria: vale lo del estado de la app.
  const inMemory = memoryScanId(state);
  const doneId =
    scanState.status === 'done' && scanState.scanId === inMemory
      ? scanState.scanId
      : scanState.status === 'idle' ||
          scanState.status === 'cancelled' ||
          scanState.status === 'failed' ||
          scanState.status === 'done'
        ? state.scanId
        : null;
  // El árbol de esta unidad en memoria es su escaneo guardado (REQ-083): solo para mirar.
  const readOnly =
    state.readOnly !== null && doneId !== null && state.readOnly.scanId === doneId
      ? state.readOnly
      : null;
  const savedScan: SavedScanDto | undefined =
    state.drive === null ? undefined : state.saved[state.drive];
  const loading = state.loadingSaved !== null && state.loadingSaved === state.drive;
  const explore = (letter: string) => {
    if (readOnly !== null) {
      setView('explorer');
      return;
    }
    loadSaved(letter);
  };
  const { sizeMode } = state;
  const startScan = () => {
    if (drive !== undefined && canScan(drive)) scan.start(drive.letter);
  };

  const startElevated = (letter: string) => {
    if (drive !== undefined && unsupportedFormat(drive) === null) scan.start(letter, true);
  };

  // Un escaneo que acabó mientras se miraba otra unidad se recoge al abrir la suya.
  useEffect(() => {
    if (
      scanState.status !== 'done' ||
      state.drive === null ||
      state.scanId === scanState.scanId ||
      scanState.scanId !== inMemory
    )
      return;
    setScanId(state.drive, scanState.scanId, {
      scanId: scanState.scanId,
      files: scanState.event.files,
      elapsedMs: scanState.event.elapsed_ms,
      finishedAtMs: scanState.event.finished_at_ms,
    });
  }, [scanState, state.drive, state.scanId, setScanId, inMemory]);

  // Un escaneo guardado se pinta con el disco de entonces (capacidad y espacio libre).
  const barDrive = useMemo(
    () =>
      drive === undefined || readOnly === null || savedScan === undefined
        ? drive
        : { ...drive, total_bytes: savedScan.total_bytes, free_bytes: savedScan.free_bytes },
    [drive, readOnly, savedScan],
  );
  // Se vuelve a pedir también cuando el motor recalculó las recomendaciones (REQ-097).
  const revision = state.recommendationsRevision;
  // Lo borrado desde el análisis se descuenta de su categoría; un guardado se pinta como estaba.
  const freed =
    readOnly === null && state.cleaned !== null && state.cleaned.scanId === doneId
      ? state.cleaned.freed
      : undefined;
  useEffect(() => {
    if (doneId === null || barDrive === undefined) return;
    let alive = true;
    Promise.all([api.getNode(doneId, ROOT_ID), api.getRecommendations(doneId, 0, PAGE)]).then(
      ([view, page]) => {
        if (!alive) return;
        setResult({
          scanId: doneId,
          data: {
            segments: buildSegments(view.root, barDrive, sizeMode, view.category_bytes, freed),
            items: page.items,
            zones: page.protected_zones ?? [],
            freeable: page.total_freeable_bytes,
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
  }, [api, doneId, barDrive, sizeMode, revision, freed]);

  const resultData =
    result !== null && result !== 'error' && result.scanId === doneId ? result.data : null;
  // Lo que ya se limpió sobre este análisis deja de ofrecerse hasta el próximo.
  const cleaned = state.cleaned !== null && state.cleaned.scanId === doneId ? state.cleaned : null;
  const items = useMemo(() => {
    if (resultData === null) return undefined;
    if (cleaned === null) return resultData.items;
    const gone = new Set(cleaned.ids);
    return resultData.items.filter((c) => !gone.has(c.id));
  }, [resultData, cleaned]);
  const liveStats = doneId !== null && state.scanStats?.scanId === doneId ? state.scanStats : null;
  const stats =
    liveStats ??
    (readOnly !== null && savedScan !== undefined
      ? {
          scanId: readOnly.scanId,
          files: savedScan.files,
          elapsedMs: savedScan.elapsed_ms,
          finishedAtMs: savedScan.finished_at_ms,
        }
      : null);

  // El resumen del análisis queda guardado para enseñarlo la próxima vez que se abra la app.
  const letter = drive?.letter ?? null;
  const cleanedBytes = cleaned?.bytes ?? 0;
  useEffect(() => {
    if (resultData === null || liveStats === null || letter === null) return;
    const stats = liveStats;
    saveLastScan({
      version: 1,
      letter,
      finishedAtMs: stats.finishedAtMs,
      elapsedMs: stats.elapsedMs,
      files: stats.files,
      sizeMode,
      segments: resultData.segments,
      freeableBytes: resultData.freeable,
      cleanedBytes,
    });
  }, [resultData, liveStats, letter, sizeMode, cleanedBytes]);

  const filter = filterBy !== null && filterBy.scanId === doneId ? filterBy.key : null;
  const setFilter = (key: SegmentKey | null) =>
    setFilterBy(key === null || doneId === null ? null : { scanId: doneId, key });
  const selected = useMemo(() => {
    const executable = new Set((items ?? []).filter(isExecutable).map((c) => c.id));
    const base = state.picked ?? [...defaultSelection(items ?? [])];
    return new Set(base.filter((id) => executable.has(id)));
  }, [items, state.picked]);
  const chosen = (items ?? []).filter((c) => selected.has(c.id));
  const chosenBytes = chosen.reduce((sum, c) => sum + c.freeable_bytes, 0);
  // Una limpieza es una regla, como en la revisión: varias carpetas de la misma cuentan una vez.
  const cleanups = new Set(chosen.map((c) => c.rule_id)).size;
  const toggle = (id: number) => {
    const next = new Set(selected);
    if (!next.delete(id)) next.add(id);
    setPicked([...next]);
  };
  const toggleMany = (ids: readonly number[], on: boolean) => {
    const next = new Set(selected);
    for (const id of ids) {
      if (on) next.add(id);
      else next.delete(id);
    }
    setPicked([...next]);
  };

  if (state.drives.status !== 'ready') return null;
  const scanning = isScanActive(scanState);
  const analyzed = (at: { finishedAtMs: number; elapsedMs: number }) => {
    const finished = new Date(at.finishedAtMs);
    const time = new Intl.DateTimeFormat(localeOf(lang), { timeStyle: 'short' }).format(finished);
    const duration = formatDuration(at.elapsedMs);
    return finished.toDateString() === new Date().toDateString()
      ? t('summary.analyzedToday', { time, duration })
      : t('summary.analyzedOn', { date: date(at.finishedAtMs), time, duration });
  };
  const showEmpty = doneId === null && !scanning;
  // Sin escaneo guardado en disco queda el resumen del último análisis en el almacenamiento local.
  const saved: SavedScan | null =
    showEmpty && drive !== undefined && savedScan === undefined ? loadLastScan(drive.letter) : null;
  const saveError = scanState.status === 'done' ? scanState.saveError : undefined;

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
                    <span>{analyzed(stats)}</span>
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
              <button
                type="button"
                className="disk-scan"
                disabled={scanning || otherScan !== null}
                onClick={startScan}
              >
                <RescanIcon />
                {t('summary.rescan')}
              </button>
            ) : null}
            {scanState.status !== 'scanning' && (
              <ElevatedScan
                drive={drive}
                disabled={scanning || otherScan !== null}
                onStart={startElevated}
              />
            )}
          </header>
          {otherScan !== null && doneId !== null && (
            <ScanElsewhere letter={otherScan} onGo={selectDrive} />
          )}
          {drive.class === 'network' && (
            <p role="note" className="summary-strip">
              {t('drives.networkText')}
            </p>
          )}
          {drive.class === 'removable' && drive.recycle_bin && (
            <p role="note" className="summary-strip">
              {t('drives.removableBinText')}
            </p>
          )}
          {scanState.status === 'scanning' && (
            <ScanProgress
              drive={drive}
              progress={scanState.progress}
              elapsedMs={scanLive?.elapsedMs ?? 0}
            />
          )}
          {scanState.status === 'starting' && (
            <StateMessage kind="loading" title={t('summary.starting')} />
          )}
          {scanState.status === 'cancelled' && (
            <p role="status" className="summary-strip">
              {doneId !== null ? t('summary.cancelledKept') : t('summary.cancelled')}
            </p>
          )}
          {scanState.status === 'failed' && (
            <p role="alert" className="summary-strip" data-tone="error">
              {scanState.busy ? t('summary.busy') : t('summary.failed')}
            </p>
          )}
          {saveError !== undefined && (
            <p role="alert" className="summary-strip" data-tone="error">
              {saveError === 'disk_full' ? t('summary.saveDiskFull') : t('summary.saveFailed')}
            </p>
          )}
          {state.savedError === drive.letter && (
            <p role="alert" className="summary-strip" data-tone="error">
              {t('summary.savedLoadError')}
            </p>
          )}
          {result === 'error' && doneId !== null && (
            <p role="alert" className="summary-strip" data-tone="error">
              {t('summary.resultError')}
            </p>
          )}
          {doneId !== null &&
            (result === null || (result !== 'error' && result.scanId !== doneId)) && (
              <StateMessage kind="loading" title={t('cleanup.loading')} />
            )}
          {showEmpty && savedScan !== undefined && (
            <>
              <StowBar
                segments={savedSegments(savedScan, drive, sizeMode)}
                capacity={savedScan.total_bytes}
                active={active}
                onActive={setActive}
              />
              <section className="unscanned" aria-labelledby="unscanned-title">
                <h2 id="unscanned-title" className="unscanned-title">
                  {t('summary.savedTitle', { date: date(savedScan.finished_at_ms) })}
                </h2>
                <p className="unscanned-text">{t('summary.savedText')}</p>
                {savedScan.cleaned_items > 0 && (
                  <p className="unscanned-text">
                    {savedScan.cleaned_bytes > 0
                      ? t('summary.savedCleaned', { size: bytes(savedScan.cleaned_bytes) })
                      : t('summary.savedCleanedUnknown')}
                  </p>
                )}
                <div className="unscanned-action">
                  <button
                    type="button"
                    className="btn-primary"
                    disabled={loading}
                    aria-busy={loading || undefined}
                    onClick={() => explore(drive.letter)}
                  >
                    {t(loading ? 'summary.exploring' : 'summary.explore')}
                  </button>
                  {canScan(drive) && (
                    <button type="button" disabled={otherScan !== null} onClick={startScan}>
                      <RescanIcon />
                      {t('summary.rescan')}
                    </button>
                  )}
                  {otherScan !== null && <ScanElsewhere letter={otherScan} onGo={selectDrive} />}
                </div>
                {loading && (
                  <div className="unscanned-loading" role="status">
                    <progress aria-label={t('summary.exploring')} />
                    <p className="unscanned-text">{t('summary.exploringText')}</p>
                  </div>
                )}
              </section>
            </>
          )}
          {showEmpty && saved !== null && (
            <>
              <p role="status" className="summary-strip">
                {t('summary.lastScanStrip', { when: analyzed(saved) })}
              </p>
              <StowBar
                segments={saved.segments}
                capacity={drive.total_bytes}
                active={active}
                onActive={setActive}
              />
              <section className="unscanned" aria-labelledby="unscanned-title">
                <h2 id="unscanned-title" className="unscanned-title">
                  {t('summary.lastScanTitle')}
                </h2>
                <p className="unscanned-text">
                  {t('summary.lastScanText', { size: bytes(saved.freeableBytes) })}
                  {saved.cleanedBytes > 0 &&
                    ` ${t('summary.lastScanCleaned', { size: bytes(saved.cleanedBytes) })}`}
                </p>
                {canScan(drive) && (
                  <div className="unscanned-action">
                    <button
                      type="button"
                      className="btn-primary"
                      disabled={otherScan !== null}
                      onClick={startScan}
                    >
                      <RescanIcon />
                      {t('summary.rescan')}
                    </button>
                    <ElevatedScan
                      drive={drive}
                      disabled={otherScan !== null}
                      onStart={startElevated}
                    />
                    {otherScan !== null && <ScanElsewhere letter={otherScan} onGo={selectDrive} />}
                  </div>
                )}
              </section>
            </>
          )}
          {showEmpty && saved === null && savedScan === undefined && (
            <>
              <StowEmpty capacity={drive.total_bytes} free={drive.free_bytes} />
              <section className="unscanned" aria-labelledby="unscanned-title">
                <h2 id="unscanned-title" className="unscanned-title">
                  {t('summary.emptyTitle')}
                </h2>
                <p className="unscanned-text">{t('summary.emptyText')}</p>
                {drive.cloud !== undefined ? (
                  <p className="unscanned-text" role="note">
                    {t('drives.cloudText', { provider: CLOUD_DRIVE_NAME[drive.cloud] })}
                  </p>
                ) : unsupportedFormat(drive) !== null ? (
                  <p className="unscanned-text" role="note">
                    {t('drives.unsupportedText', { fs: unsupportedFormat(drive) ?? '' })}
                  </p>
                ) : !canScan(drive) ? null : (
                  <div className="unscanned-action">
                    <button
                      type="button"
                      className="btn-primary"
                      disabled={otherScan !== null}
                      onClick={startScan}
                    >
                      {t('summary.scan')}
                    </button>
                    <ElevatedScan
                      drive={drive}
                      disabled={otherScan !== null}
                      onStart={startElevated}
                    />
                    {otherScan !== null && <ScanElsewhere letter={otherScan} onGo={selectDrive} />}
                  </div>
                )}
              </section>
            </>
          )}
          {resultData !== null && readOnly !== null && (
            <>
              <p role="status" className="summary-strip">
                {t('summary.savedStrip', { date: date(readOnly.finishedAtMs) })}
              </p>
              {cleaned !== null && (
                <p className="summary-strip">
                  {cleaned.bytes > 0
                    ? t('summary.savedCleaned', { size: bytes(cleaned.bytes) })
                    : t('summary.savedCleanedUnknown')}
                </p>
              )}
              <StowBar
                segments={resultData.segments}
                capacity={barDrive?.total_bytes ?? drive.total_bytes}
                active={active ?? filter}
                onActive={setActive}
                filter={filter}
                onFilter={setFilter}
                pin
              />
              <p className="summary-strip">
                {t('summary.estimated', { date: date(readOnly.finishedAtMs) })}
              </p>
              <Recommendations
                items={items ?? []}
                zones={resultData.zones}
                active={active}
                onActive={setActive}
                filter={filter}
                onClearFilter={() => setFilter(null)}
              />
              <SavedScanNotice
                finishedAtMs={readOnly.finishedAtMs}
                onScanNow={startScan}
                disabled={scanning || otherScan !== null || !canScan(drive)}
              />
            </>
          )}
          {resultData !== null && readOnly === null && (
            <>
              {cleaned !== null && (
                <p role="status" className="summary-strip">
                  {cleaned.bytes > 0
                    ? t('summary.cleanedSince', { size: bytes(cleaned.bytes) })
                    : t('summary.cleanedSinceUnknown')}
                </p>
              )}
              <StowBar
                segments={resultData.segments}
                capacity={drive.total_bytes}
                active={active ?? filter}
                onActive={setActive}
                animate={scanState.status === 'done'}
                filter={filter}
                onFilter={setFilter}
                pin
              />
              <Recommendations
                items={items ?? []}
                zones={resultData.zones}
                selected={selected}
                onToggle={toggle}
                onToggleMany={toggleMany}
                active={active}
                onActive={setActive}
                filter={filter}
                onClearFilter={() => setFilter(null)}
              />
              <div className="summary-dock">
                <p className="summary-dock-sum">
                  {chosen.length === 0 ? (
                    t('summary.selectedNone')
                  ) : (
                    <>
                      <b className="num">{bytes(chosenBytes)}</b>{' '}
                      {cleanups === 1
                        ? t('summary.selectedOne')
                        : t('summary.selectedMany', { count: cleanups })}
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
          {/* «Liberar espacio» solo con el análisis vivo: un escaneo guardado no actúa (REQ-084). */}
          <CloudPanel
            letter={drive.letter}
            scanId={doneId !== null && state.scanId === doneId && readOnly === null ? doneId : null}
            cloudDrive={drive.cloud !== undefined}
          />
        </>
      )}
    </div>
  );
}
