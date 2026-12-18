import { describe, expect, it } from 'vitest';

import {
  contrast,
  TINTABLE,
  HARDEST_SURFACE,
  MIN_CONTRAST,
  readableAccent,
  tintedPalette,
} from './accent';

const WINDOWS = ['#0078d4', '#ffb900', '#e81123', '#00cc6a', '#8764b8', '#000000', '#ffffff'];

describe('acento de Windows (REQ-009)', () => {
  it.each(WINDOWS)('%s se lee en claro y en oscuro, y la tinta encima también', (color) => {
    for (const scheme of ['light', 'dark'] as const) {
      const { accent, ink } = readableAccent(color, scheme)!;
      expect(contrast(accent, HARDEST_SURFACE[scheme])).toBeGreaterThanOrEqual(MIN_CONTRAST);
      expect(contrast(ink, accent)).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
  });

  it.each(WINDOWS)('con %s el marco cambia de tono y guarda sus contrastes', (color) => {
    for (const scheme of ['light', 'dark'] as const) {
      const own = TINTABLE[scheme];
      const tinted = tintedPalette(color, scheme)!;
      expect(Object.keys(tinted)).toEqual(Object.keys(own));
      for (const ground of ['--color-rail', '--color-rail-hover', '--color-rail-active'] as const) {
        for (const ink of ['--color-rail-ink', '--color-rail-ink-2'] as const) {
          const before = contrast(own[ink], own[ground]);
          const after = contrast(tinted[ink]!, tinted[ground]!);
          expect(Math.abs(after - before) / before).toBeLessThan(0.05);
        }
      }
    }
  });

  it.each(WINDOWS)('con %s los fondos del contenido guardan el contraste del texto', (color) => {
    for (const [scheme, ink] of [
      ['light', '#5f696c'],
      ['dark', '#87918f'],
    ] as const) {
      const tinted = tintedPalette(color, scheme)!;
      for (const ground of ['--color-bg', '--color-surface', '--color-track'] as const) {
        const before = contrast(ink, TINTABLE[scheme][ground]);
        expect(Math.abs(contrast(ink, tinted[ground]!) - before) / before).toBeLessThan(0.02);
      }
      const { accent } = readableAccent(color, scheme)!;
      expect(contrast(accent, tinted['--color-track']!)).toBeGreaterThanOrEqual(
        MIN_CONTRAST * 0.98,
      );
    }
  });

  it('el marco toma el tono de Windows: azul sale azul y un gris sale gris', () => {
    const channels = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    const [r, g, b] = channels(tintedPalette('#0078d4', 'dark')!['--color-rail']!);
    expect(b).toBeGreaterThan(g!);
    expect(g).toBeGreaterThan(r!);
    expect(new Set(channels(tintedPalette('#808080', 'dark')!['--color-rail']!)).size).toBe(1);
    expect(tintedPalette('url(x)', 'dark')).toBeNull();
  });

  it('no toca un color que ya se lee', () => {
    expect(readableAccent('#004a83', 'light')?.accent).toBe('#004a83');
  });

  it('no acepta nada que no sea un color', () => {
    expect(readableAccent('red; background: url(x)', 'light')).toBeNull();
  });

  it('los fondos de la cuenta son los de tokens.css, y el acento propio también cumple', () => {
    const [css = ''] = Object.values(
      import.meta.glob('/src/styles/tokens.css', { query: '?raw', import: 'default', eager: true }),
    ) as string[];
    const of = (name: string) =>
      [...css.matchAll(new RegExp(`${name}: (#[0-9a-f]{6})`, 'g'))].map((m) => m[1]!);
    for (const [name, value] of Object.entries(TINTABLE.light)) expect(of(name)[0]).toBe(value);
    for (const [name, value] of Object.entries(TINTABLE.dark)) {
      expect(new Set(of(name).slice(1))).toEqual(new Set([value]));
    }
    const [light, ...dark] = of('--color-track');
    const [accentLight, ...accentDark] = of('--color-accent');
    expect(light).toBe(HARDEST_SURFACE.light);
    expect(new Set(dark)).toEqual(new Set([HARDEST_SURFACE.dark]));
    expect(contrast(accentLight!, light!)).toBeGreaterThanOrEqual(MIN_CONTRAST);
    for (const accent of accentDark) {
      expect(contrast(accent, HARDEST_SURFACE.dark)).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
  });
});
