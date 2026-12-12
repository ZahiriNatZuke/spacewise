// Último análisis guardado por unidad (0.2.0): al abrir la app se ve cómo estaba el disco.
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../../app/App';
import { createMockIpc } from '../../ipc/mock';
import { loadLastScan, saveLastScan, type SavedScan } from './last-scan';

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    media: '',
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
});

const SAVED: SavedScan = {
  version: 1,
  letter: 'C',
  finishedAtMs: Date.UTC(2026, 11, 10, 15, 30),
  elapsedMs: 38_000,
  files: 1000,
  sizeMode: 'disk',
  segments: [
    { key: 'system', bytes: 100, fraction: 0.4 },
    { key: 'free', bytes: 150, fraction: 0.6 },
  ],
  freeableBytes: 5 * 1024 ** 3,
  cleanedBytes: 0,
};

describe('loadLastScan', () => {
  it('devuelve lo guardado para esa unidad y nada para otra', () => {
    saveLastScan(SAVED);
    expect(loadLastScan('C')).toEqual(SAVED);
    expect(loadLastScan('c')).toEqual(SAVED);
    expect(loadLastScan('D')).toBeNull();
  });

  it('ignora lo que no tiene la forma esperada', () => {
    const put = (value: unknown) =>
      window.localStorage.setItem('spacewise.lastScan.C', JSON.stringify(value));
    put({ ...SAVED, version: 2 });
    expect(loadLastScan('C')).toBeNull();
    put({ ...SAVED, letter: 'D' });
    expect(loadLastScan('C')).toBeNull();
    put({ ...SAVED, segments: [{ key: 'C:\\Users', bytes: 1, fraction: 0.1 }] });
    expect(loadLastScan('C')).toBeNull();
    put({ ...SAVED, freeableBytes: -1 });
    expect(loadLastScan('C')).toBeNull();
    window.localStorage.setItem('spacewise.lastScan.C', '{no es json');
    expect(loadLastScan('C')).toBeNull();
  });

  it('no guarda rutas: solo categorías, cifras y fechas', () => {
    saveLastScan(SAVED);
    const raw = window.localStorage.getItem('spacewise.lastScan.C') ?? '';
    expect(raw).not.toMatch(/\\\\|:\\/);
  });
});

describe('al abrir la app', () => {
  it('un disco con análisis guardado enseña su barra, la fecha y lo que se podía recuperar', async () => {
    saveLastScan(SAVED);
    const mock = createMockIpc();
    render(<App api={mock.api} language="es" />);
    expect(
      await screen.findByText(/Es el último análisis guardado, no el estado de ahora\./),
    ).toBeTruthy();
    expect(screen.getByText(/Analizado el .+ a las .+, en 38 s/)).toBeTruthy();
    expect(screen.getByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
    expect(
      screen.getByRole('heading', { name: 'Así estaba el disco en el último análisis' }),
    ).toBeTruthy();
    expect(screen.getByText(/Entonces se podían recuperar 5 GB\./)).toBeTruthy();
    // Sin recomendaciones: limpiar exige un análisis de ahora.
    expect(screen.queryByRole('table', { name: 'Qué puedes recuperar' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Volver a analizar' }));
    await screen.findByRole('table', { name: 'Qué puedes recuperar' });
    expect(screen.queryByText(/Es el último análisis guardado/)).toBeNull();
  });

  it('un análisis nuevo queda guardado, y también lo que se limpie después', async () => {
    const mock = createMockIpc();
    const view = render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Escanear este disco/ }));
    await screen.findByRole('table', { name: 'Qué puedes recuperar' });
    const saved = loadLastScan('C');
    expect(saved).not.toBeNull();
    expect(saved!.segments.length).toBeGreaterThan(0);
    expect(saved!.cleanedBytes).toBe(0);

    const dock = document.querySelector('.summary-dock') as HTMLElement;
    await userEvent.click(within(dock).getByRole('button', { name: /Revisar limpieza/ }));
    const panel = await screen.findByRole('complementary', { name: 'Se liberarán' });
    await userEvent.click(within(panel).getByRole('button', { name: /^Limpiar/ }));
    await screen.findByText('Resultado');
    await userEvent.click(screen.getByRole('button', { name: 'Volver al resumen' }));
    await screen.findByRole('table', { name: 'Qué puedes recuperar' });
    expect(loadLastScan('C')!.cleanedBytes).toBeGreaterThan(0);

    // La próxima vez que se abra la app, lo limpiado sale en el texto.
    view.unmount();
    render(<App api={createMockIpc().api} language="es" />);
    expect(await screen.findByText(/Después de ese análisis limpiaste .+\./)).toBeTruthy();
  });
});
