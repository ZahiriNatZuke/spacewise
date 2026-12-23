import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';

import { AppProvider, useApp } from '../../app/state';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { DeleteLocalDataDto, IpcApi } from '../../ipc/types';
import { readingGroup } from './groups';
import { SettingsScreen } from './SettingsScreen';

function withOverrides(api: IpcApi, overrides: Partial<IpcApi>): IpcApi {
  return Object.assign(Object.create(api) as IpcApi, overrides);
}

function SizeProbe() {
  const { state } = useApp();
  return (
    <>
      <output aria-label="modo">{state.sizeMode}</output>
      <output aria-label="tema">{state.theme}</output>
      <output aria-label="pantalla">{state.view}</output>
    </>
  );
}

function setup(api: IpcApi) {
  return render(
    <I18nProvider initial="es">
      <AppProvider api={api}>
        <SettingsScreen />
        <SizeProbe />
      </AppProvider>
    </I18nProvider>,
  );
}

/** Abre un grupo del índice. */
async function openGroup(
  user: ReturnType<typeof userEvent.setup>,
  name: 'General' | 'Qué se limpia' | 'Privacidad' | 'Avanzado',
) {
  const index = await screen.findByRole('navigation', { name: 'Grupos de ajustes' });
  await user.click(within(index).getByRole('button', { name }));
}

beforeEach(() => {
  window.localStorage.clear();
});

describe('Ajustes: tamaño', () => {
  it('empieza en disco y cambiar a lógico lo deja en el estado y lo guarda', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Avanzado');
    await screen.findByRole('heading', { name: 'Tamaño que se muestra' });
    expect(screen.getByLabelText('modo').textContent).toBe('disk');
    expect(screen.getByRole('button', { name: 'En disco' }).getAttribute('aria-pressed')).toBe(
      'true',
    );

    await user.click(screen.getByRole('button', { name: 'Lógico' }));
    expect(screen.getByLabelText('modo').textContent).toBe('logical');
    expect(window.localStorage.getItem('spacewise.sizeMode')).toBe('logical');
  });
});

describe('Ajustes: idioma', () => {
  it('cambiar a inglés traduce la pantalla', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await screen.findByRole('heading', { name: 'Tema' });
    await user.selectOptions(screen.getByRole('combobox', { name: 'Idioma' }), 'English');
    expect(await screen.findByRole('heading', { name: 'Theme' })).toBeTruthy();
  });
});

describe('Ajustes: tema', () => {
  it('ofrece Sistema, Claro y Oscuro, con Sistema por defecto', async () => {
    const { api } = createMockIpc();
    setup(api);
    await screen.findByRole('heading', { name: 'Tema' });
    for (const [name, pressed] of [
      ['Sistema', 'true'],
      ['Claro', 'false'],
      ['Oscuro', 'false'],
    ] as const) {
      expect(screen.getByRole('button', { name }).getAttribute('aria-pressed')).toBe(pressed);
    }
  });

  it('elegir Oscuro se aplica al momento y se guarda en los ajustes', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await user.click(await screen.findByRole('button', { name: 'Oscuro' }));

    expect(screen.getByLabelText('tema').textContent).toBe('dark');
    expect(screen.getByRole('button', { name: 'Oscuro' }).getAttribute('aria-pressed')).toBe(
      'true',
    );
    await waitFor(async () => expect((await api.getSettings()).settings.theme).toBe('dark'));
    const sets = controls.calls().filter((c) => c.command === 'set_settings');
    expect(sets.at(-1)?.args).toEqual({
      settings: {
        version: 7,
        markers: {},
        updates_enabled: true,
        language: 'es',
        theme: 'dark',
        accent: 'spacewise',
        crash_reports: 'ask',
        material: 'solid',
        exclusions: [],
        welcome_seen: true,
      },
    });
  });

  it('si el backend no guarda el tema, vuelve al anterior y se explica', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const claro = await screen.findByRole('button', { name: 'Claro' });
    controls.failNext('set_settings', 'ReadOnly', 'ajustes en solo lectura');
    await user.click(claro);
    expect((await screen.findByRole('alert')).textContent).toContain('ajustes en solo lectura');
    expect(screen.getByLabelText('tema').textContent).toBe('system');
  });

  it('un tema guardado se aplica al abrir la app', async () => {
    const { api } = createMockIpc();
    await api.setSettings({ ...(await api.getSettings()).settings, theme: 'light' });
    setup(api);
    await waitFor(() => expect(screen.getByLabelText('tema').textContent).toBe('light'));
  });
});

