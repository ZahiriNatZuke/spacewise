import { act, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { createMockIpc } from '../ipc/mock';
import { contrast, HARDEST_SURFACE, MIN_CONTRAST } from '../lib/accent';
import { App } from './App';

const root = document.documentElement;
const accent = () => root.style.getPropertyValue('--color-accent');

afterEach(() => root.removeAttribute('style'));

describe('acento y material en la ventana (REQ-009, REQ-017)', () => {
  it('de fábrica manda el color propio y el fondo sólido', async () => {
    const { api } = createMockIpc();
    render(<App api={api} language="es" />);
    await screen.findByRole('heading', { level: 1 });
    expect(accent()).toBe('');
    expect(root.hasAttribute('data-material')).toBe(false);
  });

  it('el acento de Windows se aplica legible y sigue sus cambios', async () => {
    const { api, controls } = createMockIpc();
    await api.setSettings({
      ...(await api.getSettings()).settings,
      accent: 'windows',
      theme: 'light',
    });
    render(<App api={api} language="es" />);
    await waitFor(() => expect(accent()).not.toBe(''));
    act(() => controls.setAppearance({ accent: '#ffb900' }));
    await waitFor(() =>
      expect(contrast(accent(), HARDEST_SURFACE.light)).toBeGreaterThanOrEqual(MIN_CONTRAST),
    );
    expect(root.style.getPropertyValue('--color-rail')).not.toBe('');
    act(() => controls.setAppearance({ accent: null }));
    expect(accent()).toBe('');
    expect(root.style.getPropertyValue('--color-rail')).toBe('');
  });

  it('el material sale de lo que Windows puso de verdad, no de lo pedido', async () => {
    const { api, controls } = createMockIpc();
    await api.setSettings({ ...(await api.getSettings()).settings, material: 'mica' });
    render(<App api={api} language="es" />);
    await waitFor(() => expect(root.getAttribute('data-material')).toBe('mica'));
    act(() => controls.setAppearance({ blocked: 'contrast' }));
    expect(root.hasAttribute('data-material')).toBe(false);
  });
});
