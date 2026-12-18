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

/** Los fondos y el marco propios por tema, lo que se tiñe con el color de Windows; una prueba los compara con `tokens.css`. */
export const TINTABLE = {
  light: {
    '--color-bg': '#edf1ef',
    '--color-content-bg': '#edf1ef',
    '--color-surface': '#fbfcfb',
    '--color-surface-2': '#f1f5f3',
    '--color-track': '#dfe6e3',
    '--color-rule': '#d6dedb',
    '--color-rule-strong': '#b7c2be',
    '--color-rail': '#173a33',
    '--color-rail-ink': '#e4efe9',
    '--color-rail-ink-2': '#a9c3ba',
    '--color-rail-hover': '#21473f',
    '--color-rail-active': '#2b5a50',
  },
  dark: {
    '--color-bg': '#101615',
    '--color-content-bg': '#101615',
    '--color-surface': '#19211f',
    '--color-surface-2': '#212b29',
    '--color-track': '#283331',
    '--color-rule': '#293532',
    '--color-rule-strong': '#3f4e4a',
    '--color-rail': '#0e2723',
    '--color-rail-ink': '#dcebe5',
    '--color-rail-ink-2': '#8fb0a5',
    '--color-rail-hover': '#163631',
    '--color-rail-active': '#1f4740',
  },
} as const;

function hueAndSaturation([r, g, b]: Rgb): { hue: number; saturation: number } {
  const [max, min] = [Math.max(r, g, b), Math.min(r, g, b)];
  const d = max - min;
  if (d === 0) return { hue: 0, saturation: 0 };
  const sum = max + min;
  const saturation = d / (sum > 255 ? 510 - sum : sum);
  const turn = max === r ? (g - b) / d + 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return { hue: (turn * 60) % 360, saturation };
}

function fromHsl(hue: number, saturation: number, light: number): Rgb {
  const a = saturation * Math.min(light, 1 - light);
  const channel = (n: number) => {
    const k = (n + hue / 30) % 12;
    return Math.round(255 * (light - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return [channel(0), channel(8), channel(4)];
}

/**
 * Los fondos y el marco con el tono del color de Windows. Cada pieza guarda la luminosidad de la propia, así que
 * los contrastes entre ellas no cambian con ningún color. `null` si el color no es válido.
 */
export function tintedPalette(
  color: string,
  scheme: 'light' | 'dark',
): Record<string, string> | null {
  const base = parse(color);
  if (base === null) return null;
  const tone = hueAndSaturation(base);
  return Object.fromEntries(
    Object.entries(TINTABLE[scheme]).map(([name, own]) => {
      const rgb = parse(own)!;
      const target = luminance(rgb);
      const saturation = Math.min(tone.saturation, hueAndSaturation(rgb).saturation);
      let [low, high] = [0, 1];
      for (let i = 0; i < 16; i++) {
        const mid = (low + high) / 2;
        if (luminance(fromHsl(tone.hue, saturation, mid)) < target) low = mid;
        else high = mid;
      }
      const tinted = fromHsl(tone.hue, saturation, high);
      return [name, `#${tinted.map((v) => v.toString(16).padStart(2, '0')).join('')}`];
    }),
  );
}
