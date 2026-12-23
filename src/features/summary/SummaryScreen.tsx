import { Loader } from '../../components/Loader';
import { useEffect, useMemo, useRef, useState } from 'react';

import { memoryScanId, useApp } from '../../app/state';
import { StateMessage } from '../../components/StateMessage';
import { useI18n, type MessageKey } from '../../i18n';
import { localeOf } from '../../i18n/format';
import { formatDuration } from '../../lib/duration';
import { UntrustedText } from '../../lib/UntrustedText';
import type { DriveDto, SavedScanDto } from '../../ipc/types';
import { useAmount, useWhen } from '../cleanup/parts';
import { useRecommendations } from '../cleanup/useRecommendations';
import { CloudPanel } from '../cloud/CloudPanel';
import { canScan, DriveList, unsupportedFormat } from './DriveList';
import { buildSegments, savedSegments, type Segment, type SegmentKey } from './model';
import { BinLine, Recoverable, recoverable } from './Recoverable';
import { ScanMenu, useElevatedScan, useElevationBlocked } from './ScanMenu';
import { ScanProgress } from './ScanProgress';
import { StowBar, StowEmpty } from './StowBar';
import { useProfile } from '../../lib/profile-storage';
import { loadLastScan, saveLastScan, type SavedScan } from './last-scan';
import { isScanActive, scanStateFor } from './useScan';
import { DiskChanges, type FolderGoal } from '../history/DiskChanges';
import { GAP_TOPIC } from '../help/guide';
import { useHelp } from '../help/help-context';
import { useTour } from '../tour/tour-context';
import { Welcome } from './Welcome';
import './summary.css';

const ROOT_ID = 0;

const NONE: readonly number[] = [];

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

/** Lo que se sabe de un disco por un análisis anterior. */
interface OldData {
  segments: Segment[];
  capacity: number;
  at: number;
  /** Lo que se podía recuperar entonces; `null` si no se sabe. */
  freeable: { bytes: number; upTo: boolean } | null;
  /** Lo limpiado después: 0 si no se sabe cuánto liberó, `null` si nada. */
  cleaned: number | null;
}

