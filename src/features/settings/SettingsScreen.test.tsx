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
  return <output aria-label="modo">{state.sizeMode}</output>;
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

describe('Ajustes: marcadores', () => {
  it('editar {SteamLibrary} llama a set_settings con el valor', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const input = await screen.findByLabelText('Ruta de Biblioteca de Steam');
    await user.type(input, 'D:\\Juegos\\Steam');
    await user.click(screen.getByRole('button', { name: 'Guardar rutas' }));

    expect(await screen.findByText('Rutas guardadas.')).toBeTruthy();
    const call = controls.calls().find((c) => c.command === 'set_settings');
    expect(call?.args).toEqual({
      settings: {
        version: 3,
        markers: { SteamLibrary: 'D:\\Juegos\\Steam' },
        updates_enabled: true,
        language: 'es',
      },
    });
  });

  it('vaciar un marcador lo quita de los ajustes', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    await api.setSettings({
      version: 3,
      markers: { Projects: 'D:\\Proyectos' },
      updates_enabled: true,
      language: 'es',
    });
    setup(api);
    const input = await screen.findByLabelText('Ruta de Carpeta de proyectos');
    await user.clear(input);
    await user.click(screen.getByRole('button', { name: 'Guardar rutas' }));
    await screen.findByText('Rutas guardadas.');
    const calls = controls.calls().filter((c) => c.command === 'set_settings');
    expect(calls.at(-1)?.args).toEqual({
      settings: { version: 3, markers: {}, updates_enabled: true, language: 'es' },
    });
  });

  it('un valor rechazado muestra su motivo y no dice que se guardó', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    setup(api);
    const input = await screen.findByLabelText('Ruta de Carpeta de proyectos');
    controls.failNext('set_settings', 'InvalidArgument', 'la ruta no existe');
    await user.type(input, 'D:\\NoExiste');
    await user.click(screen.getByRole('button', { name: 'Guardar rutas' }));

    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('la ruta no existe');
    expect(screen.queryByText('Rutas guardadas.')).toBeNull();
    // Lo escrito se conserva para corregirlo.
    expect((input as HTMLInputElement).value).toBe('D:\\NoExiste');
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
      settings: { version: 3, markers: {}, updates_enabled: false, language: 'es' },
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
