import { Loader } from '../components/Loader';
import { driveDisplayName } from '../lib/drive-label';
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { StateMessage } from '../components/StateMessage';
import { useI18n, type MessageKey } from '../i18n';
import { AboutScreen } from '../features/about/AboutScreen';
import { CrashNotice } from '../features/crash/CrashNotice';
import { SettingsScreen } from '../features/settings/SettingsScreen';
import { UpdateGate } from '../features/update/UpdateGate';
import { CleanupView } from '../features/cleanup/CleanupView';
import { DuplicatesScreen } from '../features/duplicates/DuplicatesScreen';
import { useDuplicates } from '../features/duplicates/useDuplicates';
import { HelpPanel } from '../features/help/HelpPanel';
import { useHelp } from '../features/help/help-context';
import { VIEW_TOPIC } from '../features/help/guide';
import { ExpertBanner } from '../features/expert/ExpertBanner';
import { useExpertMode } from '../features/expert/expert-mode';
import { Explorer } from '../features/explorer/Explorer';
import { RunStrip } from '../features/cleanup/RunStrip';
import { canScan } from '../features/summary/DriveList';
import { isScanActive } from '../features/summary/useScan';
import { cloudDriveName } from '../features/cloud/cloud-model';
import { CloudPanel } from '../features/cloud/CloudPanel';
import { CloudScreen } from '../features/cloud/CloudScreen';
import { StaleTasksNotice } from '../features/schedule/StaleTasksNotice';
import { HistoryScreen } from '../features/history/HistoryScreen';
import type { FolderGoal } from '../features/history/DiskChanges';
import { SummaryScreen } from '../features/summary/SummaryScreen';
import { formatElapsed } from '../features/summary/scan-model';
import { UntrustedText } from '../lib/UntrustedText';
import { useStage } from './stage';
import { TitleBar } from './TitleBar';
import { useColorScheme, useReducedMotion } from './media';
import { useAppearance, useApplyAppearance } from './appearance';
import { APP_VIEWS, useApp, VIEWS, type View } from './state';

const VIEW_LABEL: Record<View, MessageKey> = {
  summary: 'nav.summary',
  explorer: 'nav.explorer',
  cleanup: 'nav.cleanup',
  duplicates: 'nav.duplicates',
  history: 'nav.history',
  settings: 'nav.settings',
  about: 'nav.about',
};
const VIEW_TITLE: Record<View, MessageKey> = {
  summary: 'view.summaryTitle',
  explorer: 'view.explorerTitle',
  cleanup: 'view.cleanupTitle',
  duplicates: 'view.duplicatesTitle',
  history: 'view.historyTitle',
  settings: 'view.settingsTitle',
  about: 'about.title',
};
/**
 * Pantallas cuyo título es otro (el disco o la tarea) y no el de la sección: el h1 de la sección
 * se queda solo para lectores de pantalla (la maqueta no lo pinta; auditoría R4).
 */
const HIDDEN_TITLE: ReadonlySet<View> = new Set(['summary', 'explorer']);

/** Parte usada del disco, de 0 a 100. */
function usedPercent(drive: { total_bytes: number; free_bytes: number }) {
  if (drive.total_bytes <= 0) return 0;
  const used = (drive.total_bytes - drive.free_bytes) / drive.total_bytes;
  return Math.round(Math.min(1, Math.max(0, used)) * 100);
}
/** Nodo raíz del árbol de un escaneo. */
const ROOT_ID = 0;

/** Iconos de trazo fino de la maqueta (viewBox 16). Decorativos: el rótulo ya nombra el botón. */
const VIEW_ICON: Record<View, ReactNode> = {
  summary: <path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h7" />,
  explorer: (
    <>
      <rect x="2.5" y="2.5" width="11" height="11" />
      <path d="M8 2.5v11M8 7h5.5" />
    </>
  ),
  cleanup: <path d="M3.5 4.5h9M6.5 4.5V3h3v1.5M4.5 4.5l.7 8.5h5.6l.7-8.5" />,
  duplicates: (
    <>
      <path d="M5.5 5.5h8v8h-8z" />
      <path d="M3.5 10.5h-1v-8h8v1" />
    </>
  ),
  history: (
    <>
      <path d="M8 4.5V8l2.5 1.5" />
      <circle cx="8" cy="8" r="5.5" />
    </>
  ),
  settings: (
    <>
      <circle cx="8" cy="8" r="2" />
      <path d="M8 1.8v1.7M8 12.5v1.7M1.8 8h1.7M12.5 8h1.7M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M3.6 12.4l1.2-1.2M11.2 4.8l1.2-1.2" />
    </>
  ),
  about: (
    <>
      <circle cx="8" cy="8" r="5.5" />
      <path d="M8 7.3v3.4M8 5v.4" />
    </>
  ),
};

