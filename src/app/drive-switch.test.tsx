import { act, render, screen, waitFor, within } from '@testing-library/react';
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
const driveButton = (letter: string) =>
  rail().getByRole('button', { name: new RegExp(`${letter}:`) });

describe('cambiar de disco con un análisis en marcha', () => {
  it('no lo cancela: sigue en segundo plano, se ve al volver y termina', async () => {
    const user = userEvent.setup();
    const mock = createMockIpc({ autoFinishScan: false });
    render(<App api={mock.api} language="en" />);
    await user.click(await screen.findByRole('button', { name: /Scan now/ }));
    await screen.findByRole('progressbar');

    await user.click(driveButton('D'));
    expect(driveButton('D').getAttribute('aria-pressed')).toBe('true');
    await user.click(driveButton('C'));
    expect(await screen.findByRole('progressbar')).toBeTruthy();

    act(() => {
      mock.controls.finishScan('completed');
    });
    expect(await screen.findByRole('group', { name: 'What the drive is used for' })).toBeTruthy();
    expect(mock.controls.calls().filter((c) => c.command === 'cancel_scan')).toHaveLength(0);
  });

  it('desde el Historial, otro disco y volver tampoco cancela el análisis', async () => {
    const user = userEvent.setup();
    const mock = createMockIpc({ autoFinishScan: false });
    render(<App api={mock.api} language="en" />);
    await user.click(await screen.findByRole('button', { name: /Scan now/ }));
    await screen.findByRole('progressbar');
    await user.keyboard('{Alt>}5{/Alt}');
    await heading(/^History of /);
    await user.click(driveButton('D'));
    await heading(/^History of /);
    await user.click(driveButton('C'));
    await heading(/^History of /);
    expect(mock.controls.calls().filter((c) => c.command === 'cancel_scan')).toHaveLength(0);
    act(() => {
      mock.controls.finishScan('completed');
    });
    await user.keyboard('{Alt>}1{/Alt}');
    expect(await screen.findByRole('group', { name: 'What the drive is used for' })).toBeTruthy();
  });
});

describe('cambiar de disco mantiene la vista de abajo', () => {
  const VIEWS = [
    ['Explore', '2', 'Explore'],
    ['Cleanup', '3', /^Clean /],
    ['Duplicates', '4', 'Duplicates'],
    ['History', '5', /^History of /],
    ['Settings', '6', 'Settings'],
  ] as const;

  for (const [name, key, title] of VIEWS) {
    it(`en ${name}, tocar otro disco carga esa vista del otro disco`, async () => {
      const user = userEvent.setup();
      render(<App api={createMockIpc().api} language="en" />);
      await heading('Summary');
      await user.keyboard(`{Alt>}${key}{/Alt}`);
      await heading(title);
      await user.click(driveButton('D'));
      await heading(title);
      expect(driveButton('D').getAttribute('aria-pressed')).toBe('true');
      await user.click(driveButton('C'));
      await heading(title);
      expect(driveButton('C').getAttribute('aria-pressed')).toBe('true');
    });
  }
});

describe('con una unidad de la nube elegida', () => {
  it('Resumen, Explorar, Limpieza e Historial no cambian de disco; Ajustes sí abre', async () => {
    const user = userEvent.setup();
    const mock = createMockIpc();
    mock.controls.setDrives([
      ...(await mock.api.listDrives()),
      {
        letter: 'G',
        label: 'Google Drive',
        class: 'network',
        file_system: 'NTFS',
        total_bytes: 400,
        free_bytes: 200,
        cloud: 'google_drive',
      } as never,
    ]);
    render(<App api={mock.api} language="en" />);
    await heading('Summary');
    await user.click(await rail().findByRole('button', { name: /Google Drive/ }));
    const before = rail()
      .getAllByRole('button', { pressed: true })
      .map((b) => b.textContent);
    for (const name of ['Summary', 'Explore', 'Cleanup', 'History']) {
      const button = rail().getByRole('button', { name });
      expect(button.getAttribute('aria-disabled')).toBe('true');
      await user.click(button);
    }
    expect(
      rail()
        .getAllByRole('button', { pressed: true })
        .map((b) => b.textContent),
    ).toEqual(before);
    await user.keyboard('{Alt>}2{/Alt}');
    expect(
      rail()
        .getByRole('button', { name: /Google Drive/ })
        .getAttribute('aria-pressed'),
    ).toBe('true');
    await user.click(rail().getByRole('button', { name: 'Settings' }));
    await heading('Settings');
  });
});

