import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { createMockIpc } from '../ipc/mock';
import { App } from './App';
import { shortcutView } from './Shell';

interface FakeMedia {
  matches: boolean;
  listeners: Set<() => void>;
}
const media = new Map<string, FakeMedia>();

function setMedia(query: string, matches: boolean) {
  const entry = media.get(query);
  if (entry === undefined) {
    media.set(query, { matches, listeners: new Set() });
    return;
  }
  entry.matches = matches;
  entry.listeners.forEach((fn) => fn());
}

beforeEach(() => {
  media.clear();
  vi.stubGlobal('matchMedia', (query: string) => {
    const entry = media.get(query) ?? { matches: false, listeners: new Set<() => void>() };
    media.set(query, entry);
    return {
      get matches() {
        return entry.matches;
      },
      media: query,
      addEventListener: (_: string, fn: () => void) => entry.listeners.add(fn),
      removeEventListener: (_: string, fn: () => void) => entry.listeners.delete(fn),
    };
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  window.localStorage.clear();
});

const shell = () => document.querySelector('.app-shell') as HTMLElement;

describe('tema de Windows y reducir animaciones', () => {
  it('sigue prefers-color-scheme en vivo', async () => {
    render(<App api={createMockIpc().api} language="en" />);
    await screen.findByRole('heading', { level: 1 });
    expect(shell().dataset.scheme).toBe('light');
    act(() => setMedia('(prefers-color-scheme: dark)', true));
    expect(shell().dataset.scheme).toBe('dark');
    act(() => setMedia('(prefers-color-scheme: dark)', false));
    expect(shell().dataset.scheme).toBe('light');
  });

  it('un tema forzado manda sobre Windows y se pinta en <html>', async () => {
    const { api } = createMockIpc();
    await api.setSettings({ ...(await api.getSettings()).settings, theme: 'dark' });
    setMedia('(prefers-color-scheme: dark)', false);
    render(<App api={api} language="en" />);
    await screen.findByRole('heading', { level: 1 });
    await waitFor(() => expect(shell().dataset.scheme).toBe('dark'));
    expect(document.documentElement.getAttribute('data-tema')).toBe('oscuro');
    // Windows pasa a oscuro y luego a claro: el tema forzado no se mueve.
    act(() => setMedia('(prefers-color-scheme: dark)', true));
    act(() => setMedia('(prefers-color-scheme: dark)', false));
    expect(shell().dataset.scheme).toBe('dark');
  });

  it('Claro forzado con Windows en oscuro; Sistema deja sin <html data-tema>', async () => {
    const { api } = createMockIpc();
    await api.setSettings({ ...(await api.getSettings()).settings, theme: 'light' });
    setMedia('(prefers-color-scheme: dark)', true);
    render(<App api={api} language="en" />);
    await screen.findByRole('heading', { level: 1 });
    await waitFor(() => expect(shell().dataset.scheme).toBe('light'));
    expect(document.documentElement.getAttribute('data-tema')).toBe('claro');
  });

  it('con el tema Sistema no hay data-tema y se sigue a Windows', async () => {
    setMedia('(prefers-color-scheme: dark)', true);
    render(<App api={createMockIpc().api} language="en" />);
    await screen.findByRole('heading', { level: 1 });
    expect(shell().dataset.scheme).toBe('dark');
    expect(document.documentElement.hasAttribute('data-tema')).toBe(false);
  });

  it('sigue prefers-reduced-motion en vivo', async () => {
    setMedia('(prefers-reduced-motion: reduce)', true);
    render(<App api={createMockIpc().api} language="en" />);
    await screen.findByRole('heading', { level: 1 });
    expect(shell().dataset.reducedMotion).toBe('true');
    act(() => setMedia('(prefers-reduced-motion: reduce)', false));
    expect(shell().dataset.reducedMotion).toBe('false');
  });
});

describe('teclado', () => {
  it('Alt+2 y Alt+3 cambian de sección y Alt+0 no hace nada', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await screen.findByRole('heading', { level: 1, name: 'Summary' });
    await user.keyboard('{Alt>}2{/Alt}');
    expect(screen.getByRole('heading', { level: 1, name: 'Explore' })).toBeTruthy();
    await user.keyboard('{Alt>}3{/Alt}');
    expect(screen.getByRole('heading', { level: 1, name: 'Cleanup' })).toBeTruthy();
    await user.keyboard('{Alt>}0{/Alt}');
    expect(screen.getByRole('heading', { level: 1, name: 'Cleanup' })).toBeTruthy();
  });

  it('shortcutView ignora Ctrl y Meta', () => {
    expect(shortcutView({ altKey: true, ctrlKey: false, metaKey: false, key: '1' })).toBe(
      'summary',
    );
    expect(shortcutView({ altKey: true, ctrlKey: true, metaKey: false, key: '1' })).toBeNull();
    expect(shortcutView({ altKey: false, ctrlKey: false, metaKey: false, key: '1' })).toBeNull();
  });

  it('las flechas mueven el foco entre secciones y Enter activa', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await screen.findByRole('heading', { level: 1, name: 'Summary' });
    screen.getByRole('button', { name: 'Summary' }).focus();
    await user.keyboard('{ArrowDown}');
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Explore' }));
    await user.keyboard('{Enter}');
    expect(screen.getByRole('heading', { level: 1, name: 'Explore' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Explore' }).getAttribute('aria-current')).toBe(
      'page',
    );
  });

  it('el enlace de saltar lleva el foco al contenido', async () => {
    const user = userEvent.setup();
    render(<App api={createMockIpc().api} language="en" />);
    await screen.findByRole('heading', { level: 1 });
    await user.click(screen.getByRole('link', { name: 'Skip to content' }));
    expect(document.activeElement).toBe(screen.getByRole('main'));
  });
});

describe('estado de discos', () => {
  it('lista los discos del simulador y elige el primero', async () => {
    render(<App api={createMockIpc().api} language="en" />);
    await waitFor(() => {
      const disks = document.querySelectorAll('.rail-disk');
      expect(disks.length).toBeGreaterThan(1);
      expect(disks[0]!.getAttribute('aria-pressed')).toBe('true');
    });
  });

  it('un error al listar discos se avisa', async () => {
    const { api, controls } = createMockIpc();
    controls.failNext('list_drives', 'Internal');
    render(<App api={api} language="en" />);
    expect(await screen.findByRole('alert')).toBeTruthy();
  });
});

describe('ventana oculta hasta el primer pintado', () => {
  it('avisa a app_ready una sola vez, con el contenido ya montado', async () => {
    const { api, controls } = createMockIpc();
    const { rerender } = render(<App api={api} language="es" />);
    await waitFor(() => {
      expect(controls.calls().filter((c) => c.command === 'app_ready')).toHaveLength(1);
    });
    rerender(<App api={api} language="es" />);
    await act(async () => {
      await new Promise((r) => setTimeout(r, 50));
    });
    expect(controls.calls().filter((c) => c.command === 'app_ready')).toHaveLength(1);
  });

  it('mientras carga el idioma pinta el marco vacío y no avisa todavía', async () => {
    const { api, controls } = createMockIpc();
    let release: (value: Awaited<ReturnType<typeof api.getSettings>>) => void = () => undefined;
    const settings = await api.getSettings();
    api.getSettings = () =>
      new Promise((resolve) => {
        release = resolve;
      });
    render(<App api={api} />);
    expect(document.querySelector('.boot-frame .rail')).not.toBeNull();
    await act(async () => {
      await new Promise((r) => setTimeout(r, 50));
    });
    expect(controls.calls().some((c) => c.command === 'app_ready')).toBe(false);
    await act(async () => {
      release(settings);
      await Promise.resolve();
    });
    await waitFor(() => {
      expect(controls.calls().some((c) => c.command === 'app_ready')).toBe(true);
    });
    expect(document.querySelector('.boot-frame')).toBeNull();
  });

  it('si app_ready falla, la interfaz sigue en pie', async () => {
    const { api } = createMockIpc();
    api.appReady = () => Promise.reject(new Error('boom'));
    render(<App api={api} language="es" />);
    await waitFor(() => {
      expect(shell()).not.toBeNull();
    });
  });
});

describe('splash de index.html', () => {
  it('se retira cuando la interfaz avisa de que pintó', async () => {
    const splash = document.createElement('div');
    splash.id = 'splash';
    document.body.appendChild(splash);
    const { api } = createMockIpc();
    render(<App api={api} language="es" />);
    await waitFor(() => {
      expect(document.getElementById('splash')).toBeNull();
    });
  });
});
