import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';

import { I18nProvider } from '../../i18n';
import { formatDateTime } from '../../i18n/format';
import { createMockIpc, type MockIpc } from '../../ipc/mock';
import type { ScheduledInput, TaskResultDto } from '../../ipc/types';
import { startedState } from './LastResult';
import { SchedulePanel } from './SchedulePanel';
import { GIB, nextRun } from './model';

afterEach(() => window.localStorage.clear());

async function setup(options: { scan?: boolean } = {}) {
  const mock = createMockIpc();
  let scanId: number | null = null;
  if (options.scan !== false) scanId = (await mock.api.startScan('C')).scan_id;
  render(
    <I18nProvider initial="es">
      <SchedulePanel api={mock.api} drive="C" scanId={scanId} />
    </I18nProvider>,
  );
  return { mock, user: userEvent.setup() };
}

const calls = (mock: MockIpc, command: string) =>
  mock.controls.calls().filter((c) => c.command === command);

const RESULT: TaskResultDto = {
  task_id: 'tarea-1',
  started_utc: '2026-12-01T15:00:00Z',
  mode: 'clean',
  outcome: 'cleaned',
  reason: null,
  found_bytes: 5 * GIB,
  moved_to_recycle_bin_bytes: 3 * GIB,
  items_total: 4,
  items_done: 3,
  items_skipped: 1,
  rules: [{ rule_id: 'temp-usuario', bytes: 3 * GIB }],
  braked: [{ rule_id: 'cache-npm', planned_bytes: 2 * GIB, reference_bytes: 100 * 1024 ** 2 }],
  warnings: ['<b>aviso</b> \u202Eoculto'],
  log_ref: null,
  lock_was_abandoned: false,
  seen: true,
};

async function openNew(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole('button', { name: 'Nueva tarea' }));
}

