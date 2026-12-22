import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { createMockIpc } from '../ipc/mock';
import { App } from './App';

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    media: '',
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
});

afterEach(() => {
  vi.unstubAllGlobals();
  window.localStorage.clear();
});

const rail = () => within(screen.getByRole('navigation', { name: 'Drives and sections' }));
const heading = (name: string | RegExp) => screen.findByRole('heading', { level: 1, name });

describe('recorrido por las cinco vistas con el simulador', () => {
  it('sin escaneo, Explorar y Limpieza piden escanear antes', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await heading('Summary');
    await user.keyboard('{Alt>}2{/Alt}');
    await heading('Explore');
    expect(screen.getByText('Scan a drive in Summary to explore it.')).toBeTruthy();
    await user.keyboard('{Alt>}3{/Alt}');
    await heading(/^Clean /);
    expect(screen.getByText('Scan this drive to see what can be cleaned.')).toBeTruthy();
  });

  it('la barra lateral lleva Duplicados antes de Historial, y Ajustes y Acerca de al final', async () => {
    render(<App api={createMockIpc().api} language="en" />);
    await heading('Summary');
    const names = rail()
      .getAllByRole('button')
      .map((b) => b.textContent);
    const views = ['Summary', 'Explore', 'Cleanup', 'Duplicates', 'History', 'Settings', 'About'];
    expect(names.slice(-views.length)).toEqual(views);
  });

  it('tras escanear, Alt+1..5 pintan resumen, explorador, limpieza, historial y ajustes', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await heading('Summary');
    await user.click(await screen.findByRole('button', { name: /Scan now/ }));
    await screen.findByRole('group', { name: 'What the drive is used for' });

    await user.keyboard('{Alt>}2{/Alt}');
    await heading('Explore');
    expect(await screen.findByRole('navigation', { name: 'Path' })).toBeTruthy();
    expect(await screen.findByRole('group', { name: /^Space usage, / })).toBeTruthy();
    expect(screen.getByRole('navigation', { name: 'Path' }).textContent).toContain('C:');

    await user.keyboard('{Alt>}3{/Alt}');
    await heading(/^Clean /);
    expect(await screen.findByRole('button', { name: 'Continue' })).toBeTruthy();

    await user.keyboard('{Alt>}5{/Alt}');
    await heading(/^History of /);
    expect(screen.getByRole('button', { name: 'History', current: 'page' })).toBeTruthy();

    await user.keyboard('{Alt>}6{/Alt}');
    await heading('Settings');
    expect(screen.getByRole('button', { name: 'Settings', current: 'page' })).toBeTruthy();

    await user.keyboard('{Alt>}1{/Alt}');
    await heading('Summary');
    expect(await screen.findByRole('group', { name: 'What the drive is used for' })).toBeTruthy();
  });
});

it('al cambiar de pantalla, la nueva empieza arriba', async () => {
  const user = userEvent.setup();
  const { container } = render(<App api={createMockIpc().api} language="en" />);
  await heading('Summary');
  await user.keyboard('{Alt>}6{/Alt}');
  await heading('Settings');
  const panel = container.querySelector('.content') as HTMLElement;
  panel.scrollTop = 600;
  await user.keyboard('{Alt>}1{/Alt}');
  await heading('Summary');
  expect(panel.scrollTop).toBe(0);
});