function freeableOf(saved: SavedScan): OldData['freeable'] {
  // Lo guardado sin el dato puede llevar una herramienta: «hasta» nunca promete de más.
  return { bytes: saved.freeableBytes, upTo: saved.freeableUpTo ?? true };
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

/** Apps whose welcome was closed in this run: it stays closed even if saving that fails. */
const closedWelcomes = new WeakSet<object>();

/** Resumen de la unidad elegida: lista de discos, escaneo, barra por categorías y recomendaciones. */
export function SummaryScreen({
  onOpenFolder,
}: {
  /** Abre en el mapa una carpeta que cambió. */
  onOpenFolder?: (goal: FolderGoal) => void;
}) {
  const { api, state, selectDrive, setScanId, setView, scan, scanLive } = useApp();
  const { t, bytes, lang, date } = useI18n();
  const help = useHelp();
  const tour = useTour();
  const when = useWhen();
  const amount = useAmount();
  const drives = state.drives.status === 'ready' ? state.drives.drives : [];
  const drive: DriveDto | undefined = drives.find((d) => d.letter === state.drive);
  const [active, setActive] = useState<SegmentKey | null>(null);
  const [result, setResult] = useState<{ scanId: number; segments: Segment[] } | 'error' | null>(
    null,
  );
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
  const { sizeMode } = state;
  const elevated = useElevatedScan(drive);
  const elevationBlocked = useElevationBlocked(drive);
  // The welcome of a first install: shown until it is closed, and that is saved in the settings.
  // `null` until the settings answer, so neither the welcome nor the summary flashes first.
  const [welcome, setWelcome] = useState<boolean | null>(null);
  useEffect(() => {
    let alive = true;
    api.getSettings().then(
      // Settings that cannot be saved could never record that it was closed: no welcome then.
      (dto) =>
        alive &&
        setWelcome(!dto.settings.welcome_seen && !dto.read_only && !closedWelcomes.has(api)),
      () => alive && setWelcome(false),
    );
    return () => {
      alive = false;
    };
  }, [api]);
  const closeWelcome = () => {
    // Closed for this run at once, whatever happens to the save.
    closedWelcomes.add(api);
    setWelcome(false);
    api
      .getSettings()
      .then((dto) => api.setSettings({ ...dto.settings, welcome_seen: true }))
      .catch(() => undefined);
  };
  const firstDrive = drive !== undefined && canScan(drive) ? drive : drives.find(canScan);
  // The button that starts an analysis goes away with it: the focus moves to «Cancel» (REQ-045).
  const cancelButton = useRef<HTMLButtonElement>(null);
  const followScan = useRef(false);
  const startScan = (asAdmin: boolean) => {
    if (drive === undefined || !canScan(drive)) return;
    followScan.current = true;
    scan.start(drive.letter, asAdmin);
  };
  useEffect(() => {
    if (!followScan.current || scanState.status === 'starting') return;
    if (scanState.status === 'scanning') cancelButton.current?.focus();
    // Anything else means it did not start or is over: the focus is not moved later.
    if (scanState.status !== 'idle') followScan.current = false;
  }, [scanState.status]);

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
      elevated: scanState.event.elevated,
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
  // Lo borrado desde el análisis se descuenta de su categoría; un guardado se pinta como estaba.
  const freed =
    readOnly === null && state.cleaned !== null && state.cleaned.scanId === doneId
      ? state.cleaned.freed
      : undefined;
  useEffect(() => {
    if (doneId === null || barDrive === undefined) return;
    let alive = true;
    api.getNode(doneId, ROOT_ID).then(
      (view) => {
        if (!alive) return;
        setResult({
          scanId: doneId,
          segments: buildSegments(view.root, barDrive, sizeMode, view.category_bytes, freed),
        });
      },
      () => {
        if (alive) setResult('error');
      },
    );
    return () => {
      alive = false;
    };
  }, [api, doneId, barDrive, sizeMode, freed]);
  const { data: recs } = useRecommendations(api, doneId, state.recommendationsRevision);
  const items = recs === null || recs === 'error' ? null : recs.items;
  // Todo lo que ofrecía el análisis, sin descontar lo que se limpió después.
  const profile = useProfile();
  const freeable = useMemo(() => {
    if (items === null) return null;
    const { first, second, firstUpTo, secondUpTo } = recoverable(items, NONE);
    return { bytes: first + second, upTo: firstUpTo || secondUpTo };
  }, [items]);

  const segments =
    result !== null && result !== 'error' && result.scanId === doneId ? result.segments : null;
  // Lo que ya se limpió sobre este análisis deja de ofrecerse hasta el próximo.
  const cleaned = state.cleaned !== null && state.cleaned.scanId === doneId ? state.cleaned : null;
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
    if (segments === null || freeable === null || liveStats === null || letter === null) return;
    const stats = liveStats;
    const summary: SavedScan = {
      version: 2,
      letter,
      finishedAtMs: stats.finishedAtMs,
      elapsedMs: stats.elapsedMs,
      files: stats.files,
      sizeMode,
      segments,
      freeableBytes: freeable.bytes,
      freeableUpTo: freeable.upTo,
      cleanedBytes,
    };
    saveLastScan(summary, profile);
  }, [segments, freeable, liveStats, letter, sizeMode, cleanedBytes, profile]);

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
  const local =
    drive !== undefined && (showEmpty || readOnly !== null)
      ? loadLastScan(drive.letter, profile)
      : null;
  // Datos de otro día (REQ-023): el guardado abierto en memoria, el guardado en disco o, si no hay,
  // el resumen del almacenamiento local. Siempre con su fecha, y la acción es analizar.
  const old: OldData | null =
    drive === undefined
      ? null
      : readOnly !== null
        ? segments === null
          ? null
          : {
              segments,
              capacity: barDrive?.total_bytes ?? drive.total_bytes,
              at: readOnly.finishedAtMs,
              freeable,
              cleaned: cleaned?.bytes ?? null,
            }
        : !showEmpty
          ? null
          : savedScan !== undefined
            ? {
                segments: savedSegments(savedScan, drive, sizeMode),
                capacity: savedScan.total_bytes,
                at: savedScan.finished_at_ms,
                freeable:
                  local?.finishedAtMs === savedScan.finished_at_ms ? freeableOf(local) : null,
                cleaned: savedScan.cleaned_items > 0 ? savedScan.cleaned_bytes : null,
              }
            : local !== null
              ? {
                  segments: local.segments,
                  capacity: drive.total_bytes,
                  at: local.finishedAtMs,
                  freeable: freeableOf(local),
                  cleaned: local.cleanedBytes > 0 ? local.cleanedBytes : null,
                }
              : null;
  const menu = drive !== undefined && canScan(drive) && (
    <ScanMenu
      primary={doneId === null || readOnly !== null}
      disabled={scanning || otherScan !== null}
      elevated={elevated}
      blocked={elevationBlocked}
      onScan={startScan}
    />
  );
  /** Cuándo acabó el análisis que está a la vista, vivo o guardado. */
  const shownAt = old?.at ?? (segments !== null ? stats?.finishedAtMs : undefined);
  const saveError = scanState.status === 'done' ? scanState.saveError : undefined;

  if (welcome === null) return <div className="summary" />;
  if (welcome)
    return (
      <div className="summary">
        <Welcome
          drive={firstDrive}
          onScan={() => {
            closeWelcome();
            if (firstDrive === undefined) return;
            selectDrive(firstDrive.letter);
            followScan.current = true;
            scan.start(firstDrive.letter, false);
          }}
          onLater={closeWelcome}
          onTour={tour.blocked ? undefined : () => tour.start('all')}
          onGuide={() => help.open('index')}
        />
      </div>
    );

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
                    <span className="num">{t('summary.scanFiles', { count: stats.files })}</span>
                  </>
                )}
              </p>
            </div>
            {scanState.status === 'scanning' ? (
              <button
                ref={cancelButton}
                type="button"
                className="disk-scan"
                disabled={scanState.cancelling}
                onClick={scan.cancel}
              >
                {scanState.cancelling ? t('summary.cancelling') : t('summary.cancel')}
              </button>
            ) : doneId !== null || old !== null ? (
              menu
            ) : null}
          </header>
          {otherScan !== null && (doneId !== null || old !== null) && (
            <ScanElsewhere letter={otherScan} onGo={selectDrive} />
          )}
          {drive.class === 'network' && (
            <p role="note" className="summary-strip">
              {t('drives.networkText')}
            </p>
          )}
          {drive.class === 'removable' && (
            <p role="note" className="summary-strip">
              {t(drive.recycle_bin ? 'drives.removableBinText' : 'drives.removableText')}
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
              {scanState.busy
                ? t('summary.busy')
                : scanState.driveGone === true
                  ? t('summary.driveGone')
                  : t('summary.failed')}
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
          {(result === 'error' || recs === 'error') && doneId !== null && (
            <p role="alert" className="summary-strip" data-tone="error">
              {t('summary.resultError')}
            </p>
          )}
          {doneId !== null &&
            (result === null || (result !== 'error' && result.scanId !== doneId)) && (
              <StateMessage kind="loading" title={t('cleanup.loading')} />
            )}
          {loading && (
            <div className="unscanned-loading" role="status">
              <p>{t('summary.exploring')}</p>
              <Loader size="lg" />
              <p className="unscanned-text">{t('summary.exploringText')}</p>
            </div>
          )}
          {old !== null && (
            <>
              <p role="status" className="summary-strip">
                {t('summary.oldStrip', { when: when(old.at) })}
              </p>
              <StowBar
                segments={old.segments}
                capacity={old.capacity}
                active={active}
                onActive={setActive}
                asOf={date(old.at)}
                onLearnMore={() => help.open(GAP_TOPIC)}
              />
              {(old.cleaned !== null || (old.freeable?.bytes ?? 0) > 0) && (
                <section className="recoverable">
                  <div>
                    {old.freeable !== null && old.freeable.bytes > 0 && (
                      <h2>
                        {t('summary.oldFreeable', {
                          size: amount(old.freeable.bytes, old.freeable.upTo),
                        })}
                      </h2>
                    )}
                    {old.cleaned !== null && (
                      <p>
                        {old.cleaned > 0
                          ? t('summary.savedCleaned', { size: bytes(old.cleaned) })
                          : t('summary.savedCleanedUnknown')}
                      </p>
                    )}
                  </div>
                  <button type="button" onClick={() => setView('cleanup')}>
                    {t('summary.seeCleanup')}
                  </button>
                </section>
              )}
            </>
          )}
          {showEmpty && old === null && (
            <>
              <StowEmpty capacity={drive.total_bytes} free={drive.free_bytes} />
              <section className="unscanned" aria-labelledby="unscanned-title">
                <h2 id="unscanned-title" className="unscanned-title">
                  {t('summary.emptyTitle')}
                </h2>
                <p className="unscanned-text">{t('summary.emptyText')}</p>
                {unsupportedFormat(drive) !== null ? (
                  <p className="unscanned-text" role="note">
                    {t('drives.unsupportedText', { fs: unsupportedFormat(drive) ?? '' })}
                  </p>
                ) : !canScan(drive) ? null : (
                  <div className="unscanned-action">
                    {menu}
                    {otherScan !== null && <ScanElsewhere letter={otherScan} onGo={selectDrive} />}
                  </div>
                )}
              </section>
            </>
          )}
          {segments !== null && readOnly === null && (
            <>
              {cleaned !== null && (
                <p role="status" className="summary-strip">
                  {cleaned.bytes > 0
                    ? t('summary.cleanedSince', { size: bytes(cleaned.bytes) })
                    : t('summary.cleanedSinceUnknown')}
                </p>
              )}
              <StowBar
                segments={segments}
                capacity={drive.total_bytes}
                active={active}
                onActive={setActive}
                animate={scanState.status === 'done'}
                onLearnMore={() => help.open(GAP_TOPIC)}
                onElevated={
                  elevated && liveStats?.elevated !== true && otherScan === null
                    ? () => startScan(true)
                    : undefined
                }
              />
              {items !== null && <Recoverable items={items} cleaned={cleaned?.ids ?? NONE} />}
            </>
          )}
          <BinLine drive={drive} />
          {shownAt !== undefined && (
            <DiskChanges
              key={drive.letter}
              api={api}
              letter={drive.letter}
              analyzedAt={shownAt}
              mapId={state.scanId}
              onOpenFolder={onOpenFolder}
            />
          )}
          {/* «Liberar espacio» solo con el análisis vivo: un escaneo guardado no actúa (REQ-084). */}
          <CloudPanel
            letter={drive.letter}
            scanId={doneId !== null && state.scanId === doneId && readOnly === null ? doneId : null}
          />
        </>
      )}
    </div>
  );
}
