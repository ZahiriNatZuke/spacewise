import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { I18nProvider, type Language } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { DriveDto, IpcApi, OplogRecord, OplogRun, RecycleBinDto } from '../../ipc/types';
import { describeRuns, groupHistory, reasonOf } from './history-model';
import { niceTicks, runColumns, share, summarizeRun } from './run-summary';
import { HistoryScreen } from './HistoryScreen';

const GIB = 1024 ** 3;

function record(fields: Record<string, unknown>): OplogRecord {
  return {
    time: '2026-12-02T10:00:00Z',
    rule: 'cache-npm',
    path: 'C:\\Users\\user\\npm\\a',
    size: GIB,
    action: 'recycle',
    result: 'moved_to_recycle_bin',
    dry_run: false,
    ...fields,
  };
}

const run = (records: OplogRecord[], fields: Partial<OplogRun> = {}): OplogRun => ({
  id: 'a',
  day: false,
  records,
  ...fields,
});

interface Options {
  language?: Language;
  bin?: RecycleBinDto | null;
  drive?: boolean;
}

async function setup(runs: OplogRun[], { language = 'es', bin, drive = false }: Options = {}) {
  const mock = createMockIpc();
  const letters: (string | null)[] = [];
  const api: IpcApi = {
    ...mock.api,
    getOplog: (letter, offset, limit) => {
      letters.push(letter);
      const end = offset + limit;
      return Promise.resolve({
        total: runs.length,
        offset,
        ...(end < runs.length ? { next: end } : {}),
        runs: runs.slice(offset, end),
        rules: [{ rule_id: 'regla-sin-analisis', name_es: 'Caché de uv', name_en: 'uv cache' }],
      });
    },
  };
  const chosen: DriveDto | null = drive ? ((await mock.api.listDrives())[0] ?? null) : null;
  const user = userEvent.setup();
  render(
    <I18nProvider initial={language}>
      <HistoryScreen api={api} scanId={null} drive={chosen} bin={bin} />
    </I18nProvider>,
  );
  return { user, mock, letters };
}

const rows = async () =>
  within(await screen.findByRole('region', { name: /Limpiezas|Cleanups/ }))
    .getAllByRole('listitem')
    .filter((row) => row.classList.contains('history-run'));

const emptyBin = (fields: Record<string, unknown> = {}) =>
  record({ rule: 'note', action: 'empty_recycle_bin', result: 'emptied', path: 'C:\\', ...fields });

describe('describeRuns', () => {
  it('cuenta lo que quedó dentro de una carpeta limpiada a medias', () => {
    const part = (detail: string) =>
      describeRuns([
        run([record({ result: 'contents_moved_to_recycle_bin', size: 100, detail })]),
      ])[0]!;
    expect(part('recycled=4 kept=1 failed=2 sent=100').left).toBe(2);
    expect(part('recycled=4 kept=1 failed=0 sent=100').left).toBe(0);
    expect(part('recycled=4 kept=1 failed=2 sent=100').recycledBytes).toBe(100);
  });
});

describe('groupHistory', () => {
  it('junta registros seguidos de la misma regla y acción, y separa los lejanos', () => {
    const entries = groupHistory([
      record({ time: '2026-12-02T10:05:00Z' }),
      record({ time: '2026-12-02T10:00:00Z', size: 2 * GIB }),
      record({ time: '2026-12-01T10:00:00Z' }),
      record({ time: '2026-12-01T09:58:00Z', rule: 'temp-usuario' }),
    ]);
    expect(entries.map((e) => e.items.length)).toEqual([2, 1, 1]);
    expect(entries[0]?.movedBytes).toBe(3 * GIB);
    expect(entries[0]?.drive).toBe('C');
  });

  it('no cuenta como espacio lo que se omitió o falló', () => {
    const [entry] = groupHistory([
      record({}),
      record({ result: 'skipped:in_use', time: '2026-12-02T09:59:00Z' }),
      record({ result: 'failed', detail: 'win32=5', time: '2026-12-02T09:58:00Z' }),
    ]);
    expect(entry?.movedBytes).toBe(GIB);
    const admin = (result: string) => groupHistory([record({ result })])[0]?.kind;
    expect(['done', 'partial', 'nothing', 'emptied'].map(admin)).toEqual([
      'freed',
      'partiallyFreed',
      'nothing',
      'freed',
    ]);
    expect(entry?.kind).toBe('partial');
  });
});

