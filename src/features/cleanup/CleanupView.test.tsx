import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import { createMockIpc, type MockOptions } from '../../ipc/mock';
import { IpcError } from '../../ipc/types';
import type { CandidateDto, CleanReportDto, IpcApi, PreviewDto } from '../../ipc/types';
import { CleanupView } from './CleanupView';
import { ResultsPanel } from './ResultsPanel';
import type { CleanupCandidate } from './cleanup-model';

const GIB = 1024 ** 3;

async function setup(overrides: Partial<IpcApi> = {}, options: MockOptions = {}) {
  const mock = createMockIpc(options);
  const { scan_id } = await mock.api.startScan('C');
  await Promise.resolve();
  const api: IpcApi = { ...mock.api, ...overrides };
  const user = userEvent.setup();
  render(
    <I18nProvider initial="es">
      <CleanupView api={api} scanId={scan_id} />
    </I18nProvider>,
  );
  await screen.findByRole('button', { name: 'Revisar limpieza' });
  return { ...mock, api, user, scanId: scan_id };
}

function names(controls: { calls(): readonly { command: string }[] }) {
  return controls.calls().map((c) => c.command);
}

function candidate(id: number, fields: Partial<CleanupCandidate>): CleanupCandidate {
  return {
    id,
    rule_id: `regla-${id}`,
    has_settings_action: false,
    node_id: id + 1,
    path: `C:\\Users\\user\\dato-${id}`,
    risk: 'seguro',
    method: 'recycle',
    regenerates: true,
    actionability: { kind: 'executable' },
    preselected: true,
    permanent_delete_allowed: false,
    freeable_bytes: GIB,
    logical_bytes: GIB,
    files: 1,
    shared_files: 0,
    cloud_files: 0,
    unreadable_files: 0,
    from_tree_only: false,
    protected: false,
    ...fields,
  };
}

function pageOf(items: CandidateDto[]) {
  return () =>
    Promise.resolve({
      scan_id: 1,
      total: items.length,
      offset: 0,
      total_freeable_bytes: 0,
      items,
      disabled: [],
    });
}

const checkbox = (name: RegExp) => screen.getByRole('checkbox', { name });

/** Pantalla «Revisar limpieza» (sustituye al antiguo diálogo de vista previa). */
async function review(): Promise<HTMLElement> {
  await screen.findByRole('heading', { level: 1, name: 'Revisar limpieza' });
  return document.querySelector<HTMLElement>('.review')!;
}

/** Despliega el detalle de todas las filas (guía, acción oficial y «Abrir Configuración» van ahí). */
async function expandAll(user: ReturnType<typeof userEvent.setup>) {
  for (const button of screen.queryAllByRole('button', { expanded: false })) {
    await user.click(button);
  }
}