describe('Ajustes: ya no hay rutas de marcadores', () => {
  it('no muestra campos para carpeta de proyectos, unidad D ni biblioteca de Steam', async () => {
    const { api } = createMockIpc();
    setup(api);
    await screen.findByRole('heading', { name: 'Tema' });
    expect(screen.queryByText('Rutas de los marcadores')).toBeNull();
    expect(screen.queryByLabelText(/Ruta de/)).toBeNull();
    expect(screen.queryByText(/Unidad de datos/)).toBeNull();
    expect(screen.queryByRole('button', { name: 'Guardar rutas' })).toBeNull();
  });
});

describe('Ajustes: actualizaciones', () => {
  it('apagar la comprobación persiste y «Buscar ahora» dice que está apagada', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const toggle = await screen.findByRole('checkbox', {
      name: 'Buscar actualizaciones al abrir la app',
    });
    expect((toggle as HTMLInputElement).checked).toBe(true);
    await user.click(toggle);

    await waitFor(async () =>
      expect((await api.getSettings()).settings.updates_enabled).toBe(false),
    );
    expect((toggle as HTMLInputElement).checked).toBe(false);
    const sets = controls.calls().filter((c) => c.command === 'set_settings');
    expect(sets.at(-1)?.args).toEqual({
      settings: {
        version: 7,
        markers: {},
        updates_enabled: false,
        language: 'es',
        theme: 'system',
        accent: 'spacewise',
        crash_reports: 'ask',
        material: 'solid',
        exclusions: [],
        welcome_seen: true,
      },
    });

    await user.click(screen.getByRole('button', { name: 'Buscar ahora' }));
    expect(await screen.findByText('Las actualizaciones están apagadas.')).toBeTruthy();
  });

  it('si el guardado falla, el interruptor vuelve a su valor y se explica', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const toggle = await screen.findByRole('checkbox', {
      name: 'Buscar actualizaciones al abrir la app',
    });
    controls.failNext('set_settings', 'ReadOnly', 'ajustes en solo lectura');
    await user.click(toggle);
    expect((await screen.findByRole('alert')).textContent).toContain('ajustes en solo lectura');
    expect((toggle as HTMLInputElement).checked).toBe(true);
  });

  it('«Buscar ahora» con versión nueva abre el diálogo de actualización', async () => {
    const { api, controls } = createMockIpc();
    controls.setAvailableUpdate('1.2.0');
    const user = userEvent.setup();
    setup(api);
    await user.click(await screen.findByRole('button', { name: 'Buscar ahora' }));
    const dialog = await screen.findByRole('dialog', { name: 'Hay una versión nueva' });
    expect(dialog.textContent).toContain('1.2.0');
  });

  it('sin versión nueva dice que ya está al día', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await user.click(await screen.findByRole('button', { name: 'Buscar ahora' }));
    expect(await screen.findByText('Tienes la última versión.')).toBeTruthy();
  });
});

