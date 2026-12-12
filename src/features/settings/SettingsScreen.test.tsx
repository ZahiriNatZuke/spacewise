import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';

import { AppProvider, useApp } from '../../app/state';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { DeleteLocalDataDto, IpcApi } from '../../ipc/types';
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

beforeEach(() => {
  window.localStorage.clear();
});

describe('Ajustes: tamaño', () => {
  it('empieza en disco y cambiar a lógico lo deja en el estado y lo guarda', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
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
    await screen.findByRole('heading', { name: 'Actualizaciones' });
    await user.click(screen.getByRole('button', { name: 'English' }));
    expect(await screen.findByRole('heading', { name: 'Updates' })).toBeTruthy();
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
        version: 5,
        markers: {},
        updates_enabled: true,
        language: 'es',
        theme: 'dark',
        exclusions: [],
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
        version: 5,
        markers: {},
        updates_enabled: false,
        language: 'es',
        theme: 'system',
        exclusions: [],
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
    await user.click(await screen.findByRole('button', { name: 'Borrar datos locales…' }));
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
    await user.click(await screen.findByRole('button', { name: 'Borrar datos locales…' }));
    await screen.findByRole('dialog');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(controls.calls().some((c) => c.command === 'delete_local_data')).toBe(false);
  });

  it('al confirmar borra y el resultado cuenta las tareas quitadas', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await user.click(await screen.findByRole('button', { name: 'Borrar datos locales…' }));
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
    await user.click(await screen.findByRole('button', { name: 'Borrar datos locales…' }));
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
    expect(result.textContent).toContain('No se pudieron quitar 1 elementos');
  });

  it('un fallo del borrado se explica y deja el diálogo abierto', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await user.click(await screen.findByRole('button', { name: 'Borrar datos locales…' }));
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
  it('oculta la programación y avisa de que las tareas programadas no se tocan', async () => {
    const mock = createMockIpc();
    mock.controls.setPortable(true);
    const user = userEvent.setup();
    setup(mock.api);
    await screen.findByRole('heading', { name: 'Tamaño que se muestra' });
    expect(screen.queryByRole('heading', { name: 'Limpieza programada' })).toBeNull();
    await user.click(await screen.findByRole('button', { name: 'Borrar datos locales…' }));
    expect(screen.getByText(/No se tocan las tareas programadas de Windows/)).toBeTruthy();
    expect(screen.queryByText(/También se quitan las tareas programadas/)).toBeNull();
  });

  // REQ-100: la portable con su carpeta de datos en una unidad fija sí programa tareas.
  it('la portable que puede programar enseña la programación', async () => {
    const mock = createMockIpc();
    mock.controls.setPortable(true);
    mock.controls.setPortableScheduling(true);
    setup(mock.api);
    expect(await screen.findByRole('heading', { name: 'Limpieza programada' })).toBeTruthy();
  });

  it('en la versión instalada sigue la programación y se avisa de que se quitan las tareas', async () => {
    const mock = createMockIpc();
    const user = userEvent.setup();
    setup(mock.api);
    expect(await screen.findByRole('heading', { name: 'Limpieza programada' })).toBeTruthy();
    await user.click(await screen.findByRole('button', { name: 'Borrar datos locales…' }));
    expect(screen.getByText(/También se quitan las tareas programadas/)).toBeTruthy();
  });
});

