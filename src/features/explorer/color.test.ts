import { describe, expect, it } from 'vitest';

import palette from '../../../design/palette.json';
import type { Category } from '../../ipc/types';
import tokens from '../../styles/tokens.css?raw';
import { contrast, siblingStep, tintOf, toOklab, type Theme } from './color';

const CATEGORIES = palette.barOrder as (keyof typeof palette.categories)[];
const THEMES: Theme[] = ['light', 'dark'];
const hue = (hex: string) => {
  const [, a, b] = toOklab(hex);
  return (Math.atan2(b, a) * 180) / Math.PI;
};
const lightness = (hex: string) => toOklab(hex)[0];
/** Todos los niveles y puestos que puede tener una pieza. */
const spots = [1, 2, 3].flatMap((depth) =>
  [0, 1, 2, 3, 4].map((place) => [depth, siblingStep(depth, place)] as const),
);

describe('color del mapa (REQ-019)', () => {
  it('parte de la misma paleta que el resto de la app', () => {
    for (const category of CATEGORIES) {
      for (const theme of THEMES) {
        expect(tokens.toLowerCase()).toContain(
          `--color-cat-${category}: ${palette.categories[category][theme].toLowerCase()}`,
        );
      }
      expect(tintOf(category, 1, 0, false)!.light.fill).toBe(
        palette.categories[category].light.toLowerCase(),
      );
    }
  });

  it('todo rótulo se lee a 4,5:1 o más en los dos temas, también al señalar la pieza', () => {
    for (const category of CATEGORIES) {
      for (const [depth, steps] of spots) {
        const tint = tintOf(category, depth, steps, false)!;
        for (const theme of THEMES) {
          const { fill, hover, ink } = tint[theme];
          expect(contrast(ink, fill), `${category} ${theme} ${depth}`).toBeGreaterThanOrEqual(4.5);
          expect(contrast(ink, hover), `${category} ${theme} hover`).toBeGreaterThanOrEqual(4.5);
          expect(hover).not.toBe(fill);
        }
      }
    }
  });

  it('ni el nivel ni el puesto cambian el tono de la categoría', () => {
    for (const category of CATEGORIES) {
      for (const theme of THEMES) {
        const base = hue(palette.categories[category][theme]);
        for (const [depth, steps] of spots) {
          const turn = Math.abs(hue(tintOf(category, depth, steps, false)![theme].fill) - base);
          expect(Math.min(turn, 360 - turn), `${category} ${theme}`).toBeLessThan(8);
        }
      }
    }
  });

  it('ninguna pieza con nombre queda en gris', () => {
    for (const category of CATEGORIES) {
      for (const theme of THEMES) {
        for (const [depth, steps] of spots) {
          const [, a, b] = toOklab(tintOf(category, depth, steps, false)![theme].fill);
          expect(Math.hypot(a, b), `${category} ${theme} ${depth}`).toBeGreaterThanOrEqual(0.1);
        }
      }
    }
  });

  it('dos hermanos seguidos no llevan el mismo color, y lo pequeño se aparta de todos', () => {
    const games = (place: number) => tintOf('games', 1, siblingStep(1, place), false)!.dark.fill;
    for (const place of [0, 1, 2, 3]) expect(games(place)).not.toBe(games(place + 1));
    const small = lightness(tintOf('games', 1, 0, true)!.light.fill);
    expect(small).toBeGreaterThan(lightness(games(4)));
  });

  it('en oscuro todas las hermanas llevan la misma tinta: ninguna parece apagada', () => {
    for (const category of CATEGORIES) {
      const inks = new Set(
        spots.map(([depth, steps]) => tintOf(category, depth, steps, false)!.dark.ink),
      );
      expect([...inks], category).toHaveLength(1);
    }
  });

  it('lo que no es categoría no lleva color de serie', () => {
    for (const category of ['free', 'unaccounted'] as Category[]) {
      expect(tintOf(category, 1, 0, false)).toBeNull();
    }
  });
});
