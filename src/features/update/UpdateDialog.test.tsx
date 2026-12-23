import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { AppProvider } from '../../app/state';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { IpcApi, UpdateInfoDto, UpdateProgressEvent } from '../../ipc/types';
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
  portable_package: false,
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
  it('pinta las notas con HTML y enlaces como texto literal, sin crear elementos', () => {
    const { api } = createMockIpc();
    const notes = '<img src=x onerror=alert(1)>\n<b>negrita</b> y [x](http://a.b) ![i](http://c.d)';
    const { baseElement } = renderWith(
      api,
      <UpdateDialog info={{ ...INFO, notes }} onClose={() => undefined} />,
    );
    const box = baseElement.querySelector('.settings-notes') as HTMLElement;
    expect(box.textContent).toContain('<img src=x onerror=alert(1)>');
    expect(box.textContent).toContain('<b>negrita</b>');
    expect(box.textContent).toContain('[x](http://a.b) ![i](http://c.d)');
    expect(box.querySelector('img, b, a')).toBeNull();
  });

  it('pinta títulos, viñetas y negrita de CHANGELOG.md sin marcas de salto de línea', () => {
    const { api } = createMockIpc();
    const notes = [
      '### Added',
      '',
      '- **Last scan on start:** each drive remembers a summary of its last scan, so opening',
      '  the app shows the bar as it was.',
      '- **Daily totals in History:** cleanups are grouped by day. Dry runs do',
      '  not count.',
    ].join('\n');
    const { baseElement } = renderWith(
      api,
      <UpdateDialog info={{ ...INFO, notes }} onClose={() => undefined} />,
    );
    const box = baseElement.querySelector('.settings-notes') as HTMLElement;
    expect(box.textContent).not.toContain('U+000A');
    expect(box.textContent).not.toContain('###');
    expect(box.textContent).not.toContain('**');
    expect(box.querySelector('h4')?.textContent).toBe('Added');
    const items = [...box.querySelectorAll('li')].map((li) => li.textContent);
    expect(items).toEqual([
      'Last scan on start: each drive remembers a summary of its last scan, so opening the app shows the bar as it was.',
      'Daily totals in History: cleanups are grouped by day. Dry runs do not count.',
    ]);
    expect(box.querySelectorAll('strong')).toHaveLength(2);
  });

  it('las notas siguen neutralizando caracteres bidi y de control', () => {
    const { api } = createMockIpc();
    const rlo = String.fromCodePoint(0x202e);
    const { baseElement } = renderWith(
      api,
      <UpdateDialog info={{ ...INFO, notes: `- uno${rlo}dos` }} onClose={() => undefined} />,
    );
    const box = baseElement.querySelector('.settings-notes') as HTMLElement;
    expect(box.textContent).not.toContain(rlo);
    expect(box.textContent).toContain('U+202E');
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

  it('si el usuario dice que no en el diálogo nativo, no es un error y se cierra', async () => {
    const { api, controls } = createMockIpc();
    controls.setAvailableUpdate('1.2.0');
    controls.setDialogAnswer('cancel');
    const onClose = vi.fn();
    const user = userEvent.setup();
    renderWith(api, <UpdateDialog info={INFO} onClose={onClose} />);
    await user.click(screen.getByRole('button', { name: 'Instalar' }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('mientras la confirmación nativa está abierta no hay un segundo aviso en la app', async () => {
    const { api } = createMockIpc();
    let answer: (() => void) | undefined;
    const pending = new Promise<void>((resolve) => {
      answer = resolve;
    });
    const user = userEvent.setup();
    renderWith(
      withOverrides(api, { installUpdate: () => pending }),
      <UpdateDialog info={INFO} onClose={() => undefined} />,
    );
    expect(screen.getByRole('dialog')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Instalar' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    answer?.();
  });

  // REQ-029: after the person says yes the download is in sight.
  it('at the first progress notice the dialog is back, downloading and then installing', async () => {
    const { api } = createMockIpc();
    let notify: (event: UpdateProgressEvent) => void = () => undefined;
    const user = userEvent.setup();
    renderWith(
      withOverrides(api, {
        installUpdate: () => new Promise<void>(() => undefined),
        onUpdateProgress: (handler) => {
          notify = handler;
          return Promise.resolve(() => undefined);
        },
      }),
      <UpdateDialog info={INFO} onClose={() => undefined} />,
    );
    await user.click(screen.getByRole('button', { name: 'Instalar' }));
    expect(screen.queryByRole('dialog')).toBeNull();

    act(() => notify({ phase: 'downloading', received: 0, total: null }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByRole('status').textContent).toBe('Descargando…');
    expect(within(dialog).getByRole('progressbar')).toBeTruthy();

    act(() => notify({ phase: 'downloading', received: 1_048_576, total: 4_194_304 }));
    const bar = within(dialog).getByRole('progressbar');
    expect(bar.getAttribute('aria-valuenow')).toBe('1048576');
    expect(bar.getAttribute('aria-valuemax')).toBe('4194304');
    expect(dialog.textContent).toContain('25 %');

    act(() => notify({ phase: 'installing', received: 4_194_304, total: 4_194_304 }));
    expect(within(dialog).getByRole('status').textContent).toBe('Instalando…');
    await user.keyboard('{Escape}');
    expect(screen.getByRole('dialog')).toBeTruthy();
  });

  it('si la instalación falla, el diálogo vuelve con el motivo', async () => {
    const { api, controls } = createMockIpc();
    controls.failNext('install_update', 'Failed', 'firma no válida');
    const user = userEvent.setup();
    renderWith(api, <UpdateDialog info={INFO} onClose={() => undefined} />);
    await user.click(screen.getByRole('button', { name: 'Instalar' }));
    expect((await screen.findByRole('alert')).textContent).toContain('firma no válida');
    expect(screen.getByRole('dialog')).toBeTruthy();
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

  // REQ-101: con el zip portable firmado en la versión, la portable lo descarga y lo deja listo.
  it('con el paquete portable firmado ofrece descargar y avisa de que se aplica al reabrir', async () => {
    const { api, controls } = createMockIpc();
    controls.setPortable(true);
    controls.setPortablePackage(true);
    controls.setAvailableUpdate('1.2.0');
    const user = userEvent.setup();
    const onClose = vi.fn();
    renderWith(
      api,
      <UpdateDialog info={{ ...INFO, portable: true, portable_package: true }} onClose={onClose} />,
    );
    expect(screen.queryByRole('button', { name: 'Instalar' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Descargar' }));
    expect(await screen.findByText(/la versión 1.2.0 se aplicará la próxima vez/)).toBeTruthy();
    expect(controls.calls().some((c) => c.command === 'install_update')).toBe(true);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('sin el paquete portable no ofrece descargar', () => {
    const { api } = createMockIpc();
    renderWith(api, <UpdateDialog info={{ ...INFO, portable: true }} onClose={() => undefined} />);
    expect(screen.queryByRole('button', { name: 'Descargar' })).toBeNull();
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
      accent: 'spacewise',
      crash_reports: 'ask',
      material: 'solid',
      exclusions: [],
      welcome_seen: true,
    });
    renderWith(withOverrides(api, {}), <UpdateGate />);
    await waitFor(() =>
      expect(controls.calls().some((c) => c.command === 'check_for_update')).toBe(true),
    );
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});