describe('describeRuns', () => {
  it('suma por destino, sin las simulaciones ni lo que se quedó', () => {
    const [row] = describeRuns([
      run([
        record({ time: '2026-12-02T10:03:00Z' }),
        record({ time: '2026-12-02T10:02:00Z', result: 'skipped:in_use' }),
        record({ rule: 'x', action: 'permanent_delete', result: 'freed', size: 2 * GIB }),
        record({ rule: 'y', action: 'command', result: 'command_ran', path: '', size: 0 }),
        record({ rule: 'z', dry_run: true, result: 'dry_run', size: 9 * GIB }),
      ]),
    ]);
    expect(row).toMatchObject({
      recycledBytes: GIB,
      permanentBytes: 2 * GIB,
      toolBytes: 0,
      left: 1,
      dryRun: false,
      restorable: true,
    });
    const [dry] = describeRuns([run([record({ dry_run: true, result: 'dry_run' })])]);
    expect(dry).toMatchObject({ dryRun: true, recycledBytes: 0, restorable: false });
  });

  it('si la Papelera de ese disco se vació después, ya no hay nada que restaurar', () => {
    const restorable = (...runs: OplogRun[]) => describeRuns(runs).map((r) => r.restorable);
    const clean = run([record({})]);
    expect(restorable(run([emptyBin()]), clean)).toEqual([false, false]);
    // En la misma limpieza, los registros van del más nuevo al más viejo.
    expect(restorable(run([emptyBin(), record({})]))).toEqual([false]);
    expect(restorable(run([record({}), emptyBin()]))).toEqual([true]);
    // Vaciar la de D no toca lo de C; antes de la 0.4 se vaciaban todas a la vez.
    expect(restorable(run([emptyBin({ path: 'D:\\' })]), clean)).toEqual([false, true]);
    expect(restorable(run([emptyBin({ path: '' })]), clean)).toEqual([false, false]);
    // Un vaciado que falló no cuenta.
    expect(restorable(run([emptyBin({ result: 'failed' })]), clean)).toEqual([false, true]);
  });
});

describe('reasonOf', () => {
  // Los nombres son los que escribe el motor: `SkipReason`, `RejectReason`, `CommandNotRun`.
  it.each([
    ['skipped', 'Vanished InUse Cloud ReparseComponent ReparseItem IdentityChanged'],
    ['skipped', 'OtherVolume PathChanged RootUnavailable ContentChanged KeptCopyMissing'],
    ['skipped', 'OpenFailed(5) OpenFailed(1231)'],
    ['rejected', 'Protected InvalidPath OutsideRoot RemovableVolume UnknownVolume NetworkVolume'],
    ['rejected', 'VolumeChanged UnknownRule NotFileRule NotExecutable PermanentNotAllowed'],
    ['rejected', 'PermanentNotConfirmed'],
    ['failed', 'win32=5 win32=32 win32=1117'],
  ])('%s: %s tiene motivo', (result, details) => {
    for (const detail of details.split(' ')) {
      expect(reasonOf(result, detail), detail).not.toBeNull();
    }
  });

  it('una herramienta que no se lanzó siempre dice por qué', () => {
    for (const why of [
      'hash_changed',
      'not_verified',
      'manual_approval_not_allowed',
      'guide',
      'blocked',
      'error',
      'no_runner',
      'tool_in_use',
      'cancelled',
      'excluded_inside',
      'protected_inside',
    ]) {
      expect(reasonOf(`command_not_run:${why}`, null), why).not.toBeNull();
    }
    expect(reasonOf('failed', 'win32=32')).toBe('history.reason.inUse');
    // Un disco lleno o que ya no está tiene su propio motivo, no «Windows devolvió un error».
    expect(reasonOf('failed', 'win32=112')).toBe('history.reason.diskFull');
    expect(reasonOf('failed', 'win32=21')).toBe('history.reason.driveGone');
    expect(reasonOf('failed', 'win32=1167')).toBe('history.reason.driveGone');
    expect(reasonOf('failed', 'win32=87')).toBe('history.reason.windowsError');
  });
});

