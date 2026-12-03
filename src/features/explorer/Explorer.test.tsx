import { render, screen, within, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import type { ExplorerView, IpcApi, NodeView } from '../../ipc/types';
import { Explorer } from './Explorer';

const GIB = 1024 ** 3;
const RLO = String.fromCodePoint(0x202e);
const EVIL = `evil${RLO}gpj.exe`;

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

const TREE: Record<number, NodeView> = {
  1: dir(1, 'Disco', 100 * GIB, {
    children: [
      dir(2, 'Games', 40 * GIB, {
        category: 'games',
        children: [
          dir(5, 'Steam', 30 * GIB, { category: 'games', children: [dir(6, 'Deep', 20 * GIB)] }),
        ],
      }),
      dir(3, EVIL, 20 * GIB),
      dir(4, 'Windows', 30 * GIB, { category: 'system', protected: true }),
    ],
    others: { count: 87, logical: 5 * GIB, on_disk: 5 * GIB },
  }),
};

function fakeApi(): { api: IpcApi; getNode: ReturnType<typeof vi.fn> } {
  const getNode = vi.fn((_scan: number, id: number): Promise<ExplorerView> => {
    const root = TREE[id] ?? dir(id, `n${id}`, GIB);
    return Promise.resolve({ version: 1, root });
  });
  // Solo getNode: el explorador no usa nada más.
  return { api: { getNode } as unknown as IpcApi, getNode };
}

function setup() {
  const { api, getNode } = fakeApi();
  // Los hijos con hijos se sirven por su id.
  TREE[2] = TREE[1]!.children![0]!;
  TREE[5] = TREE[2]!.children![0]!;
  const user = userEvent.setup();
  render(
    <I18nProvider initial="es">
      <Explorer api={api} scanId={7} rootId={1} />
    </I18nProvider>,
  );
  return { user, getNode };
}

async function ready() {
  await screen.findByRole('button', { name: /Games/ });
}

describe('Explorer', () => {
  it('pinta un bloque por nodo y el grupo «otros»', async () => {
    setup();
    await ready();
    expect(
      screen.getAllByRole('button', { name: /Windows|Games|Otros/ }).length,
    ).toBeGreaterThanOrEqual(3);
    expect(screen.getByRole('button', { name: /Otros \(87 elementos\)/ })).toBeTruthy();
  });

  it('«otros» no se expande', async () => {
    const { user, getNode } = setup();
    await ready();
    const others = screen.getByRole('button', { name: /Otros \(87/ });
    expect(others.getAttribute('aria-disabled')).toBe('true');
    await user.click(others);
    expect(getNode).toHaveBeenCalledTimes(1);
  });

  it('un nodo protegido lleva candado y no ofrece acciones', async () => {
    setup();
    await ready();
    const win = screen.getByRole('button', { name: /Windows/ });
    expect(win.getAttribute('data-protected')).toBe('true');
    expect(win.getAttribute('aria-label')).toContain('Zona protegida');
    const lock = document.querySelector('.explorer-lock');
    expect(lock).not.toBeNull();
    // El candado dice qué protege al pasar el ratón.
    expect(lock!.querySelector('title')!.textContent).toBe(
      'Zona protegida: solo se mide, sin acciones.',
    );
    expect(screen.queryByRole('button', { name: /limpiar|borrar|eliminar/i })).toBeNull();
  });

  it('entra con clic, vuelve con migas, Backspace y Escape', async () => {
    const { user, getNode } = setup();
    await ready();
    await user.click(screen.getByRole('button', { name: /Games/ }));
    await screen.findByRole('button', { name: /Steam/ });
    expect(getNode).toHaveBeenLastCalledWith(7, 2, 3);
    await user.click(screen.getByRole('button', { name: /Steam/ }));
    await screen.findByRole('button', { name: /Deep/ });
    const crumbs = screen.getByRole('navigation', { name: 'Ruta' });
    expect(crumbs.querySelectorAll('li')).toHaveLength(3);

    await user.keyboard('{Backspace}');
    await screen.findByRole('button', { name: /Steam/ });
    await user.keyboard('{Escape}');
    await screen.findByRole('button', { name: /Windows/ });

    await user.click(screen.getByRole('button', { name: /Games/ }));
    await screen.findByRole('button', { name: /Steam/ });
    await user.click(screen.getByRole('button', { name: 'Disco' }));
    await screen.findByRole('button', { name: /Windows/ });
  });

  it('se maneja con flechas y Enter, y el panel de detalle sigue al foco', async () => {
    const { user } = setup();
    await ready();
    await user.tab();
    await user.tab();
    await user.tab();
    const first = document.activeElement as HTMLElement;
    expect(first.getAttribute('data-key')).toBeTruthy();
    await user.keyboard('{ArrowRight}');
    const second = document.activeElement as HTMLElement;
    expect(second).not.toBe(first);
    const detail = screen.getByRole('complementary', { name: 'Detalle de la selección' });
    expect(detail.textContent).toMatch(/De la carpeta/);
    expect(detail.querySelector('li[data-on="true"]')).not.toBeNull();
    await user.keyboard('{ArrowLeft}{Enter}');
    await screen.findByRole('button', { name: /Steam/ });
    await waitFor(() =>
      expect((document.activeElement as HTMLElement).getAttribute('data-key')).toBeTruthy(),
    );
  });

  it('un nombre malicioso se neutraliza en etiqueta, migas y panel de detalle', async () => {
    const { user } = setup();
    await ready();
    const evil = screen.getByRole('button', { name: /evil/ });
    const label = evil.getAttribute('aria-label') ?? '';
    expect(label).not.toContain(RLO);
    expect(label).toContain('U+202E');
    await user.hover(evil);
    const tip = screen.getByRole('complementary', { name: 'Detalle de la selección' });
    expect(tip.textContent).not.toContain(RLO);
    expect(tip.textContent).toContain('U+202E');
    expect(document.body.textContent).not.toContain(RLO);
  });

  it('muestra la leyenda de las categorías que hay en la vista', async () => {
    setup();
    await ready();
    const legend = screen.getByRole('list', { name: 'Categorías' });
    const items = within(legend).getAllByRole('listitem');
    expect(items.length).toBeGreaterThan(0);
    expect(within(legend).getByText('Juegos')).toBeTruthy();
  });

  it('cambia a mosaico con los mismos datos', async () => {
    const { user } = setup();
    await ready();
    await user.click(screen.getByRole('button', { name: 'Mosaico' }));
    const tile = await screen.findByRole('button', { name: /Windows/ });
    expect(tile.tagName.toLowerCase()).toBe('rect');
    expect(screen.getByRole('button', { name: /Otros \(87/ }).getAttribute('aria-disabled')).toBe(
      'true',
    );
  });
});