describe('crear la tarea', () => {
  it('con valores por defecto deja «solo escanear y avisar» y el freno activo 3x y 1 GB', async () => {
    const { mock, user } = await setup();
    await openNew(user);
    expect(
      (screen.getByRole('radio', { name: 'Solo analizar y avisar' }) as HTMLInputElement).checked,
    ).toBe(true);
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(calls(mock, 'create_scheduled')).toHaveLength(1));
    const input = calls(mock, 'create_scheduled')[0]?.args.input as ScheduledInput;
    expect(input.mode).toBe('scan_only');
    expect(input.drive).toBe('C');
    expect(input.rules).toEqual([]);
    expect(input.brake).toEqual({ enabled: true, factor: 3, min_bytes: GIB, runs: 5 });
    expect(input.schedule).toEqual({ kind: 'daily', hour: 12, minute: 0 });
    expect(
      await screen.findByText(/Solo analizar y avisar/, { selector: 'h2 *, h2' }),
    ).toBeTruthy();
  });

  it('con Enter en la hora guarda lo escrito aunque falten los dos puntos', async () => {
    const { mock, user } = await setup();
    await openNew(user);
    const time = screen.getByRole('textbox', { name: /^Hora/ });
    await user.clear(time);
    await user.type(time, '830{Enter}');
    await waitFor(() => expect(calls(mock, 'create_scheduled')).toHaveLength(1));
    const input = calls(mock, 'create_scheduled')[0]?.args.input as ScheduledInput;
    expect(input.schedule).toEqual({ kind: 'daily', hour: 8, minute: 30 });
  });

  it('la lista de reglas solo ofrece reglas seguras y muestra la verificación de las command', async () => {
    const { user } = await setup();
    await openNew(user);
    const group = screen.getByRole('group', { name: /Qué puede limpiar/ });
    expect(
      await within(group).findByRole('checkbox', { name: /Archivos temporales|Temporales/ }),
    ).toBeTruthy();
    const npm = within(group).getByRole('checkbox', { name: /Caché de npm/ });
    expect(npm.closest('label')?.textContent).toContain('herramienta verificada');
    expect(within(group).getAllByRole('checkbox')).toHaveLength(2);
    expect(within(group).queryByRole('checkbox', { name: /Windows Update/ })).toBeNull();
    expect(within(group).queryByRole('checkbox', { name: /hibernación/ })).toBeNull();
  });

  it('en modo limpiar envía las reglas elegidas con su tamaño de la vista previa', async () => {
    const { mock, user } = await setup();
    await openNew(user);
    await user.click(screen.getByRole('radio', { name: 'Limpiar' }));
    await user.click(
      await screen.findByRole('checkbox', { name: /Archivos temporales|Temporales/ }),
    );
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(calls(mock, 'create_scheduled')).toHaveLength(1));
    const input = calls(mock, 'create_scheduled')[0]?.args.input as ScheduledInput;
    expect(input.mode).toBe('clean');
    expect(input.rules).toEqual(['temp-usuario']);
    expect(input.preview_bytes).toEqual({ 'temp-usuario': 3 * GIB });
    // Lo aprobado es la vista previa de las reglas elegidas, por su id; nunca rutas.
    const previews = calls(mock, 'build_preview');
    const last = previews[previews.length - 1];
    expect(input.plan_id).toBeTruthy();
    expect(JSON.stringify(input)).not.toContain('\\\\');
    expect(last?.args.candidateIds).toHaveLength(1);
    expect(
      await screen.findByText(/Solo limpia lo aprobado al guardarla: 1 elemento,/),
    ).toBeTruthy();
  });

  it('cancelar la ventana de Windows al guardar una tarea que limpia deja el formulario abierto, sin error', async () => {
    const { mock, user } = await setup();
    await openNew(user);
    await user.click(screen.getByRole('radio', { name: 'Limpiar' }));
    await user.click(
      await screen.findByRole('checkbox', { name: /Archivos temporales|Temporales/ }),
    );
    mock.controls.setDialogAnswer('cancel');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(calls(mock, 'create_scheduled')).toHaveLength(1));
    await waitFor(() =>
      expect((screen.getByRole('button', { name: 'Guardar' }) as HTMLButtonElement).disabled).toBe(
        false,
      ),
    );
    expect(screen.queryByRole('alert')).toBeNull();
    expect((screen.getByRole('radio', { name: 'Limpiar' }) as HTMLInputElement).checked).toBe(true);
  });

  it('una tarea «Limpiar» sin lo aprobado avisa que no limpiará y pide analizar para guardarla', async () => {
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('C');
    const page = await mock.api.getRecommendations(scan_id, 0, 50);
    const ids = page.items.filter((c) => c.rule_id === 'temp-usuario').map((c) => c.id);
    const preview = await mock.api.buildPreview(scan_id, ids);
    await mock.api.createScheduled({
      drive: 'C',
      mode: 'clean',
      rules: ['temp-usuario'],
      plan_id: preview.plan_id,
      schedule: { kind: 'daily', hour: 9, minute: 30 },
    });
    // Como la dejó una versión anterior: modo «Limpiar» sin conjunto aprobado.
    const api = {
      ...mock.api,
      listScheduled: async () =>
        (await mock.api.listScheduled()).map((task) => ({ ...task, approval: null })),
    };
    render(
      <I18nProvider initial="es">
        <SchedulePanel api={api} drive="C" scanId={null} />
      </I18nProvider>,
    );
    const user = userEvent.setup();
    expect(
      await screen.findByText(/se creó con una versión anterior y no limpiará nada/),
    ).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Editar' }));
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    expect(await screen.findByText(/analiza el disco primero/)).toBeTruthy();
    expect(calls(mock, 'update_scheduled')).toHaveLength(0);
  });

  it('limpiar sin reglas no envía nada y lo explica', async () => {
    const { mock, user } = await setup();
    await openNew(user);
    await user.click(screen.getByRole('radio', { name: 'Limpiar' }));
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    expect(await screen.findByText('Para limpiar elige al menos una opción.')).toBeTruthy();
    expect(calls(mock, 'create_scheduled')).toHaveLength(0);
  });

  it('el freno se puede cambiar y desactivar', async () => {
    const { mock, user } = await setup({ scan: false });
    await openNew(user);
    const factor = screen.getByLabelText('Veces lo habitual');
    await user.clear(factor);
    await user.type(factor, '5');
    const min = screen.getByLabelText('Mínimo en GB');
    await user.clear(min);
    await user.type(min, '0,5');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(calls(mock, 'create_scheduled')).toHaveLength(1));
    expect((calls(mock, 'create_scheduled')[0]?.args.input as ScheduledInput).brake).toEqual({
      enabled: true,
      factor: 5,
      min_bytes: GIB / 2,
      runs: 5,
    });

    await openNew(user);
    await user.click(screen.getByRole('checkbox', { name: /Saltar una limpieza/ }));
    expect(screen.queryByLabelText('Veces lo habitual')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(calls(mock, 'create_scheduled')).toHaveLength(2));
    expect((calls(mock, 'create_scheduled')[1]?.args.input as ScheduledInput).brake?.enabled).toBe(
      false,
    );
  });

  it('valores del freno fuera de rango no se envían', async () => {
    const { mock, user } = await setup({ scan: false });
    await openNew(user);
    const factor = screen.getByLabelText('Veces lo habitual');
    await user.clear(factor);
    await user.type(factor, '0');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    expect(await screen.findByText(/entero de 1 a 1000/)).toBeTruthy();
    expect(calls(mock, 'create_scheduled')).toHaveLength(0);
  });

  it('semanal sin días no se envía; con días lo hace en orden de semana', async () => {
    const { mock, user } = await setup({ scan: false });
    await openNew(user);
    await user.click(screen.getByRole('radio', { name: 'Días elegidos' }));
    await user.click(screen.getByRole('checkbox', { name: 'lunes' }));
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    expect(await screen.findByText('Elige al menos un día.')).toBeTruthy();
    await user.click(screen.getByRole('checkbox', { name: 'viernes' }));
    await user.click(screen.getByRole('checkbox', { name: 'martes' }));
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(calls(mock, 'create_scheduled')).toHaveLength(1));
    expect((calls(mock, 'create_scheduled')[0]?.args.input as ScheduledInput).schedule).toEqual({
      kind: 'weekly',
      days: ['tuesday', 'friday'],
      hour: 12,
      minute: 0,
    });
  });

  it('muestra el error del backend al guardar', async () => {
    const { mock, user } = await setup({ scan: false });
    mock.controls.failNext('create_scheduled', 'Failed', 'el Programador no respondió');
    await openNew(user);
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    expect((await screen.findByRole('alert')).textContent).toContain('el Programador no respondió');
  });
});

