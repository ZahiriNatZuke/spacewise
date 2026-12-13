import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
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
  recycle_bin: false,
  scannable: true,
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

  it('con los bytes por categoría de la raíz, cada archivo cuenta en la suya', () => {
    // `Users` entera es «Otros» por su categoría dominante, pero dentro hay documentos,
    // datos de apps y cachés: la barra los separa como la barra en vivo del escaneo.
    const root: NodeView = {
      ...node('C:\\', 'other', 0),
      children: [node('Users', 'other', 40 * GIB), node('Windows', 'system', 20 * GIB)],
    };
    const onDisk = [0, 15 * GIB, 20 * GIB, 0, 5 * GIB, 8 * GIB, 12 * GIB, 0];
    const seg = Object.fromEntries(
      buildSegments(root, drive, 'disk', {
        on_disk: onDisk,
        logical: onDisk.map((b) => b / 2),
      }).map((s) => [s.key, s.bytes]),
    );
    expect(seg.other).toBe(5 * GIB);
    expect(seg.apps).toBe(15 * GIB);
    expect(seg.personal).toBe(12 * GIB);
    expect(seg.cache).toBe(8 * GIB);
    const total = Object.values(seg).reduce((a, b) => a + b, 0);
    expect(total).toBe(drive.total_bytes);
    const logical = Object.fromEntries(
      buildSegments(root, drive, 'logical', {
        on_disk: onDisk,
        logical: onDisk.map((b) => b / 2),
      }).map((s) => [s.key, s.bytes]),
    );
    expect(logical.apps).toBe(7.5 * GIB);
  });

  it('descuenta lo borrado de su categoría y la barra nunca pasa de la capacidad', () => {
    const disk = { ...drive, total_bytes: 1000, free_bytes: 400 };
    const root = node('C:\\', 'other', 0);
    const zero = [0, 0, 0, 0, 0, 0, 0, 0];
    // 600 usados y 800 escaneados: se borraron 200 después del análisis.
    const scan = { on_disk: [500, 0, 0, 100, 0, 200, 0, 0], logical: zero };
    const sum = (segments: ReturnType<typeof buildSegments>) =>
      segments.reduce((total, seg) => total + seg.fraction, 0);
    const known = buildSegments(root, disk, 'disk', scan, [0, 0, 0, 0, 0, 200, 0, 0]);
    expect(known.find((seg) => seg.key === 'cache')?.bytes).toBe(0);
    expect(sum(known)).toBeCloseTo(1);
    // Si no se sabe de qué categoría salió (Papelera vaciada, una herramienta), tampoco se pasa.
    const unknown = buildSegments(root, disk, 'disk', scan);
    expect(unknown.find((seg) => seg.key === 'games')?.bytes).toBe(500);
    expect(unknown.find((seg) => seg.key === 'free')?.fraction).toBeCloseTo(0.4);
    expect(sum(unknown)).toBeCloseTo(1);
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
    expect(scanPercent(99, 100)).toBe(99);
    // Sin dato fiable (analizado alcanza o pasa lo ocupado, o no se sabe lo ocupado): indeterminado.
    expect(scanPercent(100, 100)).toBeNull();
    expect(scanPercent(300, 100)).toBeNull();
    expect(scanPercent(5, 0)).toBeNull();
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

  it('sin analizar, la cabecera lleva nombre, tipo y sistema de archivos y «Escanear» es la acción principal', async () => {
    render(<App api={createMockIpc().api} language="es" />);
    const title = await screen.findByRole('heading', { level: 2, name: 'Windows (C:)' });
    const head = title.closest('header')!;
    expect(head.textContent).toContain('SSD NVMe · NTFS');
    expect(within(head).queryByText(/Analizado/)).toBeNull();
    // El botón va bajo el mensaje, en un bloque ordenado, no en la cabecera.
    expect(within(head).queryByRole('button', { name: /Escanear este disco/ })).toBeNull();
    const scan = screen.getByRole('button', { name: /Escanear este disco/ });
    expect(scan.classList.contains('btn-primary')).toBe(true);
    expect((scan as HTMLButtonElement).disabled).toBe(false);
    // Estado vacío: barra sin segmentos, con lo usado y lo libre, y un aviso de qué pasará.
    expect(screen.getByText('Este disco aún no se ha analizado')).toBeTruthy();
    expect(screen.getByRole('img', { name: 'Este disco aún no se ha analizado' })).toBeTruthy();
    expect(screen.getAllByText('libres').length).toBeGreaterThan(0);
  });

  it('tras analizar, la cabecera añade hora, duración y archivos y ofrece «Volver a analizar»', async () => {
    await scanned();
    const title = await screen.findByRole('heading', { level: 2, name: 'Windows (C:)' });
    const head = title.closest('header')!;
    await waitFor(() =>
      expect(within(head).getByText(/Analizado hoy a las .+, en 38 s/)).toBeTruthy(),
    );
    expect(within(head).getByText(/archivos/)).toBeTruthy();
    expect(within(head).getByRole('button', { name: /Volver a analizar/ })).toBeTruthy();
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

  it('el riel sigue mostrando el escaneo del disco aunque se mire otro, con barra propia', async () => {
    const mock = await scanned(false);
    await screen.findAllByText('Esperando los primeros resultados…');
    const rail = () => document.querySelector('.rail-mini[data-scan]');
    // Antes del primer progreso no hay porcentaje fiable: barra indeterminada.
    expect(rail()?.getAttribute('data-indeterminate')).toBe('true');
    expect(screen.getByText('Escaneando…')).toBeTruthy();
    act(() => {
      mock.controls.emitProgress({ allocated_bytes: 11 * GIB, entries: 1200, directories: 200 });
    });
    expect(await screen.findByText(/Escaneando… 3 %/)).toBeTruthy();
    expect(rail()?.getAttribute('data-indeterminate')).toBeNull();
    // Se mira otra unidad: C: sigue escaneando en el riel.
    await userEvent.click(screen.getByRole('button', { name: /Datos/ }));
    await screen.findByRole('heading', { level: 2, name: 'Datos (D:)' });
    expect(screen.getByText(/Escaneando… 3 %/)).toBeTruthy();
    expect(rail()).not.toBeNull();
    // Y al volver a C: el progreso sigue ahí, sin pedir otro escaneo.
    await userEvent.click(screen.getByRole('button', { name: /Windows/ }));
    expect(await screen.findByRole('progressbar')).toBeTruthy();
    expect(mock.controls.calls().filter((c) => c.command === 'start_scan')).toHaveLength(1);
    act(() => {
      mock.controls.finishScan('completed');
    });
    await waitFor(() => expect(document.querySelector('.rail-mini[data-scan]')).toBeNull());
  });

  it('el reloj es el tiempo transcurrido y avanza cada segundo aunque no llegue progreso', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval', 'Date'] });
    try {
      const mock = createMockIpc({ autoFinishScan: false });
      render(<App api={mock.api} language="es" />);
      const flush = () => act(async () => void (await vi.advanceTimersByTimeAsync(0)));
      await flush();
      await flush();
      fireEvent.click(screen.getByRole('button', { name: /Escanear este disco/ }));
      await flush();
      expect(screen.getByText('Lleva 0:00')).toBeTruthy();
      await act(async () => void (await vi.advanceTimersByTimeAsync(3000)));
      expect(screen.getByText('Lleva 0:03')).toBeTruthy();
      // El tiempo del evento de progreso no manda: cuenta el reloj propio.
      act(() => {
        mock.controls.emitProgress({
          allocated_bytes: GIB,
          entries: 10,
          directories: 1,
          elapsed_ms: 500,
        });
      });
      expect(screen.getByText('Lleva 0:03')).toBeTruthy();
      await act(async () => void (await vi.advanceTimersByTimeAsync(65_000)));
      expect(screen.getByText('Lleva 1:08')).toBeTruthy();
      // El riel marca el mismo tiempo.
      expect(screen.getAllByText('1:08').length).toBeGreaterThan(0);
    } finally {
      vi.useRealTimers();
    }
  });

  it('con otro disco escaneando, uno sin analizar desactiva «Escanear» y dice por qué, con enlace', async () => {
    const mock = await scanned(false);
    await screen.findAllByText('Esperando los primeros resultados…');
    await userEvent.click(screen.getByRole('button', { name: /Datos/ }));
    await screen.findByRole('heading', { level: 2, name: 'Datos (D:)' });
    const scan = screen.getByRole('button', { name: /Escanear este disco/ }) as HTMLButtonElement;
    expect(scan.disabled).toBe(true);
    expect(screen.getByText(/Espera a que termine el escaneo de/)).toBeTruthy();
    // Sin bloque de error en mitad de la pantalla.
    expect(screen.queryByRole('alert')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'C:' }));
    expect(await screen.findByRole('progressbar')).toBeTruthy();
    expect(mock.controls.calls().filter((c) => c.command === 'start_scan')).toHaveLength(1);
  });

  it('si lo analizado pasa de lo ocupado, o el recorrido terminó, no hay porcentaje: se dice la fase', async () => {
    const mock = await scanned(false);
    await screen.findAllByText('Esperando los primeros resultados…');
    act(() => {
      mock.controls.emitProgress({ allocated_bytes: 400 * GIB, entries: 1200, directories: 200 });
    });
    const bar = await screen.findByRole('progressbar');
    expect(bar.getAttribute('aria-valuenow')).toBeNull();
    expect(screen.queryByText(/99 %/)).toBeNull();
    act(() => {
      mock.controls.emitProgress({
        allocated_bytes: 10 * GIB,
        entries: 1500,
        directories: 300,
        done: true,
      });
    });
    expect(
      (await screen.findAllByText('Calculando lo que se puede liberar…')).length,
    ).toBeGreaterThan(0);
    expect(screen.queryByText(/ 99 %/)).toBeNull();
  });

  it('tras el recorrido dice en qué paso está y cuánto lleva, sin quedarse parada', async () => {
    const mock = await scanned(false);
    await screen.findAllByText('Esperando los primeros resultados…');
    const done = { allocated_bytes: 10 * GIB, entries: 1500, directories: 300, done: true };
    act(() => {
      mock.controls.emitProgress({ ...done, finalizing: { step: 'tree', done: 0, total: 0 } });
    });
    expect(await screen.findByText('Paso 1 de 4: ordenando carpetas y tamaños')).toBeTruthy();
    act(() => {
      mock.controls.emitProgress({ ...done, finalizing: { step: 'rules', done: 12, total: 85 } });
    });
    expect(
      await screen.findByText('Paso 2 de 4: aplicando las reglas de limpieza (12 de 85)'),
    ).toBeTruthy();
    expect(screen.getByRole('status').textContent).toBe(
      'Calculando lo que se puede liberar… aplicando las reglas de limpieza',
    );
    act(() => {
      mock.controls.emitProgress({ ...done, finalizing: { step: 'sizes', done: 0, total: 0 } });
    });
    expect(await screen.findByText('Paso 4 de 4: midiendo cuánto se libera')).toBeTruthy();
    // Los números del recorrido siguen a la vista.
    expect(screen.getByText(/^1\.?200 archivos$/)).toBeTruthy();
  });

  it('«Lo más grande hasta ahora» lista carpetas y archivos bajo «Elemento»', async () => {
    const mock = await scanned(false);
    await screen.findAllByText('Esperando los primeros resultados…');
    act(() => {
      mock.controls.emitProgress({
        top: [
          { name: 'Users', allocated_bytes: 40 * GIB, category: 'personal' },
          { name: 'pagefile.sys', allocated_bytes: 16 * GIB, category: 'system' },
        ],
      });
    });
    const table = (await screen.findByText('C:\\pagefile.sys')).closest('table')!;
    expect(within(table).getByRole('columnheader', { name: 'Elemento' })).toBeTruthy();
    expect(within(table).queryByRole('columnheader', { name: 'Carpeta' })).toBeNull();
    const rows = within(table).getAllByRole('row').slice(1);
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringContaining('C:\\UsersArchivos personales'),
      expect.stringContaining('C:\\pagefile.sysSistema'),
    ]);
  });

  it('la leyenda solo lista las categorías con espacio (y Libre), con su porcentaje', async () => {
    await scanned();
    const bar = await screen.findByRole('group', { name: 'En qué se usa el disco' });
    const legend = bar.closest('section')!.querySelector('.stow-legend')! as HTMLElement;
    const entries = within(legend).getAllByRole('button');
    expect(entries.length).toBeGreaterThan(1);
    expect(entries.length).toBeLessThan(SEGMENT_ORDER.length);
    const empty = entries.filter(
      (e) => e.querySelector('.stow-legend-value')!.textContent === '0 B',
    );
    expect(empty).toHaveLength(0);
    expect(within(legend).getByText('Libre')).toBeTruthy();
    expect(within(legend).getAllByText(/ %$/)).toHaveLength(entries.length);
    // La escala va de 0 a la capacidad.
    const ticks = bar.closest('section')!.querySelectorAll('.stow-tick');
    expect(ticks[0]!.textContent).toBe('0');
    expect(ticks[ticks.length - 1]!.textContent).toBe('476 GB');
  });

  it('al terminar el análisis la barra entra con la animación de estiba y cada segmento lleva su orden', async () => {
    await scanned();
    const bar = await screen.findByRole('group', { name: 'En qué se usa el disco' });
    expect(bar.getAttribute('data-enter')).toBe('true');
    const segs = Array.from(bar.children) as HTMLElement[];
    expect(segs.map((e) => e.style.getPropertyValue('--i'))).toEqual(segs.map((_, i) => String(i)));
  });

  it('señalar un segmento atenúa el resto de la barra, las filas de otras categorías y las zonas protegidas', async () => {
    await scanned();
    const bar = await screen.findByRole('group', { name: 'En qué se usa el disco' });
    await screen.findByRole('table', { name: 'Qué puedes recuperar' });
    const segs = Array.from(bar.children) as HTMLElement[];
    expect(segs.every((e) => e.dataset.dim === 'false')).toBe(true);
    await userEvent.hover(segs[0]!);
    expect(segs[0]!.dataset.dim).toBe('false');
    expect(segs.slice(1).every((e) => e.dataset.dim === 'true')).toBe(true);
    const rows = Array.from(document.querySelectorAll<HTMLElement>('tr.cand-row:not(.cand-zone)'));
    const key = segs[0]!.dataset.category;
    for (const row of rows) {
      const own = row.querySelector('.cand-sw')!.getAttribute('data-category');
      const mapped = own !== null && own !== 'unaccounted' ? own : 'other';
      expect(row.dataset.dim === 'true').toBe(mapped !== key);
    }
    // Las zonas protegidas, al final de la tabla, no tienen categoría: también se atenúan.
    const zones = Array.from(document.querySelectorAll<HTMLElement>('tr.cand-zone'));
    expect(zones.length).toBeGreaterThan(0);
    expect(zones.every((z) => z.dataset.dim === 'true')).toBe(true);
    await userEvent.unhover(segs[0]!);
    expect(segs.every((e) => e.dataset.dim === 'false')).toBe(true);
    expect(zones.every((z) => z.dataset.dim === undefined)).toBe(true);
  });

  it('muestra las recomendaciones en el orden de la barra con sus campos (REQ-103)', async () => {
    await scanned();
    const section = (await screen.findByRole('heading', { name: 'Qué puedes recuperar' })).closest(
      'section',
    )!;
    const table = within(section).getByRole('table', { name: 'Qué puedes recuperar' });
    const items = Array.from(
      table.querySelectorAll<HTMLElement>('tbody tr.cand-row:not(.cand-zone)'),
    );
    expect(items.length).toBeGreaterThanOrEqual(6);
    // Por categoría en el orden de los segmentos de la barra.
    const ranks = items.map((row) =>
      SEGMENT_ORDER.indexOf(row.querySelector('.cand-sw')!.getAttribute('data-category') as never),
    );
    expect(ranks).toEqual([...ranks].sort((a, b) => a - b));
    // La primera de Sistema es la más grande de su categoría.
    expect(items[0]!.querySelector('.cand-size')!.textContent).toBe('6 GB');
    expect(within(items[0]!).getByText('Archivo de hibernación')).toBeTruthy();
    expect(within(items[0]!).getByText('Peligroso')).toBeTruthy();
    const byName = (name: string) => items.find((r) => within(r).queryByText(name) !== null)!;
    expect(byName('Imágenes y contenedores de Docker')).toBeTruthy();
    const temp = byName('Archivos temporales del usuario');
    expect(within(temp).getByText('Sí')).toBeTruthy();
    // Qué se pierde va en el detalle desplegable de la fila.
    const expand = within(temp).getByRole('button', { expanded: false });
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

describe('un resultado por disco', () => {
  async function scanC() {
    const mock = createMockIpc({ autoFinishScan: false });
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Escanear este disco/ }));
    await screen.findAllByText('Esperando los primeros resultados…');
    act(() => {
      mock.controls.finishScan('completed');
    });
    await screen.findByRole('group', { name: 'En qué se usa el disco' });
    return mock;
  }

  it('cancelar el escaneo de D: no borra el resultado terminado de C:', async () => {
    const mock = await scanC();
    await userEvent.click(screen.getByRole('button', { name: /Datos/ }));
    await screen.findByRole('heading', { level: 2, name: 'Datos (D:)' });
    await userEvent.click(screen.getByRole('button', { name: /Escanear este disco/ }));
    await screen.findByRole('button', { name: 'Cancelar análisis' });
    await userEvent.click(screen.getByRole('button', { name: 'Cancelar análisis' }));
    act(() => {
      mock.controls.finishScan('cancelled');
    });
    await screen.findByText(/Escaneo cancelado/);
    await userEvent.click(screen.getAllByRole('button', { name: /Windows/ })[0]!);
    expect(await screen.findByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
    expect(screen.queryByText('Este disco aún no se ha analizado')).toBeNull();
    // Explorar sigue usando el escaneo de C:.
    await userEvent.click(screen.getByRole('button', { name: /Explorar/ }));
    expect(screen.queryByText(/Escanea un disco en Resumen/)).toBeNull();
  });

  it('cancelar un nuevo análisis del mismo disco conserva el resultado anterior', async () => {
    const mock = await scanC();
    const head = screen.getByRole('heading', { level: 2, name: 'Windows (C:)' }).closest('header')!;
    await waitFor(() => expect(within(head).getByText(/Analizado hoy a las/)).toBeTruthy());
    await userEvent.click(within(head).getByRole('button', { name: /Volver a analizar/ }));
    await screen.findByRole('button', { name: 'Cancelar análisis' });
    await userEvent.click(screen.getByRole('button', { name: 'Cancelar análisis' }));
    act(() => {
      mock.controls.finishScan('cancelled');
    });
    await screen.findByText('Se canceló el nuevo análisis; se muestra el anterior.');
    expect(screen.queryByText('Este disco aún no se ha analizado')).toBeNull();
    expect(screen.queryByText(/No se guardó ningún resultado/)).toBeNull();
    expect(screen.getByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
    expect(within(head).getByText(/Analizado hoy a las/)).toBeTruthy();
  });

  it('si D: termina bien, C: enseña su último escaneo guardado y no un aviso de descarte', async () => {
    const mock = await scanC();
    await userEvent.click(screen.getByRole('button', { name: /Datos/ }));
    await userEvent.click(await screen.findByRole('button', { name: /Escanear este disco/ }));
    await screen.findByRole('button', { name: 'Cancelar análisis' });
    act(() => {
      mock.controls.finishScan('completed');
    });
    await screen.findByRole('group', { name: 'En qué se usa el disco' });
    await userEvent.click(screen.getAllByRole('button', { name: /Windows/ })[0]!);
    // C: conserva en disco su último escaneo completo (REQ-080): «Último escaneo del …».
    expect(
      await screen.findByRole('heading', { level: 2, name: /^Último escaneo del / }),
    ).toBeTruthy();
    expect(within(savedSection()).getByRole('button', { name: 'Explorar' })).toBeTruthy();
    expect(screen.queryByText(/descart/)).toBeNull();
    expect(screen.queryByText('Este disco aún no se ha analizado')).toBeNull();
    // Y al volver a D: su resultado sigue ahí.
    await userEvent.click(screen.getByRole('button', { name: /Datos/ }));
    expect(await screen.findByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
  });
});

/** El bloque del Resumen con el último escaneo guardado del disco elegido. */
function savedSection(): HTMLElement {
  return screen
    .getByRole('heading', { level: 2, name: /^Último escaneo del / })
    .closest('section')!;
}

async function findSavedSection(): Promise<HTMLElement> {
  return (await screen.findByRole('heading', { level: 2, name: /^Último escaneo del / })).closest(
    'section',
  )!;
}

describe('escaneos guardados (REQ-083, REQ-084)', () => {
  it('cada disco con escaneo guardado enseña su reparto, su fecha y «Explorar»', async () => {
    const mock = createMockIpc({ savedScans: ['C', 'D'] });
    render(<App api={mock.api} language="es" />);
    for (const name of [/Windows/, /Datos/]) {
      await userEvent.click((await screen.findAllByRole('button', { name }))[0]!);
      expect(
        await screen.findByRole('heading', { level: 2, name: /^Último escaneo del / }),
      ).toBeTruthy();
      expect(screen.getByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
      expect(within(savedSection()).getByRole('button', { name: 'Explorar' })).toBeTruthy();
      expect(
        within(savedSection()).getByRole('button', { name: /Volver a analizar/ }),
      ).toBeTruthy();
    }
    // Nada se carga hasta pulsar «Explorar»: el árbol en memoria no cambia por mirar.
    expect(mock.controls.calls().some((c) => c.command === 'load_saved_scan')).toBe(false);
  });

  it('«Explorar» carga el guardado: se navega, pero no se limpia nada', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    render(<App api={mock.api} language="es" />);
    await userEvent.click(
      within(await findSavedSection()).getByRole('button', { name: 'Explorar' }),
    );
    expect(await screen.findByText(/^Escaneo guardado del /)).toBeTruthy();
    expect(await screen.findByRole('group', { name: /^Uso del espacio, / })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
    expect(mock.controls.calls().filter((c) => c.command === 'load_saved_scan')).toHaveLength(1);

    // El Resumen marca las recomendaciones como estimadas y no deja elegir.
    await userEvent.keyboard('{Alt>}1{/Alt}');
    expect(
      await screen.findByText(/^Recomendaciones estimadas a partir del análisis del /),
    ).toBeTruthy();
    expect(screen.queryAllByRole('checkbox')).toHaveLength(0);
    expect(document.querySelector('.summary-dock')).toBeNull();

    // Limpieza: el aviso y «Analizar ahora», sin vista previa.
    await userEvent.keyboard('{Alt>}3{/Alt}');
    expect(
      await screen.findByText(/^Estos datos son del .* y pueden haber cambiado\.$/),
    ).toBeTruthy();
    expect(screen.getByText('Vuelve a analizar para limpiar.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Revisar limpieza/ })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Analizar ahora' }));
    await waitFor(() =>
      expect(mock.controls.calls().some((c) => c.command === 'start_scan')).toBe(true),
    );
    expect(mock.controls.calls().some((c) => c.command === 'build_preview')).toBe(false);
  });

  it('con el guardado cargado, «Liberar espacio» de la nube no se ofrece (REQ-084)', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    mock.controls.setCloudStorage({
      roots: [
        {
          id: 0,
          provider: 'onedrive',
          name: 'OneDrive - Personal',
          path: 'C:\\Users\\usuario\\OneDrive',
          measured: true,
          local_bytes: 3 * 1024 ** 3,
          online_only_bytes: 0,
          pinned_bytes: 0,
          files: 10,
          online_only_files: 0,
          can_free_up: true,
        },
      ],
    });
    render(<App api={mock.api} language="es" />);
    await userEvent.click(
      within(await findSavedSection()).getByRole('button', { name: 'Explorar' }),
    );
    expect(await screen.findByText(/^Escaneo guardado del /)).toBeTruthy();
    await userEvent.keyboard('{Alt>}1{/Alt}');
    expect(
      await screen.findByText(/^Recomendaciones estimadas a partir del análisis del /),
    ).toBeTruthy();
    expect(await screen.findByText('OneDrive - Personal')).toBeTruthy();
    const freeUp = screen.getByRole('button', { name: 'Liberar espacio (sigue en la nube)' });
    expect((freeUp as HTMLButtonElement).disabled).toBe(true);
  });

  it('mientras se abre el guardado se ve que está cargando, también desde Explorar', async () => {
    for (const from of ['summary', 'explorer'] as const) {
      const mock = createMockIpc({ savedScans: ['C'] });
      let open: () => void = () => undefined;
      const wait = new Promise<void>((resolve) => {
        open = resolve;
      });
      const api = {
        ...mock.api,
        loadSavedScan: (letter: string) => wait.then(() => mock.api.loadSavedScan(letter)),
      };
      const { unmount } = render(<App api={api} language="es" />);
      const section = await findSavedSection();
      if (from === 'explorer') await userEvent.keyboard('{Alt>}2{/Alt}');
      await userEvent.click(
        from === 'summary'
          ? within(section).getByRole('button', { name: 'Explorar' })
          : within(screen.getByRole('main')).getByRole('button', { name: 'Explorar' }),
      );
      const status = (await screen.findByText(/puede tardar unos segundos/)).closest(
        '[role="status"]',
      );
      expect(status).not.toBeNull();
      expect(screen.getAllByText('Abriendo el último análisis…').length).toBeGreaterThan(0);
      open();
      expect(await screen.findByText(/^Escaneo guardado del /)).toBeTruthy();
      expect(screen.queryByText(/puede tardar unos segundos/)).toBeNull();
      unmount();
    }
  });

  it('la carga del guardado se sigue viendo al cambiar de vista y no mueve de disco', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    let open: () => void = () => undefined;
    const wait = new Promise<void>((resolve) => {
      open = resolve;
    });
    const loadSavedScan = vi.fn((letter: string) =>
      wait.then(() => mock.api.loadSavedScan(letter)),
    );
    render(<App api={{ ...mock.api, loadSavedScan }} language="es" />);
    await userEvent.click(
      within(await findSavedSection()).getByRole('button', { name: 'Explorar' }),
    );
    await userEvent.keyboard('{Alt>}2{/Alt}');
    expect(await screen.findByText('Abriendo el último análisis…')).toBeTruthy();
    expect(within(screen.getByRole('main')).queryByRole('button', { name: 'Explorar' })).toBeNull();
    // En otro disco no se ve la carga ni se salta a Explorar cuando termina.
    await userEvent.click(screen.getByRole('button', { name: /^D:|\(D:\)/ }));
    expect(screen.queryByText('Abriendo el último análisis…')).toBeNull();
    open();
    await waitFor(() => expect(loadSavedScan).toHaveBeenCalledTimes(1));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.queryByText(/^Escaneo guardado del /)).toBeNull();
    expect(screen.getByRole('heading', { name: /D:/ })).toBeTruthy();
  });

  it('si solo limpió una herramienta, el guardado lo dice aunque no se sepa cuánto liberó', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    const listSavedScans = () =>
      mock.api
        .listSavedScans()
        .then((scans) => scans.map((scan) => ({ ...scan, cleaned_items: 1 })));
    render(<App api={{ ...mock.api, listSavedScans }} language="es" />);
    expect(within(await findSavedSection()).getByText(/no se sabe cuánto liberaron/)).toBeTruthy();
  });

  it('un guardado que no se puede leer se aparta con un aviso', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    mock.controls.failNext('load_saved_scan', 'NotFound');
    render(<App api={mock.api} language="es" />);
    await userEvent.click(
      within(await findSavedSection()).getByRole('button', { name: 'Explorar' }),
    );
    expect(
      await screen.findByText(/No se pudo leer el escaneo guardado de este disco/),
    ).toBeTruthy();
  });

  it('si el análisis no se pudo guardar por falta de espacio, lo dice', async () => {
    const mock = createMockIpc();
    mock.controls.failNextSave('disk_full');
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Escanear este disco/ }));
    expect(await screen.findByText(/no se pudo guardar porque el disco está lleno/)).toBeTruthy();
  });
});

