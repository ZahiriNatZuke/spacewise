import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { I18nProvider } from '../../i18n';
import { createMockIpc, type MockOptions } from '../../ipc/mock';
import type { IpcApi } from '../../ipc/types';
import { CleanupView } from './CleanupView';

async function setup(options: MockOptions = {}, overrides: Partial<IpcApi> = {}) {
  const mock = createMockIpc({ elevatedCandidates: true, ...options });
  const { scan_id } = await mock.api.startScan('C');
  await Promise.resolve();
  const api: IpcApi = { ...mock.api, ...overrides };
  const user = userEvent.setup();
  render(
    <I18nProvider initial="es">
      <CleanupView api={api} scanId={scan_id} />
    </I18nProvider>,
  );
  await screen.findByRole('button', { name: 'Revisar limpieza' });
  return { ...mock, api, user, scanId: scan_id };
}

const group = () =>
  within(screen.getByRole('region', { name: 'Necesitan permisos de administrador' }));

const BUTTON = 'Limpiar con permisos de administrador';

describe('grupo con permisos de administrador', () => {
  it('muestra el grupo con casillas sin marcar y el botón deshabilitado', async () => {
    await setup();
    await screen.findByRole('heading', { name: 'Necesitan permisos de administrador' });
    const boxes = group().getAllByRole('checkbox');
    expect(boxes.length).toBeGreaterThan(0);
    for (const b of boxes) expect((b as HTMLInputElement).checked).toBe(false);
    expect((screen.getByRole('button', { name: BUTTON }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('no deja entrar un elevated en la vista previa normal', async () => {
    const { api, scanId } = await setup();
    await expect(api.buildPreview(scanId, [7])).rejects.toMatchObject({ code: 'Rejected' });
  });

  it('el botón llama con los ids elegidos y pinta el resultado por regla', async () => {
    const { user, controls } = await setup();
    await screen.findByRole('heading', { name: 'Necesitan permisos de administrador' });
    await user.click(group().getByRole('checkbox', { name: /SoftwareDistribution.Download/ }));
    await user.click(group().getByRole('checkbox', { name: /DeliveryOptimization/ }));
    await user.click(screen.getByRole('button', { name: BUTTON }));
    await screen.findByText('Resultado de la limpieza con permisos de administrador');
    const call = controls.calls().find((c) => c.command === 'run_elevated_rules');
    expect(call?.args.candidateIds).toEqual([7, 8]);
    // Dos candidatos de la misma regla: una sola línea de resultado.
    expect(screen.getAllByText(/Hecho: se liberaron/)).toHaveLength(1);
  });

  it('lo que no se pudo limpiar sigue en la lista', async () => {
    const { user } = await setup(
      {},
      {
        runElevatedRules: async () => ({
          freed_bytes: 0,
          items: [
            {
              rule_id: 'windows-old',
              result: 'in_use',
              freed_bytes: 0,
              deleted: 0,
              kept: 0,
              failed: 1,
            },
          ],
        }),
      },
    );
    await screen.findByRole('heading', { name: 'Necesitan permisos de administrador' });
    await user.click(group().getByRole('checkbox', { name: /Windows\.old/ }));
    await user.click(screen.getByRole('button', { name: BUTTON }));
    await screen.findByText(/Hay archivos en uso/);
    expect(group().getByRole('checkbox', { name: /Windows\.old/ })).toBeTruthy();
  });

  it('cancelar el permiso no se pinta como error', async () => {
    const { user, controls } = await setup();
    await screen.findByRole('heading', { name: 'Necesitan permisos de administrador' });
    controls.setDialogAnswer('cancel');
    await user.click(group().getByRole('checkbox', { name: /Windows\.old/ }));
    await user.click(screen.getByRole('button', { name: BUTTON }));
    await screen.findByText('No se hizo nada: se canceló el permiso.');
    expect(screen.queryByRole('alert')).toBeNull();
    expect((screen.getByRole('button', { name: BUTTON }) as HTMLButtonElement).disabled).toBe(
      false,
    );
  });

  it('deshabilita el botón mientras corre', async () => {
    let release: () => void = () => undefined;
    const { user } = await setup(
      {},
      {
        runElevatedRules: () =>
          new Promise((resolve) => {
            release = () => resolve({ items: [], freed_bytes: 0 });
          }),
      },
    );
    await screen.findByRole('heading', { name: 'Necesitan permisos de administrador' });
    await user.click(group().getByRole('checkbox', { name: /Windows\.old/ }));
    await user.click(screen.getByRole('button', { name: BUTTON }));
    expect(
      ((await screen.findByRole('button', { name: 'Limpiando…' })) as HTMLButtonElement).disabled,
    ).toBe(true);
    release();
    await waitFor(() =>
      expect((screen.getByRole('button', { name: BUTTON }) as HTMLButtonElement).disabled).toBe(
        true,
      ),
    );
  });

  it('sin ayudante no hay botón y se ve como informativo de administrador', async () => {
    await setup({ elevationAvailable: false });
    expect(screen.queryByRole('button', { name: BUTTON })).toBeNull();
    expect(
      screen.queryByRole('heading', { name: 'Necesitan permisos de administrador' }),
    ).toBeNull();
    expect(screen.queryByRole('checkbox', { name: /Windows\.old/ })).toBeNull();
  });
});
