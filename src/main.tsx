import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './app/App';
import { ipc } from './ipc/client';
import type { IpcApi } from './ipc/types';
import './styles/tokens.css';
import './styles/global.css';

/** Dentro de Tauri se usa el cliente real; en `pnpm dev` en un navegador, el simulador. */
async function pickApi(): Promise<IpcApi> {
  const insideTauri = '__TAURI_INTERNALS__' in window;
  if (import.meta.env.DEV && !insideTauri) {
    const { createMockIpc } = await import('./ipc/mock');
    return createMockIpc().api;
  }
  return ipc;
}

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
