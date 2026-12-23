import { useEffect, useRef, useState, type MouseEvent } from 'react';
import { emit } from '@tauri-apps/api/event';
import { getCurrentWindow, type Window } from '@tauri-apps/api/window';

import { useI18n } from '../i18n';
import { useStage } from './stage';

/** Solo dentro de Tauri hay ventana nativa; en el navegador (mock) los botones no hacen nada. */
function nativeWindow(): Window | null {
  return '__TAURI_INTERNALS__' in window ? getCurrentWindow() : null;
}

/** Evento que pide a Rust el menú de sistema de la ventana (`window.rs`, `SYSTEM_MENU_EVENT`). */
export const SYSTEM_MENU_EVENT = 'titlebar-system-menu';

/**
 * Punto de la ventana (píxeles CSS) donde abrir el menú de sistema. Windows lo pasa a pantalla con
 * la escala de la ventana; la página no puede cuando hay monitores de escala distinta.
 */
export function menuPoint(x: number, y: number) {
  const clamp = (n: number) => Math.min(65535, Math.max(0, Math.round(n)));
  return { x: clamp(x), y: clamp(y) };
}

function openSystemMenu(x: number, y: number) {
  void emit(SYSTEM_MENU_EVENT, menuPoint(x, y)).catch(() => undefined);
}

/**
 * Barra de título propia (la ventana va sin marco nativo). La zona de arrastre y el doble clic
 * para maximizar los pone Tauri con `data-tauri-drag-region`; los tres botones son botones de
 * verdad, con nombre y foco visible. Como en una ventana nativa: clic derecho en la barra y
 * Alt+Espacio abren el menú de sistema (Restaurar, Mover, Tamaño, Minimizar, Maximizar, Cerrar),
 * que pinta Windows; arrastrar una ventana maximizada la restaura por el mismo arrastre nativo.
 */
export function TitleBar({
  helpOpen = false,
  onHelp,
}: {
  helpOpen?: boolean;
  /** Without it there is no help button: the crash screen has no help panel. */
  onHelp?: () => void;
}) {
  const { t } = useI18n();
  const stage = useStage();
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

  // Alt+Espacio: el menú aparece bajo la esquina de la barra, como en el marco nativo.
  const barRef = useRef<HTMLElement>(null);
  useEffect(() => {
    if (nativeWindow() === null || stage === 'away') return;
    const onKey = (e: KeyboardEvent) => {
      if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.code !== 'Space') return;
      e.preventDefault();
      const box = barRef.current?.getBoundingClientRect();
      openSystemMenu(box?.left ?? 0, box?.bottom ?? 0);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [stage]);

  const onContextMenu = (e: MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    if (nativeWindow() === null) return;
    openSystemMenu(e.clientX, e.clientY);
  };

  const run = (action: (win: Window) => Promise<void>) => () => {
    const win = nativeWindow();
    if (win !== null) void action(win).catch(() => undefined);
  };

  return (
    <header className="titlebar" ref={barRef}>
      <div className="titlebar-drag" data-tauri-drag-region onContextMenu={onContextMenu}>
        <span className="titlebar-mark" aria-hidden="true" data-tauri-drag-region>
          <i data-tauri-drag-region />
          <i data-tauri-drag-region />
          <i data-tauri-drag-region />
        </span>
        <span className="titlebar-name" data-tauri-drag-region>
          {t('app.name')}
        </span>
        {stage === 'demo' && (
          <span className="titlebar-example" data-tauri-drag-region>
            {t('tour.example')}
          </span>
        )}
      </div>
      <div className="titlebar-controls">
        {onHelp !== undefined && (
          <button
            type="button"
            className="titlebar-button titlebar-help"
            data-tour="help"
            aria-label={t('titlebar.help')}
            aria-keyshortcuts="F1"
            aria-expanded={helpOpen}
            title={`${t('titlebar.help')} (F1)`}
            onClick={onHelp}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
              <circle cx="8" cy="8" r="6.2" />
              <path d="M6.2 6.4a1.8 1.8 0 1 1 2.6 1.7c-.5.3-.8.6-.8 1.2M8 11.2v.2" />
            </svg>
          </button>
        )}
        <button
          type="button"
          className="titlebar-button titlebar-window"
          aria-label={t('titlebar.minimize')}
          onClick={run((win) => win.minimize())}
        >
          <svg viewBox="0 0 10 10" aria-hidden="true" focusable="false">
            <path d="M0 5h10" />
          </svg>
        </button>
        <button
          type="button"
          className="titlebar-button titlebar-window"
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
          className="titlebar-button titlebar-window titlebar-close"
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
