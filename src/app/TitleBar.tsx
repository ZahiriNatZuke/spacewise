import { useEffect, useState } from 'react';
import { getCurrentWindow, type Window } from '@tauri-apps/api/window';

import { useI18n } from '../i18n';

/** Solo dentro de Tauri hay ventana nativa; en el navegador (mock) los botones no hacen nada. */
function nativeWindow(): Window | null {
  return '__TAURI_INTERNALS__' in window ? getCurrentWindow() : null;
}

/**
 * Barra de título propia (la ventana va sin marco nativo). La zona de arrastre y el doble clic
 * para maximizar los pone Tauri con `data-tauri-drag-region`; los tres botones son botones de
 * verdad, con nombre y foco visible.
 */
export function TitleBar() {
  const { t } = useI18n();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const win = nativeWindow();
    if (win === null) return;
    let alive = true;
    let unlisten: (() => void) | undefined;
    const refresh = () =>
      win.isMaximized().then(
        (value) => {
          if (alive) setMaximized(value);
        },
        () => undefined,
      );
    void refresh();
    void win
      .onResized(() => void refresh())
      .then((off) => {
        if (alive) unlisten = off;
        else off();
      });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  const run = (action: (win: Window) => Promise<void>) => () => {
    const win = nativeWindow();
    if (win !== null) void action(win).catch(() => undefined);
  };

  return (
    <header className="titlebar">
      <div className="titlebar-drag" data-tauri-drag-region>
        <span className="titlebar-mark" aria-hidden="true" data-tauri-drag-region>
          <i data-tauri-drag-region />
          <i data-tauri-drag-region />
          <i data-tauri-drag-region />
        </span>
        <span className="titlebar-name" data-tauri-drag-region>
          {t('app.name')}
        </span>
      </div>
      <div className="titlebar-controls">
        <button
          type="button"
          className="titlebar-button"
          aria-label={t('titlebar.minimize')}
          onClick={run((win) => win.minimize())}
        >
          <svg viewBox="0 0 10 10" aria-hidden="true" focusable="false">
            <path d="M0 5h10" />
          </svg>
        </button>
        <button
          type="button"
          className="titlebar-button"
          aria-label={t(maximized ? 'titlebar.restore' : 'titlebar.maximize')}
          onClick={run((win) => win.toggleMaximize())}
        >
          <svg viewBox="0 0 10 10" aria-hidden="true" focusable="false">
            {maximized ? (
              <path d="M2.5 2.5V0.5h7v7h-2M0.5 2.5h7v7h-7z" />
            ) : (
              <rect x="0.5" y="0.5" width="9" height="9" />
            )}
          </svg>
        </button>
        <button
          type="button"
          className="titlebar-button titlebar-close"
          aria-label={t('titlebar.close')}
          onClick={run((win) => win.close())}
        >
          <svg viewBox="0 0 10 10" aria-hidden="true" focusable="false">
            <path d="M0 0l10 10M10 0L0 10" />
          </svg>
        </button>
      </div>
    </header>
  );
}