function NavIcon({ view }: { view: View }) {
  return (
    <svg className="rail-icon" viewBox="0 0 16 16" aria-hidden="true">
      {VIEW_ICON[view]}
    </svg>
  );
}

const PRIMARY_VIEWS = VIEWS.filter((view) => !APP_VIEWS.has(view));

/** Alt+1 a Alt+7 cambian de sección; las flechas se mueven dentro de un grupo de botones. */
export function shortcutView(
  event: Pick<globalThis.KeyboardEvent, 'altKey' | 'ctrlKey' | 'metaKey' | 'key'>,
) {
  if (!event.altKey || event.ctrlKey || event.metaKey) return null;
  const index = Number(event.key) - 1;
  return Number.isInteger(index) ? (VIEWS[index] ?? null) : null;
}

function arrowMove(event: globalThis.KeyboardEvent, group: HTMLElement) {
  const forward = event.key === 'ArrowDown' || event.key === 'ArrowRight';
  const backward = event.key === 'ArrowUp' || event.key === 'ArrowLeft';
  if (!forward && !backward) return;
  const items = Array.from(group.querySelectorAll<HTMLElement>('button:not(:disabled)'));
  const at = items.indexOf(document.activeElement as HTMLElement);
  if (at < 0) return;
  event.preventDefault();
  items[(at + (forward ? 1 : items.length - 1)) % items.length]?.focus();
}

/** Grupo de botones con flechas para moverse entre ellos (REQ-017). */
function ButtonGroup({ children, label }: { children: ReactNode; label?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const group = ref.current;
    if (group === null) return;
    const onKeyDown = (event: globalThis.KeyboardEvent) => arrowMove(event, group);
    group.addEventListener('keydown', onKeyDown);
    return () => group.removeEventListener('keydown', onKeyDown);
  }, []);
  return (
    <div className="rail-group" role="group" aria-label={label} ref={ref}>
      {children}
    </div>
  );
}

function ViewButton({ view, index }: { view: View; index: number }) {
  const { t } = useI18n();
  const { state, setView } = useApp();
  // Una unidad de la nube no tiene Resumen, Explorar, Limpieza ni Historial: la opción no se
  // activa (y no salta a otro disco por su cuenta). Ajustes no depende del disco.
  const needsDisk = state.cloud !== null && !APP_VIEWS.has(view);
  return (
    <button
      type="button"
      className="rail-item rail-view"
      data-tour={`nav-${view}`}
      aria-current={state.cloud === null && state.view === view ? 'page' : undefined}
      aria-keyshortcuts={`Alt+${index + 1}`}
      aria-disabled={needsDisk ? true : undefined}
      title={needsDisk ? t('view.selectDrive') : undefined}
      onClick={needsDisk ? undefined : () => setView(view)}
    >
      <NavIcon view={view} />
      <span>{t(VIEW_LABEL[view])}</span>
    </button>
  );
}

