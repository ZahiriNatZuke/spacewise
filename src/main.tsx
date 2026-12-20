import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './app/App';
import { ipc } from './ipc/client';
import { initColorPatterns } from './lib/color-patterns';
import type { IpcApi } from './ipc/types';
import './styles/tokens.css';
import './styles/global.css';
import './styles/panels.css';

/** Dentro de Tauri se usa el cliente real; en `pnpm dev` en un navegador, el simulador. */
async function pickApi(): Promise<IpcApi> {
  const insideTauri = '__TAURI_INTERNALS__' in window;
  if (import.meta.env.DEV && !insideTauri) {
    const { createMockIpc } = await import('./ipc/mock');
    const params = new URLSearchParams(window.location.search);
    // Solo para las pruebas de navegador: `?holdscan=1` deja el escaneo en curso hasta que la prueba
    // lo mueva con `window.__mockProgress(...)` (no hay escaneo que acabe solo).
    const { api, controls } = createMockIpc({
      autoFinishScan: !params.has('holdscan'),
      // `?firstrun=1`: a data folder never used, so the welcome is shown.
      firstRun: params.has('firstrun'),
      permanentDeleteCandidate: true,
      approvedTools: params.has('tools')
        ? [
            {
              id: 'a1'.repeat(32),
              path: 'C:\\Programas\\pnpm\\pnpm.exe',
              approved_at_ms: Date.UTC(2026, 11, 14, 15),
            },
            { id: 'b2'.repeat(32) },
          ]
        : undefined,
    });
    // Solo en `pnpm dev`: las pruebas de navegador (T34) leen qué comandos llegaron al simulador.
    Object.assign(window, {
      __mockCalls: () => controls.calls().map((c) => c.command),
      __mockProgress: controls.emitProgress,
      __mockFinish: controls.finishScan,
      __mockFail: controls.failAlways,
      __mockHeal: controls.clearFailures,
    });
    // Solo para las pruebas de navegador de T34: `?update=1.2.3` simula una versión nueva.
    const update = params.get('update');
    if (update !== null) controls.setAvailableUpdate(update);
    // Solo para las pruebas de navegador: `?portable=1` simula la versión portable.
    if (params.has('portable')) controls.setPortable(true);
    // Solo para las pruebas de navegador: `?crash=1` arranca con un informe de error pendiente.
    if (params.has('crash')) controls.crash('panic');
    // Solo para las pruebas de navegador: `?cloud=1` añade una unidad virtual de Google Drive.
    if (params.has('cloud')) {
      const disks = await api.listDrives();
      const base = disks[0];
      if (base !== undefined) {
        controls.setDrives([
          ...disks,
          { ...base, letter: 'G', root: 'G:\\', label: 'Google Drive', cloud: 'google_drive' },
        ]);
        controls.setCloudStorage({
          roots: [],
          drivefs: {
            drive: 'C',
            content_cache_bytes: 4.6 * 1024 ** 3,
            total_bytes: 5.8 * 1024 ** 3,
            accounts: 1,
          },
        });
      }
    }
    // Solo para las pruebas de navegador de T34 (REQ-056): `?hostile=1` carga nombres hostiles.
    if (params.has('hostile')) {
      const { hostileApi } = await import('./ipc/hostile');
      return hostileApi(api);
    }
    // Solo para las pruebas de navegador: `?holdclean=1` deja la limpieza en su último paso.
    if (params.has('holdclean')) {
      const held: Partial<IpcApi> = {
        runCleanup: async (...args) => {
          await api.runCleanup(...args);
          return new Promise(() => undefined);
        },
      };
      return Object.assign(Object.create(api) as IpcApi, held);
    }
    return api;
  }
  return ipc;
}

initColorPatterns();

const container = document.getElementById('root');
if (container === null) {
  throw new Error('Root element not found');
}
const root = createRoot(container);

void pickApi().then((api) => {
  root.render(
    <StrictMode>
      <App api={api} />
    </StrictMode>,
  );
});