describe('HistoryScreen (REQ-025)', () => {
  it('una fila por limpieza: qué, a dónde fue y qué se quedó, sin ids ni códigos crudos', async () => {
    await setup([
      run([
        record({}),
        record({ result: 'skipped:in_use', time: '2026-12-02T09:59:00Z' }),
        record({ rule: 'temp-usuario', size: 2 * GIB, time: '2026-12-02T09:58:00Z' }),
      ]),
    ]);
    const [row, ...others] = await rows();
    expect(others).toHaveLength(0);
    const text = row!.textContent ?? '';
    expect(text).toMatch(/Caché de npm y /);
    expect(text).toContain('3 GB a la Papelera');
    expect(text).toContain('1 elemento no se limpió');
    expect(text).not.toMatch(/cache-npm|temp-usuario|skipped|moved_to_recycle_bin|in_use/);
  });

  it('lo anterior a la 0.4 va por días, sin hora', async () => {
    await setup([run([record({})], { id: '2026-12-02', day: true })]);
    const when = (await rows())[0]!.querySelector('.history-when')!.textContent!;
    expect(when).toContain('2 dic 2026');
    expect(when).not.toContain(':');
  });

  it('las limpiezas van antes que la evolución, y solo las del disco elegido', async () => {
    const { letters } = await setup([run([record({})])], { drive: true });
    expect(
      await screen.findByRole('heading', { level: 1, name: /Historial de .*\(C:\)/ }),
    ).toBeTruthy();
    await screen.findByRole('heading', { name: 'Cuánto se ha llenado' });
    expect(screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)).toEqual([
      'Limpiezas',
      'Cuánto se ha llenado',
    ]);
    expect(letters).toEqual(['C']);
  });

  it('despliega los elementos con su ruta y el motivo traducido', async () => {
    const { user } = await setup([
      run(
        [
          record({ path: 'C:\\Users\\user\\npm\\a' }),
          record({
            path: 'C:\\Users\\user\\npm\\b',
            result: 'skipped:in_use',
            time: '2026-12-02T09:59:00Z',
          }),
        ],
        { omitted: 12 },
      ),
    ]);
    await user.click(await screen.findByRole('button', { name: /Ver elementos/ }));
    expect(screen.getByText('C:\\Users\\user\\npm\\a')).toBeTruthy();
    expect(screen.getByText(/Omitido \(otro programa lo estaba usando\)/)).toBeTruthy();
    expect(screen.getByText(/ruta original/i)).toBeTruthy();
    // Lo que el motor dejó fuera se dice: la lista no parece entera.
    expect(screen.getByText(/12 elementos más/)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: /Ocultar elementos/ }));
    expect(screen.queryByText('C:\\Users\\user\\npm\\a')).toBeNull();
  });

  it('distingue Papelera, borrado para siempre y herramienta propia', async () => {
    await setup([
      run([record({ action: 'permanent_delete', result: 'freed' })]),
      run([record({ rule: 'docker-prune', action: 'command', result: 'command_ran', size: 0 })]),
      run([record({})]),
    ]);
    const text = (await rows()).map((row) => row.textContent);
    expect(text[0]).toContain('1 GB borrados para siempre');
    expect(text[1]).toContain('limpiado por la propia herramienta');
    expect(text[2]).toContain('1 GB a la Papelera');
  });

  it('«Abrir la Papelera» sale solo donde aún puede haber algo, y no manda nada', async () => {
    const { user, mock } = await setup([
      run([record({})]),
      run([emptyBin()]),
      run([record({ time: '2026-11-02T10:00:00Z' })]),
    ]);
    const buttons = await screen.findAllByRole('button', { name: /Abrir la Papelera/ });
    expect(buttons).toHaveLength(1);
    expect((await rows())[0]!.contains(buttons[0]!)).toBe(true);
    await user.click(buttons[0]!);
    expect(mock.controls.calls().find((c) => c.command === 'open_recycle_bin')?.args).toEqual({});
  });

  it('con la Papelera del disco vacía no se ofrece abrirla', async () => {
    await setup([run([record({})])], { drive: true, bin: { bytes: 0, items: 0 } });
    await rows();
    expect(screen.queryByRole('button', { name: /Abrir la Papelera/ })).toBeNull();
  });

  it('las más antiguas se añaden debajo de las que ya se ven', async () => {
    const many = Array.from({ length: 23 }, (_, n) => run([record({ size: GIB })], { id: `${n}` }));
    const { user } = await setup(many);
    expect(await rows()).toHaveLength(20);
    await user.click(screen.getByRole('button', { name: 'Ver más antiguas (3)' }));
    await waitFor(async () => expect(await rows()).toHaveLength(23));
    expect(screen.queryByRole('button', { name: /Ver más antiguas/ })).toBeNull();
  });

  it('en inglés usa los textos de ese idioma', async () => {
    await setup([run([record({})])], { language: 'en' });
    const text = (await rows())[0]!.textContent;
    expect(text).toContain('npm cache');
    expect(text).toContain('1 GB to the Recycle Bin');
  });

  it('sin registros, explica qué verá el usuario', async () => {
    await setup([]);
    expect(await screen.findByText('Todavía no has limpiado nada')).toBeTruthy();
    expect(screen.getByText(/aparecerá aquí con la fecha/)).toBeTruthy();
  });

  it('si el registro no se puede leer, avisa', async () => {
    const mock = createMockIpc();
    const api: IpcApi = { ...mock.api, getOplog: () => Promise.reject(new Error('x')) };
    render(
      <I18nProvider initial="es">
        <HistoryScreen api={api} scanId={null} />
      </I18nProvider>,
    );
    expect(await screen.findByText('No se pudo leer el historial.')).toBeTruthy();
  });

  it('exportar llama a export_oplog sin argumentos y dice cuántas líneas', async () => {
    const { user, mock } = await setup([run([record({})])]);
    await user.click(await screen.findByRole('button', { name: /Exportar registro/ }));
    expect(await screen.findByText(/Registro exportado: 25 líneas/)).toBeTruthy();
    expect(mock.controls.calls().find((c) => c.command === 'export_oplog')?.args).toEqual({});
  });
});

