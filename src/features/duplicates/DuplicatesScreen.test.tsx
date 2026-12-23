import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { DuplicatesProgressEvent, IpcApi } from '../../ipc/types';
import { DuplicatesScreen } from './DuplicatesScreen';
import { useDuplicates } from './useDuplicates';

/** La pantalla con la búsqueda que le pasa el armazón; `open`: se está mirando. */
function Harness({
  api,
  scanId,
  expertOn = false,
  open = true,
}: {
  api: IpcApi;
  scanId: number | null;
  expertOn?: boolean;
  open?: boolean;
}) {
  const duplicates = useDuplicates(api, scanId);
  return (
    <I18nProvider initial="es">
      {open && <DuplicatesScreen duplicates={duplicates} expertOn={expertOn} />}
    </I18nProvider>
  );
}

async function setup(expertOn = false, overrides: Partial<IpcApi> = {}) {
  const mock = createMockIpc();
  const { scan_id } = await mock.api.startScan('C');
  await Promise.resolve();
  const api: IpcApi = { ...mock.api, ...overrides };
  const user = userEvent.setup();
  const view = render(<Harness api={api} scanId={scan_id} expertOn={expertOn} />);
  return { ...mock, api, user, scanId: scan_id, view };
}

const box = (path: RegExp) => screen.getByRole('checkbox', { name: path }) as HTMLInputElement;

async function search(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole('button', { name: 'Buscar' }));
  await screen.findByText(/Grupos: 2/);
  for (const summary of document.querySelectorAll('summary')) await user.click(summary);
  // The copies are drawn once the group says it is open.
  await screen.findAllByRole('checkbox');
}

describe('Duplicados (REQ-095)', () => {
  it('busca con el umbral elegido y muestra grupos, fechas y lo que quedó fuera', async () => {
    const { user, controls, scanId } = await setup();
    // Por defecto 1 MiB; se puede subir.
    const select = screen.getByRole('combobox', {
      name: /Archivo más pequeño/,
    }) as HTMLSelectElement;
    expect(Number(select.value)).toBe(1024 * 1024);
    await search(user);
    const call = controls.calls().find((c) => c.command === 'find_duplicates');
    expect(call?.args).toEqual({ scanId, minSize: 1024 * 1024 });
    expect(screen.getByText(/3 copias de/)).toBeTruthy();
    expect(screen.getAllByText(/modificado el/).length).toBe(5);
    expect(
      screen.getByText(
        /Quedaron fuera: 2 en la nube, 14 del sistema, 1 que ya comparten espacio\./,
      ),
    ).toBeTruthy();
  });

  it('con un umbral mayor deja fuera los grupos pequeños', async () => {
    const { user } = await setup();
    await user.selectOptions(screen.getByRole('combobox'), String(100 * 1024 * 1024));
    await user.click(screen.getByRole('button', { name: 'Buscar' }));
    await screen.findByText(/Grupos: 1/);
  });

  it('cada grupo sale plegado con el nombre del archivo y lo que libera', async () => {
    const { user } = await setup();
    await user.click(screen.getByRole('button', { name: 'Buscar' }));
    await screen.findByText(/Grupos: 2/);
    const groups = [...document.querySelectorAll('details')];
    expect(groups.map((g) => g.open)).toEqual([false, false]);
    expect(groups[0]!.querySelector('summary')!.textContent).toMatch(
      /^viaje\.mp4.*3 copias de .*Libera hasta /,
    );
  });

  it('el pie cuenta lo marcado, y plegar el grupo no lo pierde', async () => {
    const { user } = await setup();
    await search(user);
    const group = document.querySelector('details')!;
    expect(group.textContent).toContain('Marcadas: 0 de 3. Se quedan: 3.');
    await user.click(box(/Videos.viaje\.mp4/));
    expect(group.textContent).toMatch(/Marcadas: 1 de 3\. Se quedan: 2\.Liberas /);
    await user.click(group.querySelector('summary')!);
    await user.click(group.querySelector('summary')!);
    expect(box(/Videos.viaje\.mp4/).checked).toBe(true);
  });

  it('salir y volver mientras busca no pierde la búsqueda', async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => (release = resolve));
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('C');
    await Promise.resolve();
    const api: IpcApi = {
      ...mock.api,
      findDuplicates: (id, min) => gate.then(() => mock.api.findDuplicates(id, min)),
    };
    const user = userEvent.setup();
    const view = render(<Harness api={api} scanId={scan_id} />);
    await user.click(screen.getByRole('button', { name: 'Buscar' }));
    view.rerender(<Harness api={api} scanId={scan_id} open={false} />);
    view.rerender(<Harness api={api} scanId={scan_id} />);
    expect(screen.getByRole('button', { name: 'Cancelar la búsqueda' })).toBeTruthy();
    // En otro disco se avisa, y no se puede empezar otra a la vez.
    view.rerender(<Harness api={api} scanId={scan_id + 1} />);
    expect(screen.getByText(/duplicados de otro disco/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Buscar' })).toBeNull();
    view.rerender(<Harness api={api} scanId={scan_id} open={false} />);
    release();
    await Promise.resolve();
    view.rerender(<Harness api={api} scanId={scan_id} />);
    expect(await screen.findByText(/Grupos: 2/)).toBeTruthy();
  });
});