describe('Ajustes: borrar datos locales', () => {
  it('pide confirmación, avisa de las tareas programadas y cancelar no borra nada', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Avanzado');
    await user.click(screen.getByRole('button', { name: 'Borrar datos locales…' }));
    const dialog = await screen.findByRole('dialog', { name: '¿Borrar los datos locales?' });
    expect(dialog.textContent).toContain('tareas programadas');
    expect(controls.calls().some((c) => c.command === 'delete_local_data')).toBe(false);

    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(controls.calls().some((c) => c.command === 'delete_local_data')).toBe(false);
  });

  it('Escape también cancela', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Avanzado');
    await user.click(screen.getByRole('button', { name: 'Borrar datos locales…' }));
    await screen.findByRole('dialog');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(controls.calls().some((c) => c.command === 'delete_local_data')).toBe(false);
  });

  it('al confirmar borra y el resultado cuenta las tareas quitadas', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Avanzado');
    await user.click(screen.getByRole('button', { name: 'Borrar datos locales…' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Borrar' }));

    const result = await screen.findByRole('dialog', { name: 'Datos locales borrados' });
    expect(controls.calls().filter((c) => c.command === 'delete_local_data')).toHaveLength(1);
    expect(result.textContent).toContain('Archivos quitados: 4');
    expect(result.textContent).toContain('Tareas programadas quitadas: 1');
    expect(within(result).queryByText(/no se pudieron quitar/i)).toBeNull();
  });

  it('el resultado lista las tareas que no se pudieron quitar, como texto', async () => {
    const { api } = createMockIpc();
    const failing: DeleteLocalDataDto = {
      removed_files: 1,
      removed_dirs: 0,
      failed_count: 1,
      failed: ['C:\\Users\\user\\<b>raro</b>.json'],
      tasks_removed: 2,
      tasks_failed_count: 2,
      tasks_failed: ['Spacewise\\Semanal', 'Spacewise\\<script>x</script>'],
    };
    const user = userEvent.setup();
    setup(withOverrides(api, { deleteLocalData: () => Promise.resolve(failing) }));
    await openGroup(user, 'Avanzado');
    await user.click(screen.getByRole('button', { name: 'Borrar datos locales…' }));
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Borrar' }),
    );

    const result = await screen.findByRole('dialog', { name: 'Datos locales borrados' });
    expect(result.textContent).toContain('Tareas programadas quitadas: 2');
    expect(result.textContent).toContain('No se pudieron quitar 2 tareas programadas');
    expect(result.textContent).toContain('Spacewise\\Semanal');
    expect(result.textContent).toContain('<script>x</script>');
    expect(result.querySelector('script')).toBeNull();
    expect(result.querySelector('b')).toBeNull();
    expect(result.textContent).toContain('No se pudo quitar 1 elemento');
  });

  it('un fallo del borrado se explica y deja el diálogo abierto', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Avanzado');
    await user.click(screen.getByRole('button', { name: 'Borrar datos locales…' }));
    const dialog = await screen.findByRole('dialog');
    controls.failNext('delete_local_data', 'Busy', 'hay una limpieza en curso');
    await user.click(within(dialog).getByRole('button', { name: 'Borrar' }));
    expect((await within(dialog).findByRole('alert')).textContent).toContain(
      'hay una limpieza en curso',
    );
    expect(screen.getByRole('dialog', { name: '¿Borrar los datos locales?' })).toBeTruthy();
  });
});

describe('Ajustes: versión portable', () => {
  it('avisa de que las tareas programadas no se tocan', async () => {
    const mock = createMockIpc();
    mock.controls.setPortable(true);
    const user = userEvent.setup();
    setup(mock.api);
    await openGroup(user, 'Avanzado');
    await user.click(screen.getByRole('button', { name: 'Borrar datos locales…' }));
    expect(screen.getByText(/No se tocan las tareas programadas de Windows/)).toBeTruthy();
    expect(screen.queryByText(/También se quitan las tareas programadas/)).toBeNull();
  });

  it('en la versión instalada avisa de que se quitan las tareas', async () => {
    const mock = createMockIpc();
    const user = userEvent.setup();
    setup(mock.api);
    await openGroup(user, 'Avanzado');
    await user.click(screen.getByRole('button', { name: 'Borrar datos locales…' }));
    expect(screen.getByText(/También se quitan las tareas programadas/)).toBeTruthy();
  });
});