describe('Historial con gráficos (0.4.2)', () => {
  const mixed = () =>
    run([
      record({ rule: 'a', path: 'C:\\a1', size: 10 }),
      record({ rule: 'b', path: 'C:\\b1', size: 500, action: 'command', result: 'command_ran' }),
      record({ rule: 'a', path: 'C:\\a2', size: 90 }),
      record({ rule: 'a', path: 'C:\\a3', size: 40, result: 'skipped:in_use' }),
      record({ rule: 'c', path: 'C:\\c1', size: 900, result: 'skipped:in_use' }),
      record({ rule: 'note', action: 'note', path: null, size: 0, result: 'algo' }),
    ]);

  it('junta cada regla en una barra, de mayor a menor, y aparta lo que no se limpió', () => {
    const { done, left, maxBytes } = summarizeRun(describeRuns([mixed()])[0]!);
    expect(done.map((g) => [g.entry.ruleId, g.doneBytes, g.leftBytes])).toEqual([
      ['b', 500, 0],
      ['a', 100, 40],
    ]);
    expect(done[1]!.items.map((i) => i.size)).toEqual([90, 40, 10]);
    expect(left.map((g) => [g.entry.ruleId, g.leftBytes, g.reasons])).toEqual([
      ['c', 900, ['history.reason.inUse']],
    ]);
    expect(maxBytes).toBe(900);
  });

  it('las columnas van de la más antigua a la más nueva y no mezclan Papelera con liberado', () => {
    const columns = runColumns(
      describeRuns([
        run([emptyBin({ size: 100 })]),
        run([
          record({ size: 100 }),
          record({ action: 'permanent_delete', result: 'freed', size: 7 }),
        ]),
        run([record({ size: 3, dry_run: true, result: 'dry_run' })]),
      ]),
    );
    expect(columns.map((c) => [c.freed, c.recycled])).toEqual([
      [7, 100],
      [100, 0],
    ]);
  });

  it('una cantidad minúscula se ve, y nada es nada', () => {
    expect([share(0, 100), share(1, 1e9), share(50, 100), share(5, 0)]).toEqual([0, 0.5, 50, 0]);
  });

  it('pulsar una columna abre esa limpieza y solo esa', async () => {
    const { user } = await setup([
      run([record({ path: 'C:\\nueva' })]),
      run([record({ path: 'C:\\vieja', time: '2026-12-01T10:00:00Z' })]),
    ]);
    const [older, newer] = within(await screen.findByRole('figure')).getAllByRole('button');
    await user.click(older!);
    expect(screen.getByText('C:\\vieja')).toBeTruthy();
    expect(screen.queryByText('C:\\nueva')).toBeNull();
    await user.click(newer!);
    expect(screen.getByText('C:\\nueva')).toBeTruthy();
    expect(screen.queryByText('C:\\vieja')).toBeNull();
    expect(newer!.getAttribute('aria-pressed')).toBe('true');
  });

  it('el nombre de lo limpiado sale sin ningún análisis abierto', async () => {
    await setup([run([record({ rule: 'regla-sin-analisis' })])]);
    const text = (await rows())[0]!.textContent;
    expect(text).toContain('Caché de uv');
    expect(text).not.toContain('Otra limpieza');
  });
});

