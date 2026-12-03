import { useEffect, useRef } from 'react';
import type { ReactNode } from 'react';

import { useI18n, type Language, type MessageKey } from '../i18n';
import { SettingsScreen } from '../features/settings/SettingsScreen';
import { UpdateGate } from '../features/update/UpdateGate';
import { CleanupView } from '../features/cleanup/CleanupView';
import { Explorer } from '../features/explorer/Explorer';
import { SummaryScreen } from '../features/summary/SummaryScreen';
import { UntrustedText } from '../lib/UntrustedText';
import { TitleBar } from './TitleBar';
import { useColorScheme, useReducedMotion } from './media';
import { useApp, VIEWS, type View } from './state';

const VIEW_LABEL: Record<View, MessageKey> = {
  summary: 'nav.summary',
  explorer: 'nav.explorer',
  cleanup: 'nav.cleanup',
  settings: 'nav.settings',
};
const VIEW_TITLE: Record<View, MessageKey> = {
  summary: 'view.summaryTitle',
  explorer: 'view.explorerTitle',
  cleanup: 'view.cleanupTitle',
  settings: 'view.settingsTitle',
};
/** Nodo raíz del árbol de un escaneo. */
const ROOT_ID = 0;
const LANGUAGES: readonly Language[] = ['es', 'en'];

/** Alt+1, Alt+2, Alt+3 cambian de sección; las flechas se mueven dentro de un grupo de botones. */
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

export function Shell() {
  const { t, lang, setLang, bytes } = useI18n();
  const { api, state, setView, selectDrive } = useApp();
  const scheme = useColorScheme();
  const reduced = useReducedMotion();
  const mainRef = useRef<HTMLElement>(null);

  useEffect(() => {
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      const view = shortcutView(event);
      if (view === null) return;
      event.preventDefault();
      setView(view);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [setView]);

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
      <TitleBar />
      <nav className="rail" aria-label={t('nav.label')}>
        <h2 className="rail-heading">{t('nav.drives')}</h2>
        <ButtonGroup>
          {state.drives.status === 'loading' && <p className="rail-note">{t('drives.loading')}</p>}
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
                className="rail-item"
                aria-pressed={state.drive === drive.letter}
                onClick={() => selectDrive(drive.letter)}
              >
                <span className="rail-item-name">
                  <UntrustedText value={`${drive.letter}:`} />
                </span>
                <span className="rail-item-detail">
                  {t('drives.free', { size: bytes(drive.free_bytes) })}
                </span>
              </button>
            ))}
        </ButtonGroup>
        <h2 className="rail-heading">{t('nav.views')}</h2>
        <ButtonGroup>
          {VIEWS.map((view, index) => (
            <button
              key={view}
              type="button"
              className="rail-item"
              aria-current={state.view === view ? 'page' : undefined}
              aria-keyshortcuts={`Alt+${index + 1}`}
              onClick={() => setView(view)}
            >
              {t(VIEW_LABEL[view])}
            </button>
          ))}
        </ButtonGroup>
        <div className="rail-spacer" />
        <ButtonGroup label={t('language.label')}>
          {LANGUAGES.map((code) => (
            <button
              key={code}
              type="button"
              className="rail-item"
              lang={code}
              aria-pressed={lang === code}
              onClick={() => setLang(code)}
            >
              {t(code === 'es' ? 'language.es' : 'language.en')}
            </button>
          ))}
        </ButtonGroup>
      </nav>
      <main id="contenido" className="content" ref={mainRef} tabIndex={-1}>
        <h1>{t(VIEW_TITLE[state.view])}</h1>
        {state.view === 'settings' ? (
          <SettingsScreen />
        ) : state.view === 'summary' ? (
          <SummaryScreen />
        ) : state.view === 'cleanup' ? (
          <CleanupView api={api} scanId={state.scanId} />
        ) : state.drive === null ? (
          <p>{t('view.selectDrive')}</p>
        ) : state.scanId === null ? (
          <p>{t('view.noScan')}</p>
        ) : (
          <Explorer api={api} scanId={state.scanId} rootId={ROOT_ID} sizeMode={state.sizeMode} />
        )}
        <UpdateGate />
      </main>
    </div>
  );
}
