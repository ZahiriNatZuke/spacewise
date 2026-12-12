import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import {
  IpcError,
  type ExplorerView,
  type IpcApi,
  type ManualReportDto,
  type NodeView,
} from '../../ipc/types';
import { Explorer } from './Explorer';

const GIB = 1024 ** 3;

function dir(id: number, name: string, on_disk: number, extra: Partial<NodeView> = {}): NodeView {
  return {
    id,
    name,
    kind: 'dir',
    category: 'other',
    logical: on_disk,
    on_disk,
    protected: false,
    ...extra,
  };
}

const ROOT = dir(1, 'Disco', 100 * GIB, {
  contains_system: true,
  children: [
    dir(2, 'Documents', 40 * GIB, { category: 'personal', protected: true, tier: 'user_data' }),
    dir(3, 'Windows', 30 * GIB, { category: 'system', protected: true, tier: 'system' }),
    dir(4, 'Users', 20 * GIB, { contains_system: true }),
    dir(5, 'Juegos', 8 * GIB),
    dir(6, 'Fotos', 6 * GIB, { excluded: true }),
  ],
});

const REPORT: ManualReportDto = {
  items: [
    { node_id: 2, path: 'C:\\Users\\user\\Documents', size_on_disk: 40 * GIB, result: 'recycled' },
  ],
  cancelled: false,
  lock_was_abandoned: false,
  log_errors: 0,
  moved_to_recycle_bin_bytes: 40 * GIB,
};

function setup(
  props: { expertMode?: boolean; onFindDuplicates?: () => void } = {},
  recycle: () => Promise<ManualReportDto> = () => Promise.resolve(REPORT),
) {
  const expertRecycle = vi.fn<(scan: number, ids: number[]) => Promise<ManualReportDto>>(recycle);
  const api = {
    getNode: vi.fn((_scan: number, id: number): Promise<ExplorerView> =>
      Promise.resolve({ version: 1, root: id === 1 ? ROOT : dir(id, `n${id}`, GIB) }),
    ),
    expertRecycle,
  } as unknown as IpcApi;
  const user = userEvent.setup();
  render(
    <I18nProvider initial="es">
      <Explorer api={api} scanId={7} rootId={1} {...props} />
    </I18nProvider>,
  );
  return { user, expertRecycle };
}

const detail = () => screen.getByRole('complementary', { name: 'Detalle de la selección' });
const sendButton = () => within(detail()).queryByRole('button', { name: 'Enviar a la Papelera' });

async function point(user: ReturnType<typeof userEvent.setup>, name: RegExp) {
  await user.hover(await screen.findByRole('button', { name }));
  await waitFor(() => expect(detail().textContent).toMatch(name));
}

describe('Explorer: modo experto (REQ-091)', () => {
  it('apagado no ofrece «Enviar a la Papelera» en ningún nodo', async () => {
    const { user } = setup();
    for (const name of [/Documents/, /Juegos/]) {
      await point(user, name);
      expect(sendButton()).toBeNull();
    }
  });

  it('encendido lo ofrece en datos personales y en carpetas sin protección', async () => {
    const { user } = setup({ expertMode: true });
    await point(user, /Documents/);
    expect(sendButton()).not.toBeNull();
    expect(detail().textContent).toContain('Datos personales protegidos');
    await point(user, /Juegos/);
    expect(sendButton()).not.toBeNull();
  });

  it('nunca en el sistema ni en lo que contiene sistema', async () => {
    const { user } = setup({ expertMode: true });
    await point(user, /Windows/);
    expect(sendButton()).toBeNull();
    expect(detail().textContent).toContain('Datos protegidos del sistema');
    await point(user, /Users/);
    expect(sendButton()).toBeNull();
    expect(detail().textContent).toContain('Contiene datos protegidos del sistema');
  });

  it('nunca en una ruta excluida en Ajustes (REQ-097)', async () => {
    const { user } = setup({ expertMode: true });
    await point(user, /Fotos/);
    expect(sendButton()).toBeNull();
    expect(detail().textContent).toContain('Excluida en Ajustes');
  });

  it('manda solo el id del nodo y, enviado, deja de ofrecerlo', async () => {
    const { user, expertRecycle } = setup({ expertMode: true });
    await point(user, /Documents/);
    await user.click(sendButton()!);
    expect(expertRecycle).toHaveBeenCalledWith(7, [2]);
    expect(await within(detail()).findByRole('status')).toBeTruthy();
    expect(detail().textContent).toContain('fue a la Papelera');
    expect(sendButton()).toBeNull();
  });

  it('si el diálogo nativo se cancela, no se envía nada y se dice', async () => {
    const { user } = setup({ expertMode: true }, () =>
      Promise.reject(new IpcError('Cancelled', 'no')),
    );
    await point(user, /Documents/);
    await user.click(sendButton()!);
    await waitFor(() => expect(detail().textContent).toContain('No se envió nada.'));
    expect(sendButton()).not.toBeNull();
  });
});

describe('Explorer: buscar duplicados (REQ-095)', () => {
  it('solo se ofrece con el análisis vivo y avisa al pulsarlo', async () => {
    const onFind = vi.fn();
    const { user } = setup({ onFindDuplicates: onFind });
    await user.click(await screen.findByRole('button', { name: 'Buscar duplicados' }));
    expect(onFind).toHaveBeenCalledTimes(1);
  });

  it('sin la función (mapa guardado) no aparece', async () => {
    setup();
    await screen.findByRole('button', { name: /Juegos/ });
    expect(screen.queryByRole('button', { name: 'Buscar duplicados' })).toBeNull();
  });
});