describe('cambiar y borrar', () => {
  it('editar llama a update_scheduled con la tarea y los valores nuevos', async () => {
    const { mock, user } = await setup({ scan: false });
    await openNew(user);
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await user.click(await screen.findByRole('button', { name: 'Editar' }));
    await user.click(screen.getByRole('radio', { name: 'Días elegidos' }));
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(calls(mock, 'update_scheduled')).toHaveLength(1));
    const call = calls(mock, 'update_scheduled')[0];
    expect(call?.args.taskId).toBe('tarea-1');
    expect((call?.args.input as ScheduledInput).schedule.kind).toBe('weekly');
    expect(await screen.findByText(/lunes 12:00/)).toBeTruthy();
  });

  it('borrar pide confirmación y solo entonces llama a delete_scheduled', async () => {
    const { mock, user } = await setup({ scan: false });
    await openNew(user);
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await user.click(await screen.findByRole('button', { name: 'Borrar' }));
    const dialog = screen.getByRole('dialog', { name: 'Borrar la tarea programada' });
    expect(within(dialog).getByRole('button', { name: 'Sí, borrar' }).className).toBe('btn-danger');
    expect(calls(mock, 'delete_scheduled')).toHaveLength(0);
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(calls(mock, 'delete_scheduled')).toHaveLength(0);
    await user.click(screen.getByRole('button', { name: 'Borrar' }));
    await user.click(screen.getByRole('button', { name: 'Sí, borrar' }));
    await waitFor(() => expect(calls(mock, 'delete_scheduled')).toHaveLength(1));
    expect(calls(mock, 'delete_scheduled')[0]?.args.taskId).toBe('tarea-1');
    expect(await screen.findByText('Todavía no hay ninguna tarea programada.')).toBeTruthy();
  });
});