describe('Ajustes: grupos (REQ-026)', () => {
  it('cada grupo enseña lo suyo y empieza en General', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await screen.findByRole('heading', { name: 'Idioma' });
    // Esta fila espera a saber si hay servicio de informes.
    await screen.findByRole('heading', { name: 'Enviar informes de error' });
    const headings = (level: number) =>
      screen.getAllByRole('heading', { level }).map((h) => h.textContent);
    // Una sola pantalla: los grupos y todos sus ajustes a la vez, sin abrir nada.
    expect(headings(2)).toEqual(['General', 'Qué se limpia', 'Privacidad', 'Avanzado']);
    expect(headings(3)).toEqual(
      expect.arrayContaining([
        'Idioma',
        'Tema',
        'Color de acento',
        'Fondo de la ventana',
        'Patrones además del color',
        'Enviar informes de error',
        'Buscar actualizaciones al abrir la app',
        'Carpetas que no se tocan',
        'Herramientas permitidas',
        'Limpieza programada',
        'Tamaño que se muestra',
        'Análisis guardados',
        'Datos locales',
      ]),
    );
    await openGroup(user, 'Avanzado');
    expect(screen.getByRole('button', { name: 'Avanzado' }).getAttribute('aria-current')).toBe(
      'true',
    );
    expect(document.activeElement).toBe(screen.getByRole('heading', { name: 'Avanzado' }));
    expect(screen.getByRole('heading', { name: 'Idioma' })).not.toBeNull();
  });

  it('el índice marca el grupo que se está leyendo', () => {
    expect(readingGroup([16, 500, 900, 1200], false)).toBe('general');
    expect(readingGroup([-400, 100, 500, 900], false)).toBe('cleaning');
    expect(readingGroup([-400, 300, 500, 900], true)).toBe('advanced');
  });

  it('la limpieza programada ya no se configura aquí: lleva a Limpieza', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Qué se limpia');
    await user.click(screen.getByRole('button', { name: 'Ir a Limpieza' }));
    expect(screen.getByLabelText('pantalla').textContent).toBe('cleanup');
    expect(controls.calls().some((c) => c.command === 'list_scheduled')).toBe(false);
  });

  it('el rojo lleno solo sale dentro de un diálogo', async () => {
    const { api } = createMockIpc({ savedScans: ['C'] });
    const user = userEvent.setup();
    setup(api);
    for (const name of ['General', 'Qué se limpia', 'Privacidad', 'Avanzado'] as const) {
      await openGroup(user, name);
      expect(document.querySelector('.btn-danger')).toBeNull();
    }
    for (const name of ['Borrar análisis…', 'Borrar datos locales…']) {
      const button = screen.getByRole('button', { name });
      await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(false));
      await user.click(button);
      expect(document.querySelectorAll('.btn-danger')).toHaveLength(1);
      expect(screen.getByRole('dialog').querySelector('.btn-danger')).not.toBeNull();
      await user.keyboard('{Escape}');
    }
  });
});

describe('Ajustes: herramientas permitidas (REQ-013)', () => {
  const tools = [
    {
      id: 'a'.repeat(64),
      path: 'C:\\Programas\\pnpm\\pnpm.exe',
      approved_at_ms: new Date(2026, 11, 14, 12).getTime(),
    },
    { id: 'b'.repeat(64) },
  ];

  it('lista ruta y fecha, y «sin datos» para los permisos anteriores', async () => {
    const { api } = createMockIpc({ approvedTools: tools });
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Qué se limpia');
    const list = await screen.findByRole('list', { name: 'Herramientas permitidas' });
    const [known, old] = within(list).getAllByRole('listitem');
    expect(known?.textContent).toContain('C:\\Programas\\pnpm\\pnpm.exe');
    expect(known?.textContent).toMatch(/permitida el .*2026/);
    expect(old?.textContent).toContain('Sin datos · permitida antes de la versión 0.4');
    expect(old?.textContent).toContain('bbbbbbbbbbbb');
  });

  it('retirar quita solo ese permiso y lleva el foco al aviso', async () => {
    const { api, controls } = createMockIpc({ approvedTools: tools });
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Qué se limpia');
    await user.click(await screen.findByRole('button', { name: 'Retirar permiso pnpm.exe' }));
    const notice = await screen.findByText('Permiso retirado. Spacewise volverá a pedírtelo.');
    await waitFor(() => expect(document.activeElement).toBe(notice));
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Retirar permiso pnpm.exe' })).toBeNull(),
    );
    expect(controls.calls().filter((c) => c.command === 'revoke_approved_tool')).toEqual([
      { command: 'revoke_approved_tool', args: { approvalId: 'a'.repeat(64) } },
    ]);
    expect(await api.listApprovedTools()).toHaveLength(1);
  });

  it('si la lista no se puede leer lo dice, y no la enseña vacía', async () => {
    const { api, controls } = createMockIpc({ approvedTools: tools });
    controls.failNext('list_approved_tools', 'Failed', 'archivo dañado');
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Qué se limpia');
    expect((await screen.findByRole('alert')).textContent).toContain('Siguen guardados');
    expect(screen.queryByText('No has permitido ninguna.')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(await screen.findByRole('list', { name: 'Herramientas permitidas' })).toBeTruthy();
  });

  it('si retirar falla, dice por qué y el permiso sigue', async () => {
    const { api, controls } = createMockIpc({ approvedTools: tools });
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Qué se limpia');
    const button = await screen.findByRole('button', { name: 'Retirar permiso pnpm.exe' });
    controls.failNext('revoke_approved_tool', 'Busy', 'hay una limpieza en curso');
    await user.click(button);
    expect((await screen.findByRole('alert')).textContent).toContain('hay una limpieza en curso');
    expect(await screen.findByRole('button', { name: 'Retirar permiso pnpm.exe' })).toBeTruthy();
  });
});

