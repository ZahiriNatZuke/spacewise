/* eslint-disable no-restricted-syntax -- aquí se hacen cuentas con colores; no es un estilo */
/** Contraste mínimo del acento como texto (REQ-009). */
export const MIN_CONTRAST = 4.5;

/** El fondo de `tokens.css` que peor se lo pone al acento en cada tema; una prueba los compara. */
export const HARDEST_SURFACE = { light: '#dfe6e3', dark: '#283331' } as const;

type Rgb = readonly [number, number, number];

function parse(hex: string): Rgb | null {
  const match = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex);
  return match === null
    ? null
    : [parseInt(match[1]!, 16), parseInt(match[2]!, 16), parseInt(match[3]!, 16)];
}

function luminance(rgb: Rgb): number {
  const [r, g, b] = rgb.map((v) => {
    const c = v / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrastOf(a: Rgb, b: Rgb): number {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/** Contraste WCAG entre dos colores `#rrggbb`. */
export function contrast(a: string, b: string): number {
  return contrastOf(parse(a)!, parse(b)!);
}

/**
 * El color de Windows, oscurecido o aclarado lo justo para leerse como enlace en este tema, y la
 * tinta que va encima. `null` si Windows no da un color válido.
 */
export function readableAccent(
  color: string,
  scheme: 'light' | 'dark',
): { accent: string; ink: string } | null {
  const base = parse(color);
  if (base === null) return null;
  const surface = parse(HARDEST_SURFACE[scheme])!;
  const end = scheme === 'light' ? 0 : 255;
  for (let step = 0; step <= 20; step++) {
    const rgb = base.map((v) => Math.round(v + ((end - v) * step) / 20)) as unknown as Rgb;
    if (contrastOf(rgb, surface) < MIN_CONTRAST) continue;
    const accent = `#${rgb.map((v) => v.toString(16).padStart(2, '0')).join('')}`;
    return { accent, ink: luminance(rgb) > 0.18 ? '#000000' : '#ffffff' };
  }
  return null;
}
