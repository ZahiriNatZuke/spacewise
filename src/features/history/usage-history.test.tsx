import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { I18nProvider, type Language } from '../../i18n';
import { createMockIpc, mockHistory } from '../../ipc/mock';
import type { HistoryPointDto, IpcApi, ScanHistoryDto } from '../../ipc/types';
import { HistoryScreen } from './HistoryScreen';
import { CHART, plotUsage, signedDelta } from './usage-model';

const GIB = 1024 ** 3;
const DAY = 24 * 60 * 60 * 1000;

function point(day: number, usedGib: number, capacityGib = 100): HistoryPointDto {
  return {
    taken_at_ms: Date.UTC(2026, 10, 1) + day * DAY,
    capacity: capacityGib * GIB,
    used: usedGib * GIB,
    categories: [0, 0, 0, 0, usedGib * GIB, 0, 0, 0],
  };
}

function setup(history: ScanHistoryDto | 'fail', language: Language = 'es') {
  const mock = createMockIpc();
  const api: IpcApi = {
    ...mock.api,
    getOplog: (offset) => Promise.resolve({ total: 0, offset, items: [] }),
    getScanHistory: () =>
      history === 'fail' ? Promise.reject(new Error('no')) : Promise.resolve(history),
  };
  const user = userEvent.setup();
  render(
    <I18nProvider initial={language}>
      <HistoryScreen api={api} scanId={null} />
    </I18nProvider>,
  );
  return { user };
}

describe('plotUsage', () => {
  it('lleva el eje de 0 a la capacidad y reparte los puntos por fecha', () => {
    const plot = plotUsage([point(0, 50), point(1, 60), point(4, 75)]);
    const bottom = CHART.height - CHART.bottom;
    expect(plot.capacity).toBe(100 * GIB);
    expect(plot.ticks.map((t) => t.y)).toEqual([bottom, (bottom + CHART.top) / 2, CHART.top]);
    expect(plot.capacityY).toBe(CHART.top);
    const xs = plot.points.map((p) => p.x);
    expect(xs[0]).toBe(CHART.left);
    expect(xs[2]).toBe(CHART.width - CHART.right);
    // El día 1 queda a un cuarto del ancho: el eje X es de tiempo, no de índice.
    expect(xs[1]).toBeCloseTo(CHART.left + (CHART.width - CHART.left - CHART.right) / 4);
    expect(plot.points[2]?.y).toBeLessThan(plot.points[0]?.y ?? 0);
    expect(plot.path.startsWith('M')).toBe(true);
    expect(plot.path.split('L')).toHaveLength(3);
  });

  it('centra un único escaneo y nunca sale del lienzo', () => {
    const plot = plotUsage([point(0, 500, 100)]);
    expect(plot.points[0]?.x).toBe(CHART.left + (CHART.width - CHART.left - CHART.right) / 2);
    expect(plot.points[0]?.y).toBe(CHART.top);
    expect(plotUsage([]).path).toBe('');
  });

  it('da el signo y el tamaño de un cambio', () => {
    expect(signedDelta(10, 25)).toEqual({ sign: '+', size: 15 });
    expect(signedDelta(25, 10)).toEqual({ sign: '−', size: 15 });
  });
});

describe('Historial: espacio usado por unidad (REQ-086)', () => {
  it('pinta un gráfico por unidad con el último valor y lo que más creció y menguó', async () => {
    setup(mockHistory());
    const c = await screen.findByRole('article', { name: 'Unidad C:' });
    expect(
      within(c).getByRole('img', { name: 'Espacio usado en C: escaneo a escaneo' }),
    ).toBeTruthy();
    expect(within(c).getByText('356 GB de 476 GB')).toBeTruthy();
    expect(within(c).getByText('Lo que más creció')).toBeTruthy();
    const grew = within(c).getAllByRole('list')[0];
    expect(grew).toBeDefined();
    const rows = within(grew as HTMLElement).getAllByRole('listitem');
    expect(rows[0]?.textContent).toContain('Juegos\\carpeta-00');
    expect(rows[0]?.textContent).toContain('+11 GB');
    expect(within(c).getByText('Lo que más se redujo')).toBeTruthy();
    expect(c.textContent).toContain('−4 GB');
    expect(await screen.findByRole('article', { name: 'Unidad D:' })).toBeTruthy();
  });

  it('enseña el valor de un punto al enfocarlo y ofrece la vista de tabla', async () => {
    const { user } = setup({
      volumes: [{ letter: 'E', points: [point(0, 40), point(7, 55)] }],
    });
    const card = await screen.findByRole('article', { name: 'Unidad E:' });
    const dots = within(card).getAllByRole('button', { name: /usados$/ });
    expect(dots).toHaveLength(2);
    dots[1]?.focus();
    expect((await within(card).findByRole('status')).textContent).toContain('55 GB de 100 GB');

    await user.click(within(card).getByRole('button', { name: 'Ver como tabla' }));
    const table = within(card).getByRole('table');
    const body = within(table).getAllByRole('row').slice(1);
    // El escaneo más reciente arriba.
    expect(body.map((r) => r.textContent)).toEqual([
      expect.stringContaining('55 GB'),
      expect.stringContaining('40 GB'),
    ]);
    expect(within(card).queryByRole('img')).toBeNull();
  });

  it('con un solo escaneo avisa de que falta el segundo para comparar', async () => {
    setup({ volumes: [{ letter: 'C', points: [point(0, 40)] }] });
    const card = await screen.findByRole('article', { name: 'Unidad C:' });
    expect(within(card).getByText(/segundo escaneo/)).toBeTruthy();
    expect(within(card).queryByText('Lo que más creció')).toBeNull();
  });

  it('marca la unidad cuyo archivo no era válido sin pintar datos', async () => {
    setup({ volumes: [{ letter: 'C', points: [], unreadable: true }] });
    const card = await screen.findByRole('article', { name: 'Unidad C:' });
    expect(within(card).getByRole('status').textContent).toContain('no era válido');
    expect(within(card).queryByRole('img')).toBeNull();
  });

  it('sin escaneos guardados lo dice, y un fallo de lectura no tapa las limpiezas', async () => {
    setup({ volumes: [] });
    expect(await screen.findByText(/Todavía no hay escaneos guardados/)).toBeTruthy();
    setup('fail', 'en');
    expect(await screen.findByText('The saved scans could not be read.')).toBeTruthy();
    expect(screen.getAllByRole('heading', { name: /Limpiezas|Cleanups/ }).length).toBe(2);
  });
});

describe('mock: borrar datos locales borra el historial', () => {
  it('deja el historial vacío', async () => {
    const { api } = createMockIpc();
    expect((await api.getScanHistory()).volumes.length).toBe(2);
    await api.deleteLocalData();
    expect((await api.getScanHistory()).volumes).toEqual([]);
  });
});