describe('Ajustes: patrones para daltonismo', () => {
  it('empieza apagado; al activarlo marca <html> y lo guarda', async () => {
    const mock = createMockIpc();
    const user = userEvent.setup();
    setup(mock.api);
    const toggle = await screen.findByRole('checkbox', { name: 'Patrones además del color' });
    expect((toggle as HTMLInputElement).checked).toBe(false);
    expect(document.documentElement.hasAttribute('data-patterns')).toBe(false);
    await user.click(toggle);
    expect(document.documentElement.getAttribute('data-patterns')).toBe('on');
    expect(window.localStorage.getItem('spacewise.colorPatterns')).toBe('on');
    await user.click(toggle);
    expect(document.documentElement.hasAttribute('data-patterns')).toBe(false);
    expect(window.localStorage.getItem('spacewise.colorPatterns')).toBeNull();
  });
});

describe('Ajustes: escaneos guardados (REQ-085)', () => {
  it('enseña cuánto ocupan y los borra', async () => {
    const mock = createMockIpc({ savedScans: ['C', 'D'] });
    const user = userEvent.setup();
    setup(mock.api);
    await openGroup(user, 'Avanzado');
    const section = screen.getByRole('heading', { name: 'Análisis guardados' }).closest('section')!;
    expect(await within(section).findByText(/^Análisis guardados: 2, ocupan /)).toBeTruthy();
    const button = within(section).getByRole('button', { name: 'Borrar análisis…' });
    await user.click(button);
    expect(mock.controls.calls().some((c) => c.command === 'delete_saved_scans')).toBe(false);
    const dialog = screen.getByRole('dialog', { name: '¿Borrar los análisis guardados?' });
    await user.click(within(dialog).getByRole('button', { name: 'Borrar' }));
    expect(await within(section).findByText('Se borraron los análisis guardados.')).toBeTruthy();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect((button as HTMLButtonElement).disabled).toBe(true);
    expect(await mock.api.listSavedScans()).toEqual([]);
  });

  it('«Borrar datos locales» se lleva también los escaneos guardados', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    const user = userEvent.setup();
    setup(mock.api);
    await openGroup(user, 'Avanzado');
    const section = screen.getByRole('heading', { name: 'Análisis guardados' }).closest('section')!;
    await within(section).findByText(/^Análisis guardado: 1, ocupa /);
    await user.click(screen.getByRole('button', { name: 'Borrar datos locales…' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Borrar' }));
    expect(await within(section).findByText('No hay análisis guardados.')).toBeTruthy();
  });

  it('si no se pueden borrar, dice por qué', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    mock.controls.failNext('delete_saved_scans', 'Busy', 'hay un análisis en curso');
    const user = userEvent.setup();
    setup(mock.api);
    await openGroup(user, 'Avanzado');
    const section = screen.getByRole('heading', { name: 'Análisis guardados' }).closest('section')!;
    await within(section).findByText(/^Análisis guardado: 1, ocupa /);
    await user.click(within(section).getByRole('button', { name: 'Borrar análisis…' }));
    const dialog = screen.getByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Borrar' }));
    expect((await within(dialog).findByRole('alert')).textContent).toContain(
      'hay un análisis en curso',
    );
  });
});

describe('Ajustes: exclusiones (REQ-097)', () => {
  it('añade y quita patrones, y los guarda en el backend', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Qué se limpia');
    await screen.findByRole('heading', { name: 'Carpetas que no se tocan' });
    expect(screen.getByText('No has apartado ninguna.')).toBeTruthy();

    const field = screen.getByRole('textbox', { name: 'Ruta o patrón' });
    await user.type(field, 'D:/Fotos/**');
    await user.click(screen.getByRole('button', { name: 'Añadir' }));
    const list = await screen.findByRole('list', { name: 'Carpetas que no se tocan' });
    expect(within(list).getByText('D:\\Fotos\\**', { selector: '.settings-path' })).toBeTruthy();
    expect((field as HTMLInputElement).value).toBe('');
    expect((await api.getSettings()).settings.exclusions).toEqual(['D:\\Fotos\\**']);
    expect(screen.getByText('1 de 100')).toBeTruthy();

    await user.click(within(list).getByRole('button', { name: /Quitar/ }));
    await waitFor(async () => expect((await api.getSettings()).settings.exclusions).toEqual([]));
    expect(await screen.findByText('No has apartado ninguna.')).toBeTruthy();
  });

  it('si el backend rechaza el patrón, enseña el motivo y conserva lo escrito', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await openGroup(user, 'Qué se limpia');
    const field = await screen.findByRole('textbox', { name: 'Ruta o patrón' });
    await user.type(field, 'carpeta-relativa');
    await user.click(screen.getByRole('button', { name: 'Añadir' }));
    expect((await screen.findByRole('alert')).textContent).toContain('no es una ruta absoluta');
    expect((field as HTMLInputElement).value).toBe('carpeta-relativa');
    expect((await api.getSettings()).settings.exclusions).toEqual([]);
  });

  it('con 100 exclusiones no deja añadir más', async () => {
    const user = userEvent.setup();
    const { api } = createMockIpc();
    const current = (await api.getSettings()).settings;
    await api.setSettings({
      ...current,
      exclusions: Array.from({ length: 100 }, (_, i) => `D:\\keep${i}`),
    });
    setup(api);
    await openGroup(user, 'Qué se limpia');
    const field = await screen.findByRole('textbox', { name: 'Ruta o patrón' });
    expect((field as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByRole('button', { name: 'Añadir' })).toHaveProperty('disabled', true);
    expect(screen.getByText(/el máximo/)).toBeTruthy();
  });
});

