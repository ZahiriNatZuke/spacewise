// REQ-097: al guardar otras exclusiones en Ajustes, el motor recalcula las recomendaciones del
// árbol en memoria sin volver a escanear y avisa con `scan://recommendations`. La interfaz lleva lo
// marcado a los ids nuevos, vuelve a pedir la lista y cierra la revisión abierta (su plan ya no vale).
import { act, render, screen, waitFor, within } from '@testing-library/react';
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
      reviewIds: [0, 1],
      focusCandidate: 2,
      cleaned: { scanId: 3, ids: [1, 2], bytes: 10 },
    };
    // El candidato 1 quedó excluido; el 0 y el 2 cambian de sitio.
    const next = reducer(base, { type: 'recommendations-changed', scanId: 3, ids: [1, null, 0] });
    expect(next.picked).toEqual([1, 0]);
    expect(next.queued).toEqual([0]);
    expect(next.reviewIds).toEqual([1]);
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

  it('el Resumen vuelve a pedir las recomendaciones en cuanto cambian las exclusiones', async () => {
    const mock = createMockIpc();
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Escanear este disco/ }));
    await screen.findByRole('table', { name: 'Qué puedes recuperar' });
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
    expect(screen.getByRole('table', { name: 'Qué puedes recuperar' })).toBeTruthy();
  });

  it('una revisión abierta se cierra: su vista previa ya no se puede ejecutar', async () => {
    const mock = createMockIpc();
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Escanear este disco/ }));
    await screen.findByRole('table', { name: 'Qué puedes recuperar' });
    const dock = document.querySelector('.summary-dock') as HTMLElement;
    await userEvent.click(within(dock).getByRole('button', { name: /Revisar limpieza/ }));
    await screen.findByRole('heading', { level: 1, name: 'Revisar limpieza' });
    const previews = () =>
      mock.controls.calls().filter((c) => c.command === 'build_preview').length;
    expect(previews()).toBe(1);

    const settings = (await mock.api.getSettings()).settings;
    await act(async () => {
      await mock.api.setSettings({ ...settings, exclusions: ['D:\\Fotos'] });
    });
    // La vista de Limpieza empieza de nuevo con la lista recalculada, sin la revisión vieja.
    await waitFor(() =>
      expect(screen.queryByRole('heading', { level: 1, name: 'Revisar limpieza' })).toBeNull(),
    );
    expect(previews()).toBe(1);
    // El plan de la revisión vieja ya no existe.
    await expect(mock.api.dryRun('plan-1')).rejects.toMatchObject({ code: 'Rejected' });
  });
});
