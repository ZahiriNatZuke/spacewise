import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { AppProvider } from '../../app/state';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { IpcApi, UpdateInfoDto } from '../../ipc/types';
import { UpdateDialog } from './UpdateDialog';
import { UpdateGate } from './UpdateGate';

function withOverrides(api: IpcApi, overrides: Partial<IpcApi>): IpcApi {
  return Object.assign(Object.create(api) as IpcApi, overrides);
}

const INFO: UpdateInfoDto = {
  status: 'available',
  version: '1.2.0',
  notes: 'Arregla cosas',
  portable: false,
  releases_url: null,
  message: null,
};

function renderWith(api: IpcApi, ui: React.ReactNode) {
  return render(
    <I18nProvider initial="es">
      <AppProvider api={api}>{ui}</AppProvider>
    </I18nProvider>,
  );
}

describe('Diálogo de actualización', () => {
  it('pinta las notas con HTML como texto literal, sin crear elementos', () => {
    const { api } = createMockIpc();
    const notes = '<img src=x onerror=alert(1)>\n<b>negrita</b> y **markdown** [x](http://a.b)';
    const { baseElement } = renderWith(
      api,
      <UpdateDialog info={{ ...INFO, notes }} onClose={() => undefined} />,
    );
    const box = baseElement.querySelector('.settings-notes') as HTMLElement;
    expect(box.textContent).toContain('<img src=x onerror=alert(1)>');
    expect(box.textContent).toContain('<b>negrita</b>');
    expect(box.textContent).toContain('**markdown** [x](http://a.b)');
    expect(box.querySelector('img, b, a, strong')).toBeNull();
  });

  it('Instalar llama a installUpdate y cierra', async () => {
    const { api, controls } = createMockIpc();
    controls.setAvailableUpdate('1.2.0');
    const onClose = vi.fn();
    const user = userEvent.setup();
    renderWith(api, <UpdateDialog info={INFO} onClose={onClose} />);
    await user.click(screen.getByRole('button', { name: 'Instalar' }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(controls.calls().some((c) => c.command === 'install_update')).toBe(true);
  });

  it('«Ahora no» cierra sin instalar nada', async () => {
    const { api, controls } = createMockIpc();
    const onClose = vi.fn();
    const user = userEvent.setup();
    renderWith(api, <UpdateDialog info={INFO} onClose={onClose} />);
    await user.click(screen.getByRole('button', { name: 'Ahora no' }));
    expect(onClose).toHaveBeenCalled();
    expect(controls.calls().some((c) => c.command === 'install_update')).toBe(false);
  });

  it('si el usuario dice que no en el diálogo nativo, no es un error y sigue abierto', async () => {
    const { api, controls } = createMockIpc();
    controls.setAvailableUpdate('1.2.0');
    controls.setDialogAnswer('cancel');
    const onClose = vi.fn();
    const user = userEvent.setup();
    renderWith(api, <UpdateDialog info={INFO} onClose={onClose} />);
    await user.click(screen.getByRole('button', { name: 'Instalar' }));
    await waitFor(() =>
      expect((screen.getByRole('button', { name: 'Instalar' }) as HTMLButtonElement).disabled).toBe(
        false,
      ),
    );
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('un fallo al instalar muestra el motivo', async () => {
    const { api, controls } = createMockIpc();
    controls.failNext('install_update', 'Failed', 'sin espacio para descargar');
    const user = userEvent.setup();
    renderWith(api, <UpdateDialog info={INFO} onClose={() => undefined} />);
    await user.click(screen.getByRole('button', { name: 'Instalar' }));
    expect((await screen.findByRole('alert')).textContent).toContain('sin espacio para descargar');
  });

  it('la versión portable no ofrece instalar y muestra la página de versiones como texto', () => {
    const { api } = createMockIpc();
    renderWith(
      api,
      <UpdateDialog
        info={{ ...INFO, portable: true, releases_url: 'https://github.com/x/y/releases' }}
        onClose={() => undefined}
      />,
    );
    expect(screen.queryByRole('button', { name: 'Instalar' })).toBeNull();
    expect(screen.getByText('https://github.com/x/y/releases')).toBeTruthy();
    expect(document.querySelector('a')).toBeNull();
  });
});

describe('Diálogo de actualización portable', () => {
  it('«Abrir la página de descargas» llama a open_releases_page', async () => {
    const { api, controls } = createMockIpc();
    controls.setPortable(true);
    const user = userEvent.setup();
    renderWith(api, <UpdateDialog info={{ ...INFO, portable: true }} onClose={() => undefined} />);
    await user.click(screen.getByRole('button', { name: 'Abrir la página de descargas' }));
    expect(controls.calls().some((c) => c.command === 'open_releases_page')).toBe(true);
  });

  it('si la página no se puede abrir, muestra el error', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    renderWith(
      withOverrides(api, { openReleasesPage: () => Promise.reject(new Error('sin navegador')) }),
      <UpdateDialog info={{ ...INFO, portable: true }} onClose={() => undefined} />,
    );
    await user.click(screen.getByRole('button', { name: 'Abrir la página de descargas' }));
    expect(await screen.findByRole('alert')).toBeTruthy();
  });

  it('la versión instalada no ofrece el botón de descargas', () => {
    const { api } = createMockIpc();
    renderWith(api, <UpdateDialog info={INFO} onClose={() => undefined} />);
    expect(screen.queryByRole('button', { name: 'Abrir la página de descargas' })).toBeNull();
  });
});

describe('Comprobación al abrir', () => {
  it('con versión nueva abre el diálogo', async () => {
    const { api, controls } = createMockIpc();
    controls.setAvailableUpdate('2.0.0');
    renderWith(api, <UpdateGate />);
    const dialog = await screen.findByRole('dialog', { name: 'Hay una versión nueva' });
    expect(dialog.textContent).toContain('2.0.0');
  });

  it('sin novedades no muestra nada', async () => {
    const { api, controls } = createMockIpc();
    renderWith(api, <UpdateGate />);
    await waitFor(() =>
      expect(controls.calls().some((c) => c.command === 'check_for_update')).toBe(true),
    );
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('un fallo de red no muestra error bloqueante', async () => {
    const { api, controls } = createMockIpc();
    controls.failNext('check_for_update', 'Failed', 'sin red');
    renderWith(api, <UpdateGate />);
    await waitFor(() =>
      expect(controls.calls().some((c) => c.command === 'check_for_update')).toBe(true),
    );
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('con las actualizaciones apagadas no abre nada', async () => {
    const { api, controls } = createMockIpc();
    controls.setAvailableUpdate('2.0.0');
    await api.setSettings({
      version: 3,
      markers: {},
      updates_enabled: false,
      language: 'es',
      theme: 'system',
    });
    renderWith(withOverrides(api, {}), <UpdateGate />);
    await waitFor(() =>
      expect(controls.calls().some((c) => c.command === 'check_for_update')).toBe(true),
    );
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});