describe('selección y barra de acción', () => {
  async function scannedWithRecs() {
    const mock = createMockIpc();
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Escanear este disco/ }));
    await screen.findByRole('table', { name: 'Qué puedes recuperar' });
    return mock;
  }

  it('las recomendaciones ejecutables llevan casilla, con lo seguro marcado, y la barra suma lo elegido', async () => {
    await scannedWithRecs();
    const boxes = screen.getAllByRole('checkbox') as HTMLInputElement[];
    expect(boxes.length).toBeGreaterThan(0);
    const dock = document.querySelector('.summary-dock') as HTMLElement;
    const review = within(dock).getByRole('button', { name: /Revisar limpieza/ });
    expect(review.classList.contains('btn-primary')).toBe(true);
    const marked = boxes.filter((b) => b.checked).length;
    expect(marked).toBeGreaterThan(0);
    expect(within(dock).getByText(/seleccionados en/)).toBeTruthy();
    // Desmarcar todo deja la barra sin acción.
    for (const box of boxes.filter((b) => b.checked)) await userEvent.click(box);
    expect(within(dock).getByText('Nada seleccionado. Marca lo que quieras limpiar.')).toBeTruthy();
    expect((review as HTMLButtonElement).disabled).toBe(true);
  });

  it('«Revisar limpieza» abre la revisión con lo marcado en el Resumen', async () => {
    await scannedWithRecs();
    const boxes = screen.getAllByRole('checkbox') as HTMLInputElement[];
    const marked = boxes.filter((b) => b.checked);
    const dock = document.querySelector('.summary-dock') as HTMLElement;
    await userEvent.click(within(dock).getByRole('button', { name: /Revisar limpieza/ }));
    await screen.findByRole('heading', { level: 1, name: 'Revisar limpieza' });
    const rows = document.querySelectorAll('.review-list > li');
    expect(rows.length).toBe(marked.length);
  });

  it('desde la revisión abierta en el Resumen, «Volver al resumen» vuelve al Resumen', async () => {
    await scannedWithRecs();
    const dock = document.querySelector('.summary-dock') as HTMLElement;
    await userEvent.click(within(dock).getByRole('button', { name: /Revisar limpieza/ }));
    await screen.findByRole('heading', { level: 1, name: 'Revisar limpieza' });
    expect(screen.getAllByRole('checkbox').some((b) => !(b as HTMLInputElement).disabled)).toBe(
      true,
    );
    await userEvent.click(screen.getByRole('button', { name: /Volver al resumen/ }));
    expect(await screen.findByRole('button', { name: /Revisar limpieza/ })).toBeTruthy();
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
    // Solo los botones de ordenar de la cabecera; la fila no tiene ninguno.
    const body = document.querySelector('.cand-table tbody') as HTMLElement;
    expect(within(body).queryAllByRole('button')).toHaveLength(0);
  });
});

