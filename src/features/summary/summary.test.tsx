import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../../app/App';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { DriveDto, NodeView } from '../../ipc/types';
import { buildSegments, othersThreshold, SEGMENT_ORDER } from './model';
import { Recommendations } from './Recommendations';
import { formatElapsed, liveSegments, scanPercent } from './scan-model';

const GIB = 1024 ** 3;
const MIB = 1024 ** 2;

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    media: '',
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
});

const drive: DriveDto = {
  letter: 'C',
  root: 'C:\\',
  class: 'fixed',
  total_bytes: 100 * GIB,
  free_bytes: 40 * GIB,
};

function node(name: string, category: NodeView['category'], size: number): NodeView {
  return { id: 1, name, kind: 'dir', category, logical: size, on_disk: size, protected: false };
}

describe('umbral relativo de «Otros»', () => {
  it('es el 1 % de la capacidad, con 64 MiB como mínimo', () => {
    expect(othersThreshold(100 * GIB)).toBe(Math.floor(GIB));
    expect(othersThreshold(1 * GIB)).toBe(64 * MIB);
  });

  it('manda a «Otros» lo que queda bajo el umbral y deja el resto con su categoría', () => {
    const root: NodeView = {
      ...node('C:\\', 'other', 0),
      children: [
        node('Juegos', 'games', 30 * GIB),
        node('Pequeña', 'dev', 500 * MIB), // < 1 GiB de un disco de 100 GiB
        node('Mediana', 'apps', 2 * GIB),
      ],
      others: { count: 4, logical: 100 * MIB, on_disk: 100 * MIB },
    };
    const seg = Object.fromEntries(buildSegments(root, drive, 'disk').map((s) => [s.key, s.bytes]));
    expect(seg.games).toBe(30 * GIB);
    expect(seg.apps).toBe(2 * GIB);
    expect(seg.dev).toBe(0);
    expect(seg.other).toBe(600 * MIB);
    // REQ-011: las categorías, lo no contabilizado y lo libre suman la capacidad.
    const total = Object.values(seg).reduce((a, b) => a + b, 0);
    expect(total).toBe(drive.total_bytes);
    expect(seg.free).toBe(40 * GIB);
  });

  it('con un disco chico el mínimo de 64 MiB manda sobre el 1 %', () => {
    const small: DriveDto = { ...drive, total_bytes: 2 * GIB, free_bytes: 1 * GIB };
    const root: NodeView = {
      ...node('E:\\', 'other', 0),
      children: [node('A', 'games', 30 * MIB), node('B', 'apps', 100 * MIB)],
    };
    const seg = Object.fromEntries(buildSegments(root, small, 'disk').map((s) => [s.key, s.bytes]));
    expect(seg.other).toBe(30 * MIB);
    expect(seg.apps).toBe(100 * MIB);
  });
});

describe('estado de escaneo (lógica)', () => {
  it('el porcentaje es bytes analizados sobre ocupados y topa en 99 hasta terminar', () => {
    expect(scanPercent(50, 100)).toBe(50);
    expect(scanPercent(100, 100)).toBe(99);
    expect(scanPercent(300, 100)).toBe(99);
    expect(scanPercent(5, 0)).toBe(0);
  });

  it('el tiempo sale como m:ss y h:mm:ss', () => {
    expect(formatElapsed(41_000)).toBe('0:41');
    expect(formatElapsed(125_900)).toBe('2:05');
    expect(formatElapsed(3_725_000)).toBe('1:02:05');
  });

  it('los segmentos vivos siguen el orden de los slots y callan las categorías vacías', () => {
    const segs = liveSegments([5, 0, 0, 2, 0, 0, 7, 0]);
    expect(segs.map((s) => s.key)).toEqual(['games', 'dev', 'personal']);
    expect(liveSegments([])).toEqual([]);
  });
});

