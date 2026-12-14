// REQ-028 y REQ-029: la unidad virtual de la nube va aparte de los discos, con lo que ocupa en este
// equipo, el enlace a la cuenta y un mapa que solo se mira.
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../../app/App';
import { createMockIpc, type MockIpc, type MockOptions } from '../../ipc/mock';

const GIB = 1024 ** 3;

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    media: '',
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
});
afterEach(() => {
  vi.unstubAllGlobals();
  window.localStorage.clear();
});

async function open(options?: MockOptions): Promise<MockIpc> {
  const mock = createMockIpc(options);
  const disks = await mock.api.listDrives();
  mock.controls.setDrives([
    ...disks,
    { ...disks[0]!, letter: 'G', root: 'G:\\', label: 'Google Drive', cloud: 'google_drive' },
  ]);
  mock.controls.setCloudStorage({
    roots: [],
    drivefs: { drive: 'C', content_cache_bytes: 4 * GIB, total_bytes: 6 * GIB, accounts: 1 },
  });
  render(<App api={mock.api} language="es" />);
  return mock;
}

const title = (name: string | RegExp) => screen.findByRole('heading', { level: 1, name });
const rail = () => within(screen.getByRole('navigation', { name: /Discos/ }));
const calls = (mock: MockIpc, command: string) =>
  mock.controls.calls().filter((c) => c.command === command);

describe('pantalla de la nube', () => {
  it('sale aparte de los discos y no se elige sola', async () => {
    await open();
    await title('Resumen');
    const cloud = await rail().findByRole('button', { name: /Google Drive \(G:\)/ });
    expect(cloud.getAttribute('aria-pressed')).toBe('false');
    expect(rail().getByRole('heading', { name: 'Nube' })).toBeTruthy();
    // Ni capacidad ni espacio libre: no es un disco de este equipo.
    expect(cloud.textContent).not.toMatch(/GB|libres/);
  });

  it('dice cuánto ocupa aquí y en qué disco, sin ofrecer un análisis', async () => {
    const user = userEvent.setup();
    const mock = await open();
    await user.click(await screen.findByRole('button', { name: /Google Drive \(G:\)/ }));
    await title('Google Drive (G:)');
    expect(await screen.findByText('Ocupa 6 GB en este equipo')).toBeTruthy();
    expect(screen.getByRole('region', { name: 'En este equipo' }).textContent).toMatch(
      /4 GB son copias .* Está en Windows \(C:\)\./,
    );
    expect(screen.queryByRole('button', { name: /Analizar/ })).toBeNull();
    // Los botones de los discos y las secciones dejan de estar marcados.
    expect(rail().getAllByRole('button', { pressed: true })).toHaveLength(1);
    expect(rail().queryByRole('button', { current: 'page' })).toBeNull();
    expect(calls(mock, 'start_scan')).toHaveLength(0);
  });

  it('abre la cuenta por la letra, y si falla lo dice', async () => {
    const user = userEvent.setup();
    const mock = await open();
    await user.click(await screen.findByRole('button', { name: /Google Drive \(G:\)/ }));
    const button = await screen.findByRole('button', { name: 'Abrir en Google' });
    await user.click(button);
    expect(calls(mock, 'open_cloud_storage').map((c) => c.args)).toEqual([{ letter: 'G' }]);
    mock.controls.failNext('open_cloud_storage', 'Failed', 'sin navegador');
    await user.click(button);
    expect((await screen.findByRole('alert')).textContent).toContain('sin navegador');
  });

  it('el mapa solo se mira, y el análisis del disco sigue como estaba', async () => {
    const user = userEvent.setup();
    const mock = await open();
    await title('Resumen');
    await user.click(await screen.findByRole('button', { name: 'Analizar ahora' }));
    await screen.findByRole('group', { name: 'En qué se usa el disco' });

    await user.click(rail().getByRole('button', { name: /Google Drive \(G:\)/ }));
    await user.click(await screen.findByRole('button', { name: 'Ver el mapa' }));
    const heading = await title('Mapa de Google Drive (G:)');
    await waitFor(() => expect(document.activeElement).toBe(heading));
    expect(await screen.findByRole('group', { name: /^Uso del espacio, / })).toBeTruthy();
    expect(calls(mock, 'start_cloud_scan').map((c) => c.args)).toEqual([{ letter: 'G' }]);
    const main = within(screen.getByRole('main'));
    expect(
      main.queryByRole('button', { name: /limpieza|Papelera|duplicados|Abrir en/i }),
    ).toBeNull();

    await user.click(screen.getByRole('button', { name: 'Volver' }));
    await title('Google Drive (G:)');
    // El disco conserva su análisis: no hace falta repetirlo.
    await user.click(rail().getByRole('button', { name: 'Resumen' }));
    expect(await screen.findByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
    expect(calls(mock, 'start_scan')).toHaveLength(1);
  });

  it('con un análisis en marcha, el mapa espera y lo explica', async () => {
    const user = userEvent.setup();
    const mock = await open();
    await user.click(await screen.findByRole('button', { name: /Google Drive \(G:\)/ }));
    mock.controls.failNext('start_cloud_scan', 'Busy', 'hay un análisis en marcha');
    await user.click(await screen.findByRole('button', { name: 'Ver el mapa' }));
    expect((await screen.findByRole('alert')).textContent).toContain('Hay un análisis en marcha');
    expect(screen.getByRole('button', { name: 'Ver el mapa' })).toBeTruthy();
  });

  it('elegir una sección vuelve al disco que se miraba', async () => {
    const user = userEvent.setup();
    await open();
    await user.click(await screen.findByRole('button', { name: /Google Drive \(G:\)/ }));
    await title('Google Drive (G:)');
    await user.keyboard('{Alt>}3{/Alt}');
    await title('Limpiar Windows (C:)');
    expect(rail().getByRole('button', { name: /^Windows \(C:\)/, pressed: true })).toBeTruthy();
  });
});
