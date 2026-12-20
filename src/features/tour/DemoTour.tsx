import { Component, useEffect, useState, type ReactNode } from 'react';

import { Shell } from '../../app/Shell';
import { StageContext } from '../../app/stage';
import { AppProvider } from '../../app/state';
import { useI18n } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { IpcApi, SettingsDto } from '../../ipc/types';
import { ExpertModeProvider } from '../expert/expert-mode';
import { TourRunner } from './TourRunner';

/** A failure of the example ends the tour: it is not one of the app, so nobody reports it. */
class EndOnFailure extends Component<{ onEnd: () => void; children: ReactNode }> {
  override state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  override componentDidCatch() {
    this.props.onEnd();
  }
  override render() {
    return this.state.failed ? null : this.props.children;
  }
}

/** The example engine, dressed like the real app. It never calls the real one. */
async function exampleApi(real: SettingsDto | null): Promise<IpcApi> {
  const { api } = createMockIpc({ example: true });
  if (real !== null) {
    const { settings } = await api.getSettings();
    const { theme, accent, language, material } = real.settings;
    await api.setSettings({ ...settings, theme, accent, language, material });
  }
  return api;
}

function Example({ settings }: { settings: SettingsDto | null }) {
  const [api, setApi] = useState<IpcApi | null>(null);
  useEffect(() => {
    let alive = true;
    void exampleApi(settings).then((made) => {
      if (alive) setApi(made);
    });
    return () => {
      alive = false;
    };
  }, [settings]);
  if (api === null) return null;
  return (
    <AppProvider api={api}>
      <ExpertModeProvider api={api}>
        <Shell />
      </ExpertModeProvider>
    </AppProvider>
  );
}

export default function DemoTour({
  api,
  first,
  last,
  onEnd,
}: {
  api: IpcApi;
  first: number;
  last: number;
  onEnd: () => void;
}) {
  const { t } = useI18n();
  // `undefined` until the real settings answer; `null` when they do not.
  const [settings, setSettings] = useState<SettingsDto | null | undefined>(undefined);
  useEffect(() => {
    let alive = true;
    api.getSettings().then(
      (dto) => alive && setSettings(dto),
      () => alive && setSettings(null),
    );
    return () => {
      alive = false;
    };
  }, [api]);
  if (settings === undefined) return null;
  return (
    <StageContext.Provider value="demo">
      <p className="visually-hidden" role="status">
        {t('tour.example')}
      </p>
      <EndOnFailure onEnd={onEnd}>
        <TourRunner first={first} last={last} onEnd={onEnd}>
          {(run) => <Example key={run} settings={settings} />}
        </TourRunner>
      </EndOnFailure>
    </StageContext.Provider>
  );
}