describe('Duplicados: enviar copias (REQ-096)', () => {
  it('deja una copia de cada grupo y, sin modo experto, no ofrece los datos personales', async () => {
    const { user } = await setup();
    await search(user);
    const personal = box(/Downloads.viaje\.mp4/);
    expect(personal.disabled).toBe(true);
    expect(screen.getByText(/no se ofrece por seguridad/)).toBeTruthy();

    await user.click(box(/fotos\.zip/));
    expect(box(/fotos \(2\)\.zip/).disabled).toBe(true);
    await user.click(box(/fotos\.zip/));
    expect(box(/fotos \(2\)\.zip/).disabled).toBe(false);
  });

  it('con modo experto se pueden elegir las copias personales', async () => {
    const { user } = await setup(true);
    await search(user);
    expect(box(/Downloads.viaje\.mp4/).disabled).toBe(false);
  });

  it('manda grupos e índices, nunca rutas, y marca lo que fue a la Papelera', async () => {
    const { user, controls, scanId } = await setup();
    await search(user);
    await user.click(box(/Videos.viaje\.mp4/));
    await user.click(box(/viaje \(1\)\.mp4/));
    await user.click(box(/fotos \(2\)\.zip/));
    expect(screen.getByText(/Elegidas: 3/)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Enviar las elegidas a la Papelera' }));
    await screen.findByText(/3 copias fueron a la Papelera/);
    const call = controls.calls().find((c) => c.command === 'recycle_duplicates');
    expect(call?.args).toEqual({
      scanId,
      searchId: 1,
      selections: [
        { group: 0, copies: [0, 2] },
        { group: 1, copies: [1] },
      ],
    });
    expect(JSON.stringify(call?.args)).not.toContain('\\\\');
    expect(box(/fotos \(2\)\.zip/).disabled).toBe(true);
    expect(box(/fotos\.zip/).disabled).toBe(true);
    expect(screen.getAllByText('En la Papelera').length).toBe(3);
  });

  it('si el diálogo nativo se cancela no se envía nada', async () => {
    const { user, controls } = await setup();
    await search(user);
    controls.setDialogAnswer('cancel');
    await user.click(box(/fotos\.zip/));
    await user.click(screen.getByRole('button', { name: 'Enviar las elegidas a la Papelera' }));
    await screen.findByText('No se envió nada.');
    expect(box(/fotos\.zip/).checked).toBe(true);
  });

  it('un error del backend se enseña como texto', async () => {
    const { user } = await setup(false, {
      findDuplicates: () => Promise.reject(new Error('x')),
    });
    await user.click(screen.getByRole('button', { name: 'Buscar' }));
    const alert = await screen.findByRole('alert');
    expect(within(alert).getByText(/No se pudo hacer la búsqueda/)).toBeTruthy();
  });
});

describe('Duplicados: progreso', () => {
  it('cancelar llama al backend y el resultado parcial se avisa', async () => {
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('C');
    let release: () => void = () => undefined;
    const cancelDuplicates = vi.fn(() => {
      release();
      return Promise.resolve();
    });
    const api: IpcApi = {
      ...mock.api,
      findDuplicates: (scanId, minSize) =>
        new Promise((resolve) => {
          release = () =>
            void mock.api
              .findDuplicates(scanId, minSize)
              .then((dto) => resolve({ ...dto, cancelled: true }));
        }),
      cancelDuplicates,
    };
    const user = userEvent.setup();
    render(<Harness api={api} scanId={scan_id} />);
    await user.click(screen.getByRole('button', { name: 'Buscar' }));
    expect(await screen.findByRole('status')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Cancelar la búsqueda' }));
    expect(cancelDuplicates).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(screen.getByText(/Búsqueda cancelada/)).toBeTruthy());
  });
});

describe('closed groups and announcements', () => {
  it('a closed group draws no copies (REQ-042)', async () => {
    const { user } = await setup();
    await user.click(screen.getByRole('button', { name: 'Buscar' }));
    await screen.findByText(/Grupos: 2/);
    expect(screen.queryAllByRole('checkbox')).toHaveLength(0);
    await user.click(document.querySelector('summary')!);
    expect((await screen.findAllByRole('checkbox')).length).toBeGreaterThan(1);
    await user.click(document.querySelector('summary')!);
    await waitFor(() => expect(screen.queryAllByRole('checkbox')).toHaveLength(0));
  });

  it('announces only on a new phase or each 10 % (REQ-046)', async () => {
    let emit: (event: DuplicatesProgressEvent) => void = () => undefined;
    const { user, scanId } = await setup(false, {
      findDuplicates: () => new Promise(() => undefined),
      onDuplicatesProgress: (listener) => {
        emit = listener;
        return Promise.resolve(() => undefined);
      },
    });
    await user.click(screen.getByRole('button', { name: 'Buscar' }));
    const progress = (files_done: number) =>
      act(() =>
        emit({
          scan_id: scanId,
          phase: 'partial',
          files_done,
          files_total: 100,
          bytes_done: 1,
          bytes_total: 2,
        }),
      );
    const live = () => screen.getByRole('status').textContent;
    progress(21);
    const first = live();
    expect(first).toContain('20 %');
    progress(29);
    expect(live()).toBe(first);
    progress(30);
    expect(live()).not.toBe(first);
  });
});
