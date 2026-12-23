import { Component, useEffect, type ReactNode } from 'react';

import { TitleBar } from '../../app/TitleBar';
import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';
import type { IpcApi } from '../../ipc/types';
import { CrashNotice } from './CrashNotice';

/** Avisos del navegador que no rompen nada. */
const HARMLESS = /^ResizeObserver loop/;

/** Apunta los errores sueltos de la interfaz: solo su tipo, nunca su texto (REQ-012). */
function useLooseErrors(api: IpcApi) {
  useEffect(() => {
    const seen = new Set<string>();
    const record = (kind: 'error' | 'rejection') => {
      if (seen.has(kind)) return;
      seen.add(kind);
      api.recordUiCrash(kind).catch(() => undefined);
    };
    const onError = (event: ErrorEvent) => {
      if (!HARMLESS.test(event.message)) record('error');
    };
    const onRejection = () => record('rejection');
    window.addEventListener('error', onError);
    window.addEventListener('unhandledrejection', onRejection);
    return () => {
      window.removeEventListener('error', onError);
      window.removeEventListener('unhandledrejection', onRejection);
    };
  }, [api]);
}

class Boundary extends Component<
  { onCrash: () => void; fallback: ReactNode; children: ReactNode },
  { crashed: boolean }
> {
  override state = { crashed: false };

  static getDerivedStateFromError() {
    return { crashed: true };
  }

  override componentDidCatch() {
    this.props.onCrash();
  }

  override render() {
    return this.state.crashed ? this.props.fallback : this.props.children;
  }
}

/** Si la interfaz se cae, en vez de una ventana en blanco queda un aviso y cómo seguir. */
export function CrashBoundary({ api, children }: { api: IpcApi; children: ReactNode }) {
  useLooseErrors(api);
  return (
    <Boundary
      onCrash={() => void api.recordUiCrash('render').catch(() => undefined)}
      fallback={<Crashed api={api} />}
    >
      {children}
    </Boundary>
  );
}

function Crashed({ api }: { api: IpcApi }) {
  const { t } = useI18n();
  return (
    // The window has no native frame: without this bar it could not be moved or closed (REQ-041).
    <div className="crash-frame">
      <TitleBar />
      <main className="crash-screen">
        <StateMessage
          kind="error"
          title={t('crash.screenTitle')}
          text={t('crash.screenText')}
          action={{ label: t('crash.reload'), onClick: () => window.location.reload() }}
        />
        <CrashNotice api={api} />
      </main>
    </div>
  );
}