describe('recomendaciones con el mismo nombre', () => {
  const base = {
    rule_id: 'temp-usuario',
    name_es: 'Grabaciones y clips de Steam',
    name_en: 'Steam recordings and clips',
    desc_es: 'Clips grabados por Steam.',
    desc_en: 'Clips recorded by Steam.',
    has_settings_action: false,
    risk: 'revisar' as const,
    method: 'recycle' as const,
    regenerates: false,
    actionability: { kind: 'executable' as const },
    preselected: false,
    permanent_delete_allowed: false,
    logical_bytes: 1,
    files: 1,
    shared_files: 0,
    cloud_files: 0,
    unreadable_files: 0,
    from_tree_only: false,
    protected: false,
  };

  it('una por carpeta: cada fila dice dónde está, sin agruparlas', () => {
    render(
      <I18nProvider initial="es">
        <Recommendations
          items={[
            {
              ...base,
              id: 1,
              node_id: 2,
              path: 'D:\\SteamLibrary\\userdata\\1\\gamerecordings',
              freeable_bytes: 33 * MIB,
            },
            {
              ...base,
              id: 2,
              node_id: 3,
              path: 'C:\\Program Files (x86)\\Steam\\userdata\\2\\clips',
              freeable_bytes: 16 * MIB,
            },
            {
              ...base,
              id: 3,
              node_id: 4,
              rule_id: 'cache-npm',
              name_es: 'Caché de npm',
              name_en: 'npm cache',
              path: 'C:\\Cache\\npm-cache',
              freeable_bytes: MIB,
            },
          ]}
        />
      </I18nProvider>,
    );
    expect(screen.getAllByText('Grabaciones y clips de Steam')).toHaveLength(2);
    expect(screen.getByText(/Clips grabados por Steam\. · D:\\…\\1\\gamerecordings/)).toBeTruthy();
    expect(screen.getByText(/Clips grabados por Steam\. · C:\\…\\2\\clips/)).toBeTruthy();
  });
});
