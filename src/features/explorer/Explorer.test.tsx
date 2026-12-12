import { render, screen, within, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import type { CandidateDto, ExplorerView, IpcApi, NodeView } from '../../ipc/types';
import { Explorer } from './Explorer';

const GIB = 1024 ** 3;
const SEP = String.fromCharCode(92);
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
    expect(crumbs.querySelectorAll('li')).toHaveLength(4);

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
    expect(detail.textContent).toMatch(/De Disco/);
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

  it('arranca en Mosaico (primero del control) y cambia a anillos con los mismos datos', async () => {
    const { user } = setup();
    await ready();
    const modes = screen.getByRole('group', { name: 'Tipo de gráfico' });
    expect(
      within(modes)
        .getAllByRole('button')
        .map((b) => b.textContent),
    ).toEqual(['Mosaico', 'Anillos']);
    expect(screen.getByRole('button', { name: 'Mosaico' }).getAttribute('aria-pressed')).toBe(
      'true',
    );
    expect(screen.getByRole('button', { name: /Windows/ }).tagName.toLowerCase()).toBe('rect');
    await user.click(screen.getByRole('button', { name: 'Anillos' }));
    const arc = await screen.findByRole('button', { name: /Windows/ });
    expect(arc.tagName.toLowerCase()).toBe('path');
    expect(screen.getByRole('button', { name: /Otros .87/ }).getAttribute('aria-disabled')).toBe(
      'true',
    );
  });

  it('el mosaico rotula los bloques de primer nivel con nombre y tamaño', async () => {
    setup();
    await ready();
    const labels = Array.from(document.querySelectorAll('text.explorer-label-head')).map(
      (el) => el.textContent ?? '',
    );
    expect(labels.some((l) => l.includes('Games') && l.includes('40'))).toBe(true);
    expect(labels.some((l) => l.includes('Windows'))).toBe(true);
  });

  it('el panel muestra ruta, cabecera de contenido, porcentajes y pista de teclado', async () => {
    const { user } = setup();
    await ready();
    const detail = screen.getByRole('complementary', { name: 'Detalle de la selección' });
    // Sin nada señalado, el bloque mayor de la carpeta (no el disco).
    expect(detail.querySelector('.explorer-detail-name')?.textContent).toBe('Games');
    expect(detail.querySelector('.explorer-detail-path')?.textContent).toBe(
      'Disco' + SEP + 'Games',
    );
    expect(within(detail).getByRole('heading', { name: /Contenido de Disco · 100/ })).toBeTruthy();
    const rows = detail.querySelectorAll('.explorer-detail-list li');
    expect(rows[0]?.textContent).toMatch(/Games.*40.*%/);
    expect(detail.querySelectorAll('kbd')).toHaveLength(4);
    expect(detail.textContent).toMatch(/Intro.*entra.*Retroceso.*sube.*recorren/);
    await user.hover(screen.getByRole('button', { name: /Windows/ }));
    await waitFor(() =>
      expect(detail.querySelector('.explorer-detail-path')?.textContent).toBe(
        'Disco' + SEP + 'Windows',
      ),
    );
  });

  it('subir un nivel está desactivado en la raíz y sube desde dentro', async () => {
    const { user } = setup();
    await ready();
    const up = screen.getByRole('button', { name: 'Subir un nivel' });
    expect((up as HTMLButtonElement).disabled).toBe(true);
    await user.click(screen.getByRole('button', { name: /Games/ }));
    await screen.findByRole('button', { name: /Steam/ });
    expect((up as HTMLButtonElement).disabled).toBe(false);
    await user.click(up);
    await screen.findByRole('button', { name: /Windows/ });
  });
});

function cand(id: number, nodeId: number, extra: Partial<CandidateDto> = {}): CandidateDto {
  return {
    id,
    rule_id: 'regla',
    node_id: nodeId,
    path: `C:/Users/user/n${nodeId}`,
    risk: 'revisar',
    method: 'recycle',
    regenerates: false,
    actionability: { kind: 'executable' },
    preselected: false,
    permanent_delete_allowed: false,
    freeable_bytes: GIB,
    logical_bytes: GIB,
    files: 1,
    shared_files: 0,
    cloud_files: 0,
    unreadable_files: 0,
    from_tree_only: false,
    protected: false,
    has_settings_action: false,
    ...extra,
  };
}