describe('resumen de una unidad', () => {
  async function scanned(autoFinishScan = true) {
    const mock = createMockIpc({ autoFinishScan });
    render(<App api={mock.api} language="es" />);
    await screen.findByRole('button', { name: /Escanear este disco/ });
    await userEvent.click(screen.getByRole('button', { name: /Escanear este disco/ }));
    return mock;
  }

  it('la cabecera muestra el disco elegido con su tipo, capacidad y espacio libre', async () => {
    render(<App api={createMockIpc().api} language="es" />);
    const title = await screen.findByRole('heading', { level: 2, name: 'C:' });
    const head = title.closest('header')!;
    expect(within(head).getByText('Disco fijo')).toBeTruthy();
    expect(within(head).getByText(/120 GB libres de 476 GB/)).toBeTruthy();
    // «Escanear» es un botón normal: el principal de la pantalla es otro.
    const scan = within(head).getByRole('button', { name: /Escanear este disco/ });
    expect(scan.classList.contains('btn-primary')).toBe(false);
  });

  it('el progreso se actualiza con eventos y «Cancelar análisis» llama a cancel_scan', async () => {
    const mock = await scanned(false);
    await screen.findAllByText('Esperando los primeros resultados…');
    act(() => {
      mock.controls.emitProgress({ allocated_bytes: 11 * GIB, entries: 1200, directories: 200 });
    });
    const bar = await screen.findByRole('progressbar');
    // 11 GiB de los 356 GiB ocupados de C: es el 3 %.
    expect(bar.getAttribute('aria-valuenow')).toBe('3');
    expect(screen.getAllByText(/3 %/).length).toBeGreaterThan(0);
    expect(screen.getByText(/1000 archivos/)).toBeTruthy();
    expect(screen.getByText('C:\\Juegos')).toBeTruthy();
    act(() => {
      mock.controls.emitProgress({ allocated_bytes: 12 * GIB, entries: 1500, directories: 300 });
    });
    expect(await screen.findByText(/1200 archivos/)).toBeTruthy();
    // El riel enseña el avance del disco que se escanea.
    expect(screen.getByText(/Escaneando… 3 %/)).toBeTruthy();

    await userEvent.click(screen.getByRole('button', { name: 'Cancelar análisis' }));
    expect(mock.controls.calls().some((c) => c.command === 'cancel_scan')).toBe(true);
    act(() => {
      mock.controls.finishScan('cancelled');
    });
    expect(await screen.findByText(/Escaneo cancelado/)).toBeTruthy();
    expect(screen.queryByRole('group', { name: 'En qué se usa el disco' })).toBeNull();
  });

  it('al terminar hay un segmento y una entrada de leyenda por categoría no vacía', async () => {
    await scanned();
    const bar = await screen.findByRole('group', { name: 'En qué se usa el disco' });
    const legend = bar.closest('section')!.querySelector('.stow-legend')!;
    const entries = within(legend as HTMLElement).getAllByRole('button');
    // La leyenda solo muestra las categorías con algo: una entrada por segmento, ninguna vacía.
    expect(entries.length).toBeGreaterThan(1);
    expect(entries.length).toBeLessThanOrEqual(SEGMENT_ORDER.length);
    expect(bar.children).toHaveLength(entries.length);
    expect(within(legend as HTMLElement).queryByText(/^0 B$/)).toBeNull();
    expect(within(legend as HTMLElement).getByText('Libre')).toBeTruthy();
    // La escala va de 0 a la capacidad.
    const ticks = bar.closest('section')!.querySelectorAll('.stow-tick');
    expect(ticks[0]!.textContent).toBe('0');
    expect(ticks[ticks.length - 1]!.textContent).toBe('476 GB');
  });

  it('muestra las recomendaciones de mayor a menor con sus campos', async () => {
    await scanned();
    const section = (await screen.findByRole('heading', { name: 'Qué se puede liberar' })).closest(
      'section',
    )!;
    const table = within(section).getByRole('table', { name: 'Qué se puede liberar' });
    const items = Array.from(table.querySelectorAll<HTMLElement>('tbody tr.cand-row'));
    expect(items).toHaveLength(6);
    const sizes = items.map((row) => row.querySelector('.cand-size')!.textContent);
    expect(sizes[0]).toBe('6 GB');
    expect(within(items[0]!).getByText('Archivo de hibernación')).toBeTruthy();
    expect(within(items[0]!).getByText('Peligroso')).toBeTruthy();
    expect(within(items[1]!).getByText('Imágenes y contenedores de Docker')).toBeTruthy();
    expect(within(items[2]!).getByText('Archivos temporales del usuario')).toBeTruthy();
    expect(within(items[2]!).getByText('Sí')).toBeTruthy();
    // Qué se pierde va en el detalle desplegable de la fila.
    const expand = within(items[2]!).getByRole('button', { expanded: false });
    await userEvent.click(expand);
    const detail = document.getElementById(expand.getAttribute('aria-controls')!)!;
    expect(detail.hidden).toBe(false);
    expect(within(detail).getByText(/Se pierden archivos temporales sin usar/)).toBeTruthy();
  });

  it('«Ver como tabla» cambia la leyenda por una tabla con porcentajes', async () => {
    await scanned();
    await screen.findByRole('group', { name: 'En qué se usa el disco' });
    await userEvent.click(screen.getByRole('button', { name: 'Ver como tabla' }));
    const table = await screen.findByRole('table', { name: 'En qué se usa el disco' });
    expect(within(table).getAllByRole('row')).toHaveLength(SEGMENT_ORDER.length + 1);
    await waitFor(() => expect(within(table).getByText('Libre')).toBeTruthy());
  });
});

describe('recomendaciones protegidas', () => {
  it('una recomendación protegida lleva candado y no ofrece ningún botón', () => {
    render(
      <I18nProvider initial="es">
        <Recommendations
          items={[
            {
              id: 1,
              rule_id: 'temp-usuario',
              has_settings_action: false,
              node_id: 2,
              path: 'C:\\Windows\\Temp',
              risk: 'revisar',
              method: 'recycle',
              regenerates: false,
              actionability: { kind: 'informative', reason: 'dangerous' },
              preselected: false,
              permanent_delete_allowed: false,
              freeable_bytes: 5 * MIB,
              logical_bytes: 5 * MIB,
              files: 1,
              shared_files: 0,
              cloud_files: 0,
              unreadable_files: 0,
              from_tree_only: false,
              protected: true,
            },
          ]}
        />
      </I18nProvider>,
    );
    expect(screen.getByRole('img', { name: 'Zona protegida' })).toBeTruthy();
    expect(screen.queryAllByRole('button')).toHaveLength(0);
  });
});
