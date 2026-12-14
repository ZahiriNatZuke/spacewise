import { describe, expect, it } from 'vitest';

import { arcLabel, fit, tileLabel } from './labels';
import { radiusAt, ringRadii, type Geo } from './layout';

const radii = ringRadii({ width: 500, height: 500 });
/** Un arco del primer anillo con esa longitud, en píxeles. */
const arc = (length: number): Geo => [0, length / radiusAt(radii, 0.5), 0, 0];

describe('rótulos (REQ-018)', () => {
  it('en un arco, nombre desde 56 px y también tamaño desde 110', () => {
    expect(arcLabel(arc(55), radii, 'Fotos', '12 GB')).toEqual([]);
    expect(arcLabel(arc(57), radii, 'Fotos', '12 GB').map((l) => l.kind)).toEqual(['name']);
    expect(arcLabel(arc(112), radii, 'Fotos', '12 GB').map((l) => l.kind)).toEqual([
      'name',
      'size',
    ]);
  });

  it('en el mosaico, desde 72 × 28 px', () => {
    const tile = (w: number, h: number) =>
      tileLabel([0, 0, w, h], false, 'Fotos', '12 GB').map((l) => l.text);
    expect(tile(71, 100)).toEqual([]);
    expect(tile(100, 27)).toEqual([]);
    expect(tile(72, 28)).toEqual(['Fotos']);
    expect(tile(72, 42)).toEqual(['Fotos', '12 GB']);
    expect(tile(140, 28)).toEqual(['Fotos', '12 GB']);
  });

  it('un nombre largo se recorta a lo que cabe, sin partir un carácter', () => {
    expect(fit('Fotos', 200)).toBe('Fotos');
    expect(fit('Fotografías del verano', 80)).toMatch(/^Fotogr.*…$/);
    expect(fit('Fotografías', 10)).toBe('');
    expect(fit('😀😀😀😀😀😀😀😀😀😀', 45)).toMatch(/^😀+…$/u);
  });
});