describe('versión portable', () => {
  it('explica que la programación no está disponible y no ofrece crear', async () => {
    const mock = createMockIpc();
    mock.controls.setPortable(true);
    render(
      <I18nProvider initial="es">
        <SchedulePanel api={mock.api} drive="C" scanId={null} />
      </I18nProvider>,
    );
    expect(await screen.findByText(/necesita la versión instalada/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Nueva tarea' })).toBeNull();
  });
});

describe('resultado de la última ejecución', () => {
  async function withResult(result: TaskResultDto | null) {
    const mock = createMockIpc();
    await mock.api.createScheduled({
      drive: 'C',
      schedule: { kind: 'daily', hour: 9, minute: 30 },
    });
    if (result !== null) mock.controls.setScheduledResult('tarea-1', result);
    render(
      <I18nProvider initial="es">
        <SchedulePanel api={mock.api} drive="C" scanId={null} />
      </I18nProvider>,
    );
    return { mock, user: userEvent.setup() };
  }

  it('al abrir muestra el aviso con el resumen y se puede cerrar', async () => {
    const { user } = await withResult(RESULT);
    const banner = await screen.findByRole('status');
    expect(banner.textContent).toContain('Última ejecución programada:');
    expect(banner.textContent).toContain('Limpieza hecha');
    expect(banner.textContent).toContain('Hechos: 3 de 4');
    await user.click(within(banner).getByRole('button', { name: 'Cerrar aviso' }));
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('detalla reglas, reglas frenadas y avisos, y pinta el texto no confiable literal', async () => {
    await withResult(RESULT);
    expect(await screen.findByRole('heading', { name: 'Frenadas' })).toBeTruthy();
    expect(screen.getByText(/iba a mover 2 GB; lo habitual es 100 MB/)).toBeTruthy();
    const warning = screen.getByRole('heading', { name: 'Avisos' }).nextElementSibling;
    expect(warning?.textContent).toContain('<b>aviso</b>');
    expect(warning?.querySelector('b')).toBeNull();
  });

  it('un fallo se anuncia como alerta con su motivo', async () => {
    await withResult({
      ...RESULT,
      outcome: 'failed',
      reason: 'el Programador devolvió 0x80070005',
      moved_to_recycle_bin_bytes: 0,
      braked: [],
      warnings: [],
      rules: [],
    });
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('Falló');
    expect(screen.getByText(/0x80070005/)).toBeTruthy();
  });

  it('un escaneo muestra lo que se podría liberar', async () => {
    await withResult({
      ...RESULT,
      mode: 'scan_only',
      outcome: 'scanned',
      braked: [],
      warnings: [],
    });
    expect((await screen.findAllByText(/5 GB se podrían liberar/)).length).toBeGreaterThan(0);
  });

  it('sin ejecuciones lo dice y no hay aviso', async () => {
    await withResult(null);
    expect(await screen.findByText('Todavía no se ha ejecutado.')).toBeTruthy();
    expect(screen.queryByRole('status')).toBeNull();
  });
});

describe('próxima ejecución', () => {
  it('diaria: hoy si falta la hora, mañana si ya pasó', () => {
    const now = new Date(2026, 11, 2, 10, 0);
    expect(nextRun({ kind: 'daily', hour: 12, minute: 0 }, now)).toEqual(
      new Date(2026, 11, 2, 12, 0),
    );
    expect(nextRun({ kind: 'daily', hour: 8, minute: 0 }, now)).toEqual(
      new Date(2026, 11, 3, 8, 0),
    );
  });

  it('semanal: el primer día elegido que viene', () => {
    const now = new Date(2026, 11, 2, 10, 0); // miércoles
    expect(
      nextRun({ kind: 'weekly', days: ['friday', 'monday'], hour: 8, minute: 0 }, now),
    ).toEqual(new Date(2026, 11, 4, 8, 0));
  });
});

describe('resultado sin ver y próxima ejecución', () => {
  async function open(seen: boolean) {
    const mock = createMockIpc();
    await mock.api.createScheduled({
      drive: 'C',
      schedule: { kind: 'daily', hour: 9, minute: 30 },
    });
    mock.controls.setScheduledResult('tarea-1', RESULT);
    const api = {
      ...mock.api,
      getScheduledResult: async (id: string) => {
        const found = await mock.api.getScheduledResult(id);
        return found === null ? null : { ...found, seen };
      },
    };
    render(
      <I18nProvider initial="es">
        <SchedulePanel api={api} drive="C" scanId={null} />
      </I18nProvider>,
    );
    return mock;
  }

  it('un resultado sin ver lleva su distintivo y se marca como visto una sola vez', async () => {
    const mock = await open(false);
    expect((await screen.findAllByText('Sin ver')).length).toBeGreaterThanOrEqual(1);
    await waitFor(() =>
      expect(
        mock.controls.calls().filter((c) => c.command === 'mark_scheduled_result_seen'),
      ).toHaveLength(1),
    );
  });

  it('un resultado ya visto no lleva distintivo ni vuelve a marcarse', async () => {
    const mock = await open(true);
    await screen.findAllByText(/Limpieza hecha/);
    expect(screen.queryByText('Sin ver')).toBeNull();
    expect(mock.controls.calls().some((c) => c.command === 'mark_scheduled_result_seen')).toBe(
      false,
    );
  });

  it('la próxima ejecución sale del next_run del backend, en hora local', async () => {
    const mock = createMockIpc();
    await mock.api.createScheduled({
      drive: 'C',
      schedule: { kind: 'daily', hour: 9, minute: 30 },
    });
    const nextRunUtc = '2030-05-06T12:00:00Z';
    const api = {
      ...mock.api,
      listScheduled: async () =>
        (await mock.api.listScheduled()).map((task) => ({ ...task, next_run: nextRunUtc })),
    };
    render(
      <I18nProvider initial="es">
        <SchedulePanel api={api} drive="C" scanId={null} />
      </I18nProvider>,
    );
    const shown = formatDateTime(new Date(nextRunUtc), 'es');
    expect(await screen.findByText(new RegExp(`Próxima ejecución: ${shown}`))).toBeTruthy();
  });
});

describe('the task keeps its drive (REQ-035)', () => {
  it('editing a D: task with C: selected saves D and shows the drive', async () => {
    const mock = createMockIpc();
    await mock.api.createScheduled({
      drive: 'D',
      schedule: { kind: 'daily', hour: 9, minute: 30 },
    });
    render(
      <I18nProvider initial="es">
        <SchedulePanel api={mock.api} drive="C" scanId={null} />
      </I18nProvider>,
    );
    const user = userEvent.setup();
    await user.click(await screen.findByRole('button', { name: 'Editar' }));
    expect(screen.getByText(/^Disco/).textContent).toContain('D:');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(calls(mock, 'update_scheduled')).toHaveLength(1));
    expect((calls(mock, 'update_scheduled')[0]?.args.input as ScheduledInput).drive).toBe('D');
  });

  it('a clean D: task does not approve what was found on C:', async () => {
    const mock = createMockIpc();
    await mock.api.createScheduled({
      drive: 'D',
      schedule: { kind: 'daily', hour: 9, minute: 30 },
    });
    const { scan_id } = await mock.api.startScan('C');
    render(
      <I18nProvider initial="es">
        <SchedulePanel api={mock.api} drive="C" scanId={scan_id} />
      </I18nProvider>,
    );
    const user = userEvent.setup();
    await user.click(await screen.findByRole('button', { name: 'Editar' }));
    await user.click(screen.getByRole('radio', { name: 'Limpiar' }));
    await user.click(
      await screen.findByRole('checkbox', { name: /Archivos temporales|Temporales/ }),
    );
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    expect(await screen.findByText(/analiza el disco primero/)).toBeTruthy();
    expect(calls(mock, 'update_scheduled')).toHaveLength(0);
  });
});

describe('every candidate of the scan is read (REQ-036)', () => {
  it('offers a safe rule that only shows up after the first 200 candidates', async () => {
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('C');
    const base = await mock.api.getRecommendations(scan_id, 0, 200);
    const sample = base.items.find((c) => c.rule_id === 'temp-usuario');
    if (sample === undefined) throw new Error('the mock has no temp-usuario candidate');
    const many = [
      ...Array.from({ length: 200 }, (_, i) => ({
        ...sample,
        id: 1000 + i,
        rule_id: 'big-review',
        risk: 'revisar' as const,
      })),
      { ...sample, id: 2000 },
    ];
    const api = {
      ...mock.api,
      getRecommendations: async (_: number, offset: number, limit: number) => ({
        ...base,
        items: many.slice(offset, offset + limit),
        total: many.length,
      }),
    };
    render(
      <I18nProvider initial="es">
        <SchedulePanel api={api} drive="C" scanId={scan_id} />
      </I18nProvider>,
    );
    await openNew(userEvent.setup());
    expect(
      await screen.findByRole('checkbox', { name: /Archivos temporales|Temporales/ }),
    ).toBeTruthy();
  });
});

describe('a started result (REQ-022)', () => {
  const NOW = Date.parse('2026-12-01T15:00:00Z');
  const ago = (minutes: number) => new Date(NOW - minutes * 60_000).toISOString();

  it('is running for less than two hours and interrupted after that', () => {
    expect(startedState(ago(0), NOW)).toBe('running');
    expect(startedState(ago(119), NOW)).toBe('running');
    expect(startedState(ago(120), NOW)).toBe('interrupted');
    expect(startedState(ago(5000), NOW)).toBe('interrupted');
    expect(startedState('not a date', NOW)).toBe('interrupted');
  });

  it.each([
    ['En curso', 5],
    ['Interrumpida', 300],
  ])('is shown as «%s» and never marked as seen', async (label, minutes) => {
    const mock = createMockIpc();
    await mock.api.createScheduled({
      drive: 'C',
      schedule: { kind: 'daily', hour: 9, minute: 30 },
    });
    mock.controls.setScheduledResult('tarea-1', {
      ...RESULT,
      outcome: 'started',
      started_utc: new Date(Date.now() - minutes * 60_000).toISOString(),
      rules: [],
      braked: [],
      warnings: [],
    });
    render(
      <I18nProvider initial="es">
        <SchedulePanel api={mock.api} drive="C" scanId={null} />
      </I18nProvider>,
    );
    expect((await screen.findAllByText(new RegExp(label))).length).toBeGreaterThan(0);
    expect(calls(mock, 'mark_scheduled_result_seen')).toHaveLength(0);
  });
});

describe('focus in the task flows (REQ-045)', () => {
  it('goes to the form title on open and back to the button on cancel and save', async () => {
    const { user } = await setup({ scan: false });
    await openNew(user);
    expect(document.activeElement).toBe(
      screen.getByRole('heading', { name: 'Nueva tarea programada' }),
    );
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Nueva tarea' }));
    await openNew(user);
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Nueva tarea' })),
    );
    await user.click(screen.getByRole('button', { name: 'Editar' }));
    expect(document.activeElement).toBe(screen.getByRole('heading', { name: /Editar/ }));
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Editar' }));
  });

  it('goes to the page title after deleting a task', async () => {
    const { user } = await setup({ scan: false });
    await openNew(user);
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await user.click(await screen.findByRole('button', { name: 'Borrar' }));
    const dialog = screen.getByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Sí, borrar' }));
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 })),
    );
  });
});
