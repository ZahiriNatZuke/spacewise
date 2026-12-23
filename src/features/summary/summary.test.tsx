import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../../app/App';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { DriveDto, NodeView } from '../../ipc/types';
import { buildSegments, othersThreshold, SEGMENT_ORDER } from './model';
import { StowBar } from './StowBar';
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
    await screen.findByRole('button', { name: /Analizar ahora/ });
    await userEvent.click(screen.getByRole('button', { name: /Analizar ahora/ }));
    return mock;
  }

  it('sin analizar, la cabecera lleva nombre, tipo y sistema de archivos y «Analizar ahora» es la acción principal', async () => {
    render(<App api={createMockIpc().api} language="es" />);
    const title = await screen.findByRole('heading', { level: 2, name: 'Windows (C:)' });
    const head = title.closest('header')!;
    expect(head.textContent).toContain('SSD NVMe · NTFS');
    expect(within(head).queryByText(/Analizado/)).toBeNull();
    // El botón va bajo el mensaje, en un bloque ordenado, no en la cabecera.
    expect(within(head).queryByRole('button', { name: /Analizar ahora/ })).toBeNull();
    const scan = screen.getByRole('button', { name: /Analizar ahora/ });
    expect(scan.classList.contains('btn-primary')).toBe(true);
    expect((scan as HTMLButtonElement).disabled).toBe(false);
    // Estado vacío: barra sin segmentos, con lo usado y lo libre, y un aviso de qué pasará.
    expect(screen.getByText('Este disco aún no se ha analizado')).toBeTruthy();
    expect(screen.getByRole('img', { name: 'Este disco aún no se ha analizado' })).toBeTruthy();
    expect(screen.getAllByText('libres').length).toBeGreaterThan(0);
  });

  it('tras analizar, la cabecera añade hora, duración y archivos y ofrece «Analizar ahora»', async () => {
    await scanned();
    const title = await screen.findByRole('heading', { level: 2, name: 'Windows (C:)' });
    const head = title.closest('header')!;
    await waitFor(() =>
      expect(within(head).getByText(/Analizado hoy a las .+, en 38 s/)).toBeTruthy(),
    );
    expect(within(head).getByText(/archivos/)).toBeTruthy();
    expect(within(head).getByRole('button', { name: /Analizar ahora/ })).toBeTruthy();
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
    expect(screen.getByText(/Analizando… 3 %/)).toBeTruthy();

    await userEvent.click(screen.getByRole('button', { name: 'Cancelar análisis' }));
    expect(mock.controls.calls().some((c) => c.command === 'cancel_scan')).toBe(true);
    act(() => {
      mock.controls.finishScan('cancelled');
    });
    expect(await screen.findByText(/Análisis cancelado/)).toBeTruthy();
    expect(screen.queryByRole('group', { name: 'En qué se usa el disco' })).toBeNull();
  });

  it('el riel sigue mostrando el escaneo del disco aunque se mire otro, con barra propia', async () => {
    const mock = await scanned(false);
    await screen.findAllByText('Esperando los primeros resultados…');
    const rail = () => document.querySelector('.rail-mini[data-scan]');
    // Antes del primer progreso no hay porcentaje fiable: barra indeterminada.
    expect(rail()?.getAttribute('data-indeterminate')).toBe('true');
    expect(screen.getByText('Analizando…')).toBeTruthy();
    act(() => {
      mock.controls.emitProgress({ allocated_bytes: 11 * GIB, entries: 1200, directories: 200 });
    });
    expect(await screen.findByText(/Analizando… 3 %/)).toBeTruthy();
    expect(rail()?.getAttribute('data-indeterminate')).toBeNull();
    // Se mira otra unidad: C: sigue escaneando en el riel.
    await userEvent.click(screen.getByRole('button', { name: /Datos/ }));
    await screen.findByRole('heading', { level: 2, name: 'Datos (D:)' });
    expect(screen.getByText(/Analizando… 3 %/)).toBeTruthy();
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
      fireEvent.click(screen.getByRole('button', { name: /Analizar ahora/ }));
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

  it('con otro disco en análisis, uno sin analizar desactiva «Analizar ahora» y dice por qué, con enlace', async () => {
    const mock = await scanned(false);
    await screen.findAllByText('Esperando los primeros resultados…');
    await userEvent.click(screen.getByRole('button', { name: /Datos/ }));
    await screen.findByRole('heading', { level: 2, name: 'Datos (D:)' });
    const scan = screen.getByRole('button', { name: /Analizar ahora/ }) as HTMLButtonElement;
    expect(scan.disabled).toBe(true);
    expect(screen.getByText(/Espera a que termine el análisis de/)).toBeTruthy();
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
    expect(await screen.findByText('Paso 4 de 4: midiendo cuánto se podría liberar')).toBeTruthy();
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
    const entries = Array.from(legend.querySelectorAll('.stow-legend-item'));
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

  it('señalar un segmento atenúa el resto de la barra y al soltarlo vuelve', async () => {
    await scanned();
    const bar = await screen.findByRole('group', { name: 'En qué se usa el disco' });
    const segs = Array.from(bar.children) as HTMLElement[];
    expect(segs.every((e) => e.dataset.dim === 'false')).toBe(true);
    await userEvent.hover(segs[0]!);
    expect(segs[0]!.dataset.dim).toBe('false');
    expect(segs.slice(1).every((e) => e.dataset.dim === 'true')).toBe(true);
    await userEvent.unhover(segs[0]!);
    expect(segs.every((e) => e.dataset.dim === 'false')).toBe(true);
  });

  it('lo recuperable sale en dos cifras y lleva a Limpieza; la lista está solo allí (REQ-022)', async () => {
    await scanned();
    const go = await screen.findByRole('button', { name: 'Elegir qué limpiar' });
    const box = go.closest('section')!;
    expect(box.textContent).toMatch(
      /Se podrían liberar hasta .+ de lo que se vuelve a crear solo.*Y .+ más si los revisas antes/,
    );
    expect(screen.queryAllByRole('checkbox')).toHaveLength(0);
    // Una sola acción principal en la pantalla: con datos de ahora, es limpiar.
    expect(document.querySelectorAll('main .btn-primary')).toHaveLength(1);
    await userEvent.click(go);
    expect(await screen.findByRole('heading', { level: 1, name: /^Limpiar/ })).toBeTruthy();
  });

  it('«Ver como tabla» cambia la leyenda por una tabla con porcentajes', async () => {
    await scanned();
    await screen.findByRole('group', { name: 'En qué se usa el disco' });
    await userEvent.click(screen.getByRole('button', { name: 'Ver como tabla' }));
    const table = await screen.findByRole('table', { name: 'En qué se usa el disco' });
    expect(within(table).getAllByRole('row')).toHaveLength(SEGMENT_ORDER.length + 1);
    await waitFor(() => expect(within(table).getByText('Libre')).toBeTruthy());
    // Con la tabla abierta, el botón dice lo que hace ahora y vuelve a la leyenda.
    expect(screen.queryByRole('button', { name: 'Ver como tabla' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Ocultar la tabla' }));
    expect(screen.queryByRole('table', { name: 'En qué se usa el disco' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Ver como tabla' })).toBeTruthy();
  });
});

describe('un resultado por disco', () => {
  async function scanC() {
    const mock = createMockIpc({ autoFinishScan: false });
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Analizar ahora/ }));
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
    await userEvent.click(screen.getByRole('button', { name: /Analizar ahora/ }));
    await screen.findByRole('button', { name: 'Cancelar análisis' });
    await userEvent.click(screen.getByRole('button', { name: 'Cancelar análisis' }));
    act(() => {
      mock.controls.finishScan('cancelled');
    });
    await screen.findByText(/Análisis cancelado/);
    await userEvent.click(screen.getAllByRole('button', { name: /Windows/ })[0]!);
    expect(await screen.findByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
    expect(screen.queryByText('Este disco aún no se ha analizado')).toBeNull();
    // Explorar sigue usando el escaneo de C:.
    await userEvent.click(screen.getByRole('button', { name: /Explorar/ }));
    expect(screen.queryByText(/Analiza un disco en Resumen/)).toBeNull();
  });

  it('cancelar un nuevo análisis del mismo disco conserva el resultado anterior', async () => {
    const mock = await scanC();
    const head = screen.getByRole('heading', { level: 2, name: 'Windows (C:)' }).closest('header')!;
    await waitFor(() => expect(within(head).getByText(/Analizado hoy a las/)).toBeTruthy());
    await userEvent.click(within(head).getByRole('button', { name: /Analizar ahora/ }));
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

  it('si D: termina bien, C: conserva su análisis y no pide otro (0.4.2)', async () => {
    const mock = await scanC();
    await userEvent.click(screen.getByRole('button', { name: /Datos/ }));
    await userEvent.click(await screen.findByRole('button', { name: /Analizar ahora/ }));
    await screen.findByRole('button', { name: 'Cancelar análisis' });
    act(() => {
      mock.controls.finishScan('completed');
    });
    await screen.findByRole('group', { name: 'En qué se usa el disco' });
    await userEvent.click(screen.getAllByRole('button', { name: /Windows/ })[0]!);
    expect(await screen.findByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Elegir qué limpiar' })).toBeTruthy();
    expect(screen.queryByText(OLD)).toBeNull();
    expect(screen.queryByText(/descart/)).toBeNull();
    expect(screen.queryByText('Este disco aún no se ha analizado')).toBeNull();
    // Y al volver a D: su resultado sigue ahí.
    await userEvent.click(screen.getByRole('button', { name: /Datos/ }));
    expect(await screen.findByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
  });
});

/** La franja de los datos de otro día. */
const OLD = /^Analizado .+ hace falta un análisis nuevo\.$/;

describe('análisis como administrador (REQ-024)', () => {
  const menu = () => screen.queryByRole('button', { name: 'Más formas de analizar' });
  const started = (mock: ReturnType<typeof createMockIpc>) =>
    mock.controls.calls().filter((c) => c.command === 'start_scan_elevated').length;

  it('está en el menú junto a «Analizar ahora», que se cierra con Escape', async () => {
    const mock = createMockIpc({ autoFinishScan: false });
    render(<App api={mock.api} language="es" />);
    const toggle = await screen.findByRole('button', { name: 'Más formas de analizar' });
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    await userEvent.click(toggle);
    const admin = screen.getByRole('button', { name: /^Analizar como administrador/ });
    expect(admin.textContent).toContain('Windows pedirá permiso.');
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('button', { name: /^Analizar como administrador/ })).toBeNull();
    expect(document.activeElement).toBe(toggle);
    expect(started(mock)).toBe(0);
    await userEvent.click(toggle);
    await userEvent.click(screen.getByRole('button', { name: /^Analizar como administrador/ }));
    await waitFor(() => expect(started(mock)).toBe(1));
  });

  it('también en «Sistema y no contabilizado», que es lo que aclara', async () => {
    const onElevated = vi.fn();
    const segments = [
      { key: 'games' as const, bytes: 60, fraction: 0.6 },
      { key: 'unaccounted' as const, bytes: 10, fraction: 0.1 },
      { key: 'free' as const, bytes: 30, fraction: 0.3 },
    ];
    render(
      <I18nProvider initial="es">
        <StowBar segments={segments} capacity={100} onElevated={onElevated} />
      </I18nProvider>,
    );
    const more = screen.getByRole('button', { name: 'Ver más como administrador…' });
    expect(more.closest('li')!.querySelector('[data-category="unaccounted"]')).not.toBeNull();
    await userEvent.click(more);
    expect(onElevated).toHaveBeenCalledTimes(1);
  });

  it('la frase de la diferencia con Windows lleva a su explicación en la guía', async () => {
    const onLearnMore = vi.fn();
    // Lo analizado (90) suma más que lo usado (capacidad 100, libre 30).
    const segments = [
      { key: 'games' as const, bytes: 90, fraction: 0.7 },
      { key: 'free' as const, bytes: 30, fraction: 0.3 },
    ];
    render(
      <I18nProvider initial="es">
        <StowBar segments={segments} capacity={100} onLearnMore={onLearnMore} />
      </I18nProvider>,
    );
    expect(document.querySelector('.stow-note')?.textContent).toMatch(
      /más de lo que cuenta Windows/,
    );
    await userEvent.click(screen.getByRole('button', { name: 'Saber más' }));
    expect(onLearnMore).toHaveBeenCalledTimes(1);
  });

  it('desaparece tras analizar como administrador y vuelve con un análisis normal', async () => {
    const mock = createMockIpc({});
    // Más usado de lo que suma el árbol: queda una parte sin contabilizar.
    const drives = (await mock.api.listDrives()).map((d) => ({
      ...d,
      free_bytes: Math.round(d.free_bytes / 2),
    }));
    render(<App api={{ ...mock.api, listDrives: () => Promise.resolve(drives) }} language="es" />);
    const more = () => screen.queryByRole('button', { name: 'Ver más como administrador…' });
    await userEvent.click(await screen.findByRole('button', { name: 'Analizar ahora' }));
    await waitFor(() => expect(more()).not.toBeNull());
    await userEvent.click(more()!);
    await waitFor(() => expect(more()).toBeNull());
    await screen.findByRole('button', { name: 'Elegir qué limpiar' });
    expect(started(mock)).toBe(1);
    expect(more()).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Analizar ahora' }));
    await waitFor(() => expect(more()).not.toBeNull());
  });

  it('sin ayudante no se ofrece', async () => {
    render(<App api={createMockIpc({ elevationAvailable: false }).api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: 'Analizar ahora' }));
    await screen.findByRole('button', { name: 'Elegir qué limpiar' });
    expect(menu()).toBeNull();
    expect(screen.queryByRole('button', { name: /como administrador/ })).toBeNull();
  });
});

describe('bienvenida del primer arranque', () => {
  it('sale una vez: analizar la cierra, la guarda y empieza el análisis', async () => {
    const mock = createMockIpc({ firstRun: true, autoFinishScan: false });
    render(<App api={mock.api} language="es" />);
    await screen.findByRole('heading', { name: 'Bienvenido a Spacewise' });
    await userEvent.click(screen.getByRole('button', { name: 'Leer la guía' }));
    // The guide is in the app: nothing goes to the browser.
    expect(screen.getByRole('dialog', { name: 'Ayuda' })).toBeTruthy();
    expect(mock.controls.calls().some((c) => c.command === 'open_link')).toBe(false);
    await userEvent.keyboard('{Escape}');
    expect(screen.getByRole('button', { name: 'Ver el recorrido' })).toBeTruthy();
    await userEvent.click(screen.getByRole('button', { name: /^Analizar / }));
    await waitFor(() =>
      expect(mock.controls.calls().some((c) => c.command === 'start_scan')).toBe(true),
    );
    expect(screen.queryByRole('heading', { name: 'Bienvenido a Spacewise' })).toBeNull();
    await waitFor(async () =>
      expect((await mock.api.getSettings()).settings.welcome_seen).toBe(true),
    );
  });

  it('«Ahora no» la cierra sin analizar, y a quien ya usaba la app no le sale', async () => {
    const mock = createMockIpc({ firstRun: true });
    const first = render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: 'Ahora no' }));
    expect(mock.controls.calls().some((c) => c.command === 'start_scan')).toBe(false);
    await waitFor(async () =>
      expect((await mock.api.getSettings()).settings.welcome_seen).toBe(true),
    );
    first.unmount();
    render(<App api={createMockIpc().api} language="es" />);
    await screen.findByRole('button', { name: 'Analizar ahora' });
    expect(screen.queryByRole('heading', { name: 'Bienvenido a Spacewise' })).toBeNull();
  });
});

describe('disco que desaparece a mitad del análisis', () => {
  it('lo dice con sus palabras en vez del fallo genérico', async () => {
    const mock = createMockIpc({ autoFinishScan: false });
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: 'Analizar ahora' }));
    await waitFor(() =>
      expect(mock.controls.calls().some((c) => c.command === 'start_scan')).toBe(true),
    );
    act(() =>
      mock.controls.finishScan('failed', 'el disco dejó de estar disponible', 'drive_gone'),
    );
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toMatch(/dejó de estar disponible mientras se analizaba/);
  });
});

describe('carpeta de la app abierta a otras cuentas', () => {
  it('el menú sale con el análisis como administrador apagado y el motivo', async () => {
    const mock = createMockIpc({ elevationBlocked: true });
    render(<App api={mock.api} language="es" />);
    await screen.findByRole('button', { name: 'Analizar ahora' });
    await userEvent.click(await screen.findByRole('button', { name: 'Más formas de analizar' }));
    const off = screen.getByRole('button', { name: /como administrador/ });
    expect(off.getAttribute('aria-disabled')).toBe('true');
    expect(off.textContent).toMatch(/otras cuentas de este equipo/);
    await userEvent.click(off);
    expect(mock.controls.calls().some((c) => c.command === 'start_scan_elevated')).toBe(false);
  });
});

describe('USB y discos externos (REQ-098)', () => {
  it('un USB en exFAT se analiza como C:, sin análisis como administrador y avisando de que no se limpia', async () => {
    const user = userEvent.setup();
    const mock = createMockIpc();
    render(<App api={mock.api} language="es" />);
    await screen.findByRole('button', { name: 'Analizar ahora' });
    const rail = within(screen.getByRole('navigation', { name: /Discos/ }));
    await user.click(rail.getByRole('button', { name: /^E:/ }));
    expect(rail.getByRole('button', { name: /^E:/ }).getAttribute('aria-pressed')).toBe('true');
    expect((await screen.findByRole('note')).textContent).toMatch(/sin Papelera.*no borra nada/);
    expect(screen.queryByText(/Formato no compatible/)).toBeNull();
    // exFAT no tiene MFT: el análisis como administrador no se ofrece.
    expect(screen.queryByRole('button', { name: 'Más formas de analizar' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Analizar ahora' }));
    expect(await screen.findByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
    expect(
      mock.controls
        .calls()
        .filter((c) => c.command === 'start_scan')
        .map((c) => c.args),
    ).toEqual([{ letter: 'E' }]);
  });
});

describe('análisis guardados (REQ-023, y REQ-083 y REQ-084 de la 0.3)', () => {
  const loads = (mock: ReturnType<typeof createMockIpc>) =>
    mock.controls.calls().filter((c) => c.command === 'load_saved_scan').length;

  it('cada disco enseña su reparto con la fecha, y la acción principal es analizar', async () => {
    const mock = createMockIpc({ savedScans: ['C', 'D'] });
    render(<App api={mock.api} language="es" />);
    for (const name of [/Windows/, /Datos/]) {
      await userEvent.click((await screen.findAllByRole('button', { name }))[0]!);
      expect(await screen.findByText(OLD)).toBeTruthy();
      expect(screen.getByRole('group', { name: 'En qué se usa el disco' })).toBeTruthy();
      expect(screen.getByText(/^libres el /)).toBeTruthy();
      const scan = screen.getByRole('button', { name: 'Analizar ahora' });
      expect(scan.classList.contains('btn-primary')).toBe(true);
    }
    // El Resumen no carga nada: el árbol en memoria no cambia por mirar.
    expect(loads(mock)).toBe(0);
  });

  it('Explorar lo abre sin otro clic: se navega, pero no se limpia nada', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    render(<App api={mock.api} language="es" />);
    await screen.findByText(OLD);
    await userEvent.keyboard('{Alt>}2{/Alt}');
    expect(await screen.findByText(/^Análisis guardado del /)).toBeTruthy();
    expect(await screen.findByRole('group', { name: /^Uso del espacio, / })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Añadir a la limpieza' })).toBeNull();
    expect(loads(mock)).toBe(1);

    // El Resumen dice qué se podría haber liberado entonces, sin ofrecer limpiarlo.
    await userEvent.keyboard('{Alt>}1{/Alt}');
    expect(await screen.findByText(/^Entonces se podrían liberar /)).toBeTruthy();
    expect(screen.getByText(OLD)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Elegir qué limpiar' })).toBeNull();

    // Limpieza pide un análisis de ahora, sin vista previa.
    await userEvent.keyboard('{Alt>}3{/Alt}');
    expect(await screen.findByText(/hace falta un análisis de ahora/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Continuar' })).toBeNull();
    await userEvent.click(screen.getAllByRole('button', { name: 'Analizar ahora' })[0]!);
    await waitFor(() =>
      expect(mock.controls.calls().some((c) => c.command === 'start_scan')).toBe(true),
    );
    // Con el análisis nuevo la pantalla comprueba sus herramientas (una vista previa que no toca
    // el disco), pero nada se limpia sin elegirlo.
    expect(mock.controls.calls().some((c) => c.command === 'run_cleanup')).toBe(false);
    expect(mock.controls.calls().some((c) => c.command === 'dry_run')).toBe(false);
  });

  it('desde el mapa guardado, «Analizar ahora» analiza y enseña el avance', async () => {
    const mock = createMockIpc({ savedScans: ['C'], autoFinishScan: false });
    render(<App api={mock.api} language="es" />);
    await screen.findByText(OLD);
    await userEvent.keyboard('{Alt>}2{/Alt}');
    const strip = (await screen.findByText(/^Análisis guardado del /)).closest('div')!;
    await userEvent.click(within(strip).getByRole('button', { name: 'Analizar ahora' }));
    expect(await screen.findByRole('button', { name: 'Cancelar análisis' })).toBeTruthy();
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
    await screen.findByText(OLD);
    await userEvent.keyboard('{Alt>}2{/Alt}');
    expect(await screen.findByText(/^Análisis guardado del /)).toBeTruthy();
    await userEvent.keyboard('{Alt>}1{/Alt}');
    expect(await screen.findByText('OneDrive - Personal')).toBeTruthy();
    const freeUp = screen.getByRole('button', { name: 'Liberar espacio (sigue en la nube)' });
    expect((freeUp as HTMLButtonElement).disabled).toBe(true);
  });

  it('la carga del guardado se ve, también al cambiar de vista, y no mueve de disco', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    let open: () => void = () => undefined;
    const wait = new Promise<void>((resolve) => {
      open = resolve;
    });
    const loadSavedScan = vi.fn((letter: string) =>
      wait.then(() => mock.api.loadSavedScan(letter)),
    );
    render(<App api={{ ...mock.api, loadSavedScan }} language="es" />);
    await screen.findByText(OLD);
    await userEvent.keyboard('{Alt>}2{/Alt}');
    const status = (await screen.findByText(/puede tardar unos segundos/)).closest(
      '[role="status"]',
    );
    expect(status).not.toBeNull();
    await userEvent.keyboard('{Alt>}1{/Alt}');
    expect(await screen.findByText(/puede tardar unos segundos/)).toBeTruthy();
    // En otro disco no se ve la carga ni se salta a Explorar cuando termina.
    await userEvent.click(screen.getByRole('button', { name: /^D:|\(D:\)/ }));
    expect(screen.queryByText(/puede tardar unos segundos/)).toBeNull();
    open();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(loadSavedScan).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(/^Análisis guardado del /)).toBeNull();
    expect(screen.getByRole('heading', { name: /D:/ })).toBeTruthy();
  });

  it('con un análisis en marcha, Explorar no toca el guardado hasta que termine', async () => {
    const mock = createMockIpc({ savedScans: ['C'], autoFinishScan: false });
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: 'Analizar ahora' }));
    await screen.findByRole('button', { name: 'Cancelar análisis' });
    await userEvent.keyboard('{Alt>}2{/Alt}');
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(loads(mock)).toBe(0);
  });

  it('si solo limpió una herramienta, el guardado lo dice aunque no se sepa cuánto liberó', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    const listSavedScans = () =>
      mock.api
        .listSavedScans()
        .then((scans) => scans.map((scan) => ({ ...scan, cleaned_items: 1 })));
    render(<App api={{ ...mock.api, listSavedScans }} language="es" />);
    expect(await screen.findByText(/no se sabe cuánto liberaron/)).toBeTruthy();
  });

  it('un guardado que no se puede leer se aparta con un aviso, y no se insiste', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    mock.controls.failNext('load_saved_scan', 'NotFound');
    render(<App api={mock.api} language="es" />);
    await screen.findByText(OLD);
    await userEvent.keyboard('{Alt>}2{/Alt}');
    expect(
      await screen.findByText(/No se pudo leer el análisis guardado de este disco/),
    ).toBeTruthy();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(loads(mock)).toBe(1);
  });

  it('si el análisis no se pudo guardar por falta de espacio, lo dice', async () => {
    const mock = createMockIpc();
    mock.controls.failNextSave('disk_full');
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Analizar ahora/ }));
    expect(await screen.findByText(/no se pudo guardar porque el disco está lleno/)).toBeTruthy();
  });
});

describe('focus when an analysis starts (REQ-045)', () => {
  it('moves to «Cancel», which replaces the button that was pressed', async () => {
    const mock = createMockIpc({ autoFinishScan: false });
    render(<App api={mock.api} language="es" />);
    await userEvent.click(await screen.findByRole('button', { name: /Analizar ahora/ }));
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole('button', { name: 'Cancelar análisis' }),
      ),
    );
  });
});
