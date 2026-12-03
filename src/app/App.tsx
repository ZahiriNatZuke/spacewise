import { useCallback, useEffect, useState } from 'react';

import { I18nProvider, type Language } from '../i18n';
import { loadLanguage, saveLanguage } from '../i18n/backend-language';
import type { IpcApi } from '../ipc/types';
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

  const onChange = useCallback(
    (lang: Language) => {
      // Si no se puede guardar (solo lectura), el idioma se aplica igual en esta sesión.
      saveLanguage(api, lang).catch(() => undefined);
    },
    [api],
  );

  if (!loaded.done) return null;
  return (
    <I18nProvider initial={loaded.language} onChange={onChange}>
      <AppProvider api={api}>
        <Shell />
      </AppProvider>
    </I18nProvider>
  );
}