describe('alternar entre dos discos ya analizados (0.4.2)', () => {
  /** Categorías con color en la barra de Resumen, solo si el disco elegido es ese. */
  const colors = (letter: string) => {
    if (driveButton(letter).getAttribute('aria-pressed') !== 'true') return 0;
    const bar = screen.queryByRole('group', { name: 'What the drive is used for' });
    return bar?.querySelectorAll('[data-category]:not([data-category="free"])').length ?? 0;
  };

  async function bothScanned(autoFinishScan = true) {
    const user = userEvent.setup();
    const mock = createMockIpc({ autoFinishScan });
    render(<App api={mock.api} language="en" />);
    for (const letter of ['C', 'D']) {
      await user.click(await waitForDrive(letter));
      await user.click(await screen.findByRole('button', { name: /Scan now/ }));
      if (!autoFinishScan) {
        await screen.findByRole('progressbar');
        act(() => {
          mock.controls.finishScan('completed');
        });
      }
      await screen.findByRole('group', { name: 'What the drive is used for' });
    }
    const loads = () => mock.controls.calls().filter((c) => c.command === 'load_saved_scan').length;
    return { user, mock, loads };
  }
  const waitForDrive = async (letter: string) => {
    await screen.findByRole('navigation', { name: 'Drives and sections' });
    return rail().findByRole('button', { name: new RegExp(`${letter}:`) });
  };

  it('cada uno conserva su análisis y sus colores, sin volver a abrirlo ni ofrecer analizar', async () => {
    const { user, loads } = await bothScanned();
    for (const letter of ['C', 'D', 'C', 'D']) {
      await user.click(driveButton(letter));
      expect(screen.getByRole('group', { name: 'What the drive is used for' })).toBeTruthy();
      await waitFor(() => expect(colors(letter)).toBeGreaterThan(1));
    }
    expect(loads()).toBe(0);
  });

  it('en Limpieza se alterna sin error, sin perder la lista y sin saltar al Resumen', async () => {
    const { user } = await bothScanned();
    await user.keyboard('{Alt>}3{/Alt}');
    // Con clics repetidos sobre el mismo disco, como al alternar deprisa.
    for (const letter of ['C', 'C', 'D', 'C', 'D', 'D']) {
      await user.click(driveButton(letter));
      await heading(new RegExp(`^Clean .*${letter}:`));
      await screen.findByRole('heading', { level: 2, name: 'Comes back by itself' });
      expect(screen.queryByText(/Could not read what/)).toBeNull();
    }
  });

  it('si el motor ya no tiene el análisis, se abre el guardado en vez de dar error', async () => {
    const { user, mock, loads } = await bothScanned();
    await user.keyboard('{Alt>}3{/Alt}');
    mock.controls.failNext('get_node', 'NotFound');
    await user.click(driveButton('C'));
    await waitFor(() => expect(loads()).toBe(1));
    await heading(/^Clean .*C:/);
    await screen.findByRole('heading', { level: 2, name: 'Comes back by itself' });
  });

  it('analizar y cancelar en un disco no quita los colores ni el resumen del otro', async () => {
    const { user, mock } = await bothScanned(false);
    for (const letter of ['D', 'C', 'D']) {
      await user.click(driveButton(letter));
      await user.click(screen.getAllByRole('button', { name: /^Scan/ })[0]!);
      await screen.findByRole('progressbar');
      act(() => {
        mock.controls.finishScan('cancelled');
      });
    }
    for (const letter of ['C', 'D', 'C']) {
      await user.click(driveButton(letter));
      await screen.findByRole('group', { name: 'What the drive is used for' });
      await waitFor(() => expect(colors(letter)).toBeGreaterThan(1));
    }
  });

  it('con solo el análisis guardado de otra sesión, la barra de Resumen también lleva los colores', async () => {
    const mock = createMockIpc({ savedScans: ['C', 'D'] });
    const user = userEvent.setup();
    render(<App api={mock.api} language="en" />);
    for (const letter of ['D', 'C', 'D']) {
      await user.click(await waitForDrive(letter));
      await waitFor(() => expect(colors(letter)).toBeGreaterThan(1));
    }
  });

  it('en Explorar, que otro disco acabe de abrirse por detrás no deja sin carpeta al que se mira', async () => {
    const mock = createMockIpc({ savedScans: ['C', 'D'] });
    const user = userEvent.setup();
    const opening: (() => void)[] = [];
    let hold = false;
    const api = {
      ...mock.api,
      loadSavedScan: async (letter: string) => {
        if (hold) await new Promise<void>((done) => opening.push(done));
        return mock.api.loadSavedScan(letter);
      },
    };
    render(<App api={api} language="en" />);
    await user.click(await waitForDrive('D'));
    await waitFor(() => expect(colors('D')).toBeGreaterThan(1));
    await user.keyboard('{Alt>}2{/Alt}');
    await screen.findByRole('button', { name: 'Tiles' });
    hold = true;
    await user.click(driveButton('C'));
    await waitFor(() => expect(opening.length).toBeGreaterThan(0));
    await user.click(driveButton('D'));
    await act(async () => {
      opening.forEach((done) => done());
      await Promise.resolve();
    });
    await waitFor(() => expect(screen.getByRole('button', { name: 'Tiles' })).toBeTruthy());
    expect(screen.queryByRole('alert')).toBeNull();
    await user.click(driveButton('C'));
    await user.click(driveButton('D'));
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
  });
});
