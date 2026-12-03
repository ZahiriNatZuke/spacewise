import { I18nProvider, type Language } from '../i18n';
import type { IpcApi } from '../ipc/types';
import { Shell } from './Shell';
import { AppProvider } from './state';

export function App({ api, language }: { api: IpcApi; language?: Language }) {
  return (
    <I18nProvider initial={language}>
      <AppProvider api={api}>
        <Shell />
      </AppProvider>
    </I18nProvider>
  );
}