describe('Programar (REQ-026)', () => {
  it('se abre desde Limpieza, lleva el foco al título y vuelve a la lista', async () => {
    const user = userEvent.setup();
    const mock = createMockIpc();
    render(<App api={mock.api} language="en" />);
    await heading('Summary');
    await user.keyboard('{Alt>}3{/Alt}');
    await heading(/^Clean /);
    await user.click(screen.getByRole('button', { name: 'Schedule…' }));
    const title = await heading('Scheduled cleanup');
    await waitFor(() => expect(document.activeElement).toBe(title));
    expect(await screen.findByRole('button', { name: 'New task' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Back to the list' }));
    const list = await heading(/^Clean /);
    await waitFor(() => expect(document.activeElement).toBe(list));
  });
});

describe('Explorar después de cerrar la app', () => {
  it('carga el último escaneo guardado del disco, solo para mirar', async () => {
    const user = userEvent.setup();
    // Otro arranque: el análisis no está en memoria, pero sí guardado en el equipo (REQ-083).
    const mock = createMockIpc({ savedScans: ['C'] });
    render(<App api={mock.api} language="en" />);
    await heading('Summary');
    await user.keyboard('{Alt>}2{/Alt}');
    await heading('Explore');
    expect(screen.queryByText('Scan a drive in Summary to explore it.')).toBeNull();
    // Sin pedir otro clic (REQ-023).
    expect(await screen.findByText(/^Saved scan of /)).toBeTruthy();
    expect(await screen.findByRole('group', { name: /^Space usage, / })).toBeTruthy();
    expect(screen.getByRole('navigation', { name: 'Path' }).textContent).toContain('C:');
    expect(screen.queryByRole('button', { name: 'Add to cleanup' })).toBeNull();
  });

  it('con el modo experto encendido no ofrece enviar, buscar duplicados ni liberar (REQ-084)', async () => {
    const user = userEvent.setup();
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
    await mock.api.setExpertMode(true);
    render(<App api={mock.api} language="en" />);
    await heading('Summary');
    await user.keyboard('{Alt>}2{/Alt}');
    await heading('Explore');
    expect(await screen.findByText(/^Saved scan of /)).toBeTruthy();
    await screen.findByRole('group', { name: /^Space usage, / });
    expect(await screen.findByText('OneDrive - Personal')).toBeTruthy();
    const freeUp = screen.getByRole('button', { name: /^Free up space/ });
    expect((freeUp as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryByRole('button', { name: 'Find duplicates' })).toBeNull();
    // A folder that expert mode would offer on a live scan.
    await user.click((await screen.findAllByRole('button', { name: /^Juegos/ }))[0]!);
    await waitFor(() =>
      expect(document.querySelector('.explorer-detail-name')!.textContent).toBe('Juegos'),
    );
    expect(screen.queryByRole('button', { name: 'Send to Recycle Bin' })).toBeNull();
  });
});

describe('de «Qué ha cambiado» al mapa (REQ-025)', () => {
  it('una carpeta que creció se abre en Explorar, con su ruta entera; después se olvida', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await heading('Summary');
    await user.click(await screen.findByRole('button', { name: /Scan now/ }));
    await screen.findByRole('group', { name: 'What the drive is used for' });
    await user.click(await screen.findByRole('button', { name: 'C:\\Juegos\\carpeta-00' }));
    await heading('Explore');
    const crumbs = () =>
      [...document.querySelectorAll('.explorer-crumbs button:not(.explorer-up)')].map(
        (b) => b.textContent,
      );
    await waitFor(() => expect(crumbs()).toEqual(['C:\\', 'Juegos', 'carpeta-00']));
    expect(document.querySelector('.explorer-detail-name')!.textContent).toBe('carpeta-00');
    // Subir lleva a la carpeta que la contiene.
    await user.click(screen.getByRole('button', { name: 'Go up one level' }));
    await waitFor(() => expect(crumbs()).toEqual(['C:\\', 'Juegos']));
    await user.keyboard('{Alt>}1{/Alt}');
    await heading('Summary');
    await user.keyboard('{Alt>}2{/Alt}');
    await heading('Explore');
    await waitFor(() => expect(crumbs()).toEqual(['C:\\']));
  });
});

describe('migración de la 0.2.1', () => {
  it('borra al arrancar los mapas de carpetas del almacenamiento local (REQ-085)', async () => {
    window.localStorage.setItem('spacewise.folderMap.C', '{"version":1}');
    window.localStorage.setItem('spacewise.folderMap.D', '{"version":1}');
    window.localStorage.setItem('spacewise.sizeMode', 'logical');
    render(<App api={createMockIpc().api} language="en" />);
    await heading('Summary');
    expect(window.localStorage.getItem('spacewise.folderMap.C')).toBeNull();
    expect(window.localStorage.getItem('spacewise.folderMap.D')).toBeNull();
    expect(window.localStorage.getItem('spacewise.sizeMode')).toBe('logical');
  });
});

describe('pulsar un disco del riel no saca de la pantalla en la que se está (0.4.2)', () => {
  const VIEW_KEYS = [
    ['Explore', '2', 'Explore'],
    ['Cleanup', '3', /^Clean /],
    ['Duplicates', '4', 'Duplicates'],
    ['History', '5', /^History of /],
    ['Settings', '6', 'Settings'],
  ] as const;

  for (const [name, key, title] of VIEW_KEYS) {
    const stays = name !== 'Settings';
    it(`desde ${name}, el disco ya elegido ${stays ? 'se queda en ella' : 'abre su Resumen'}`, async () => {
      const user = userEvent.setup();
      render(<App api={createMockIpc().api} language="en" />);
      await heading('Summary');
      await user.click(await screen.findByRole('button', { name: /Scan now/ }));
      await screen.findByRole('group', { name: 'What the drive is used for' });

      await user.keyboard(`{Alt>}${key}{/Alt}`);
      await heading(title);
      await user.click(rail().getByRole('button', { name: /(^|\()C:/ }));

      await heading(stays ? title : 'Summary');
      expect(
        rail()
          .getByRole('button', { name: /(^|\()C:/ })
          .getAttribute('aria-pressed'),
      ).toBe('true');
    });

    it(`desde ${name}, otro disco cambia la unidad y mantiene la vista`, async () => {
      const user = userEvent.setup();
      render(<App api={createMockIpc().api} language="en" />);
      await heading('Summary');
      await user.keyboard(`{Alt>}${key}{/Alt}`);
      await heading(title);
      const others = rail().getAllByRole('button', { name: /(^|\()[A-Z]:/ });
      expect(others.length).toBeGreaterThan(1);
      await user.click(others[1] as HTMLElement);

      await heading(title);
      expect(others[1]?.getAttribute('aria-pressed')).toBe('true');
    });
  }
});

describe('marco', () => {
  it('el título de la sección no se pinta en Resumen, Explorar ni Limpieza, pero sigue para lectores', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    const summary = await heading('Summary');
    expect(summary.closest('header')?.getAttribute('data-hidden')).toBe('true');
    await user.keyboard('{Alt>}6{/Alt}');
    const settings = await heading('Settings');
    expect(settings.closest('header')?.getAttribute('data-hidden')).toBe('false');
  });

  it('tras escanear, la minibarra del disco sigue de un solo color: solo dice cuánto está usado', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await heading('Summary');
    const bar = () => {
      const disk = rail().getByRole('button', { name: /(^|\()C:/ });
      return Array.from(disk.querySelectorAll<HTMLElement>('.rail-mini i'));
    };
    const before = bar().map((part) => part.style.inlineSize);
    expect(before).toHaveLength(1);
    await user.click(await screen.findByRole('button', { name: /Scan now/ }));
    await screen.findByRole('group', { name: 'What the drive is used for' });
    await vi.waitFor(() => expect(document.querySelector('.rail-mini[data-scan]')).toBeNull());
    expect(bar().map((part) => part.style.inlineSize)).toEqual(before);
    expect(bar()[0]?.hasAttribute('data-category')).toBe(false);
  });
});
