// Limpieza de punta a punta sobre la app entera y el backend simulado (REQ-001 a REQ-012).
import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../../app/App';
import { INITIAL_STATE, reducer } from '../../app/state';
import { createMockIpc, type MockOptions } from '../../ipc/mock';
import { IpcError } from '../../ipc/types';
import type { CleanReportDto, IpcApi } from '../../ipc/types';

const GIB = 1024 ** 3;

beforeEach(() => {
  window.localStorage.clear();
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    media: '',
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
});

async function open(
  options: MockOptions = {},
  overrides: (api: IpcApi) => Partial<IpcApi> = () => ({}),
) {
  const mock = createMockIpc(options);
  const api: IpcApi = { ...mock.api, ...overrides(mock.api) };
  const user = userEvent.setup();
  render(<App api={api} language="es" />);
  await user.click(await screen.findByRole('button', { name: /Analizar ahora/ }));
  await user.click(await screen.findByRole('button', { name: 'Elegir qué limpiar' }));
  await screen.findByRole('heading', { level: 2, name: 'Se vuelve a crear solo' });
  const calls = (command: string) => mock.controls.calls().filter((c) => c.command === command);
  return {
    ...mock,
    api,
    user,
    count: (command: string) => calls(command).length,
    last: (command: string) => calls(command).at(-1)?.args,
  };
}

type Env = Awaited<ReturnType<typeof open>>;
const rail = (name: string) => screen.getByRole('button', { name });
const box = (name: RegExp) => screen.getByRole<HTMLInputElement>('checkbox', { name });
const foot = () => document.querySelector<HTMLElement>('.clean-foot')!;
const planRow = (rule: string) =>
  document.querySelector<HTMLElement>(`.confirm-row[data-rule="${rule}"]`)!;

async function confirm({ user }: Env) {
  await user.click(screen.getByRole('button', { name: 'Continuar' }));
  await screen.findByRole('heading', { level: 1, name: 'Esto es lo que se va a limpiar' });
}

describe('elegir', () => {
  it('los grupos, con casilla de grupo solo en lo que se vuelve a crear (REQ-002)', async () => {
    const { user } = await open({ elevatedCandidates: true });
    await screen.findByRole('heading', { level: 2, name: 'Necesita administrador' });
    const main = within(document.querySelector<HTMLElement>('.clean')!);
    expect(main.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)).toEqual([
      'Se vuelve a crear solo',
      'Míralo antes',
      'Papelera',
      'Necesita administrador',
    ]);
    expect(screen.getAllByRole('checkbox', { name: /^Elegir todo/ })).toHaveLength(1);
    // A mano va plegado, con su comando para copiar y sin casilla.
    await user.click(screen.getByText('Para hacer a mano (1)'));
    const docker = document.querySelector<HTMLElement>('[data-rule="docker-prune"]')!;
    expect(within(docker).queryByRole('checkbox')).toBeNull();
    expect(docker.textContent).toContain('docker builder prune -f');
  });

  it('de entrada viene marcado solo lo seguro, y la casilla de grupo queda a medias (REQ-001)', async () => {
    const { user } = await open();
    expect(box(/Archivos temporales del usuario/).checked).toBe(true);
    expect(box(/Descargas antiguas/).checked).toBe(false);
    await user.click(box(/Archivos temporales del usuario/));
    const all = box(/^Elegir todo/);
    expect(all.indeterminate).toBe(true);
    await user.click(all);
    expect(box(/Archivos temporales del usuario/).checked).toBe(true);
  });

  it('lo marcado sigue marcado al cambiar de pantalla, y otro análisis lo vacía (REQ-001)', async () => {
    const { user } = await open();
    await user.click(box(/Descargas antiguas/));
    await user.click(rail('Historial'));
    await user.click(rail('Limpieza'));
    await waitFor(() => expect(box(/Descargas antiguas/).checked).toBe(true));
    await user.click(screen.getByRole('button', { name: 'Analizar ahora' }));
    await waitFor(() => expect(box(/Descargas antiguas/).checked).toBe(false));
  });

  it('cambiar de disco vacía lo marcado (REQ-001)', () => {
    const before = { ...INITIAL_STATE, drive: 'C', scanId: 3, picked: [0, 2], queued: [2] };
    const next = reducer(before, { type: 'drive', letter: 'D' });
    expect(next.picked).toBeNull();
    expect(next.queued).toEqual([]);
  });

  it('las rutas de una regla son una fila y se marcan por separado al desplegarla (REQ-003)', async () => {
    const { user } = await open({}, (api) => ({
      getRecommendations: async (...args) => {
        const page = await api.getRecommendations(...args);
        const temp = page.items.find((c) => c.id === 0)!;
        return { ...page, items: [...page.items, { ...temp, id: 40, path: 'C:\\Otra\\Temp' }] };
      },
    }));
    const row = document.querySelector<HTMLElement>('[data-rule="temp-usuario"]')!;
    expect(row.textContent).toContain('2 carpetas');
    await user.click(within(row).getByRole('button', { name: /^Carpetas de/ }));
    await user.click(within(row).getByRole('checkbox', { name: /Otra/ }));
    const whole = within(row).getAllByRole<HTMLInputElement>('checkbox')[0]!;
    expect(whole.indeterminate).toBe(true);
  });

  it('sin nada elegido, el botón lo dice y lleva a la primera casilla (REQ-004)', async () => {
    const { user } = await open();
    await user.click(box(/^Elegir todo/));
    expect(screen.queryByRole('button', { name: 'Continuar' })).toBeNull();
    const pick = screen.getByRole<HTMLButtonElement>('button', { name: 'Elige qué limpiar' });
    expect(pick.disabled).toBe(false);
    await user.click(pick);
    expect(document.activeElement?.closest('.clean-row')).toBeTruthy();
  });

  it('si no se pudo preparar, lo dice y «Reintentar» lo intenta otra vez', async () => {
    const env = await open();
    env.controls.failNext('build_preview', 'Internal', 'sin memoria');
    await env.user.click(screen.getByRole('button', { name: 'Continuar' }));
    expect((await within(foot()).findByRole('alert')).textContent).toContain('No se borró nada');
    await env.user.click(screen.getByRole('button', { name: 'Reintentar' }));
    await screen.findByRole('heading', { level: 1, name: 'Esto es lo que se va a limpiar' });
  });
});

