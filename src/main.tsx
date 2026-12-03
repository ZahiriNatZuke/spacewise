import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './app/App';
import { ipc } from './ipc/client';
import { initColorPatterns } from './lib/color-patterns';
import type { IpcApi } from './ipc/types';
import './styles/tokens.css';
import './styles/global.css';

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
      permanentDeleteCandidate: true,
    });
    // Solo en `pnpm dev`: las pruebas de navegador (T34) leen qué comandos llegaron al simulador.
    Object.assign(window, {
      __mockCalls: () => controls.calls().map((c) => c.command),
      __mockProgress: controls.emitProgress,
    });
    // Solo para las pruebas de navegador de T34: `?update=1.2.3` simula una versión nueva.
    const update = params.get('update');
    if (update !== null) controls.setAvailableUpdate(update);
    // Solo para las pruebas de navegador: `?portable=1` simula la versión portable.
    if (params.has('portable')) controls.setPortable(true);
    // Solo para las pruebas de navegador de T34 (REQ-056): `?hostile=1` carga nombres hostiles.
    if (params.has('hostile')) {
      const { hostileApi } = await import('./ipc/hostile');
      return hostileApi(api);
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