describe('lista de recomendaciones', () => {
  it('solo preselecciona los seguro; los revisar se marcan uno a uno (REQ-023)', async () => {
    await setup();
    expect((checkbox(/Temp/) as HTMLInputElement).checked).toBe(true);
    expect((checkbox(/npm-cache/) as HTMLInputElement).checked).toBe(true);
    expect((checkbox(/SoftwareDistribution/) as HTMLInputElement).checked).toBe(false);
    expect((checkbox(/Downloads/) as HTMLInputElement).checked).toBe(false);
  });

  it('las informativas y las de guía no tienen casilla ni botón de ejecutar (REQ-022)', async () => {
    await setup();
    expect(screen.getAllByRole('checkbox')).toHaveLength(4);
    expect(screen.getAllByText(/solo informativo/i).length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText(/Spacewise no lo ejecuta/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /ejecutar/i })).toBeNull();
  });

  it('la guía con texto lleva «Copiar» y copia el comando', async () => {
    const guide = candidate(7, {
      method: 'command',
      actionability: { kind: 'guide' },
      guide_text: 'docker system prune',
    });
    const writeText = vi.fn(() => Promise.resolve());
    const { user } = await setup({ getRecommendations: pageOf([guide]) });
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    await expandAll(user);
    await user.click(screen.getByRole('button', { name: 'Copiar' }));
    expect(writeText).toHaveBeenCalledWith('docker system prune');
    expect(screen.queryByRole('button', { name: /ejecutar/i })).toBeNull();
    expect(screen.queryByRole('checkbox')).toBeNull();
  });

  it('cada fila se despliega con teclado y muestra qué se pierde, dónde está y cómo se limpia', async () => {
    const { user } = await setup();
    const [first] = screen.getAllByRole('button', { expanded: false });
    const detail = document.getElementById(first!.getAttribute('aria-controls')!)!;
    expect(detail.hidden).toBe(true);
    first!.focus();
    await user.keyboard('{Enter}');
    expect(first!.getAttribute('aria-expanded')).toBe('true');
    expect(detail.hidden).toBe(false);
    expect(within(detail).getByText('Qué se pierde')).toBeTruthy();
    expect(detail.querySelectorAll('dt')).toHaveLength(3);
    await user.keyboard(' ');
    expect(first!.getAttribute('aria-expanded')).toBe('false');
    expect(detail.hidden).toBe(true);
  });

  it('la barra inferior muestra el total elegido y el botón principal', async () => {
    await setup();
    const dock = document.querySelector('.cleanup-dock')!;
    expect(within(dock as HTMLElement).getByText(/elegidos/)).toBeTruthy();
    expect(
      within(dock as HTMLElement).getByRole('button', { name: 'Revisar limpieza' }),
    ).toBeTruthy();
  });

  it('en una unidad extraíble no hay casilla ni botón de limpiar (REQ-001)', async () => {
    const removable = [0, 1].map((id) =>
      candidate(id, { actionability: { kind: 'informative', reason: 'removable_volume' } }),
    );
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('E');
    await Promise.resolve();
    render(
      <I18nProvider initial="es">
        <CleanupView
          api={{ ...mock.api, getRecommendations: pageOf(removable) }}
          scanId={scan_id}
        />
      </I18nProvider>,
    );
    await screen.findAllByText(/Unidad extraíble/);
    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(
      (screen.getByRole('button', { name: 'Revisar limpieza' }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });
});

describe('revisar limpieza y confirmación', () => {
  it('es una pantalla con el foco en el título, y «Volver» deja la selección intacta sin ejecutar nada', async () => {
    const { user, controls } = await setup();
    await user.click(checkbox(/Downloads/));
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(
      screen.getByRole('heading', { level: 1, name: 'Revisar limpieza' }),
    );
    expect(within(page).getByText(/Todavía no se ha borrado nada/)).toBeTruthy();
    expect(screen.queryByRole('checkbox', { name: /^Elegir/ })).toBeNull();
    await user.click(within(page).getByRole('button', { name: 'Volver a la lista' }));
    expect(screen.queryByRole('heading', { level: 1, name: 'Revisar limpieza' })).toBeNull();
    expect((checkbox(/Downloads/) as HTMLInputElement).checked).toBe(true);
    expect((checkbox(/Temp/) as HTMLInputElement).checked).toBe(true);
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Revisar limpieza' }));
    expect(names(controls)).toContain('build_preview');
    expect(names(controls)).not.toContain('run_cleanup');
    expect(names(controls)).not.toContain('dry_run');
  });

  it('una tarjeta por regla: el comando exacto de la herramienta y las rutas con su destino', async () => {
    const { user } = await setup();
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    const cards = page.querySelectorAll('.review-card');
    expect(cards.length).toBe(2);
    expect(within(page).getByText('La limpia la propia herramienta')).toBeTruthy();
    expect(within(page).getByText('herramienta-cache-npm --limpiar')).toBeTruthy();
    expect(within(page).getByText(/AppData.Local.Temp/)).toBeTruthy();
    expect(within(page).getAllByText('A la Papelera').length).toBeGreaterThan(0);
  });

  it('el panel «Se limpiarán» reparte por destino y dice cuánto quedará libre en el disco', async () => {
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('C');
    await Promise.resolve();
    const user = userEvent.setup();
    render(
      <I18nProvider initial="es">
        <CleanupView
          api={mock.api}
          scanId={scan_id}
          drive={{
            letter: 'C',
            root: 'C:/',
            class: 'fixed',
            recycle_bin: false,
            scannable: true,
            total_bytes: 100 * GIB,
            free_bytes: 10 * GIB,
          }}
        />
      </I18nProvider>,
    );
    await user.click(await screen.findByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    const panel = within(page).getByRole('complementary', { name: 'Se limpiarán' });
    expect(within(panel).getByText('en 2 limpiezas')).toBeTruthy();
    const legend = (label: string) =>
      within(panel).getByText(label).closest('.review-legend-row')!.querySelector('dd')!
        .textContent;
    expect(legend('A la Papelera')).toMatch(/^3/);
    expect(legend('Por la propia herramienta')).toMatch(/^2/);
    expect(legend('Para siempre')).toMatch(/^0/);
    expect(within(panel).getByText(/Después de limpiar, C: tendrá 12/)).toBeTruthy();
    expect(within(panel).getByText(/Y 3.* más cuando vacíes la Papelera/)).toBeTruthy();
    expect(within(panel).getByRole('button', { name: /^Limpiar 5/ })).toBeTruthy();
    expect(within(panel).getByText(/Lo que va a la Papelera se puede recuperar/)).toBeTruthy();
  });

  it('build_preview recibe solo ids y run_cleanup solo plan_id e ids', async () => {
    const { user, controls } = await setup();
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    await user.click(within(page).getByRole('button', { name: /^Limpiar/ }));
    await screen.findByText('Resultado');
    const calls = controls.calls();
    expect(calls.find((c) => c.command === 'build_preview')?.args).toEqual({
      scanId: 1,
      candidateIds: [0, 1],
    });
    expect(calls.find((c) => c.command === 'run_cleanup')?.args).toEqual({
      planId: 'plan-1',
      candidateIds: [0, 1],
      permanentIds: [],
    });
  });

  it('con otra limpieza en curso el botón de confirmar queda desactivado con aviso (REQ-078)', async () => {
    const { user, controls } = await setup();
    controls.setBusy(true);
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    expect(await within(page).findByText(/Hay otra limpieza en curso/)).toBeTruthy();
    expect(
      (within(page).getByRole('button', { name: /^Limpiar/ }) as HTMLButtonElement).disabled,
    ).toBe(true);
    expect(names(controls)).not.toContain('run_cleanup');
  });

  it('la simulación llama a dry_run y no a run_cleanup', async () => {
    const { user, controls } = await setup();
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    await user.click(within(await review()).getByRole('button', { name: /Simular/ }));
    expect(await screen.findByText(/Simulación: no se tocó nada/)).toBeTruthy();
    expect(names(controls)).toContain('dry_run');
    expect(names(controls)).not.toContain('run_cleanup');
    expect(screen.queryByRole('button', { name: /Vaciar la Papelera/ })).toBeNull();
  });
});

describe('herramientas de versión desconocida (REQ-076)', () => {
  it('pide aprobar con motivo y confirma solo con plan_id y tool_id', async () => {
    const { user, controls } = await setup();
    await user.click(checkbox(/SoftwareDistribution/));
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    expect(within(page).getByText(/firma no reconocida/)).toBeTruthy();
    const confirm = within(page).getByRole('button', { name: /^Limpiar/ });
    expect((confirm as HTMLButtonElement).disabled).toBe(true);
    await user.click(within(page).getByRole('button', { name: 'Aprobar esta herramienta' }));
    await waitFor(() => expect((confirm as HTMLButtonElement).disabled).toBe(false));
    const call = controls.calls().find((c) => c.command === 'confirm_unknown_tool');
    expect(call?.args).toEqual({ planId: 'plan-1', toolId: 2 });
  });

  it('si el usuario cancela la aprobación, la herramienta sigue sin aprobar', async () => {
    const { user, controls } = await setup();
    controls.setDialogAnswer('cancel');
    await user.click(checkbox(/SoftwareDistribution/));
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    await user.click(within(page).getByRole('button', { name: 'Aprobar esta herramienta' }));
    expect(await within(page).findByText(/No se aprobó la herramienta/)).toBeTruthy();
    expect(
      (within(page).getByRole('button', { name: /^Limpiar/ }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });

  it('una herramienta no confiable no se ejecuta ni se envía a run_cleanup', async () => {
    const run = vi.fn((): Promise<CleanReportDto> => Promise.reject(new Error('no debe llamarse')));
    const preview: PreviewDto = {
      plan_id: 'p',
      total_bytes: GIB,
      items: [
        {
          id: 0,
          candidate_id: 0,
          rule_id: 'regla-0',
          path: 'C:\\Users\\user\\a',
          size_on_disk: GIB,
          action: 'command',
          permanent_allowed: false,
          command: { command_line: 'x.exe --limpiar', verification: 'untrusted', reason: 'cambió' },
        },
      ],
    };
    const { user } = await setup({
      getRecommendations: pageOf([candidate(0, { method: 'command' })]),
      buildPreview: () => Promise.resolve(preview),
      runCleanup: run,
    });
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    expect(within(page).getByText(/No confiable/)).toBeTruthy();
    expect(
      (within(page).getByRole('button', { name: /^Limpiar/ }) as HTMLButtonElement).disabled,
    ).toBe(true);
    expect(run).not.toHaveBeenCalled();
  });
});

describe('revisión: casillas, lista de carpetas y guía', () => {
  it('dice cuántos archivos son y «Ver todas las carpetas» abre la lista de rutas', async () => {
    const items = [0, 1, 2, 3, 4].map((id) => ({
      id,
      candidate_id: 0,
      rule_id: 'regla-0',
      path: `C:/Users/user/ruta-${id}`,
      size_on_disk: GIB,
      action: 'recycle' as const,
      permanent_allowed: false,
    }));
    const preview: PreviewDto = { plan_id: 'p', total_bytes: 5 * GIB, items };
    const { user } = await setup({
      getRecommendations: pageOf([candidate(0, { files: 4809 })]),
      buildPreview: () => Promise.resolve(preview),
    });
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    expect(within(page).getByText(/4.?809 archivos/)).toBeTruthy();
    expect(within(page).queryByText(/ruta-4/)).toBeNull();
    await user.click(within(page).getByRole('button', { name: 'Ver todas las carpetas (5)' }));
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByText(/ruta-4/)).toBeTruthy();
    expect(within(dialog).getByText(/ruta-0/)).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Cerrar' }));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('la guía de la regla va al pie de la revisión con «Copiar»', async () => {
    const guide = candidate(7, {
      method: 'command',
      actionability: { kind: 'guide' },
      guide_text: 'docker system prune',
    });
    const { user } = await setup({
      getRecommendations: pageOf([candidate(0, {}), guide]),
    });
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    const section = page.querySelector<HTMLElement>('.review-guide')!;
    expect(within(section).getByText('docker system prune')).toBeTruthy();
    expect(within(section).getByRole('button', { name: 'Copiar' })).toBeTruthy();
    expect(page.querySelectorAll('.review-list > li').length).toBe(
      page.querySelectorAll('.review-card').length,
    );
  });
});

describe('borrado definitivo (REQ-050)', () => {
  it('la opción no aparece en un candidato revisar', async () => {
    const { user } = await setup();
    await user.click(checkbox(/Downloads/));
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    expect(within(page).queryByRole('radio', { name: 'Para siempre' })).toBeNull();
  });

  function permanentApi(run: IpcApi['runCleanup']): Partial<IpcApi> {
    const preview: PreviewDto = {
      plan_id: 'p',
      total_bytes: GIB,
      items: [
        {
          id: 0,
          candidate_id: 0,
          rule_id: 'regla-0',
          path: 'C:\\Users\\user\\dato-0',
          size_on_disk: GIB,
          action: 'recycle',
          permanent_allowed: true,
        },
      ],
    };
    return {
      getRecommendations: pageOf([candidate(0, { permanent_delete_allowed: true })]),
      buildPreview: () => Promise.resolve(preview),
      runCleanup: run,
    };
  }

  it('exige un primer diálogo con lista y tamaño, y no llama a run_cleanup hasta continuar', async () => {
    const run = vi.fn((): Promise<CleanReportDto> =>
      Promise.resolve({
        plan_id: 'p',
        dry_run: false,
        items: [],
        cancelled: false,
        lock_was_abandoned: false,
        log_errors: 0,
        freed_bytes: GIB,
        moved_to_recycle_bin_bytes: 0,
      }),
    );
    const { user } = await setup(permanentApi(run));
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    expect(
      (within(page).getByRole('radio', { name: 'Para siempre' }) as HTMLInputElement).checked,
    ).toBe(false);
    await user.click(within(page).getByRole('radio', { name: 'Para siempre' }));
    await user.click(within(page).getByRole('button', { name: 'Continuar…' }));
    const second = await screen.findByRole('dialog', {
      name: /^Borrar 1([.,]00)? GB para siempre$/,
    });
    expect(within(second).getByText(/dato-0/)).toBeTruthy();
    expect(within(second).getByText(/Paso 1 de 2/)).toBeTruthy();
    expect(run).not.toHaveBeenCalled();
    await user.click(within(second).getByRole('button', { name: 'Continuar' }));
    expect(run).toHaveBeenCalledWith('p', [0], [0]);
  });

  it('la marca «Para siempre» sigue a su limpieza al desmarcar otra', async () => {
    // Fallo de la 0.3.1: la marca iba por posición en el plan y caía en la limpieza siguiente.
    const run = vi.fn(() => new Promise<CleanReportDto>(() => undefined));
    const items = [10, 11, 12].map((id) => candidate(id, { permanent_delete_allowed: true }));
    const { user } = await setup({
      getRecommendations: pageOf(items),
      buildPreview: (_scan, ids) =>
        Promise.resolve({
          plan_id: `p-${ids.join('-')}`,
          total_bytes: ids.length * GIB,
          items: ids.map((cid, id) => ({
            id,
            candidate_id: cid,
            rule_id: `regla-${cid}`,
            path: `C:\\Users\\user\\dato-${cid}`,
            size_on_disk: GIB,
            action: 'recycle' as const,
            permanent_allowed: true,
          })),
        }),
      runCleanup: run,
    });
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    const card = (id: number) =>
      within(
        within(page)
          .getAllByText(new RegExp(`dato-${id}`))[0]!
          .closest<HTMLElement>('.review-card')!,
      );
    await user.click(card(11).getByRole('radio', { name: 'Para siempre' }));
    await user.click(card(10).getByRole('checkbox'));
    const go = within(page).getByRole('button', { name: 'Continuar…' });
    await waitFor(() => expect((go as HTMLButtonElement).disabled).toBe(false));
    await user.click(go);
    const dialog = await screen.findByRole('dialog', { name: /para siempre$/ });
    expect(within(dialog).getByText(/dato-11/)).toBeTruthy();
    expect(within(dialog).queryByText(/dato-12/)).toBeNull();
    await user.click(within(dialog).getByRole('button', { name: 'Continuar' }));
    // Plan rehecho: 11 es ahora el elemento 0.
    expect(run).toHaveBeenCalledWith('p-11-12', [0, 1], [0]);
  });

  it('si el diálogo nativo se cancela no se borra nada y la UI lo dice', async () => {
    const run = vi.fn(() =>
      Promise.reject(new IpcError('Cancelled', 'se canceló la confirmación')),
    );
    const { user } = await setup(permanentApi(run));
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const page = await review();
    await user.click(within(page).getByRole('radio', { name: 'Para siempre' }));
    await user.click(within(page).getByRole('button', { name: 'Continuar…' }));
    await user.click(
      within(await screen.findByRole('dialog', { name: /para siempre$/ })).getByRole('button', {
        name: 'Continuar',
      }),
    );
    expect(await screen.findByText(/Se canceló la confirmación. No se hizo nada/)).toBeTruthy();
    expect(screen.queryByText('Resultado')).toBeNull();
  });
});

describe('resultados', () => {
  const report: CleanReportDto = {
    plan_id: 'p',
    dry_run: false,
    cancelled: false,
    lock_was_abandoned: false,
    log_errors: 0,
    freed_bytes: 0,
    moved_to_recycle_bin_bytes: 2 * GIB,
    items: [
      {
        id: 0,
        rule_id: 'regla-0',
        path: 'C:\\Users\\user\\Carpeta',
        size_on_disk: 2 * GIB,
        action: 'recycle',
        result: 'contents_moved_to_recycle_bin',
      },
      {
        id: 1,
        rule_id: 'regla-1',
        path: 'C:\\Users\\user\\cache',
        size_on_disk: GIB,
        action: 'command',
        command_line: 'x.exe --limpiar',
        result: 'command_ran',
        untrusted_after: 'cambió el paquete',
      } as CleanReportDto['items'][number],
    ],
  };

  async function withReport() {
    const preview: PreviewDto = {
      plan_id: 'p',
      total_bytes: 0,
      items: [
        {
          id: 0,
          candidate_id: 0,
          rule_id: 'regla-0',
          path: 'C:\\Users\\user\\Carpeta',
          size_on_disk: GIB,
          action: 'recycle',
          permanent_allowed: false,
        },
      ],
    };
    const ctx = await setup({
      getRecommendations: pageOf([candidate(0, {})]),
      buildPreview: () => Promise.resolve(preview),
      runCleanup: () => Promise.resolve(report),
    });
    await ctx.user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    await ctx.user.click(within(await review()).getByRole('button', { name: /^Limpiar/ }));
    await screen.findByText('Resultado');
    return ctx;
  }

  it('distingue «movido a la Papelera» de «liberado» y muestra el contenido movido y untrusted_after', async () => {
    await withReport();
    const dest = screen.getByLabelText('Por destino');
    expect(within(dest).getByText('A la Papelera').closest('div')?.textContent).toMatch(/2/);
    expect(screen.getByText('Liberado')).toBeTruthy();
    expect(screen.getByText(/se puede restaurar desde allí/)).toBeTruthy();
    expect(
      screen.getByText(/El contenido se movió a la Papelera; la carpeta se queda/),
    ).toBeTruthy();
    expect(screen.getByText(/La herramienta cambió después de comprobarla/)).toBeTruthy();
    expect(screen.getByText('cambió el paquete')).toBeTruthy();
  });

  it('lo que no se limpió sale primero, aparte y con su motivo', async () => {
    const base = report.items[1]!;
    const { command_line } = base;
    const stopped: CleanReportDto = {
      ...report,
      items: [
        report.items[0]!,
        {
          id: 2,
          rule_id: 'npm-cache',
          path: 'C:\\npm',
          size_on_disk: 3 * GIB,
          action: 'command',
          command_line: command_line!,
          result: 'command_not_run:blocked',
          reasons: [{ code: 'config_file', params: { path: 'C:\\u\\.yarnrc.yml' } }],
        },
        {
          id: 3,
          rule_id: 'uv-cache',
          path: 'C:\\uv',
          size_on_disk: GIB,
          action: 'command',
          result: 'command_not_run:hash_changed',
        },
        {
          id: 4,
          rule_id: 'pip-cache',
          path: 'C:\\pip',
          size_on_disk: GIB,
          action: 'command',
          result: 'command_ran:error',
        },
        {
          id: 5,
          rule_id: 'user-temp',
          path: 'C:\\temp',
          size_on_disk: GIB,
          action: 'permanent_delete',
          result: 'partially_freed',
          contents_failed: 12,
        },
      ],
    };
    render(
      <I18nProvider initial="es">
        <ResultsPanel api={createMockIpc().api} report={stopped} onBack={() => undefined} />
      </I18nProvider>,
    );
    const heading = screen.getByRole('heading', { name: /^No se limpió \(3, 5/ });
    const list = heading.nextElementSibling as HTMLElement;
    expect(within(list).getAllByRole('listitem')).toHaveLength(3);
    expect(list.textContent).toContain(
      'El archivo de configuración C:\\u\\.yarnrc.yml puede cambiar lo que hace la herramienta. Muévelo o cámbiale el nombre para poder limpiar',
    );
    expect(list.textContent).toContain('la herramienta cambió desde la revisión');
    expect(screen.getByText(/Falló.*la herramienta terminó con un error/)).toBeTruthy();
    expect(screen.getByText(/^12 elementos no se pudieron borrar/)).toBeTruthy();
    expect(screen.queryByText(/Otro resultado/)).toBeNull();
  });

  it('una herramienta bloqueada se avisa en la revisión y no cuenta en el total', async () => {
    const preview: PreviewDto = {
      plan_id: 'p',
      total_bytes: 3 * GIB,
      items: [
        {
          id: 0,
          candidate_id: 0,
          rule_id: 'regla-0',
          path: 'C:\\x',
          size_on_disk: GIB,
          action: 'recycle',
          permanent_allowed: false,
        },
        {
          id: 1,
          candidate_id: 1,
          rule_id: 'npm-cache',
          path: 'C:\\npm',
          size_on_disk: 2 * GIB,
          action: 'command',
          permanent_allowed: false,
          command: {
            command_line: 'npm cache clean',
            verification: 'blocked',
            reason: 'x',
            reasons: [{ code: 'config_file', params: { path: 'C:\\u\\.yarnrc.yml' } }],
          },
        },
      ],
    };
    const ctx = await setup({
      getRecommendations: pageOf([candidate(0, {})]),
      buildPreview: () => Promise.resolve(preview),
    });
    await ctx.user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    expect(
      await screen.findByText(/^1 de las limpiezas elegidas no se puede hacer ahora \(2/),
    ).toBeTruthy();
    expect(screen.getByText('Ahora mismo no se puede limpiar')).toBeTruthy();
    expect(screen.getByText(/puede cambiar lo que hace la herramienta/)).toBeTruthy();
    const clean = within(await review()).getByRole('button', { name: /^Limpiar 1/ });
    expect((clean as HTMLButtonElement).disabled).toBe(false);
  });

  it('vaciar la Papelera pide su propia confirmación antes de llamar', async () => {
    const { user, controls } = await withReport();
    await user.click(screen.getByRole('button', { name: /Vaciar la Papelera/ }));
    const dialog = await screen.findByRole('dialog', { name: 'Vaciar la Papelera' });
    expect(names(controls)).not.toContain('empty_recycle_bin');
    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(names(controls)).not.toContain('empty_recycle_bin');
    await user.click(screen.getByRole('button', { name: /Vaciar la Papelera/ }));
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Vaciar' }),
    );
    expect(await screen.findByText(/Papelera vaciada: 340 elementos/)).toBeTruthy();
  });
});

describe('qué se pierde y Configuración', () => {
  it('cada candidato muestra su «qué se pierde» del contrato, en el idioma activo', async () => {
    await setup();
    expect(
      screen.getAllByText(/Se pierden archivos temporales sin usar/).length,
    ).toBeGreaterThanOrEqual(1);
  });

  it('el texto de «qué se pierde» es texto plano, no se interpreta', async () => {
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('C');
    await Promise.resolve();
    const hostile = candidate(1, {
      loss_es: '<img src=x onerror=alert(1)> ‮oculto',
      loss_en: '<img src=x onerror=alert(1)>',
    });
    render(
      <I18nProvider initial="es">
        <CleanupView
          api={{ ...mock.api, getRecommendations: pageOf([hostile]) }}
          scanId={scan_id}
        />
      </I18nProvider>,
    );
    await screen.findByText(/<img src=x onerror=alert\(1\)>/);
    expect(document.querySelector('img')).toBeNull();
  });

  it('«Abrir Configuración» solo sale con has_settings_action y llama a open_settings', async () => {
    const { controls, user } = await setup();
    expect(screen.queryByRole('button', { name: 'Abrir Configuración' })).toBeNull();
    await expandAll(user);
    const buttons = screen.getAllByRole('button', { name: 'Abrir Configuración' });
    expect(buttons).toHaveLength(1);
    await user.click(buttons[0]!);
    expect(controls.calls().some((c) => c.command === 'open_settings')).toBe(true);
  });

  it('si open_settings falla, muestra el error', async () => {
    const { user } = await setup({
      openSettings: () => Promise.reject(new IpcError('Rejected', 'no hay página')),
    });
    await expandAll(user);
    await user.click(screen.getByRole('button', { name: 'Abrir Configuración' }));
    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.getByText('no hay página')).toBeTruthy();
  });
});

describe('candidato añadido desde Explorar', () => {
  it('queda marcado además de la selección por defecto y su fila llega desplegada', async () => {
    const items = [
      candidate(0, { path: 'C:/Users/user/base' }),
      candidate(1, { path: 'C:/Users/user/extra', preselected: false, risk: 'revisar' }),
    ];
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('C');
    await Promise.resolve();
    const handled = vi.fn();
    render(
      <I18nProvider initial="es">
        <CleanupView
          api={{ ...mock.api, getRecommendations: pageOf(items) }}
          scanId={scan_id}
          queued={[1]}
          focusId={1}
          onFocusHandled={handled}
        />
      </I18nProvider>,
    );
    const extra = (await screen.findByRole('checkbox', { name: /extra/ })) as HTMLInputElement;
    expect(extra.checked).toBe(true);
    expect((screen.getByRole('checkbox', { name: /base/ }) as HTMLInputElement).checked).toBe(true);
    expect(document.querySelector('[data-cand-id="1"]')?.getAttribute('data-open')).toBe('true');
    expect(document.querySelector('[data-cand-id="0"]')?.getAttribute('data-open')).toBe('false');
    await waitFor(() => expect(handled).toHaveBeenCalled());
  });
});

describe('carpetas que faltan (REQ-020)', () => {
  const page = (disabled: { id: string; reason: string; marker?: string }[]) => () =>
    Promise.resolve({
      scan_id: 1,
      total: 0,
      offset: 0,
      total_freeable_bytes: 0,
      items: [],
      disabled,
    });

  it('si Steam está instalado y falta su biblioteca, lo dice y ofrece «Elegir carpeta»', async () => {
    const { user, controls } = await setup();
    expect(screen.getByText(/No encontré tu biblioteca de Steam/)).toBeTruthy();
    controls.setPickedFolder('D:/Juegos/Steam');
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta' }));

    expect(await screen.findByText(/Carpeta guardada/)).toBeTruthy();
    const call = controls.calls().find((c) => c.command === 'pick_marker_folder');
    // Solo viaja el nombre del marcador: la ruta la elige y guarda Rust (REQ-057).
    expect(call?.args).toEqual({ marker: 'SteamLibrary' });
    expect(screen.queryByRole('button', { name: 'Elegir carpeta' })).toBeNull();
  });

  it('cancelar el diálogo no guarda nada y lo dice', async () => {
    const { user, controls } = await setup();
    controls.setPickedFolder(null);
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta' }));
    expect(await screen.findByText('No se eligió ninguna carpeta.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Elegir carpeta' })).toBeTruthy();
  });

  it('una carpeta que el backend rechaza muestra el motivo y deja reintentar', async () => {
    const { user, controls } = await setup();
    controls.failNext('pick_marker_folder', 'InvalidArgument', 'la carpeta no es segura');
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta' }));
    expect((await screen.findByRole('alert')).textContent).toContain('la carpeta no es segura');
    expect(screen.getByRole('button', { name: 'Elegir carpeta' })).toBeTruthy();
  });

  it('una herramienta que no está instalada no genera aviso ni botón', async () => {
    // El backend ni la nombra: solo llegan las reglas desactivadas por otra causa, sin marcador.
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('C');
    await Promise.resolve();
    const api: IpcApi = {
      ...mock.api,
      getRecommendations: page([{ id: 'c', reason: 'La ruta de la regla no es segura.' }]),
    };
    render(
      <I18nProvider initial="es">
        <CleanupView api={api} scanId={scan_id} />
      </I18nProvider>,
    );
    await screen.findByText('No hay nada que limpiar en este disco.');
    expect(screen.queryByText(/No encontré/)).toBeNull();
    expect(screen.queryByRole('button', { name: 'Elegir carpeta' })).toBeNull();
  });

  it('avisa de cada marcador por separado y no de las reglas sin marcador', async () => {
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('C');
    await Promise.resolve();
    const api: IpcApi = {
      ...mock.api,
      getRecommendations: page([
        { id: 'a', reason: 'x', marker: 'Projects' },
        { id: 'b', reason: 'y', marker: 'SteamLibrary' },
        { id: 'c', reason: 'z' },
      ]),
    };
    render(
      <I18nProvider initial="es">
        <CleanupView api={api} scanId={scan_id} />
      </I18nProvider>,
    );
    expect(await screen.findByText(/No encontré tu carpeta de proyectos/)).toBeTruthy();
    expect(screen.getByText(/No encontré tu biblioteca de Steam/)).toBeTruthy();
    expect(screen.getAllByRole('button', { name: 'Elegir carpeta' })).toHaveLength(2);
  });
});

describe('lista de limpieza fiel a la maqueta', () => {
  it('pone el color de categoría, la descripción de la regla y las zonas protegidas con candado', async () => {
    const page = () =>
      Promise.resolve({
        scan_id: 1,
        total: 1,
        offset: 0,
        total_freeable_bytes: 0,
        items: [
          candidate(0, {
            category: 'cache',
            desc_es: 'Archivos temporales de tus programas',
            desc_en: 'Temporary files of your programs',
          }),
        ],
        protected_zones: [
          {
            node_id: 99,
            name: 'Windows',
            path: 'C:\\Windows',
            name_es: 'Carpeta de Windows',
            name_en: 'Windows folder',
            on_disk: 20 * GIB,
            logical: 20 * GIB,
            is_dir: true,
          },
        ],
        disabled: [],
      });
    await setup({ getRecommendations: page });
    const row = document.querySelector('[data-cand-id="0"]')!;
    expect(row.querySelector('.cand-sw')?.getAttribute('data-category')).toBe('cache');
    expect(
      within(row as HTMLElement).getByText('Archivos temporales de tus programas'),
    ).toBeTruthy();
    const zone = document.querySelector('[data-zone-id="99"]') as HTMLElement;
    expect(within(zone).getByText('Carpeta de Windows')).toBeTruthy();
    expect(within(zone).getByRole('img', { name: 'Zona protegida' })).toBeTruthy();
    expect(within(zone).queryByRole('button')).toBeNull();
    expect(within(zone).queryByRole('checkbox')).toBeNull();
  });

  it('el resultado separa omitidos con un motivo claro y dice una sola vez que se omitió', async () => {
    const skippedReport: CleanReportDto = {
      plan_id: 'p',
      dry_run: false,
      cancelled: false,
      lock_was_abandoned: false,
      log_errors: 0,
      freed_bytes: GIB,
      moved_to_recycle_bin_bytes: 0,
      items: [
        {
          id: 0,
          rule_id: 'regla-0',
          path: 'C:\\Users\\user\\en-uso',
          size_on_disk: GIB,
          action: 'recycle',
          result: 'skipped',
          detail: 'InUse',
        },
      ],
    };
    const { user } = await setup({
      getRecommendations: pageOf([candidate(0, {})]),
      buildPreview: () =>
        Promise.resolve({
          plan_id: 'p',
          total_bytes: 0,
          items: [
            {
              id: 0,
              candidate_id: 0,
              rule_id: 'regla-0',
              path: 'C:\\Users\\user\\en-uso',
              size_on_disk: GIB,
              action: 'recycle',
              permanent_allowed: false,
            },
          ],
        }),
      runCleanup: () => Promise.resolve(skippedReport),
    });
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    await user.click(within(await review()).getByRole('button', { name: /^Limpiar/ }));
    await screen.findByRole('heading', { name: /^No se limpió \(1/ });
    expect(screen.getByText('Omitido (otro programa lo estaba usando)')).toBeTruthy();
    expect(screen.queryByText(/cambió o está en uso/)).toBeNull();
  });
});

describe('una herramienta que no está no bloquea la revisión', () => {
  it('con la selección por defecto y npm sin encontrar, la revisión se abre con el aviso arriba', async () => {
    const { user, controls } = await setup({}, { missingTools: { 'cache-npm': 'npm' } });
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const screenEl = await review();
    const notice = within(screenEl).getByRole('status');
    expect(notice.textContent).toContain('Se saltó «Caché de npm»: no se encontró npm');
    // Bajo la cabecera, antes de la lista: donde se mira al entrar, no al final.
    const list = within(screenEl).getByRole('list', { name: /limpiezas/i });
    expect(notice.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screenEl.querySelector('.review-head')!.nextElementSibling).toBe(notice);
    // El resto sí se revisa y se puede limpiar.
    expect(within(list).queryByText('Caché de npm')).toBeNull();
    expect(within(list).getByText('Archivos temporales del usuario')).toBeTruthy();
    expect(screen.getByRole('button', { name: /^Limpiar/ })).toHaveProperty('disabled', false);
    expect(screen.queryByRole('alert')).toBeNull();
    const built = controls.calls().filter((c) => c.command === 'build_preview');
    expect(built).toHaveLength(1);
  });

  it('si todas las elegidas se saltan, la revisión se abre y no deja limpiar', async () => {
    const { user } = await setup({}, { missingTools: { 'cache-npm': 'npm' } });
    await user.click(checkbox(/Local\\Temp/));
    await user.click(screen.getByRole('button', { name: 'Revisar limpieza' }));
    const screenEl = await review();
    expect(within(screenEl).getByRole('status').textContent).toContain('no se encontró npm');
    expect(screen.getByRole('button', { name: /^Limpiar/ })).toHaveProperty('disabled', true);
  });

  it('si la revisión no se puede abrir, el aviso sale junto al botón', async () => {
    const { user } = await setup({
      buildPreview: () => Promise.reject(new IpcError('Failed', 'no se pudo leer un elemento')),
    });
    const button = screen.getByRole('button', { name: 'Revisar limpieza' });
    await user.click(button);
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('No se pudo abrir la revisión');
    expect(alert.textContent).toContain('no se pudo leer un elemento');
    const dock = alert.closest('.cleanup-dock');
    expect(dock).not.toBeNull();
    expect(dock!.contains(button)).toBe(true);
  });
});
