import { render, screen } from '@testing-library/react';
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

const heading = (name: string) => screen.findByRole('heading', { level: 1, name });

describe('recorrido por las cuatro vistas con el simulador', () => {
  it('sin escaneo, Explorar y Limpieza piden escanear antes', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await heading('Summary');
    await user.keyboard('{Alt>}2{/Alt}');
    await heading('Explore');
    expect(screen.getByText('Scan a drive in Summary to explore it.')).toBeTruthy();
    await user.keyboard('{Alt>}3{/Alt}');
    await heading('Cleanup');
    expect(screen.getByText('Scan a drive to see what can be cleaned.')).toBeTruthy();
  });

  it('tras escanear, Alt+1..4 pintan resumen, explorador, limpieza y ajustes', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await heading('Summary');
    await user.click(await screen.findByRole('button', { name: /Scan this drive/ }));
    await screen.findByRole('group', { name: 'What the drive is used for' });

    await user.keyboard('{Alt>}2{/Alt}');
    await heading('Explore');
    expect(await screen.findByRole('navigation', { name: 'Path' })).toBeTruthy();
    expect(await screen.findByRole('group', { name: /^Space usage, / })).toBeTruthy();
    expect(screen.getByRole('navigation', { name: 'Path' }).textContent).toContain('C:');

    await user.keyboard('{Alt>}3{/Alt}');
    await heading('Cleanup');
    expect(await screen.findByRole('button', { name: 'Review cleanup' })).toBeTruthy();

    await user.keyboard('{Alt>}4{/Alt}');
    await heading('Settings');
    expect(screen.getByRole('button', { name: 'Settings', current: 'page' })).toBeTruthy();

    await user.keyboard('{Alt>}1{/Alt}');
    await heading('Summary');
    expect(await screen.findByRole('group', { name: 'What the drive is used for' })).toBeTruthy();
  });
});