describe('Ajustes: apariencia (REQ-009, REQ-017)', () => {
  it('el acento se guarda, y si no se puede vuelve el anterior', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const group = within(await screen.findByRole('group', { name: 'Color de acento' }));
    await user.click(group.getByRole('button', { name: 'Windows' }));
    await waitFor(async () => expect((await api.getSettings()).settings.accent).toBe('windows'));

    controls.failNext('set_settings', 'Internal', 'disco lleno');
    await user.click(group.getByRole('button', { name: 'Spacewise' }));
    expect((await screen.findByRole('alert')).textContent).toContain('disco lleno');
    expect(group.getByRole('button', { name: 'Windows' }).getAttribute('aria-pressed')).toBe(
      'true',
    );
  });

  it('el material se elige y, si Windows no lo deja, se dice por qué', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const group = within(await screen.findByRole('group', { name: 'Fondo de la ventana' }));
    await user.click(group.getByRole('button', { name: 'Acrílico' }));
    await waitFor(async () => expect((await api.getAppearance()).material).toBe('acrylic'));
    expect(screen.queryByText(/efectos de transparencia/)).toBeNull();

    act(() => controls.setAppearance({ blocked: 'transparency' }));
    expect(await screen.findByText(/efectos de transparencia/)).not.toBeNull();
    expect((await api.getAppearance()).material).toBe('solid');
  });
});

