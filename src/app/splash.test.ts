import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { dismissSplash, SPLASH_FADE_MS, SPLASH_MIN_MS } from './splash';

function mountSplash() {
  document.body.innerHTML = '<div id="splash"></div><div id="root"></div>';
}

function reduced(matches: boolean) {
  vi.stubGlobal('matchMedia', () => ({ matches }));
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(performance, 'now').mockReturnValue(1000);
  mountSplash();
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  document.body.innerHTML = '';
});

describe('splash', () => {
  it('se desvanece y se quita del DOM al terminar el fade', () => {
    reduced(false);
    dismissSplash();
    const splash = document.getElementById('splash');
    expect(splash?.dataset.leaving).toBeDefined();
    vi.advanceTimersByTime(SPLASH_FADE_MS - 1);
    expect(document.getElementById('splash')).not.toBeNull();
    vi.advanceTimersByTime(1);
    expect(document.getElementById('splash')).toBeNull();
  });

  it('con reducir animaciones desaparece sin esperar el fade', () => {
    reduced(true);
    dismissSplash();
    vi.advanceTimersByTime(1);
    expect(document.getElementById('splash')).toBeNull();
  });

  it('no parpadea: si la página lleva poco, espera el mínimo', () => {
    reduced(true);
    vi.spyOn(performance, 'now').mockReturnValue(100);
    dismissSplash();
    vi.advanceTimersByTime(SPLASH_MIN_MS - 100 - 1);
    expect(document.getElementById('splash')).not.toBeNull();
    vi.advanceTimersByTime(1);
    expect(document.getElementById('splash')).toBeNull();
  });

  it('llamarla dos veces o sin splash no rompe nada', () => {
    reduced(true);
    dismissSplash();
    dismissSplash();
    vi.advanceTimersByTime(1000);
    expect(() => {
      dismissSplash();
    }).not.toThrow();
  });
});