export function Shell() {
  const { t, bytes, number, date } = useI18n();
  const {
    api,
    state,
    scanLive,
    setView,
    selectDrive,
    selectCloud,
    cloudScan,
    queueCandidate,
    markCleaned,
    setDuplicatesBusy,
    loadSaved,
    scanGone,
    scan,
  } = useApp();
  const stage = useStage();
  const help = useHelp();
  const scheme = useColorScheme(state.theme);
  useApplyAppearance(useAppearance(api), state.accent, scheme, stage !== 'demo');
  const reduced = useReducedMotion();
  const mainRef = useRef<HTMLElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  // Todas las pantallas comparten el panel que se desplaza: al cambiar, la nueva empieza arriba.
  useLayoutEffect(() => {
    if (contentRef.current !== null) contentRef.current.scrollTop = 0;
  }, [state.view, state.cloud]);
  // Limpieza trae el título de cada paso, y el de Historial nombra el disco.
  const cloud = state.clouds.find((d) => d.letter === state.cloud) ?? null;
  const showHead = cloud === null && state.view !== 'cleanup' && state.view !== 'history';
  const expert = useExpertMode();
  const expertOn = expert?.on ?? false;
  // Carpeta del Resumen que se pidió ver en el mapa; al salir de Explorar se olvida.
  const [goal, setGoal] = useState<FolderGoal | null>(null);
  if (goal !== null && (state.view !== 'explorer' || state.cloud !== null)) setGoal(null);
  const start =
    goal !== null && goal.scanId === state.scanId
      ? { rootName: `${goal.letter}:${String.fromCharCode(92)}`, folders: goal.folders }
      : undefined;
  const drive =
    state.drives.status === 'ready'
      ? (state.drives.drives.find((d) => d.letter === state.drive) ?? null)
      : null;

  const { scanId } = state;
  // Pedir la raíz le dice al motor qué análisis se mira, y avisa si ya no existe.
  useEffect(() => {
    if (scanId === null || drive === null) return;
    let alive = true;
    api.getNode(scanId, ROOT_ID).then(
      () => undefined,
      (error: unknown) => {
        const code =
          typeof error === 'object' && error !== null && 'code' in error ? error.code : null;
        if (alive && (code === 'NotFound' || code === 'NoScan')) scanGone(scanId);
      },
    );
    return () => {
      alive = false;
    };
    // Al acabar de abrir o analizar otro disco se vuelve a pedir: así el motor sabe cuál se mira.
  }, [api, scanId, drive, scanGone, state.loadingSaved, scan.state.status]);
  // El árbol en memoria es un escaneo guardado (REQ-083): se explora, pero no se limpia (REQ-084).
  const readOnly =
    state.readOnly !== null && state.readOnly.scanId === scanId ? state.readOnly : null;
  const savedHere = state.drive === null ? undefined : state.saved[state.drive];
  const exploring = state.loadingSaved !== null && state.loadingSaved === state.drive;
  const exploreFailed = state.savedError !== null && state.savedError === state.drive;
  // Lo enviado a la Papelera desde Explorar tampoco se vuelve a ofrecer en Limpieza.
  const moved = () => {
    if (state.scanId !== null) markCleaned(state.scanId, [], 0);
  };
  // Duplicados trabaja solo sobre el análisis vivo (REQ-095).
  const liveScan = readOnly === null ? scanId : null;
  const duplicates = useDuplicates(api, liveScan, (of) => markCleaned(of, [], 0));
  const { busy: duplicatesBusy } = duplicates;
  useEffect(() => setDuplicatesBusy(duplicatesBusy), [duplicatesBusy, setDuplicatesBusy]);
  // Explorar abre el mapa guardado sin pedir otro clic (REQ-023), y el Resumen y Limpieza recuperan
  // el de un disco analizado en esta sesión (0.4.2). No con algo en marcha: la limpieza o el
  // análisis están usando el que hay en memoria.
  const back = state.drive !== null && state.analyzed.includes(state.drive);
  const openSaved =
    state.cloud === null &&
    (state.view === 'explorer' ||
      (back &&
        (state.view === 'summary' || state.view === 'cleanup' || state.view === 'duplicates'))) &&
    state.scanId === null &&
    savedHere !== undefined &&
    !exploring &&
    !exploreFailed &&
    !isScanActive(scan.state) &&
    (state.run === null || state.run.report !== null)
      ? savedHere.letter
      : null;
  useEffect(() => {
    if (openSaved !== null) loadSaved(openSaved, true);
  }, [openSaved, loadSaved]);
  const scanNow = () => {
    if (drive === null) return;
    scan.start(drive.letter);
  };

  // `tokens.css` pinta según `data-tema` en <html> cuando se fuerza; sin él sigue a Windows.
  useEffect(() => {
    if (stage === 'demo') return undefined;
    const root = document.documentElement;
    if (state.theme === 'system') root.removeAttribute('data-tema');
    else root.setAttribute('data-tema', state.theme === 'light' ? 'claro' : 'oscuro');
    return () => root.removeAttribute('data-tema');
  }, [state.theme, stage]);

  const { topic: helpTopic, open: openHelp, close: closeHelp } = help;
  // Never over a dialog that waits for an answer: neither with F1 nor with its button.
  const toggleHelp = useCallback(() => {
    if (document.querySelector('[aria-modal="true"]') !== null) return;
    if (helpTopic === null) openHelp(VIEW_TOPIC[state.view]);
    else closeHelp();
  }, [helpTopic, openHelp, closeHelp, state.view]);
  // F1 opens the help of this screen.
  useEffect(() => {
    if (stage !== 'live') return undefined;
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key !== 'F1') return;
      event.preventDefault();
      toggleHelp();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [stage, toggleHelp]);

  useEffect(() => {
    if (stage !== 'live') return undefined;
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      const view = shortcutView(event);
      if (view === null) return;
      event.preventDefault();
      // Not while a dialog waits for an answer: the screen behind it stays (REQ-044).
      if (document.querySelector('[aria-modal="true"]') !== null) return;
      if (state.cloud !== null && !APP_VIEWS.has(view)) return;
      setView(view);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [setView, state.cloud, stage]);

  return (
    <div
      className="app-shell"
      data-scheme={scheme}
      data-reduced-motion={reduced ? 'true' : 'false'}
    >
      <a
        className="skip-link"
        href="#contenido"
        onClick={(event) => {
          event.preventDefault();
          mainRef.current?.focus();
        }}
      >
        {t('app.skipToContent')}
      </a>
      <TitleBar helpOpen={helpTopic !== null} onHelp={toggleHelp} />
      <nav className="rail" aria-label={t('nav.label')}>
        <h2 className="rail-heading">{t('nav.drives')}</h2>
        <ButtonGroup>
          {state.drives.status === 'loading' && (
            <>
              <p className="rail-note" aria-busy="true">
                {t('drives.loading')}
              </p>
              <Loader />
            </>
          )}
          {state.drives.status === 'error' && (
            <p className="rail-note" role="alert">
              {t('drives.error')}
            </p>
          )}
          {state.drives.status === 'ready' && state.drives.drives.length === 0 && (
            <p className="rail-note">{t('drives.empty')}</p>
          )}
          {state.drives.status === 'ready' &&
            state.drives.drives.map((drive) => (
              <button
                key={drive.letter}
                type="button"
                className="rail-item rail-disk"
                data-tour="drive"
                aria-pressed={state.cloud === null && state.drive === drive.letter}
                onClick={() => selectDrive(drive.letter)}
              >
                <span className="rail-item-name">
                  <UntrustedText value={driveDisplayName(drive)} />
                </span>
                <span className="rail-item-size num">
                  {scanLive?.letter === drive.letter
                    ? formatElapsed(scanLive.elapsedMs)
                    : bytes(drive.total_bytes)}
                </span>
                <span
                  className="rail-mini"
                  aria-hidden="true"
                  data-scan={scanLive?.letter === drive.letter ? 'true' : undefined}
                  data-indeterminate={
                    scanLive?.letter === drive.letter && scanLive.indeterminate ? 'true' : undefined
                  }
                >
                  {scanLive?.letter === drive.letter ? (
                    <i
                      style={
                        scanLive.indeterminate ? undefined : { inlineSize: `${scanLive.percent}%` }
                      }
                    />
                  ) : (
                    <i style={{ inlineSize: `${usedPercent(drive)}%` }} />
                  )}
                </span>
                <span className="rail-item-detail">
                  {scanLive?.letter === drive.letter
                    ? scanLive.indeterminate
                      ? t('drives.scanningIndeterminate')
                      : t('drives.scanning', { percent: number(scanLive.percent, 0) })
                    : t('drives.free', { size: bytes(drive.free_bytes) })}
                </span>
              </button>
            ))}
        </ButtonGroup>
        {state.clouds.length > 0 && (
          <>
            <h2 className="rail-heading">{t('cloud.title')}</h2>
            <ButtonGroup>
              {state.clouds.map((cloud) => (
                <button
                  key={cloud.letter}
                  type="button"
                  className="rail-item rail-disk"
                  aria-pressed={state.cloud === cloud.letter}
                  onClick={() => selectCloud(cloud.letter)}
                >
                  <span className="rail-item-name">{cloudDriveName(cloud)}</span>
                  <span className="rail-item-detail">
                    {t(isScanActive(cloudScan.state) ? 'cloud.map.reading' : 'cloud.rail')}
                  </span>
                </button>
              ))}
            </ButtonGroup>
          </>
        )}
        <h2 className="rail-heading">{t('nav.views')}</h2>
        <ButtonGroup>
          {PRIMARY_VIEWS.map((view) => (
            <ViewButton key={view} view={view} index={VIEWS.indexOf(view)} />
          ))}
        </ButtonGroup>
        <div className="rail-spacer" />
        <ButtonGroup>
          {[...APP_VIEWS].map((view) => (
            <ViewButton key={view} view={view} index={VIEWS.indexOf(view)} />
          ))}
        </ButtonGroup>
        <p className="rail-foot">{t('nav.offline')}</p>
      </nav>
      {/* Solo `.content` se desplaza: la franja del modo experto queda fuera, siempre a la vista. */}
      <main id="contenido" className="content-area" ref={mainRef} tabIndex={-1}>
        <ExpertBanner />
        <div className="content" ref={contentRef}>
          <StaleTasksNotice api={api} />
          <RunStrip />
          {showHead && (
            <header className="screen-head" data-hidden={HIDDEN_TITLE.has(state.view)}>
              <h1>{t(VIEW_TITLE[state.view])}</h1>
            </header>
          )}
          {cloud !== null ? (
            <CloudScreen key={cloud.letter} drive={cloud} />
          ) : state.view === 'settings' ? (
            <SettingsScreen />
          ) : state.view === 'about' ? (
            <AboutScreen api={api} />
          ) : state.view === 'history' ? (
            <HistoryScreen
              api={api}
              drive={drive}
              bin={state.drive === null ? undefined : state.bins[state.drive]}
              scanId={readOnly === null ? state.scanId : null}
              cleaning={state.run !== null && state.run.report === null}
            />
          ) : state.view === 'summary' ? (
            <SummaryScreen
              onOpenFolder={(folder) => {
                setGoal(folder);
                setView('explorer');
              }}
            />
          ) : state.view === 'cleanup' ? (
            <CleanupView drive={drive} onScanNow={scanNow} />
          ) : state.drive === null ? (
            <StateMessage title={t('view.selectDrive')} />
          ) : state.view === 'duplicates' && liveScan !== null ? (
            <DuplicatesScreen duplicates={duplicates} expertOn={expertOn} />
          ) : state.view === 'duplicates' && !exploring ? (
            <DuplicatesNeedScan
              busy={isScanActive(scan.state)}
              onScan={
                drive !== null && canScan(drive)
                  ? () => {
                      scanNow();
                      setView('summary');
                    }
                  : undefined
              }
            />
          ) : state.scanId === null && exploring ? (
            <div role="status">
              <StateMessage
                kind="loading"
                title={t('summary.exploring')}
                text={t('summary.exploringText')}
              />
            </div>
          ) : state.scanId === null && savedHere !== undefined ? (
            <StateMessage
              kind={exploreFailed ? 'error' : 'empty'}
              title={t('explorer.savedTitle', { date: date(savedHere.finished_at_ms) })}
              text={exploreFailed ? t('summary.savedLoadError') : t('explorer.savedText')}
              action={{
                label: t('explorer.openSaved'),
                onClick: () => loadSaved(savedHere.letter),
              }}
            />
          ) : state.scanId === null ? (
            <>
              <StateMessage title={t('view.noScan')} />
              {/* REQ-087: la nube de la unidad también se ve aquí, sin análisis. */}
              <CloudPanel letter={state.drive} scanId={null} />
            </>
          ) : readOnly !== null ? (
            <>
              <div role="status" className="summary-strip run-strip">
                <span>{t('explorer.readOnlyStrip', { date: date(readOnly.finishedAtMs) })}</span>
                {drive !== null && canScan(drive) && !isScanActive(scan.state) && (
                  <button
                    type="button"
                    className="link-btn"
                    onClick={() => {
                      scanNow();
                      setView('summary');
                    }}
                  >
                    {t('cleanup.scanNow')}
                  </button>
                )}
              </div>
              {/* Solo para mirar (REQ-084): sin limpieza, modo experto, duplicados ni «Liberar espacio». */}
              <Explorer
                key={readOnly.scanId}
                api={api}
                scanId={readOnly.scanId}
                rootId={ROOT_ID}
                start={start}
                sizeMode={state.sizeMode}
                usedBytes={
                  savedHere === undefined ? undefined : savedHere.total_bytes - savedHere.free_bytes
                }
              />
              <CloudPanel letter={state.drive} scanId={null} />
            </>
          ) : (
            <>
              <Explorer
                api={api}
                scanId={state.scanId}
                rootId={ROOT_ID}
                start={start}
                sizeMode={state.sizeMode}
                usedBytes={state.scanStats?.usedBytes}
                queued={state.queued}
                picked={state.picked}
                cleaned={state.cleaned?.scanId === state.scanId ? state.cleaned.ids : undefined}
                revision={state.recommendationsRevision}
                onAddToCleanup={queueCandidate}
                onGoToCleanup={() => setView('cleanup')}
                expertMode={expertOn}
                onMoved={moved}
                onFindDuplicates={() => setView('duplicates')}
              />
              <CloudPanel letter={state.drive} scanId={state.scanId} />
            </>
          )}
          <CrashNotice api={api}>
            <UpdateGate />
          </CrashNotice>
        </div>
      </main>
      <HelpPanel api={api} />
    </div>
  );
}

/** Duplicados sin un análisis de esta sesión: se ofrece hacerlo. */
function DuplicatesNeedScan({ busy, onScan }: { busy: boolean; onScan?: () => void }) {
  const { t } = useI18n();
  return busy ? (
    <StateMessage kind="loading" title={t('duplicates.waitScan')} />
  ) : (
    <StateMessage
      title={t('duplicates.needScan')}
      text={t('duplicates.needScanText')}
      action={onScan === undefined ? undefined : { label: t('cleanup.scanNow'), onClick: onScan }}
    />
  );
}