describe('Ajustes: patrones para daltonismo', () => {
  it('empieza apagado; al activarlo marca <html> y lo guarda', async () => {
    const mock = createMockIpc();
    const user = userEvent.setup();
    setup(mock.api);
    const toggle = await screen.findByRole('checkbox', { name: 'Usar patrones además del color' });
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
    const section = (await screen.findByRole('heading', { name: 'Escaneos guardados' })).closest(
      'section',
    )!;
    expect(await within(section).findByText(/^Escaneos guardados: 2, ocupan /)).toBeTruthy();
    await user.click(within(section).getByRole('button', { name: 'Borrar escaneos guardados' }));
    expect(await within(section).findByText('Se borraron los escaneos guardados.')).toBeTruthy();
    expect(within(section).getByText('No hay escaneos guardados.')).toBeTruthy();
    expect(
      (
        within(section).getByRole('button', {
          name: 'Borrar escaneos guardados',
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);
    expect(await mock.api.listSavedScans()).toEqual([]);
  });

  it('«Borrar datos locales» se lleva también los escaneos guardados', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    const user = userEvent.setup();
    setup(mock.api);
    const section = (await screen.findByRole('heading', { name: 'Escaneos guardados' })).closest(
      'section',
    )!;
    await within(section).findByText(/^Escaneos guardados: 1, ocupan /);
    await user.click(await screen.findByRole('button', { name: 'Borrar datos locales…' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Borrar' }));
    expect(await within(section).findByText('No hay escaneos guardados.')).toBeTruthy();
  });

  it('si no se pueden borrar, dice por qué', async () => {
    const mock = createMockIpc({ savedScans: ['C'] });
    mock.controls.failNext('delete_saved_scans', 'Busy', 'hay un análisis en curso');
    const user = userEvent.setup();
    setup(mock.api);
    const section = (await screen.findByRole('heading', { name: 'Escaneos guardados' })).closest(
      'section',
    )!;
    await within(section).findByText(/^Escaneos guardados: 1, ocupan /);
    await user.click(within(section).getByRole('button', { name: 'Borrar escaneos guardados' }));
    expect(await within(section).findByRole('alert')).toBeTruthy();
  });
});

describe('Ajustes: exclusiones (REQ-097)', () => {
  it('añade y quita patrones, y los guarda en el backend', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    await screen.findByRole('heading', { name: 'Exclusiones' });
    expect(screen.getByText('No hay exclusiones.')).toBeTruthy();

    const field = screen.getByRole('textbox', { name: 'Ruta o patrón' });
    await user.type(field, 'D:/Fotos/**');
    await user.click(screen.getByRole('button', { name: 'Añadir' }));
    const list = await screen.findByRole('list', { name: 'Rutas excluidas' });
    expect(
      within(list).getByText('D:\\Fotos\\**', { selector: '.settings-exclusion' }),
    ).toBeTruthy();
    expect((field as HTMLInputElement).value).toBe('');
    expect((await api.getSettings()).settings.exclusions).toEqual(['D:\\Fotos\\**']);
    expect(screen.getByText('1 de 100 exclusiones')).toBeTruthy();

    await user.click(within(list).getByRole('button', { name: /Quitar/ }));
    await waitFor(async () => expect((await api.getSettings()).settings.exclusions).toEqual([]));
    expect(await screen.findByText('No hay exclusiones.')).toBeTruthy();
  });

  it('si el backend rechaza el patrón, enseña el motivo y conserva lo escrito', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const field = await screen.findByRole('textbox', { name: 'Ruta o patrón' });
    await user.type(field, 'carpeta-relativa');
    await user.click(screen.getByRole('button', { name: 'Añadir' }));
    expect((await screen.findByRole('alert')).textContent).toContain('no es una ruta absoluta');
    expect((field as HTMLInputElement).value).toBe('carpeta-relativa');
    expect((await api.getSettings()).settings.exclusions).toEqual([]);
  });

  it('con 100 exclusiones no deja añadir más', async () => {
    const { api } = createMockIpc();
    const current = (await api.getSettings()).settings;
    await api.setSettings({
      ...current,
      exclusions: Array.from({ length: 100 }, (_, i) => `D:\\keep${i}`),
    });
    setup(api);
    const field = await screen.findByRole('textbox', { name: 'Ruta o patrón' });
    expect((field as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByRole('button', { name: 'Añadir' })).toHaveProperty('disabled', true);
    expect(screen.getByText(/el máximo/)).toBeTruthy();
  });
});