describe('confirmar', () => {
  it('dos cifras sin sumar, «hasta» con herramienta, y volver conserva lo elegido (REQ-005)', async () => {
    const env = await open();
    await env.user.click(box(/Descargas antiguas/));
    await confirm(env);
    await waitFor(() => expect(document.activeElement?.tagName).toBe('H1'));
    const figures = document.querySelector('.confirm-figures')!.textContent;
    expect(figures).toContain('3,9 GB');
    expect(figures).toContain('hasta 2 GB');
    expect(foot().textContent).toContain('Lo que limpia npm, no.');
    expect(within(foot()).getByRole('button', { name: 'Limpiar 3 elegidas' })).toBeTruthy();
    expect(planRow('descargas-antiguas').textContent).toContain('No se vuelve a crear solo');
    await env.user.click(screen.getByRole('button', { name: 'Volver a elegir' }));
    await waitFor(() => expect(box(/Descargas antiguas/).checked).toBe(true));
    expect(env.count('run_cleanup')).toBe(0);
  });

  it('con todo a la Papelera no se anuncia espacio libre y el botón dice lo que hace', async () => {
    const env = await open();
    await env.user.click(box(/Caché de npm/));
    await confirm(env);
    expect(document.querySelector('.confirm-figures')!.textContent).toContain(
      'Nada hasta vaciar la Papelera',
    );
    expect(within(foot()).getByRole('button', { name: 'Mover 3 GB a la Papelera' })).toBeTruthy();
  });

  it('«Quitar» desmarca la fila y rehace el plan sin ella', async () => {
    const env = await open();
    await confirm(env);
    await env.user.click(screen.getByRole('button', { name: 'Quitar Caché de npm' }));
    await waitFor(() => expect(planRow('cache-npm')).toBeNull());
    expect(env.last('build_preview')).toMatchObject({ candidateIds: [0] });
    await env.user.click(screen.getByRole('button', { name: 'Volver a elegir' }));
    await waitFor(() => expect(box(/Caché de npm/).checked).toBe(false));
  });

  it('«Quitar» no toca lo marcado en el grupo de administrador (REQ-001)', async () => {
    const env = await open({ elevatedCandidates: true });
    await env.user.click(await screen.findByRole('checkbox', { name: /Instalación anterior/ }));
    await confirm(env);
    await env.user.click(screen.getByRole('button', { name: 'Quitar Caché de npm' }));
    await waitFor(() => expect(planRow('cache-npm')).toBeNull());
    await env.user.click(screen.getByRole('button', { name: 'Volver a elegir' }));
    await waitFor(() => expect(box(/Caché de npm/).checked).toBe(false));
    expect(box(/Instalación anterior/).checked).toBe(true);
  });

  // 0.4.1: lo que no se puede ejecutar se dice en la pantalla de elegir, antes de continuar, y no
  // cuenta en la cifra.
  const choiceRow = (rule: string) =>
    document.querySelector<HTMLElement>(`.clean-row[data-rule="${rule}"]`)!;

  it('una herramienta sin permiso se dice al elegir, no cuenta y al permitirla entra (REQ-006)', async () => {
    const env = await open();
    const row = await waitFor(() => {
      const found = choiceRow('windows-update');
      expect(found.textContent).toContain('aún no reconoce esta versión');
      return found;
    });
    expect(box(/Caché de Windows Update/).disabled).toBe(true);
    expect(foot().textContent).toMatch(/queda fuera por ahora y no cuenta en la cifra/);
    // Tampoco en la cifra de su grupo.
    const groupFigure = () =>
      choiceRow('windows-update').closest('section')!.querySelector('.num')!.textContent;
    const held = groupFigure();

    env.controls.setDialogAnswer('cancel');
    await env.user.click(within(row).getByRole('button', { name: /^Dar permiso a/ }));
    await within(row).findByText(/No diste permiso/);
    expect(box(/Caché de Windows Update/).disabled).toBe(true);

    env.controls.setDialogAnswer('accept');
    await env.user.click(within(row).getByRole('button', { name: /^Dar permiso a/ }));
    await waitFor(() => expect(box(/Caché de Windows Update/).disabled).toBe(false));
    expect(choiceRow('windows-update').textContent).toContain('está verificado');
    expect(foot().textContent).not.toMatch(/no cuenta en la cifra/);
    expect(groupFigure()).not.toBe(held);
    await env.user.click(box(/Caché de Windows Update/));
    await confirm(env);
    expect(planRow('windows-update')).toBeTruthy();
    expect(screen.queryByRole('region', { name: /Falta tu permiso/ })).toBeNull();
  });

  it('una herramienta no fiable dice por qué al elegir, sin botón de permiso ni casilla (REQ-006)', async () => {
    const env = await open({}, (api) => ({
      buildPreview: async (scan, ids) => {
        const preview = await api.buildPreview(scan, ids);
        for (const item of preview.items) {
          if (item.rule_id !== 'cache-npm') continue;
          item.command!.verification = 'untrusted';
          item.command!.reasons = [{ code: 'signature_modified', params: {} }];
        }
        return preview;
      },
    }));
    const row = await waitFor(() => {
      const found = choiceRow('cache-npm');
      expect(found.textContent).toContain('La firma no coincide con el archivo');
      return found;
    });
    expect(row.textContent).toContain('No se va a limpiar');
    expect(within(row).queryByRole('button', { name: /permiso/ })).toBeNull();
    expect(box(/Caché de npm/).disabled).toBe(true);
    await confirm(env);
    expect(planRow('cache-npm')).toBeNull();
  });

  it('una herramienta que no está instalada se dice al elegir y no detiene lo demás', async () => {
    const env = await open({ missingTools: { 'cache-npm': 'npm' } });
    await waitFor(() =>
      expect(choiceRow('cache-npm').textContent).toContain('npm no está instalado en este equipo'),
    );
    expect(box(/Caché de npm/).disabled).toBe(true);
    await confirm(env);
    expect(planRow('temp-usuario')).toBeTruthy();
    expect(planRow('cache-npm')).toBeNull();
  });

  it('avisa antes si lo que va a la Papelera no cabe y ofrece borrarlo para siempre (0.4.1)', async () => {
    const env = await open({
      permanentDeleteCandidate: true,
      recycleBins: { C: { bytes: 0, items: 0, capacity: GIB } },
    });
    await confirm(env);
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toMatch(/admite como mucho 1 GB/);
    expect(alert.textContent).toMatch(/Windows lo borra para siempre sin avisar/);
    await env.user.click(within(alert).getByRole('button', { name: /Borrar para siempre en vez/ }));
    await waitFor(() =>
      expect(
        within(foot()).getByRole('button', { name: 'Continuar al borrado definitivo…' }),
      ).toBeTruthy(),
    );
  });

  it('avisa de que Windows vaciará lo más antiguo de la Papelera para hacer sitio (0.4.1)', async () => {
    const env = await open({
      recycleBins: { C: { bytes: 11 * GIB, items: 9, capacity: 12 * GIB } },
    });
    await confirm(env);
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toMatch(/borrará para siempre lo más antiguo/);
    expect(within(alert).queryByRole('button')).toBeNull();
  });

  it('una caché de shaders avisa de que la próxima carga de los juegos será lenta', async () => {
    const env = await open({}, (api) => ({
      buildPreview: async (...args) => {
        const plan = await api.buildPreview(...args);
        const items = plan.items.map((item, i) =>
          i === 0 ? { ...item, rule_id: 'nvidia-dxcache' } : item,
        );
        return { ...plan, items };
      },
    }));
    await confirm(env);
    const warned = screen.getAllByText(/la carga puede tardar varios minutos/);
    expect(warned).toHaveLength(1);
  });

  it('una herramienta rechazada al confirmar no se ofrece para copiar y ejecutar a mano', async () => {
    let refused = false;
    const env = await open({}, (api) => ({
      buildPreview: async (scan, ids) => {
        const preview = await api.buildPreview(scan, ids);
        for (const item of preview.items) {
          if (!refused || item.rule_id !== 'cache-npm') continue;
          item.command!.verification = 'untrusted';
          item.command!.reasons = [{ code: 'signature_modified', params: {} }];
        }
        return preview;
      },
    }));
    await waitFor(() => expect(box(/Caché de npm/).disabled).toBe(false));
    // Cambia entre elegir y confirmar (por ejemplo, alguien sustituye el programa).
    refused = true;
    await confirm(env);
    const row = await waitFor(() =>
      document.querySelector<HTMLElement>('.confirm-box[data-rule="cache-npm"]')!,
    );
    await env.user.click(within(row).getByRole('button', { name: /^Detalles/ }));
    const tech = row.querySelector<HTMLElement>('.confirm-tech')!;
    expect(tech.textContent).toContain('no te propone ejecutarlo a mano');
    expect(within(tech).queryByRole('button', { name: 'Copiar' })).toBeNull();
  });

  it('lo técnico va tras «Detalles», y simular no borra (REQ-007)', async () => {
    const env = await open();
    await confirm(env);
    const row = planRow('cache-npm');
    const tech = row.querySelector<HTMLElement>('.confirm-tech')!;
    expect(tech.hidden).toBe(true);
    await env.user.click(within(row).getByRole('button', { name: /^Detalles/ }));
    expect(tech.hidden).toBe(false);
    // 0.4.1: la ejecuta Spacewise; se ve la línea pegable, pero sin «Copiar».
    expect(tech.textContent).toContain(
      "& 'C:\\Program Files\\herramientas\\cache-npm.exe' --limpiar",
    );
    expect(tech.textContent).toContain('Lo ejecuta Spacewise al confirmar');
    expect(within(tech).queryByRole('button', { name: 'Copiar' })).toBeNull();
    expect(tech.textContent).toContain('cache-npm.exe');
    await env.user.click(within(tech).getByRole('button', { name: 'Simular sin borrar' }));
    await within(tech).findByText(/Simulación correcta/);
    expect(env.count('run_cleanup')).toBe(0);
  });

  it('la lista de archivos: buscador, motivo de los que no cuentan y hora del análisis (REQ-008)', async () => {
    const env = await open();
    await confirm(env);
    const npm = planRow('cache-npm');
    expect(within(npm).queryByRole('button', { name: /^Ver archivos/ })).toBeNull();
    expect(npm.textContent).toContain('npm decide qué sobra');
    await env.user.click(
      within(planRow('temp-usuario')).getByRole('button', { name: /^Ver archivos/ }),
    );
    const dialog = await screen.findByRole('dialog');
    await within(dialog).findByText('4 archivos, 3 GB.');
    expect(dialog.textContent).toContain('protegido: no se borra');
    expect(dialog.textContent).toContain('Según el análisis');
    await env.user.type(within(dialog).getByRole('searchbox'), 'bloque-1');
    await within(dialog).findByText(/^Archivos: 1 de 4/);
    expect(within(dialog).queryByText('indice.db')).toBeNull();
  });

  it('con otra limpieza en marcha el botón espera y se activa solo', async () => {
    const env = await open();
    env.controls.setBusy(true);
    await confirm(env);
    const wait = await within(foot()).findByRole('button', { name: 'Esperando…' });
    await env.user.click(wait);
    expect(env.count('run_cleanup')).toBe(0);
    env.controls.setBusy(false);
    await within(foot()).findByRole('button', { name: 'Limpiar 2 elegidas' }, { timeout: 4000 });
  });

  it('«Borrar para siempre» pide su propia confirmación antes de la de Windows (REQ-050)', async () => {
    const env = await open({ permanentDeleteCandidate: true });
    await confirm(env);
    // Solo se ofrece donde el motor lo permite.
    expect(within(planRow('temp-usuario')).queryByLabelText(/Borrar para siempre/)).toBeNull();
    const chrome = planRow('chrome-cache');
    await env.user.click(within(chrome).getByRole('button', { name: /^Detalles/ }));
    await env.user.click(within(chrome).getByRole('checkbox', { name: /Borrar para siempre/ }));
    expect(foot().textContent).toContain('2,5 GB se borrarán para siempre');
    await env.user.click(
      within(foot()).getByRole('button', { name: 'Continuar al borrado definitivo…' }),
    );
    const dialog = await screen.findByRole('dialog', { name: 'Borrar 2,5 GB para siempre' });
    expect(dialog.textContent).toContain('Caché de Chrome');
    expect(env.count('run_cleanup')).toBe(0);

    // Cancelar en Windows deja el plan como estaba.
    env.controls.setDialogAnswer('cancel');
    await env.user.click(within(dialog).getByRole('button', { name: 'Continuar' }));
    expect((await within(foot()).findByRole('alert')).textContent).toContain('Cancelaste');
    expect(env.last('run_cleanup')).toMatchObject({ permanentIds: [2] });
    expect(planRow('chrome-cache')).toBeTruthy();
  });

  it('cambiar las exclusiones anula el plan y lo dice (REQ-001)', async () => {
    const env = await open();
    await confirm(env);
    const settings = (await env.api.getSettings()).settings;
    await act(async () => {
      await env.api.setSettings({ ...settings, exclusions: ['D:\\Fotos'] });
    });
    await screen.findByRole('heading', { level: 1, name: /^Limpiar/ });
    expect((await screen.findByRole('alert')).textContent).toContain('ya no vale');
    expect(env.count('run_cleanup')).toBe(0);
  });
});

