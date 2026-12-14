// REQ-097: al guardar otras exclusiones en Ajustes, el motor recalcula las recomendaciones del
// árbol en memoria sin volver a escanear y avisa con `scan://recommendations`. La interfaz lleva lo
// marcado a los ids nuevos y vuelve a pedir la lista. La lista para confirmar que deja de valer se
// prueba en `features/cleanup/cleanup-flow.test.tsx`.
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { createMockIpc } from '../ipc/mock';
import { App } from './App';
import { INITIAL_STATE, reducer } from './state';

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    media: '',
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
});

describe('recomendaciones recalculadas por las exclusiones', () => {
  it('lleva lo marcado, lo pendiente y lo ya limpiado a los ids nuevos y quita lo excluido', () => {
    const base = {
      ...INITIAL_STATE,
      drive: 'C',
      scanId: 3,
      picked: [0, 2],
      queued: [2],
      focusCandidate: 2,
      cleaned: { scanId: 3, ids: [1, 2], bytes: 10 },
    };
    // El candidato 1 quedó excluido; el 0 y el 2 cambian de sitio.
    const next = reducer(base, { type: 'recommendations-changed', scanId: 3, ids: [1, null, 0] });
    expect(next.picked).toEqual([1, 0]);
    expect(next.queued).toEqual([0]);
    expect(next.focusCandidate).toBe(0);
    expect(next.cleaned).toEqual({ scanId: 3, ids: [0], bytes: 10 });
    expect(next.recommendationsRevision).toBe(base.recommendationsRevision + 1);

    // Un foco que quedó excluido se suelta; sin nada marcado, la preselección sigue valiendo.
    const fresh = reducer(
      { ...base, picked: null, focusCandidate: 1 },
      { type: 'recommendations-changed', scanId: 3, ids: [1, null, 0] },
    );
    expect(fresh.picked).toBeNull();
    expect(fresh.focusCandidate).toBeNull();
  });

  it('el aviso de otro análisis no toca la selección, pero las vistas vuelven a pedir la lista', () => {
    const base = { ...INITIAL_STATE, drive: 'C', scanId: 3, picked: [0, 2] };
    const next = reducer(base, { type: 'recommendations-changed', scanId: 9, ids: [] });
    expect(next.picked).toEqual([0, 2]);
    expect(next.recommendationsRevision).toBe(base.recommendationsRevision + 1);
  });

  it('al terminar un análisis, lo usado del disco queda con el resultado que se mira (REQ-021)', async () => {
    const mock = createMockIpc();
    const drives = (await mock.api.listDrives()).filter((d) => d.letter === 'C');
    const base = { ...INITIAL_STATE, drive: 'C', drives: { status: 'ready' as const, drives } };
    const next = reducer(base, {
      type: 'scan-done',
      letter: 'C',
      scanId: 3,
      stats: { scanId: 3, files: 10, elapsedMs: 5, finishedAtMs: 7 },
    });
    expect(next.scanStats?.usedBytes).toBe(drives[0]!.total_bytes - drives[0]!.free_bytes);
    expect(next.scanStats).toEqual(next.results['C']);
  });

  it('el Resumen vuelve a pedir las recomendaciones en cuanto cambian las exclusiones', async () => {
    const mock = createMockIpc();
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Analizar ahora/ }));
    await screen.findByRole('button', { name: 'Elegir qué limpiar' });
    const fetches = () =>
      mock.controls.calls().filter((c) => c.command === 'get_recommendations').length;
    const before = fetches();

    // Lo mismo que hace Ajustes al guardar: el backend recalcula y avisa.
    const settings = (await mock.api.getSettings()).settings;
    await act(async () => {
      await mock.api.setSettings({ ...settings, exclusions: ['%LOCALAPPDATA%\\CrashDumps'] });
    });
    await waitFor(() => expect(fetches()).toBeGreaterThan(before));

    // Guardar la misma lista no recalcula nada.
    const after = fetches();
    const same = (await mock.api.getSettings()).settings;
    await act(async () => {
      await mock.api.setSettings(same);
    });
    expect(fetches()).toBe(after);
    expect(screen.getByRole('button', { name: 'Elegir qué limpiar' })).toBeTruthy();
  });
});
