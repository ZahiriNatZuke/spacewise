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

const heading = (name: string | RegExp) => screen.findByRole('heading', { level: 1, name });
const banner = () => screen.queryByText(/Expert mode is on/);

describe('modo experto y duplicados en el shell (REQ-090, REQ-095)', () => {
  it('la franja sale en todas las pantallas mientras está encendido', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await heading('Summary');
    expect(banner()).toBeNull();
    await user.keyboard('{Alt>}6{/Alt}');
    await heading('Settings');
    await user.click(await screen.findByRole('button', { name: 'Advanced' }));
    await user.click(screen.getByRole('checkbox', { name: 'Turn on expert mode' }));
    await screen.findByText(/Expert mode is on/);
    for (const [key, name] of [
      ['1', 'Summary'],
      ['2', 'Explore'],
      ['3', /^Clean /],
      ['4', 'Duplicates'],
      ['5', /^History of /],
    ] as const) {
      await user.keyboard(`{Alt>}${key}{/Alt}`);
      await heading(name);
      expect(banner()).not.toBeNull();
    }
    await user.click(screen.getByRole('button', { name: 'Turn off' }));
    await screen.findByRole('heading', { level: 1, name: /^History of / });
    expect(banner()).toBeNull();
  });

  it('«Find duplicates» del Explorar abre Duplicados, y la búsqueda sigue ahí al volver', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await heading('Summary');
    await user.click(await screen.findByRole('button', { name: /Scan now/ }));
    await screen.findByRole('group', { name: 'What the drive is used for' });
    await user.keyboard('{Alt>}2{/Alt}');
    await heading('Explore');
    await user.click(await screen.findByRole('button', { name: 'Find duplicates' }));
    await heading('Duplicates');
    await user.click(screen.getByRole('button', { name: 'Search' }));
    await screen.findByText(/Groups: 2/);
    await user.keyboard('{Alt>}2{/Alt}');
    expect(await screen.findByRole('button', { name: 'Find duplicates' })).toBeTruthy();
    await user.keyboard('{Alt>}4{/Alt}');
    expect(await screen.findByText(/Groups: 2/)).toBeTruthy();
  });
});
