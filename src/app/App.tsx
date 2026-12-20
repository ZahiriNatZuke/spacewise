import { useCallback, useEffect, useRef, useState } from 'react';

import { I18nProvider, type Language } from '../i18n';
import { loadLanguage, saveLanguage } from '../i18n/backend-language';
import { CrashBoundary } from '../features/crash/CrashBoundary';
import { ExpertModeProvider } from '../features/expert/expert-mode';
import { HelpProvider } from '../features/help/help-context';
import { TourStage } from '../features/tour/TourStage';
import type { IpcApi } from '../ipc/types';
import { dismissSplash } from './splash';
import { Shell } from './Shell';
import { AppProvider } from './state';

export function App({ api, language }: { api: IpcApi; language?: Language }) {
  // El idioma sale de los ajustes del backend; si se pasa `language`, manda ese (pruebas).
  const [loaded, setLoaded] = useState<{ done: boolean; language?: Language }>({
    done: language !== undefined,
    language,
  });

  useEffect(() => {
    if (language !== undefined) return;
    let alive = true;
    void loadLanguage(api).then((lang) => {
      if (alive) setLoaded({ done: true, language: lang });
    });
    return () => {
      alive = false;
    };
  }, [api, language]);

  // The window is created hidden: once the first frame with content is painted, tell the
  // backend to show it (only once; a failure is harmless, the backend shows it after a deadline).
  const announced = useRef(false);
  useEffect(() => {
    if (!loaded.done) return;
    const frame = requestAnimationFrame(() => {
      if (announced.current) return;
      announced.current = true;
      dismissSplash();
      api.appReady().catch(() => undefined);
    });
    return () => {
      cancelAnimationFrame(frame);
    };
  }, [api, loaded.done]);

  const onChange = useCallback(
    (lang: Language) => {
      // Si no se puede guardar (solo lectura), el idioma se aplica igual en esta sesión.
      saveLanguage(api, lang).catch(() => undefined);
    },
    [api],
  );

  // While the language loads, the empty frame (background and rail) instead of a blank body.
  if (!loaded.done) {
    return (
      <div className="app-shell boot-frame" aria-hidden="true">
        <div className="rail" />
      </div>
    );
  }
  return (
    <I18nProvider initial={loaded.language} onChange={onChange}>
      <CrashBoundary api={api}>
        <TourStage api={api}>
          <AppProvider api={api}>
            <ExpertModeProvider api={api}>
              <HelpProvider>
                <Shell />
              </HelpProvider>
            </ExpertModeProvider>
          </AppProvider>
        </TourStage>
      </CrashBoundary>
    </I18nProvider>
  );
}