describe('cifras medidas, no estimadas', () => {
  const tool = (fields: Partial<OplogRecord>) =>
    record({ action: 'command', result: 'command_ran:ok', size: 10 * GIB, ...fields });

  it('de una herramienta cuenta lo que ganó el disco', () => {
    const [done] = describeRuns([run([tool({ detail: 'exit=0 | disk_freed=1073741824' })])]);
    expect(done!.toolBytes).toBe(GIB);
    expect(runColumns([done!])[0]!.freed).toBe(GIB);
  });

  it('una herramienta parada que ya había liberado espacio sale como limpiada en parte', () => {
    const stopped = { result: 'command_not_run:cancelled' };
    const [some, none] = describeRuns([
      run([tool({ ...stopped, detail: 'disk_freed=2147483648' })]),
      run([tool({ ...stopped, detail: 'disk_freed=4096' })]),
    ]);
    const { done, left } = summarizeRun(some!);
    expect(left).toEqual([]);
    expect(done[0]!.doneBytes).toBe(2 * GIB);
    expect(done[0]!.reasons).toEqual(['cleanup.results.notRun.cancelled']);
    expect(runColumns([some!])[0]!.freed).toBe(2 * GIB);
    // Por debajo del umbral es ruido de otros programas.
    expect(summarizeRun(none!).done).toEqual([]);
  });

  it('lo enviado a la Papelera conserva su tamaño aunque el disco no ganara nada', () => {
    const [sent] = describeRuns([run([record({ size: GIB, detail: 'disk_freed=0' })])]);
    expect(sent!.recycledBytes).toBe(GIB);
  });

  it('una carpeta limpiada en parte dice cuántos elementos se quedaron', () => {
    const [part] = describeRuns([
      run([
        record({
          result: 'contents_moved_to_recycle_bin',
          size: GIB,
          detail: 'recycled=4 failed=2',
        }),
      ]),
    ]);
    expect(summarizeRun(part!).done[0]!.stayed).toBe(2);
  });
});

describe('eje del gráfico de limpiezas', () => {
  it.each([
    [2.2 * GIB, [0, GIB, 2 * GIB, 3 * GIB]],
    [GIB, [0, 0.5 * GIB, GIB]],
    [700, [0, 500, 1000]],
    [0, [0]],
  ])('%d se lee con marcas redondas que lo cubren', (max, ticks) => {
    expect(niceTicks(max)).toEqual(ticks);
  });

  it('nunca pasa de cuatro tramos ni deja una columna fuera', () => {
    for (let max = 1; max < 1024 ** 4; max *= 1.37) {
      const ticks = niceTicks(max);
      expect(ticks.at(-1)!).toBeGreaterThanOrEqual(max * 0.999);
      expect(ticks.length).toBeLessThanOrEqual(5);
      expect(ticks.length).toBeGreaterThanOrEqual(2);
    }
  });
});
