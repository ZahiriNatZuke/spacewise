import { describe, expect, it } from 'vitest';

import { contrast, HARDEST_SURFACE, MIN_CONTRAST, readableAccent } from './accent';

const WINDOWS = ['#0078d4', '#ffb900', '#e81123', '#00cc6a', '#8764b8', '#000000', '#ffffff'];

describe('acento de Windows (REQ-009)', () => {
  it.each(WINDOWS)('%s se lee en claro y en oscuro, y la tinta encima también', (color) => {
    for (const scheme of ['light', 'dark'] as const) {
      const { accent, ink } = readableAccent(color, scheme)!;
      expect(contrast(accent, HARDEST_SURFACE[scheme])).toBeGreaterThanOrEqual(MIN_CONTRAST);
      expect(contrast(ink, accent)).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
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