describe('Ajustes: privacidad (REQ-013)', () => {
  it('el permiso para enviar errores se cambia aquí y se puede ver qué se envía', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const group = within(await screen.findByRole('group', { name: 'Enviar informes de error' }));
    expect(group.getByRole('button', { name: 'Preguntar' }).getAttribute('aria-pressed')).toBe(
      'true',
    );
    await user.click(group.getByRole('button', { name: 'Nunca' }));
    await waitFor(async () =>
      expect((await api.getSettings()).settings.crash_reports).toBe('never'),
    );
    expect(screen.getByText('Ver qué se envía')).not.toBeNull();
  });

  it('cambiar otro ajuste después no deshace el «Nunca»', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const group = within(await screen.findByRole('group', { name: 'Enviar informes de error' }));
    await user.click(group.getByRole('button', { name: 'Nunca' }));
    const theme = within(screen.getByRole('group', { name: 'Tema' }));
    await user.click(theme.getByRole('button', { name: 'Oscuro' }));
    await waitFor(async () => expect((await api.getSettings()).settings.theme).toBe('dark'));
    expect((await api.getSettings()).settings.crash_reports).toBe('never');
  });

  it('si el permiso cambia desde el aviso de un error, aquí se ve', async () => {
    const { api } = createMockIpc();
    setup(api);
    const group = within(await screen.findByRole('group', { name: 'Enviar informes de error' }));
    await act(() => api.answerCrashReports('never', []));
    await waitFor(() =>
      expect(group.getByRole('button', { name: 'Nunca' }).getAttribute('aria-pressed')).toBe(
        'true',
      ),
    );
  });

  it('si la elección no se pudo escribir, dice que vale solo esta sesión', async () => {
    const { api, controls } = createMockIpc();
    controls.setCrashSaved(false);
    setup(api);
    expect(await screen.findByText(/vale solo hasta que cierres la app/)).not.toBeNull();
  });

  it('sin servicio al que enviarlos, no se ofrece', async () => {
    const { api, controls } = createMockIpc();
    controls.setCrashAvailable(false);
    setup(api);
    await screen.findByRole('heading', { name: 'Privacidad' });
    expect(screen.queryByRole('group', { name: 'Enviar informes de error' })).toBeNull();
  });
});

describe('Ajustes: errors next to their control, focus and permissions', () => {
  it('shows a rejected exclusion in its row, tied to the field (REQ-047)', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const field = await screen.findByRole('textbox', { name: /./ });
    controls.failNext('set_settings', 'InvalidArgument', 'patrón no válido');
    await user.type(field, 'x{Enter}');
    const alert = await screen.findByRole('alert');
    expect(field.closest('section')!.contains(alert)).toBe(true);
    expect(field.getAttribute('aria-invalid')).toBe('true');
    expect(field.getAttribute('aria-describedby')).toBe(alert.id);
    await waitFor(() => expect(document.activeElement).toBe(field));
  });

  it('keeps the focus on the field after adding and removing an exclusion (REQ-045)', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const field = await screen.findByRole('textbox', { name: /./ });
    await user.type(field, 'C:\\cache{Enter}');
    await screen.findByRole('button', { name: /Quitar/ });
    await waitFor(() => expect(document.activeElement).toBe(field));
    await user.click(screen.getByRole('button', { name: /Quitar/ }));
    await waitFor(() => expect(screen.queryByRole('button', { name: /Quitar/ })).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(field));
  });

  it('reads the allowed tools again after deleting the local data (REQ-038)', async () => {
    const mock = createMockIpc({ approvedTools: [{ id: 'a'.repeat(64) }] });
    let deleted = false;
    const api = withOverrides(mock.api, {
      listApprovedTools: async () => (deleted ? [] : mock.api.listApprovedTools()),
      deleteLocalData: async () => {
        deleted = true;
        return mock.api.deleteLocalData();
      },
    });
    const user = userEvent.setup();
    setup(api);
    expect(await screen.findByRole('button', { name: /^Retirar/ })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Borrar datos locales…' }));
    const dialog = screen.getByRole('dialog');
    await user.click(within(dialog).getAllByRole('button')[1]!);
    await waitFor(() => expect(screen.queryByRole('button', { name: /^Retirar/ })).toBeNull());
  });
});