/** Un `runCleanup` que no acaba hasta que la prueba quiera. */
function held() {
  let release: (change?: (report: CleanReportDto) => void) => void = () => undefined;
  const override = (api: IpcApi): Partial<IpcApi> => ({
    runCleanup: async (...args) => {
      const report = await api.runCleanup(...args);
      return new Promise((resolve) => {
        release = (change) => {
          change?.(report);
          resolve(report);
        };
      });
    },
    cancelCleanup: () => Promise.resolve(),
  });
  const finish = (change?: (report: CleanReportDto) => void) =>
    act(async () => {
      release(change);
      await Promise.resolve();
    });
  return { override, finish };
}

async function running(env: Env) {
  await confirm(env);
  await env.user.click(within(foot()).getByRole('button', { name: 'Limpiar 2 elegidas' }));
  await screen.findByRole('heading', { level: 1, name: /2 de 2/ });
}

describe('progreso y resultado', () => {
  it('cuenta filas, «Detener» espera a lo que está a medias, y se ve desde otra pantalla (REQ-009)', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);

    await env.user.click(rail('Resumen'));
    expect(document.querySelector('.run-strip')!.textContent).toContain('2 de 2');
    // También mirando otro disco (REQ-001).
    await env.user.click(screen.getByRole('button', { name: /Datos \(D:\)/ }));
    const strip = document.querySelector<HTMLElement>('.run-strip')!;
    await env.user.click(within(strip).getByRole('button', { name: 'Ver' }));
    await env.user.click(await screen.findByRole('button', { name: 'Detener' }));
    await screen.findByText(/Corta la herramienta que esté en marcha/);

    await run.finish((report) => {
      report.cancelled = true;
      report.items[1]!.result = 'not_started';
      report.gain = { kind: 'none', bytes: 0, incomplete: false };
    });
    await screen.findByRole('heading', { level: 1, name: 'Paraste la limpieza' });
    expect(screen.getByText('Sin empezar: Caché de npm.')).toBeTruthy();
  });

  it('0.4.1: mientras se vacía la Papelera se ve que trabaja, y al acabar cuánto quedó libre', async () => {
    let release: () => void = () => undefined;
    const env = await open({}, (api) => ({
      emptyRecycleBin: async (letter) => {
        await new Promise<void>((resolve) => {
          release = resolve;
        });
        return api.emptyRecycleBin(letter);
      },
    }));
    await env.user.click(box(/Caché de npm/));
    await confirm(env);
    await env.user.click(within(foot()).getByRole('button', { name: /^Mover 3 GB/ }));
    await screen.findByRole('heading', { level: 1, name: '3 GB en la Papelera' });
    await env.user.click(screen.getByRole('button', { name: 'Vaciar la Papelera…' }));
    const dialog = await screen.findByRole('dialog', { name: /Papelera de Windows \(C:\)/ });
    await env.user.click(within(dialog).getByRole('button', { name: 'Vaciar' }));
    const working = await screen.findByText(/Vaciando la Papelera de Windows \(C:\)/);
    expect(working.closest('[aria-busy="true"]')).toBeTruthy();
    act(() => release());
    await screen.findByRole('heading', { level: 1, name: '5 GB más libres' });
    expect(screen.queryByText(/Vaciando la Papelera de/)).toBeNull();
  });

  it('lo de la Papelera no se anuncia como libre; vaciarla da lo ganado de verdad (REQ-010, REQ-012)', async () => {
    const env = await open();
    await env.user.click(box(/Caché de npm/));
    await confirm(env);
    await env.user.click(within(foot()).getByRole('button', { name: /^Mover 3 GB/ }));
    await screen.findByRole('heading', { level: 1, name: '3 GB en la Papelera' });
    expect(screen.getByText(/Siguen ocupando espacio/).textContent).not.toContain('más libres');

    await env.user.click(screen.getByRole('button', { name: 'Vaciar la Papelera…' }));
    const dialog = await screen.findByRole('dialog', { name: /Papelera de Windows \(C:\)/ });
    expect(env.count('empty_recycle_bin')).toBe(0);
    await env.user.click(within(dialog).getByRole('button', { name: 'Vaciar' }));
    // Había 2 GB antes de limpiar.
    await screen.findByRole('heading', { level: 1, name: '5 GB más libres' });
    expect(env.last('empty_recycle_bin')).toEqual({ letter: 'C' });

    await env.user.click(screen.getByRole('button', { name: 'Volver a Limpieza' }));
    await screen.findByRole('heading', { level: 1, name: /^Limpiar/ });
    await waitFor(() => expect(screen.queryByText('Archivos temporales del usuario')).toBeNull());
  });

  it('0.4.1: mientras limpia, cada paso terminado sale con su ✓ y lo que hizo, y el paso en curso dice cuánto lleva', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    const feed = await screen.findByRole('list', { name: 'Lo que ya terminó' });
    const done = within(feed).getAllByRole('listitem');
    expect(done).toHaveLength(1);
    expect(done[0]!.dataset.ok).toBe('true');
    expect(done[0]!.textContent).toMatch(/a la Papelera|Liberó/);
    const times = document.querySelector('.run-times')!;
    expect(times.textContent).toMatch(/^Este paso\d+ sEn total\d+ s$/);
    // Lo que manda queda en la parte fija; la lista, fuera de ella.
    const top = document.querySelector('.run-top')!;
    expect(top.contains(screen.getByRole('progressbar'))).toBe(true);
    expect(top.contains(screen.getByRole('button', { name: 'Detener' }))).toBe(true);
    expect(top.contains(feed)).toBe(false);
    await run.finish();
  });

  it('0.4.1: después de limpiar, una herramienta da la cifra medida, no «hasta»', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    await run.finish();
    const title = await screen.findByText('Caché de npm');
    const row = title.closest('li') ?? title.parentElement!.parentElement!;
    // El mock mide el 60 % de los 2 GB estimados.
    expect(row.textContent).toContain('1,2 GB');
    expect(row.textContent).not.toContain('hasta');
  });

  it('0.4.1: lo que no cupo en la Papelera se dice borrado para siempre, no «en la Papelera»', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    await run.finish((report) => {
      for (const item of report.items) {
        if (item.rule_id !== 'temp-usuario') continue;
        item.bin_overflowed = true;
        item.disk_freed = item.size_on_disk;
      }
    });
    await screen.findByText(/no cupieron en la Papelera y Windows los borró para siempre/);
    const title = screen.getByText('Archivos temporales del usuario');
    const row = title.closest('li')!;
    expect(row.textContent).toContain('No cupo en la Papelera');
  });

  it('una ganancia que no se pudo medir se dice, no se inventa (REQ-010)', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    await run.finish((report) => {
      report.gain = { kind: 'unknown', bytes: 0, incomplete: true };
    });
    await screen.findByText(/No se pudo medir cuánto espacio se liberó/);
  });

  it('lo que falló va primero, con motivo y consejo, y se reintenta solo eso (REQ-011)', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    await run.finish((report) => {
      report.items[0]!.result = 'skipped:in_use';
      report.moved_to_recycle_bin_bytes = 0;
    });
    await screen.findByRole('heading', { level: 1, name: 'Se limpiaron 1 de 2' });
    const first = document.querySelector<HTMLElement>('.confirm-row')!;
    expect(first.dataset['rule']).toBe('temp-usuario');
    expect(first.textContent).toContain('otro programa lo estaba usando');
    expect(first.textContent).toContain('Cierra el programa');

    const before = env.count('build_preview');
    await env.user.click(screen.getByRole('button', { name: 'Reintentar lo que falló' }));
    await waitFor(() => expect(env.count('run_cleanup')).toBe(2));
    expect(env.count('build_preview')).toBe(before + 1);
    expect(env.last('build_preview')).toMatchObject({ candidateIds: [0] });
  });

  it('con otra lista de recomendaciones no se ofrece reintentar: los ids son de otras carpetas (REQ-011)', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    await run.finish((report) => {
      report.items[0]!.result = 'skipped:in_use';
    });
    await screen.findByRole('button', { name: 'Reintentar lo que falló' });
    const settings = (await env.api.getSettings()).settings;
    await act(async () => {
      await env.api.setSettings({ ...settings, exclusions: ['D:\\Fotos'] });
    });
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Reintentar lo que falló' })).toBeNull(),
    );
    expect(screen.getByText(/^La lista cambió desde esta limpieza/)).toBeTruthy();
    expect(env.count('run_cleanup')).toBe(1);
  });

  it('si la lista cambia mientras se prepara el reintento, no se limpia nada (REQ-011)', async () => {
    const run = held();
    let gate: Promise<void> | null = null;
    let pass: () => void = () => undefined;
    const env = await open({}, (api) => ({
      ...run.override(api),
      buildPreview: async (...args) => {
        const preview = await api.buildPreview(...args);
        await gate;
        return preview;
      },
    }));
    await running(env);
    await run.finish((report) => {
      report.items[0]!.result = 'skipped:in_use';
    });
    gate = new Promise((resolve) => {
      pass = resolve;
    });
    await env.user.click(await screen.findByRole('button', { name: 'Reintentar lo que falló' }));
    const settings = (await env.api.getSettings()).settings;
    await act(async () => {
      await env.api.setSettings({ ...settings, exclusions: ['D:\\Fotos'] });
    });
    await act(async () => {
      pass();
      await Promise.resolve();
    });
    await waitFor(() => expect(env.count('build_preview')).toBeGreaterThan(1));
    expect(env.count('run_cleanup')).toBe(1);
  });

  it('una fila parada a medias dice cuántas carpetas se limpiaron (REQ-009)', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    await run.finish((report) => {
      const first = report.items[0]!;
      report.cancelled = true;
      report.items = [
        { ...first, result: 'moved_to_recycle_bin' },
        { ...first, id: 90, result: 'not_started' },
        { ...first, id: 91, result: 'not_started' },
      ];
    });
    await screen.findByRole('heading', { level: 1, name: 'Paraste la limpieza' });
    const row = document.querySelector<HTMLElement>('.confirm-row')!;
    expect(row.dataset['state']).toBe('part');
    expect(row.textContent).toContain('1 de 3 carpetas');
    expect(screen.queryByText(/^Sin empezar:/)).toBeNull();
  });

  it('lo que se quedó a propósito al borrar para siempre no es un fallo (REQ-003)', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    await run.finish((report) => {
      report.items = [
        {
          ...report.items[0]!,
          action: 'permanent_delete',
          result: 'freed',
          contents_kept: 3,
          disk_freed: 5_000_000,
        },
      ];
      report.moved_to_recycle_bin_bytes = 0;
      report.gain = { kind: 'measured', bytes: 5_000_000, incomplete: false };
    });
    await screen.findByRole('list', { name: 'Limpiadas' });
    const row = document.querySelector<HTMLElement>('.confirm-row')!;
    expect(row.dataset['state']).toBe('done');
    expect(row.textContent).toContain('Borrado para siempre.');
    const main = document.querySelector('main')!.textContent;
    expect(main).not.toMatch(/no se (limpió|pudo limpiar)/i);
    expect(screen.queryByRole('button', { name: 'Reintentar lo que falló' })).toBeNull();
    expect(row.textContent).toContain('3 elementos recientes, protegidos o de la nube');
  });

  it('una carpeta con algo en uso se limpia a medias y no dice que no se limpió nada (REQ-011)', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    await run.finish((report) => {
      report.items = [report.items[0]!];
      report.items[0] = {
        ...report.items[0]!,
        result: 'contents_moved_to_recycle_bin',
        contents_recycled: 4,
        contents_failed: 2,
      };
      // Sin el análisis delante no se puede medir cuánto fue.
      report.moved_to_recycle_bin_bytes = 0;
      report.gain = { kind: 'none', bytes: 0, incomplete: false };
    });
    await screen.findByRole('heading', { level: 1, name: 'Se limpió solo una parte' });
    const main = document.querySelector('main')!.textContent;
    expect(main).toContain('Una parte está en la Papelera');
    expect(main).toContain('2 elementos siguen en su sitio');
    expect(main).toContain('Cierra el programa');
    expect(main).not.toContain('No se borró nada');
    expect(screen.getByRole('button', { name: 'Vaciar la Papelera…' })).toBeTruthy();
    // Desde otra pantalla tampoco se da por terminada.
    await env.user.click(screen.getByRole('button', { name: 'Historial' }));
    expect(await screen.findByText(/quedó a medias/)).toBeTruthy();
  });

  it('una limpieza rechazada no llegó a empezar y lo dice (REQ-011)', async () => {
    const env = await open({}, () => ({
      runCleanup: () => Promise.reject(new IpcError('Rejected', 'hay una carpeta excluida')),
    }));
    await confirm(env);
    await env.user.click(within(foot()).getByRole('button', { name: 'Limpiar 2 elegidas' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('No se borró nada');
    expect(alert.textContent).not.toContain('se interrumpió');
  });

  it('si la limpieza se interrumpe, no se afirma que no se borró nada', async () => {
    const env = await open({}, () => ({
      runCleanup: () => Promise.reject(new IpcError('Internal', 'se cerró el motor')),
    }));
    await confirm(env);
    await env.user.click(within(foot()).getByRole('button', { name: 'Limpiar 2 elegidas' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('se cerró el motor');
    expect(alert.textContent).not.toContain('No se borró nada');
  });
});

describe('administrador', () => {
  it('desde una carpeta abierta a otras cuentas dice por qué no se ofrece', async () => {
    await open({ elevatedCandidates: true, elevationBlocked: true });
    await waitFor(() =>
      expect(document.body.textContent).toContain(
        'Las limpiezas que necesitan administrador no se ofrecen desde esta carpeta',
      ),
    );
    expect(screen.queryByRole('heading', { level: 2, name: 'Necesita administrador' })).toBeNull();
  });

  it('va con su propio botón y solo con lo suyo', async () => {
    const env = await open({ elevatedCandidates: true });
    const group = (
      await screen.findByRole('heading', { level: 2, name: 'Necesita administrador' })
    ).closest('section')!;
    await env.user.click(within(group).getByRole('button', { name: 'Elige qué limpiar' }));
    expect(document.activeElement?.closest('section')).toBe(group);
    expect(env.count('run_elevated_rules')).toBe(0);
    await env.user.click(within(group).getByRole('checkbox', { name: /Instalación anterior/ }));
    // No entra en la limpieza normal.
    expect(foot().textContent).toContain('2 elegidas');
    await env.user.click(
      within(group).getByRole('button', { name: 'Limpiar como administrador…' }),
    );
    await waitFor(() => expect(env.count('run_elevated_rules')).toBe(1));
    // Lo ganado se mide, como en cualquier limpieza (REQ-010).
    await screen.findByRole('heading', { level: 1, name: /más libres$/ });
  });

  it('se limpia la regla entera: ni casillas por carpeta ni encargos a medias (REQ-003)', async () => {
    const env = await open({ elevatedCandidates: true });
    await screen.findByRole('heading', { level: 2, name: 'Necesita administrador' });
    const row = document.querySelector<HTMLElement>('[data-rule="windows-update-cache"]')!;
    await env.user.click(within(row).getByRole('button', { name: /^Carpetas de/ }));
    expect(within(row).getAllByRole('checkbox')).toHaveLength(1);
    expect(row.textContent).toContain('va entera');
    await env.user.click(within(row).getByRole('checkbox'));
    await env.user.click(screen.getByRole('button', { name: 'Limpiar como administrador…' }));
    await waitFor(() =>
      expect(env.last('run_elevated_rules')).toMatchObject({ candidateIds: [7, 8] }),
    );
  });

  it('lo que falló va primero y se reintenta solo eso (REQ-011)', async () => {
    const env = await open({ elevatedCandidates: true }, (api) => ({
      runElevatedRules: async (...args) => {
        const report = await api.runElevatedRules(...args);
        const old = report.items.find((i) => i.rule_id === 'windows-old');
        if (old !== undefined) Object.assign(old, { result: 'in_use', freed_bytes: 0 });
        return report;
      },
    }));
    await env.user.click(await screen.findByRole('checkbox', { name: /Instalación anterior/ }));
    await env.user.click(box(/Descargas de Windows Update/));
    await env.user.click(screen.getByRole('button', { name: 'Limpiar como administrador…' }));
    await screen.findByRole('heading', { level: 1, name: 'Se limpiaron 1 de 2' });
    expect(document.querySelector('.confirm-row')!.textContent).toContain('Instalación anterior');
    await env.user.click(screen.getByRole('button', { name: 'Reintentar lo que falló' }));
    await waitFor(() => expect(env.count('run_elevated_rules')).toBe(2));
    expect(env.last('run_elevated_rules')).toMatchObject({ candidateIds: [9] });
  });
});

describe('Papelera (REQ-012)', () => {
  it('sale en Limpieza y en Resumen con su tamaño, también sin análisis', async () => {
    const mock = createMockIpc({ recycleBins: { C: { bytes: 2 * GIB, items: 3 } } });
    const user = userEvent.setup();
    render(<App api={mock.api} language="es" />);
    await screen.findByText('En la Papelera: 2 GB');
    await user.click(rail('Limpieza'));
    expect(screen.getByRole('region', { name: 'Papelera' }).textContent).toContain('2 GB');
    // Un disco sin Papelera no la ofrece.
    await user.click(screen.getByRole('button', { name: /Datos \(D:\)/ }));
    await waitFor(() => expect(screen.queryByRole('region', { name: 'Papelera' })).toBeNull());
  });

  it('los pasos a mano son texto sin «Copiar»; solo la línea de PowerShell lo lleva (REQ-003)', async () => {
    const env = await open();
    const more = await screen.findByText(/^Para hacer a mano/);
    await env.user.click(more);
    const row = document.querySelector<HTMLElement>('.clean-row[data-rule="docker-prune"]')!;
    const toggle = row.querySelector<HTMLElement>('.clean-open');
    if (toggle !== null) await env.user.click(toggle);
    const steps = await within(row).findByText(/Troubleshoot > Clean \/ Purge data/);
    expect(steps.closest('.clean-copy')).toBeNull();
    expect(steps.closest('p')!.querySelector('button')).toBeNull();
    const copies = within(row).getAllByRole('button', { name: 'Copiar' });
    expect(copies).toHaveLength(1);
    expect(copies[0]!.closest('.clean-copy')!.textContent).toContain('docker builder prune -f');
  });

  it('al confirmar, lo que se libera va antes y lo de la Papelera aparte (REQ-006)', async () => {
    const env = await open();
    await env.user.click(box(/Caché de npm/));
    await confirm(env);
    const free = await screen.findByText('Se libera al confirmar');
    const bin = screen.getByText('Va a la Papelera: sigue ocupando hasta que la vacíes');
    expect(free.compareDocumentPosition(bin) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('0.4.1: la Papelera llenada desde fuera se ve al volver a la ventana', async () => {
    let items = 0;
    const env = await open({}, () => ({
      getRecycleBin: () => Promise.resolve({ bytes: items * GIB, items }),
    }));
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Vaciar la Papelera…' })).toBeNull(),
    );
    // Se borra algo en el Explorador y se vuelve a la app.
    items = 2;
    window.dispatchEvent(new Event('focus'));
    await screen.findByRole('button', { name: 'Vaciar la Papelera…' });
    expect(env.user).toBeTruthy();
  });

  it('la pregunta lleva el tamaño de ahora, no el que se leyó antes', async () => {
    let size = 2 * GIB;
    const env = await open({}, () => ({
      getRecycleBin: () => Promise.resolve({ bytes: size, items: 3 }),
    }));
    await screen.findByRole('button', { name: 'Vaciar la Papelera…' });
    size = 7 * GIB;
    await env.user.click(screen.getByRole('button', { name: 'Vaciar la Papelera…' }));
    await screen.findByRole('dialog', { name: /7 GB/ });
  });

  it('si cambió desde la pregunta, dice que no se borró nada', async () => {
    const env = await open();
    env.controls.failNext('empty_recycle_bin', 'Rejected', 'creció');
    await env.user.click(screen.getByRole('button', { name: 'Vaciar la Papelera…' }));
    await env.user.click(await screen.findByRole('button', { name: 'Vaciar' }));
    await screen.findByText(/cambió desde la pregunta/);
  });
});

describe('0.4.2: esperas que se ven', () => {
  it('al continuar se bloquea la lista y sale una barra de carga hasta que está el plan', async () => {
    let release: () => void = () => undefined;
    let hold = false;
    const env = await open({}, (api) => ({
      buildPreview: async (...args) => {
        if (hold) await new Promise<void>((resolve) => (release = resolve));
        return api.buildPreview(...args);
      },
    }));
    await waitFor(() => expect(screen.queryByText(/^Comprobando/)).toBeNull());
    hold = true;
    await env.user.click(screen.getByRole('button', { name: 'Continuar' }));
    const body = document.querySelector<HTMLElement>('.clean-body')!;
    await waitFor(() => expect(body.hasAttribute('inert')).toBe(true));
    expect(foot().textContent).toContain('Preparando la lista');
    expect(foot().querySelector('.loader')).toBeTruthy();
    hold = false;
    await act(async () => {
      release();
      await Promise.resolve();
    });
    await screen.findByRole('heading', { level: 1, name: 'Esto es lo que se va a limpiar' });
  });

  it('tras dar permiso a una herramienta se ve que se comprueba otra vez, no el aviso viejo', async () => {
    let release: () => void = () => undefined;
    let hold = false;
    const env = await open({}, (api) => ({
      confirmUnknownTool: async (...args) => {
        const answer = await api.confirmUnknownTool(...args);
        hold = true;
        return answer;
      },
      buildPreview: async (...args) => {
        if (hold) await new Promise<void>((resolve) => (release = resolve));
        return api.buildPreview(...args);
      },
    }));
    const button = await screen.findByRole('button', { name: /^Dar permiso a/ });
    await env.user.click(button);
    const row = document.querySelector<HTMLElement>('.clean-row[data-rule="windows-update"]')!;
    await within(row).findByText(/Permiso dado\. Comprobando/);
    expect(row.querySelector('.loader')).toBeTruthy();
    expect(row.textContent).not.toContain('aún no reconoce esta versión');
    hold = false;
    await act(async () => {
      release();
      await Promise.resolve();
    });
    await waitFor(() => expect(row.textContent).toContain('está verificado'));
  });
});

describe('0.4.2: vista de terminal', () => {
  it('sale bajo la barra, fija arriba, con el comando del paso en marcha y lo que responde', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    const term = await screen.findByRole('region', { name: 'Vista de terminal' });
    expect(term.textContent).toContain('Limpiando la caché');
    expect(term.querySelector('.run-term-command')!.textContent!.length).toBeGreaterThan(4);
    const after = Node.DOCUMENT_POSITION_FOLLOWING;
    const bar = document.querySelector('.progress-bar')!;
    expect(bar.compareDocumentPosition(term) & after).toBeTruthy();
    expect(document.querySelector('.run-top')!.contains(term)).toBe(true);
    expect(term.querySelectorAll('.run-term-command')).toHaveLength(1);
    expect(screen.getByText(/La cifra buena es la de la lista/)).toBeTruthy();
    await run.finish();
  });

  it('no sale si solo se manda a la Papelera', async () => {
    const run = held();
    const env = await open({}, run.override);
    await env.user.click(box(/Caché de npm/));
    await confirm(env);
    await env.user.click(within(foot()).getByRole('button', { name: /^Mover 3 GB/ }));
    await screen.findByRole('button', { name: 'Detener' });
    expect(screen.queryByRole('region', { name: 'Vista de terminal' })).toBeNull();
    await run.finish();
  });

  it('una herramienta callada se dice que trabaja, con lo liberado; y uv avisa de que tarda', async () => {
    const run = held();
    type Output = Parameters<Parameters<IpcApi['onCleanupOutput']>[0]>[0];
    type Progress = Parameters<Parameters<IpcApi['onCleanupProgress']>[0]>[0];
    const outputs: ((event: Output) => void)[] = [];
    const steps: ((event: Progress) => void)[] = [];
    let lastStep: Progress | null = null;
    const env = await open({}, (api) => ({
      ...run.override(api),
      onCleanupOutput: (handler) => {
        outputs.push(handler);
        return Promise.resolve(() => undefined);
      },
      onCleanupProgress: (handler) => {
        steps.push(handler);
        return api.onCleanupProgress((event) => {
          lastStep = event;
          handler(event);
        });
      },
    }));
    await running(env);
    const step = lastStep!;
    act(() => {
      for (const handler of steps) handler({ ...step, rule_id: 'uv-cache' });
      for (const handler of outputs) {
        handler({ plan_id: step.plan_id, id: step.id, lines: [], freed: 2 * GIB });
      }
    });
    const term = await screen.findByRole('region', { name: 'Vista de terminal' });
    expect(term.textContent).toContain('no ha escrito nada todavía, pero sigue trabajando');
    expect(term.textContent).toContain('2 GB liberados hasta ahora');
    expect(screen.getByText(/uv revisa uno a uno/)).toBeTruthy();
    await run.finish();
  });

  it('pararla después de liberar 2 GB no dice que no se borró nada', async () => {
    const run = held();
    const env = await open({}, run.override);
    await running(env);
    await run.finish((report) => {
      const tool = report.items.find((i) => i.action === 'command')!;
      report.cancelled = true;
      report.items = [{ ...tool, result: 'command_not_run:cancelled', disk_freed: 2 * GIB }];
      report.gain = { kind: 'measured', bytes: 2 * GIB, incomplete: false };
    });
    await screen.findByRole('heading', { level: 1, name: 'Paraste la limpieza' });
    const main = screen.getByRole('main').textContent;
    expect(main).not.toContain('No se borró nada');
    expect(main).toContain('antes de parar liberó 2 GB');
  });
});

describe('0.4.2: con dos discos analizados', () => {
  async function failedOnC() {
    const run = held();
    const env = await open({}, run.override);
    // También D, y de vuelta a C para limpiar.
    await env.user.click(screen.getByRole('button', { name: /Datos \(D:\)/ }));
    await env.user.click(await screen.findByRole('button', { name: /Analizar ahora/ }));
    await screen.findByRole('heading', { level: 2, name: 'Se vuelve a crear solo' });
    await env.user.click(screen.getByRole('button', { name: /Windows \(C:\)/ }));
    await screen.findByRole('heading', { level: 2, name: 'Se vuelve a crear solo' });
    await running(env);
    await run.finish((report) => {
      report.items[0]!.result = 'skipped:in_use';
    });
    await screen.findByRole('button', { name: 'Reintentar lo que falló' });
    await env.user.click(screen.getByRole('button', { name: /Datos \(D:\)/ }));
    return env;
  }

  it('«Reintentar» lo de C mirando D sigue valiendo', async () => {
    const env = await failedOnC();
    const before = env.count('run_cleanup');
    await env.user.click(await screen.findByRole('button', { name: 'Reintentar lo que falló' }));
    await waitFor(() => expect(env.count('run_cleanup')).toBe(before + 1));
    expect(screen.queryByText(/no son de un análisis hecho en esta sesión/)).toBeNull();
  });

  it('si la lista de C cambia mirando D, ya no se ofrece reintentar', async () => {
    const env = await failedOnC();
    await screen.findByRole('button', { name: 'Reintentar lo que falló' });
    const settings = (await env.api.getSettings()).settings;
    await act(async () => {
      await env.api.setSettings({ ...settings, exclusions: ['C:\\Temp'] });
    });
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Reintentar lo que falló' })).toBeNull(),
    );
    expect(env.count('run_cleanup')).toBe(1);
  });
});
