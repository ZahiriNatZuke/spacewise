import { act, render, screen, within } from '@testing-library/react';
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
    await user.keyboard('{Alt>}4{/Alt}');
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
    ['History', '4', /^History of /],
    ['Settings', '5', 'Settings'],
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
