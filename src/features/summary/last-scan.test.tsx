// Último análisis guardado por unidad (0.2.0): al abrir la app se ve cómo estaba el disco.
import { render, screen, waitFor } from '@testing-library/react';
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
  version: 2,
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
    put({ ...SAVED, version: 1 });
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
    expect(await screen.findByText(/^Analizado .+ hace falta un análisis nuevo\.$/)).toBeTruthy();
    expect(screen.getByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
    // Cada cifra de entonces lleva su fecha (REQ-023).
    expect(screen.getByText(/^libres el /)).toBeTruthy();
    expect(screen.getByText('Entonces se podrían liberar hasta 5 GB')).toBeTruthy();
    // Limpiar exige un análisis de ahora: la acción principal es analizar.
    expect(screen.queryByRole('button', { name: 'Elegir qué limpiar' })).toBeNull();
    const scan = screen.getByRole('button', { name: 'Analizar ahora' });
    expect(scan.classList.contains('btn-primary')).toBe(true);
    await userEvent.click(scan);
    await screen.findByRole('button', { name: 'Elegir qué limpiar' });
    expect(screen.queryByText(/hace falta un análisis nuevo/)).toBeNull();
    expect(screen.queryByText(/^libres el /)).toBeNull();
  });

  it('un análisis nuevo queda guardado, y también lo que se limpie después', async () => {
    const mock = createMockIpc();
    const view = render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Analizar ahora/ }));
    await screen.findByRole('button', { name: 'Elegir qué limpiar' });
    const saved = loadLastScan('C');
    expect(saved).not.toBeNull();
    expect(saved!.segments.length).toBeGreaterThan(0);
    expect(saved!.cleanedBytes).toBe(0);
    // La misma cuenta que enseñan Resumen y Limpieza, no todo lo que encontró el motor: lo que hay
    // que hacer a mano no se ofrece como recuperable.
    const shown = screen.getByRole('heading', { name: /^Se podrían liberar/ }).parentElement!;
    const gib = [...shown.textContent!.matchAll(/([\d,]+) GB/g)]
      .map((m) => Number(m[1]!.replace(',', '.')))
      .reduce((a, b) => a + b, 0);
    expect(saved!.freeableBytes / 1024 ** 3).toBeCloseTo(gib, 0);
    const page = await mock.api.getRecommendations(1, 0, 1);
    expect(saved!.freeableBytes).toBeLessThan(page.total_freeable_bytes);

    await userEvent.click(screen.getByRole('button', { name: 'Elegir qué limpiar' }));
    await userEvent.click(await screen.findByRole('button', { name: 'Continuar' }));
    await userEvent.click(await screen.findByRole('button', { name: /^Limpiar \d/ }));
    await waitFor(() =>
      expect(document.querySelector('.cleanup')!.getAttribute('data-step')).toBe('result'),
    );
    await userEvent.keyboard('{Alt>}1{/Alt}');
    await screen.findByText(/^Ya limpiaste /);
    expect(loadLastScan('C')!.cleanedBytes).toBeGreaterThan(0);

    // La próxima vez que se abra la app, lo limpiado sale en el texto.
    view.unmount();
    render(<App api={createMockIpc().api} language="es" />);
    expect(await screen.findByText(/Después de ese análisis limpiaste .+\./)).toBeTruthy();
  });
});
