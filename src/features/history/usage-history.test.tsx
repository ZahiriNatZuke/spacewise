import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { I18nProvider, type Language } from '../../i18n';
import { createMockIpc, mockHistory } from '../../ipc/mock';
import type { HistoryPointDto, IpcApi, ScanHistoryDto } from '../../ipc/types';
import { HistoryScreen } from './HistoryScreen';
import { CHART, dailyPoints, plotUsage, signedDelta } from './usage-model';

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
    getOplog: (_letter, offset) => Promise.resolve({ total: 0, offset, runs: [], rules: [] }),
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

  it('deja un punto por día, el del último análisis', () => {
    const at = (hour: number, used: number) => ({
      ...point(0, used),
      taken_at_ms: new Date(2026, 10, 3, hour).getTime(),
    });
    const days = dailyPoints([point(0, 40), at(9, 50), at(12, 52), at(18, 51), point(6, 60)]);
    expect(days.map((p) => p.used / GIB)).toEqual([40, 51, 60]);
  });

  it('da el signo y el tamaño de un cambio', () => {
    expect(signedDelta(10, 25)).toEqual({ sign: '+', size: 15 });
    expect(signedDelta(25, 10)).toEqual({ sign: '−', size: 15 });
  });
});

const filled = (letter: string) =>
  screen.findByRole('region', { name: `Cuánto se ha llenado (${letter}:)` });

describe('Historial: cuánto se ha llenado (REQ-086)', () => {
  it('pinta un gráfico por disco con el valor de ahora, sin repetir lo que cambió', async () => {
    setup(mockHistory());
    const c = await filled('C');
    expect(
      within(c).getByRole('group', { name: 'Espacio usado en C: análisis a análisis' }),
    ).toBeTruthy();
    expect(c.textContent).toMatch(/El .+\d{4}, 356 GB de 476 GB\./);
    expect(await filled('D')).toBeTruthy();
    // Lo que cambió se dice en Resumen, no aquí.
    expect(screen.queryByRole('region', { name: /Qué ha cambiado/ })).toBeNull();
  });

  it('enseña el valor de un punto al enfocarlo y ofrece la vista de tabla', async () => {
    const { user } = setup({
      volumes: [{ letter: 'E', points: [point(0, 40), point(7, 55)] }],
    });
    const card = await filled('E');
    const dots = within(card).getAllByRole('img', { name: /usados$/ });
    expect(dots).toHaveLength(2);
    dots[1]?.focus();
    expect((await within(card).findByRole('status')).textContent).toContain('55 GB de 100 GB');

    await user.click(within(card).getByRole('button', { name: 'Ver como tabla' }));
    const table = within(card).getByRole('table');
    const body = within(table).getAllByRole('row').slice(1);
    // El análisis más reciente arriba.
    expect(body.map((r) => r.textContent)).toEqual([
      expect.stringContaining('55 GB'),
      expect.stringContaining('40 GB'),
    ]);
    expect(within(card).queryByRole('group')).toBeNull();
  });

  it('marca el disco cuyo archivo no era válido sin pintar datos', async () => {
    setup({ volumes: [{ letter: 'C', points: [], unreadable: true }] });
    const card = await filled('C');
    expect(within(card).getByRole('status').textContent).toContain('no era válido');
    expect(within(card).queryByRole('group')).toBeNull();
  });

  it('sin análisis guardados lo dice, y un fallo de lectura no tapa las limpiezas', async () => {
    setup({ volumes: [] });
    expect(await screen.findByText(/Todavía no hay análisis guardados/)).toBeTruthy();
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

describe('usage chart with the keyboard (REQ-049)', () => {
  it('is a single Tab stop walked with the arrows, Home and End', async () => {
    const { user } = setup({
      volumes: [{ letter: 'E', points: [point(0, 40), point(7, 55), point(9, 60)] }],
    });
    const card = await filled('E');
    const dots = within(card).getAllByRole('img', { name: /usados$/ });
    const stops = () => card.querySelectorAll('svg [tabindex="0"]');
    expect(stops()).toHaveLength(1);
    expect(stops()[0]).toBe(dots[2]);
    dots[2]?.focus();
    await user.keyboard('{ArrowLeft}');
    expect(document.activeElement).toBe(dots[1]);
    await user.keyboard('{Home}');
    expect(document.activeElement).toBe(dots[0]);
    await user.keyboard('{ArrowLeft}');
    expect(document.activeElement).toBe(dots[0]);
    await user.keyboard('{End}');
    expect(document.activeElement).toBe(dots[2]);
    await user.keyboard('{Home}{ArrowRight}');
    expect(document.activeElement).toBe(dots[1]);
    expect(stops()).toHaveLength(1);
    expect(stops()[0]).toBe(dots[1]);
  });
});

describe('retry in History (REQ-051)', () => {
  it('reads the log and the usage again', async () => {
    const mock = createMockIpc();
    let broken = true;
    const api: IpcApi = {
      ...mock.api,
      getOplog: (letter, offset, limit) =>
        broken ? Promise.reject(new Error('busy')) : mock.api.getOplog(letter, offset, limit),
      getScanHistory: () =>
        broken ? Promise.reject(new Error('busy')) : mock.api.getScanHistory(),
    };
    const user = userEvent.setup();
    render(
      <I18nProvider initial="es">
        <HistoryScreen api={api} scanId={null} />
      </I18nProvider>,
    );
    await waitFor(() =>
      expect(screen.getAllByRole('button', { name: 'Reintentar' })).toHaveLength(2),
    );
    broken = false;
    for (const button of screen.getAllByRole('button', { name: 'Reintentar' })) {
      await user.click(button);
    }
    expect(await filled('C')).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
  });
});
