import { emit } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../i18n';
import { menuPoint, SYSTEM_MENU_EVENT, TitleBar } from './TitleBar';

vi.mock('@tauri-apps/api/event', () => ({ emit: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: vi.fn() }));

describe('barra de título propia', () => {
  it('tiene zona de arrastre y tres botones con nombre, en español', () => {
    const { container } = render(
      <I18nProvider initial="es">
        <TitleBar helpOpen={false} onHelp={() => undefined} />
      </I18nProvider>,
    );
    expect(container.querySelector('[data-tauri-drag-region]')).not.toBeNull();
    for (const name of ['Minimizar', 'Maximizar', 'Cerrar']) {
      const button = screen.getByRole('button', { name });
      expect((button as HTMLButtonElement).type).toBe('button');
    }
  });

  it('en inglés los nombres también salen del i18n', () => {
    render(
      <I18nProvider initial="en">
        <TitleBar helpOpen={false} onHelp={() => undefined} />
      </I18nProvider>,
    );
    for (const name of ['Minimize', 'Maximize', 'Close']) {
      expect(screen.getByRole('button', { name })).toBeTruthy();
    }
  });

  it('fuera de Tauri (mock web) los botones no hacen nada ni fallan', () => {
    render(
      <I18nProvider initial="es">
        <TitleBar helpOpen={false} onHelp={() => undefined} />
      </I18nProvider>,
    );
    expect(() => screen.getByRole('button', { name: 'Cerrar' }).click()).not.toThrow();
  });
});

describe('menú de sistema de la barra', () => {
  const emitted: { event: string; payload: unknown }[] = [];

  beforeEach(() => {
    emitted.length = 0;
    vi.stubGlobal('__TAURI_INTERNALS__', {});
    vi.stubGlobal('devicePixelRatio', 1.5);
    vi.mocked(emit).mockImplementation((event, payload) => {
      emitted.push({ event, payload });
      return Promise.resolve();
    });
    vi.mocked(getCurrentWindow).mockReturnValue({
      isMaximized: () => Promise.resolve(false),
      onResized: () => Promise.resolve(() => undefined),
    } as unknown as ReturnType<typeof getCurrentWindow>);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.clearAllMocks();
  });

  const bar = () =>
    render(
      <I18nProvider initial="es">
        <TitleBar helpOpen={false} onHelp={() => undefined} />
      </I18nProvider>,
    );

  it('el punto va en píxeles CSS de la ventana, entero y sin salirse', () => {
    expect(menuPoint(100.4, 20.6)).toEqual({ x: 100, y: 21 });
    expect(menuPoint(-3, 1e9)).toEqual({ x: 0, y: 65535 });
  });

  it('el clic derecho en la barra pide el menú de sistema en ese punto y no abre el del navegador', () => {
    const { container } = bar();
    const drag = container.querySelector('.titlebar-drag') as HTMLElement;
    const event = new MouseEvent('contextmenu', {
      bubbles: true,
      cancelable: true,
      clientX: 200,
      clientY: 40,
    });
    drag.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    // Windows lo pasa a pantalla con la escala de la ventana, no la página.
    expect(emitted).toEqual([{ event: SYSTEM_MENU_EVENT, payload: { x: 200, y: 40 } }]);
  });

  it('Alt+Espacio pide el menú; Espacio solo o con otra tecla no', () => {
    bar();
    const press = (init: KeyboardEventInit) => {
      const e = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init });
      window.dispatchEvent(e);
      return e;
    };
    expect(press({ code: 'Space' }).defaultPrevented).toBe(false);
    expect(press({ code: 'KeyA', altKey: true }).defaultPrevented).toBe(false);
    expect(emitted).toHaveLength(0);
    expect(press({ code: 'Space', altKey: true }).defaultPrevented).toBe(true);
    expect(emitted).toHaveLength(1);
    expect(emitted[0]?.event).toBe(SYSTEM_MENU_EVENT);
    expect(emitted[0]?.payload).toMatchObject({ x: 0 });
  });

  it('el botón de maximizar pasa a restaurar cuando la ventana está maximizada', async () => {
    vi.mocked(getCurrentWindow).mockReturnValue({
      isMaximized: () => Promise.resolve(true),
      onResized: () => Promise.resolve(() => undefined),
    } as unknown as ReturnType<typeof getCurrentWindow>);
    bar();
    expect(await screen.findByRole('button', { name: 'Restaurar' })).toBeTruthy();
  });
});