describe('Explorer: añadir a la limpieza', () => {
  function withCleanup(candidates: CandidateDto[], extra: { queued?: readonly number[] } = {}) {
    const { api } = fakeApi();
    const openInExplorer = vi.fn<(scan: number, node: number) => Promise<void>>(() =>
      Promise.resolve(),
    );
    (api as unknown as { openInExplorer: unknown }).openInExplorer = openInExplorer;
    (api as unknown as { getRecommendations: unknown }).getRecommendations = vi.fn(() =>
      Promise.resolve({
        scan_id: 7,
        total: candidates.length,
        offset: 0,
        total_freeable_bytes: 0,
        items: candidates,
        disabled: [],
      }),
    );
    const onAdd = vi.fn();
    const onGo = vi.fn();
    const user = userEvent.setup();
    render(
      <I18nProvider initial="es">
        <Explorer
          api={api}
          scanId={7}
          rootId={1}
          queued={extra.queued}
          onAddToCleanup={onAdd}
          onGoToCleanup={onGo}
        />
      </I18nProvider>,
    );
    return { user, onAdd, onGo, openInExplorer };
  }

  const detail = () => screen.getByRole('complementary', { name: 'Detalle de la selección' });

  it('aparece con un candidato coincidente y avisa con su id', async () => {
    const { user, onAdd } = withCleanup([cand(11, 2)]);
    await ready();
    await user.hover(screen.getByRole('button', { name: /Games/ }));
    const add = await within(detail()).findByRole('button', { name: 'Añadir a la limpieza' });
    expect(add.className).toContain('btn');
    await user.click(add);
    expect(onAdd).toHaveBeenCalledWith(11);
  });

  it('no aparece sin coincidencia ni en un nodo protegido', async () => {
    const { user } = withCleanup([cand(11, 2), cand(12, 4, { protected: true })]);
    await ready();
    await user.hover(screen.getByRole('button', { name: /evil/ }));
    await waitFor(() => expect(detail().textContent).toMatch(/U\+202E/));
    expect(within(detail()).queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
    await user.hover(screen.getByRole('button', { name: /Windows/ }));
    await waitFor(() => expect(detail().textContent).toMatch(/Windows/));
    expect(within(detail()).queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
  });

  it('una carpeta excluida lleva su marca y no ofrece añadirla a la limpieza (REQ-097)', async () => {
    const games = TREE[1]!.children![0]!;
    games.excluded = true;
    try {
      const { user } = withCleanup([cand(11, 2)]);
      await ready();
      const block = screen.getByRole('button', { name: /Games/ });
      expect(block.getAttribute('data-excluded')).toBe('true');
      expect(block.getAttribute('aria-label')).toContain('Excluida');
      expect(
        screen.getByRole('button', { name: /Windows/ }).getAttribute('data-excluded'),
      ).toBeNull();
      // En la lista de contenido de la carpeta, la marca va junto al nombre.
      const row = within(detail())
        .getAllByRole('listitem')
        .find((li) => li.textContent?.includes('Games'));
      expect(row?.textContent).toContain('Excluida');
      await user.hover(block);
      await within(detail()).findByText(/Excluida en Ajustes/);
      expect(within(detail()).queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
    } finally {
      delete games.excluded;
    }
  });

  it('con regla, el panel dice la regla y abre en el Explorador mandando solo ids', async () => {
    const { user, openInExplorer } = withCleanup([
      cand(11, 2, { name_es: 'Caché de juegos', name_en: 'Games cache' }),
    ]);
    await ready();
    await user.hover(screen.getByRole('button', { name: /Games/ }));
    await within(detail()).findByText(/Juegos · regla «Caché de juegos»/);
    await user.click(within(detail()).getByRole('button', { name: 'Abrir en el Explorador' }));
    expect(openInExplorer).toHaveBeenCalledWith(7, 2);
  });

  it('abrir en el Explorador no se ofrece en zonas protegidas ni en «otros»; un fallo se avisa', async () => {
    const { user, openInExplorer } = withCleanup([]);
    await ready();
    await user.hover(screen.getByRole('button', { name: /Windows/ }));
    await waitFor(() => expect(detail().textContent).toMatch(/Windows/));
    expect(within(detail()).queryByRole('button', { name: 'Abrir en el Explorador' })).toBeNull();
    await user.hover(screen.getByRole('button', { name: /Otros .87/ }));
    expect(within(detail()).queryByRole('button', { name: 'Abrir en el Explorador' })).toBeNull();
    openInExplorer.mockRejectedValueOnce(new Error('no'));
    await user.hover(screen.getByRole('button', { name: /Games/ }));
    await user.click(
      await within(detail()).findByRole('button', { name: 'Abrir en el Explorador' }),
    );
    expect(await within(detail()).findByRole('alert')).toBeTruthy();
  });

  it('sin el análisis en memoria (mapa guardado) no ofrece abrir en el Explorador', async () => {
    const { api } = fakeApi();
    const user = userEvent.setup();
    render(
      <I18nProvider initial="es">
        <Explorer api={api} scanId={-1} rootId={1} canOpen={false} />
      </I18nProvider>,
    );
    await ready();
    await user.hover(screen.getByRole('button', { name: /Games/ }));
    await waitFor(() => expect(detail().textContent).toMatch(/Games/));
    expect(within(detail()).queryByRole('button', { name: 'Abrir en el Explorador' })).toBeNull();
  });

  it('en un candidato solo guía muestra el aviso y un enlace a Limpieza', async () => {
    const { user, onGo } = withCleanup([
      cand(11, 2, { actionability: { kind: 'informative', reason: 'dangerous' } }),
    ]);
    await ready();
    await user.hover(screen.getByRole('button', { name: /Games/ }));
    await within(detail()).findByText(/Solo guía: mira cómo se limpia en Limpieza/);
    expect(within(detail()).queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
    await user.click(within(detail()).getByRole('button', { name: 'Ir a Limpieza' }));
    expect(onGo).toHaveBeenCalledTimes(1);
  });

  it('si ya está en la selección dice que ya está y enlaza a Limpieza', async () => {
    const { user, onGo } = withCleanup([cand(11, 2)], { queued: [11] });
    await ready();
    await user.hover(screen.getByRole('button', { name: /Games/ }));
    await within(detail()).findByText(/Ya está en la limpieza/);
    expect(within(detail()).queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
    await user.click(within(detail()).getByRole('button', { name: 'Ir a Limpieza' }));
    expect(onGo).toHaveBeenCalledTimes(1);
  });
});
