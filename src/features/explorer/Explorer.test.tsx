import { cleanup, render, screen, within, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import type { CandidateDto, ExplorerView, IpcApi, NodeView } from '../../ipc/types';
import { Explorer, type ExplorerProps } from './Explorer';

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
    // La suya no dice de qué está llena: dentro manda «Otros».
    category: 'system',
    inside: ['other', 'system'],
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
  const getNode = vi.fn(
    (_scan: number, id: number, depth?: number, small?: boolean): Promise<ExplorerView> => {
      // Like the engine: the depth goes from 3 to 8, and the small-item list ignores it (REQ-024).
      if (small !== true && depth !== undefined && (depth < 3 || depth > 8)) {
        return Promise.reject(new Error('depth out of range'));
      }
      if (small === true) {
        const kids = [
          dir(41, 'Carpeta chica', 300 * 1024 ** 2, { more: true }),
          { ...dir(42, 'suelto.dat', 2 * 1024 ** 2), kind: 'file' as const },
        ];
        return Promise.resolve({
          version: 1,
          root: {
            ...dir(id, 'Disco', 100 * GIB),
            children: kids,
            others: { count: 5, logical: GIB, on_disk: GIB },
          },
        });
      }
      const root = TREE[id] ?? dir(id, `n${id}`, GIB);
      return Promise.resolve({ version: 1, root });
    },
  );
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

const detail = () => screen.getByRole('complementary', { name: 'Detalle de la selección' });
/** La pieza del mapa, no la fila del panel que se llama igual. */
const piece = (name: RegExp) =>
  within(document.querySelector<HTMLElement>('.explorer-frame')!).getByRole('button', { name });
const detailName = () => detail().querySelector('.explorer-detail-name')!.textContent;
/** Espera a estar dentro de esa carpeta. */
const atLevel = (name: string) =>
  waitFor(() =>
    expect(document.querySelector('.explorer-crumbs [aria-current]')!.textContent).toBe(name),
  );

async function ready() {
  await screen.findAllByRole('button', { name: /Games/ });
}

describe('Explorer', () => {
  it('pinta un bloque por nodo y el grupo «otros»', async () => {
    setup();
    await ready();
    expect(
      screen.getAllByRole('button', { name: /Windows|Games|pequeños/ }).length,
    ).toBeGreaterThanOrEqual(3);
    expect(piece(/87 elementos pequeños/)).toBeTruthy();
  });

  it('lo pequeño agrupado se selecciona, pero no se entra en él', async () => {
    const { user, getNode } = setup();
    await ready();
    const others = piece(/^87 elementos/);
    await user.dblClick(others);
    expect(getNode).toHaveBeenCalledTimes(1);
    expect(others.getAttribute('aria-pressed')).toBe('true');
    expect(detailName()).toBe('87 elementos pequeños');
  });

  it('lo pequeño agrupado se puede abrir: lista sus elementos, entra en una carpeta y vuelve', async () => {
    const { user, getNode } = setup();
    await ready();
    await user.click(piece(/^87 elementos/));
    await user.click(within(detail()).getByRole('button', { name: /Ver los 87 elementos/ }));
    expect(getNode).toHaveBeenLastCalledWith(7, 1, undefined, true);
    const list = await screen.findByRole('region', { name: /Elementos pequeños de Disco/ });
    expect(within(list).getByText('suelto.dat')).toBeTruthy();
    expect(within(list).getByText(/Y 5 más/)).toBeTruthy();
    // Se llega con el teclado: son botones y la carpeta se abre con Enter.
    const open = within(list).getByRole('button', { name: /Abrir Carpeta chica/ });
    open.focus();
    await user.keyboard('{Enter}');
    await atLevel('Carpeta chica');
    expect(screen.queryByRole('region', { name: /Elementos pequeños de/ })).toBeNull();
  });

  it('la lista de pequeños se cierra con Escape y con «Volver al mapa»', async () => {
    const { user } = setup();
    await ready();
    await user.click(piece(/^87 elementos/));
    await user.click(within(detail()).getByRole('button', { name: /Ver los 87 elementos/ }));
    await screen.findByRole('region', { name: /Elementos pequeños de/ });
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('region', { name: /Elementos pequeños de/ })).toBeNull();
    await user.click(within(detail()).getByRole('button', { name: /Ver los 87 elementos/ }));
    await user.click(await screen.findByRole('button', { name: 'Volver al mapa' }));
    expect(screen.queryByRole('region', { name: /Elementos pequeños de/ })).toBeNull();
  });

  it('un nodo protegido lleva candado y no ofrece acciones', async () => {
    setup();
    await ready();
    const win = piece(/Windows/);
    expect(win.getAttribute('data-protected')).toBe('true');
    expect(win.getAttribute('aria-label')).toContain('Protegido');
    const lock = document.querySelector('.explorer-lock');
    expect(lock).not.toBeNull();
    expect(screen.queryByRole('button', { name: /limpiar|borrar|eliminar/i })).toBeNull();
  });

  it('un clic selecciona y doble clic entra; se vuelve con migas, Retroceso y Escape', async () => {
    const { user, getNode } = setup();
    await ready();
    await user.click(piece(/^Games/));
    expect(getNode).toHaveBeenCalledTimes(1);
    expect(detailName()).toBe('Games');
    await user.dblClick(piece(/^Games/));
    await atLevel('Games');
    expect(getNode).toHaveBeenLastCalledWith(7, 2, 3);
    await user.dblClick(piece(/^Steam/));
    await atLevel('Steam');
    const crumbs = screen.getByRole('navigation', { name: 'Ruta' });
    expect(crumbs.querySelectorAll('li')).toHaveLength(4);

    await user.keyboard('{Backspace}');
    await atLevel('Games');
    await user.keyboard('{Escape}');
    await atLevel('Disco');

    await user.dblClick(piece(/^Games/));
    await atLevel('Games');
    await user.click(within(crumbs).getByRole('button', { name: 'Disco' }));
    await atLevel('Disco');
  });

  it('entrar en una subcarpeta deja en la ruta la carpeta de en medio', async () => {
    const { user } = setup();
    await ready();
    await user.dblClick(piece(/^Steam/));
    await atLevel('Steam');
    expect(document.querySelector('.explorer-detail-path .untrusted')!.textContent).toBe(
      ['Disco', 'Games', 'Steam'].join(SEP),
    );
    await user.click(screen.getByRole('button', { name: 'Subir un nivel' }));
    await atLevel('Games');
  });

  it('señalar no cambia el panel ni a qué afectan sus botones (REQ-014)', async () => {
    const { user } = setup();
    await ready();
    await user.click(piece(/^Games/));
    await user.hover(piece(/^Windows/));
    expect(detailName()).toBe('Games');
    // Pero sí dice qué es, junto al puntero, y marca su fila (REQ-015).
    const tip = document.querySelector('.explorer-tip')!;
    expect(tip.textContent).toContain('Windows');
    expect(tip.textContent).toContain('30 GB · 30 % de Disco');
    expect(tip.textContent).toContain('Protegido');
  });

  it('lo señalado cambia y el resto se atenúa; una fila del panel hace lo mismo (REQ-015)', async () => {
    const { user } = setup();
    await ready();
    const games = piece(/^Games/);
    const steam = piece(/^Steam/);
    const windows = piece(/^Windows/);
    await user.hover(games);
    expect(games.getAttribute('data-hover')).toBe('true');
    // Lo que está dentro de lo señalado no se atenúa.
    expect(steam.getAttribute('data-off')).toBeNull();
    expect(windows.getAttribute('data-off')).toBe('true');
    const row = within(detail()).getByRole('button', { name: /^Windows/ });
    await user.hover(row);
    expect(windows.getAttribute('data-hover')).toBe('true');
    expect(games.getAttribute('data-off')).toBe('true');
    await user.unhover(row);
    expect(document.querySelectorAll('[data-off], [data-hover]')).toHaveLength(0);
  });

  it('se maneja con flechas, espacio e Intro; el foco es una forma propia y solo con teclado (REQ-017)', async () => {
    const { user } = setup();
    await ready();
    const focus = () => document.querySelector('.explorer-focus');
    await user.click(piece(/^Windows/));
    expect(focus()).toBeNull();
    await user.keyboard('{Home}');
    const first = document.activeElement as SVGElement;
    expect(first.getAttribute('data-key')).toBe('n2');
    expect(focus()!.getAttribute('d')).toBe(first.getAttribute('d'));
    await user.keyboard('{ArrowRight}');
    expect(document.activeElement!.getAttribute('data-key')).toBe('n4');
    await user.keyboard('{ArrowLeft}{ArrowDown}');
    expect(document.activeElement!.getAttribute('data-key')).toBe('n5');
    // Moverse no selecciona: lo hace el espacio.
    expect(detailName()).toBe('Windows');
    await user.keyboard(' ');
    expect(detailName()).toBe('Steam');
    await user.keyboard('{ArrowUp}{Enter}');
    await atLevel('Games');
    await waitFor(() => expect(document.activeElement!.getAttribute('data-key')).toBe('n5'));
    // Al subir, el foco vuelve a la carpeta de la que se sale.
    await user.keyboard('{Backspace}');
    await atLevel('Disco');
    await waitFor(() => expect(document.activeElement!.getAttribute('data-key')).toBe('n2'));
  });

  it('en los anillos, el centro dice lo señalado y, dentro de una carpeta, sube un nivel (REQ-020)', async () => {
    const { user } = setup();
    await ready();
    await user.click(screen.getByRole('button', { name: 'Anillos' }));
    const center = () => document.querySelector<HTMLButtonElement>('.explorer-center')!;
    expect(center().disabled).toBe(true);
    expect(center().textContent).toContain('100 GB');
    await user.hover(piece(/^Games/));
    expect(center().textContent).toContain('40 GB Games 40 %');
    await user.dblClick(piece(/^Games/));
    await atLevel('Games');
    expect(center().disabled).toBe(false);
    await user.click(screen.getByRole('button', { name: /Subir a Disco$/ }));
    await atLevel('Disco');
  });

  it('mientras llega la carpeta nueva se sigue viendo la de antes, y si falla se dice (REQ-016)', async () => {
    const { user, getNode } = setup();
    await ready();
    let fail: () => void = () => undefined;
    getNode.mockImplementationOnce(
      () => new Promise((_, reject) => (fail = () => reject(new Error('no')))),
    );
    await user.dblClick(piece(/^Games/));
    expect(piece(/^Windows/)).toBeTruthy();
    expect(
      screen.getByRole('region', { name: 'Explorador de espacio' }).getAttribute('aria-busy'),
    ).toBe('true');
    fail();
    expect((await screen.findByRole('alert')).textContent).toBe(
      'No se pudo leer Games. Sigues en Disco.',
    );
    await user.dblClick(piece(/^Games/));
    await atLevel('Games');
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('una fila que no cabe en el mapa lleva a donde se ve y la deja seleccionada', async () => {
    const { user } = setup();
    await ready();
    await user.click(piece(/^Steam/));
    await user.click(within(detail()).getByRole('button', { name: /^Deep/ }));
    await waitFor(() => expect(detailName()).toBe('Deep'));
    expect(screen.getByRole('button', { name: /^Deep/, pressed: true })).toBeTruthy();
  });

  it('un nombre malicioso se neutraliza en etiqueta, migas y panel de detalle', async () => {
    const { user } = setup();
    await ready();
    const evil = piece(/evil/);
    const label = evil.getAttribute('aria-label') ?? '';
    expect(label).not.toContain(RLO);
    expect(label).toContain('U+202E');
    await user.click(evil);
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
    expect(piece(/Windows/).getAttribute('d')).toMatch(/^M[^A]+Z$/);
    await user.click(screen.getByRole('button', { name: 'Anillos' }));
    const arc = piece(/^Windows/);
    expect(arc.getAttribute('d')).toContain('A');
  });

  it('el mosaico rotula los bloques de primer nivel con nombre y tamaño', async () => {
    setup();
    await ready();
    const labels = Array.from(document.querySelectorAll('.explorer-label')).map(
      (el) => el.textContent ?? '',
    );
    expect(labels.some((l) => l.includes('Games') && l.includes('40'))).toBe(true);
    expect(labels.some((l) => l.includes('Windows'))).toBe(true);
  });

  it('sin nada seleccionado, el panel habla de la carpeta; dice ruta, categorías y qué hay dentro', async () => {
    const { user } = setup();
    await ready();
    expect(detailName()).toBe('Disco');
    expect(detail().textContent).toContain('Sobre todo Otros; dentro hay 2 categorías');
    const rows = within(detail()).getAllByRole('listitem');
    // De mayor a menor, con lo pequeño al final.
    expect(rows.map((row) => row.textContent)).toEqual([
      expect.stringMatching(/^Games.*40 GB$/),
      expect.stringMatching(/^Windows.*30 GB$/),
      expect.stringMatching(/^evil.*20 GB$/),
      expect.stringMatching(/^87 elementos pequeños5 GB$/),
    ]);
    await user.click(piece(/^Windows/));
    expect(detail().querySelector('.explorer-detail-path .untrusted')!.textContent).toBe(
      'Disco' + SEP + 'Windows',
    );
    expect(detail().textContent).toContain('30 % de Disco');
    // Un clic en el fondo la suelta.
    await user.click(document.querySelector('.explorer-svg')!);
    expect(detailName()).toBe('Disco');
  });

  it('la ruta del detalle se copia entera y avisa si no se pudo (0.7.1, REQ-005)', async () => {
    const writeText = vi
      .fn()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error('x'));
    const { user } = setup();
    // Después de setup(): user-event pone su propio portapapeles al arrancar.
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    await ready();
    await user.click(piece(/^Windows/));
    const path = detail().querySelector('.explorer-detail-path .untrusted')!;
    // La ruta se puede seleccionar; el resto del panel no lleva la marca.
    expect(path.classList.contains('selectable')).toBe(true);
    await user.click(within(detail()).getByRole('button', { name: 'Copiar ruta' }));
    expect(writeText).toHaveBeenCalledWith('Disco' + SEP + 'Windows');
    expect(detail().querySelector('.explorer-copy-note')!.textContent).toContain('Copiado');
    await user.click(within(detail()).getByRole('button', { name: 'Copiar ruta' }));
    expect(detail().querySelector('.explorer-copy-note')!.textContent).toContain(
      'No se pudo copiar',
    );
  });

  it('dice cuánto falta entre el mapa y lo que usa el disco (REQ-021)', async () => {
    const { api } = fakeApi();
    const view = (used: number) => (
      <I18nProvider initial="es">
        <Explorer api={api} scanId={7} rootId={1} usedBytes={used} />
      </I18nProvider>
    );
    const { rerender } = render(view(104 * GIB));
    await ready();
    expect(screen.getByText(/^Windows cuenta 4 GB más que este mapa/)).toBeTruthy();
    rerender(view(97 * GIB));
    expect(screen.getByText(/^El mapa suma 3 GB más/)).toBeTruthy();
    rerender(view(100.1 * GIB));
    expect(document.querySelector('.explorer-gap')).toBeNull();
  });

  it('subir un nivel está desactivado en la raíz y sube desde dentro', async () => {
    const { user } = setup();
    await ready();
    const up = screen.getByRole('button', { name: 'Subir un nivel' });
    expect((up as HTMLButtonElement).disabled).toBe(true);
    await user.dblClick(piece(/^Games/));
    await atLevel('Games');
    expect((up as HTMLButtonElement).disabled).toBe(false);
    await user.click(up);
    await screen.findAllByRole('button', { name: /Windows/ });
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
  function withCleanup(
    candidates: CandidateDto[],
    extra: Partial<Pick<ExplorerProps, 'queued' | 'picked' | 'cleaned'>> = {},
  ) {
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
          picked={extra.picked}
          cleaned={extra.cleaned}
          onAddToCleanup={onAdd}
          onGoToCleanup={onGo}
        />
      </I18nProvider>,
    );
    return { user, onAdd, onGo, openInExplorer };
  }

  it('aparece con un candidato coincidente y avisa con su id', async () => {
    const { user, onAdd } = withCleanup([cand(11, 2)]);
    await ready();
    await user.click(piece(/Games/));
    const add = await within(detail()).findByRole('button', { name: 'Añadir a la limpieza' });
    await user.click(add);
    expect(onAdd).toHaveBeenCalledWith(11);
  });

  it('lo marcado en Limpieza consta como ya añadido, y lo ya limpiado no se ofrece (REQ-001)', async () => {
    const marked = withCleanup([cand(11, 2)], { picked: [11] });
    await ready();
    await marked.user.click(piece(/Games/));
    await within(detail()).findByText(/Ya está en la limpieza/);
    cleanup();
    const gone = withCleanup([cand(11, 2)], { picked: [11], cleaned: [11] });
    await ready();
    await gone.user.click(piece(/Games/));
    await waitFor(() => expect(detail().textContent).toMatch(/Games/));
    expect(within(detail()).queryByText(/Ya está en la limpieza/)).toBeNull();
    expect(within(detail()).queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
  });

  it('no aparece sin coincidencia ni en un nodo protegido', async () => {
    const { user } = withCleanup([cand(11, 2), cand(12, 4, { protected: true })]);
    await ready();
    await user.click(piece(/evil/));
    await waitFor(() => expect(detail().textContent).toMatch(/U\+202E/));
    expect(within(detail()).queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
    await user.click(piece(/Windows/));
    await waitFor(() => expect(detail().textContent).toMatch(/Windows/));
    expect(within(detail()).queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
  });

  it('una carpeta excluida lleva su marca y no ofrece añadirla a la limpieza (REQ-097)', async () => {
    const games = TREE[1]!.children![0]!;
    games.excluded = true;
    try {
      const { user } = withCleanup([cand(11, 2)]);
      await ready();
      const block = piece(/Games/);
      expect(block.getAttribute('data-excluded')).toBe('true');
      expect(block.getAttribute('aria-label')).toContain('Excluida');
      expect(piece(/Windows/).getAttribute('data-excluded')).toBeNull();
      // En la lista de contenido de la carpeta, la marca va junto al nombre.
      const row = within(detail())
        .getAllByRole('listitem')
        .find((li) => li.textContent?.includes('Games'));
      expect(row?.textContent).toContain('Excluida');
      await user.click(block);
      await within(detail()).findByText(/Está entre las carpetas que no se tocan/);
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
    await user.click(piece(/Games/));
    await within(detail()).findByText(/Juegos · regla «Caché de juegos»/);
    await user.click(within(detail()).getByRole('button', { name: 'Abrir en el Explorador' }));
    expect(openInExplorer).toHaveBeenCalledWith(7, 2);
  });

  it('abrir en el Explorador no se ofrece en zonas protegidas ni en «otros»; un fallo se avisa', async () => {
    const { user, openInExplorer } = withCleanup([]);
    await ready();
    await user.click(piece(/Windows/));
    await waitFor(() => expect(detail().textContent).toMatch(/Windows/));
    expect(within(detail()).queryByRole('button', { name: 'Abrir en el Explorador' })).toBeNull();
    await user.click(piece(/87 elementos/));
    expect(within(detail()).queryByRole('button', { name: 'Abrir en el Explorador' })).toBeNull();
    openInExplorer.mockRejectedValueOnce(new Error('no'));
    await user.click(piece(/Games/));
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
    await user.click(piece(/Games/));
    await waitFor(() => expect(detail().textContent).toMatch(/Games/));
    expect(within(detail()).queryByRole('button', { name: 'Abrir en el Explorador' })).toBeNull();
  });

  it('en un candidato solo guía muestra el aviso y un enlace a Limpieza', async () => {
    const { user, onGo } = withCleanup([
      cand(11, 2, { actionability: { kind: 'informative', reason: 'dangerous' } }),
    ]);
    await ready();
    await user.click(piece(/Games/));
    await within(detail()).findByText(/Solo guía: mira cómo se limpia en Limpieza/);
    expect(within(detail()).queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
    await user.click(within(detail()).getByRole('button', { name: 'Ir a Limpieza' }));
    expect(onGo).toHaveBeenCalledTimes(1);
  });

  it('si ya está en la selección dice que ya está y enlaza a Limpieza', async () => {
    const { user, onGo } = withCleanup([cand(11, 2)], { queued: [11] });
    await ready();
    await user.click(piece(/Games/));
    await within(detail()).findByText(/Ya está en la limpieza/);
    expect(within(detail()).queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
    await user.click(within(detail()).getByRole('button', { name: 'Ir a Limpieza' }));
    expect(onGo).toHaveBeenCalledTimes(1);
  });
});

describe('Explorer: focus (REQ-045)', () => {
  it('goes back to the list link on leaving the small items', async () => {
    const { user } = setup();
    await ready();
    await user.click(piece(/^87 elementos/));
    await user.click(within(detail()).getByRole('button', { name: /Ver los 87 elementos/ }));
    const list = await screen.findByRole('region', { name: /Elementos pequeños de Disco/ });
    await user.click(within(list).getByRole('button', { name: 'Volver al mapa' }));
    await waitFor(() =>
      expect(document.activeElement).toBe(
        within(detail()).getByRole('button', { name: /Ver los 87 elementos/ }),
      ),
    );
  });
});
