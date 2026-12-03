import { afterEach, describe, expect, it, vi } from 'vitest';

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
  delete window.__splashPaintedAt;
  Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
});

/** Runs queued animation frames one by one, so the test sees the double rAF. */
function manualFrames() {
  const queue: FrameRequestCallback[] = [];
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => queue.push(cb));
  return () => {
    const cb = queue.shift();
    cb?.(0);
  };
}

describe('splash-boot', () => {
  it('avisa a splash_painted solo tras dos cuadros y anota el momento del pintado', async () => {
    const step = manualFrames();
    const invoke = vi.fn(() => Promise.resolve());
    Object.assign(window, { __TAURI_INTERNALS__: { invoke } });
    await import('./splash-boot');
    expect(invoke).not.toHaveBeenCalled();
    step();
    expect(invoke).not.toHaveBeenCalled();
    step();
    expect(invoke).toHaveBeenCalledExactlyOnceWith('splash_painted');
    expect(window.__splashPaintedAt).toBeTypeOf('number');
  });

  it('fuera de Tauri no falla', async () => {
    const step = manualFrames();
    await import('./splash-boot');
    step();
    expect(() => {
      step();
    }).not.toThrow();
    expect(window.__splashPaintedAt).toBeTypeOf('number');
  });

  it('si el comando falla, no hay error sin manejar', async () => {
    const step = manualFrames();
    Object.assign(window, {
      __TAURI_INTERNALS__: { invoke: () => Promise.reject(new Error('boom')) },
    });
    await import('./splash-boot');
    step();
    step();
    await Promise.resolve();
  });
});
