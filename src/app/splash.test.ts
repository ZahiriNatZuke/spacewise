import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { dismissSplash, SPLASH_FADE_MS, SPLASH_MIN_MS } from './splash';

const exists = () => document.getElementById('splash') !== null;

function reduced(matches: boolean) {
  vi.stubGlobal('matchMedia', () => ({ matches }));
}

/** The boot script painted the splash `ago` ms before "now". */
function paintedAgo(ago: number) {
  vi.spyOn(performance, 'now').mockReturnValue(5000);
  window.__splashPaintedAt = 5000 - ago;
}

beforeEach(() => {
  vi.useFakeTimers();
  document.body.innerHTML = '<div id="splash"></div><div id="root"></div>';
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  delete window.__splashPaintedAt;
  Reflect.deleteProperty(document, 'startViewTransition');
  document.body.innerHTML = '';
});

describe('splash', () => {
  it('se queda el minimo desde que se pinto aunque la app este lista antes', () => {
    reduced(true);
    paintedAgo(100);
    dismissSplash();
    vi.advanceTimersByTime(SPLASH_MIN_MS - 100 - 1);
    expect(exists()).toBe(true);
    vi.advanceTimersByTime(1);
    expect(exists()).toBe(false);
  });

  it('el reloj del minimo cuenta desde el pintado, no desde la carga del documento', () => {
    reduced(true);
    // The page is 10 s old but the splash was painted just now: the full minimum still applies.
    paintedAgo(0);
    dismissSplash();
    vi.advanceTimersByTime(SPLASH_MIN_MS - 1);
    expect(exists()).toBe(true);
    vi.advanceTimersByTime(1);
    expect(exists()).toBe(false);
  });

  it('si ya paso el minimo, empieza el fade de inmediato (opacity) y se quita al terminar', () => {
    reduced(false);
    paintedAgo(SPLASH_MIN_MS + 50);
    dismissSplash();
    vi.advanceTimersByTime(0);
    expect(document.getElementById('splash')?.dataset.fading).toBeDefined();
    vi.advanceTimersByTime(SPLASH_FADE_MS - 1);
    expect(exists()).toBe(true);
    vi.advanceTimersByTime(1);
    expect(exists()).toBe(false);
  });

  it('usa startViewTransition cuando existe y quita el splash dentro de la transicion', () => {
    reduced(false);
    paintedAgo(SPLASH_MIN_MS);
    const start = vi.fn((update: () => void) => {
      update();
    });
    Object.defineProperty(document, 'startViewTransition', { value: start, configurable: true });
    dismissSplash();
    vi.advanceTimersByTime(0);
    expect(start).toHaveBeenCalledOnce();
    expect(exists()).toBe(false);
  });

  it('con reducir animaciones no hay fade ni transicion: se quita al cumplir el minimo', () => {
    reduced(true);
    paintedAgo(SPLASH_MIN_MS);
    const start = vi.fn();
    Object.defineProperty(document, 'startViewTransition', { value: start, configurable: true });
    dismissSplash();
    vi.advanceTimersByTime(0);
    expect(exists()).toBe(false);
    expect(start).not.toHaveBeenCalled();
  });

  it('llamarla dos veces o sin splash no rompe nada', () => {
    reduced(true);
    paintedAgo(SPLASH_MIN_MS);
    dismissSplash();
    dismissSplash();
    vi.advanceTimersByTime(1000);
    expect(() => {
      dismissSplash();
    }).not.toThrow();
  });
});
