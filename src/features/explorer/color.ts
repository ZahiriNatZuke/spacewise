// Color de cada pieza del mapa: el de su categoría, aclarado u oscurecido hacia el fondo según el
// nivel y el puesto entre hermanos (REQ-019). El tono no cambia. Se calcula para los dos temas a la
// vez y el CSS elige con `light-dark()`.
import palette from '../../../design/palette.json';
import type { Category } from '../../ipc/types';

export type Theme = 'light' | 'dark';
type Lab = readonly [number, number, number];

export interface Shade {
  fill: string;
  hover: string;
  ink: string;
}
export type Tint = Record<Theme, Shade>;

const THEMES: readonly Theme[] = ['light', 'dark'];
const WHITE = palette.categories.apps.labelInk.light.toLowerCase();
const NIGHT = palette.surfaces.dark.background.toLowerCase();
/** Tintas posibles de un rótulo: primero la oscura, para que no salte entre hermanos. */
const INKS: Record<Theme, readonly [string, string]> = {
  light: [palette.surfaces.light.ink.toLowerCase(), WHITE],
  dark: [NIGHT, palette.surfaces.dark.ink.toLowerCase()],
};
const MIN_CONTRAST = 4.5;
const LEVEL_MIX = [0, 0.07, 0.13] as const;
const MAX_MIX = 0.38;
const SMALL_MIX = 0.55;
/** Por debajo, un color se lee como gris. */
const MIN_CHROMA = 0.1;
const HOVER_MIX = 0.14;
/** Cada cuántos hermanos se repite la escala. */
const SIBLING_STEPS = 5;

const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const fromLinear = (c: number) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);

function linear(hex: string): Lab {
  const at = (i: number) => toLinear(parseInt(hex.slice(i, i + 2), 16) / 255);
  return [at(1), at(3), at(5)];
}

export function toOklab(hex: string): Lab {
  const [r, g, b] = linear(hex);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function toHex([L, a, b]: Lab): string {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const rgb = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
  const byte = (c: number) =>
    Math.round(255 * Math.min(1, Math.max(0, fromLinear(Math.max(0, c)))));
  return `#${rgb.map((c) => byte(c).toString(16).padStart(2, '0')).join('')}`;
}

function mix(from: string, to: string, amount: number): string {
  const a = toOklab(from);
  const b = toOklab(to);
  const at = (i: 0 | 1 | 2) => a[i] + (b[i] - a[i]) * amount;
  return toHex([at(0), at(1), at(2)]);
}

function luminance(hex: string): number {
  const [r, g, b] = linear(hex);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: string, b: string): number {
  const x = luminance(a);
  const y = luminance(b);
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

const rooms = new Map<string, number>();

/**
 * En oscuro, oscurecer un color acaba pidiendo tinta clara, y esa pieza parecería apagada al lado de
 * sus hermanas: la escala entera se encoge hasta donde la tinta oscura aún se lee.
 */
function darkRoom(base: string): number {
  const known = rooms.get(base);
  if (known !== undefined) return known;
  const { chart } = palette.surfaces.dark;
  let most = MAX_MIX;
  while (most > 0 && contrast(NIGHT, mix(base, chart, most)) < MIN_CONTRAST) most -= 0.01;
  const room = Math.max(0, most) / MAX_MIX;
  rooms.set(base, room);
  return room;
}

function shade(base: string, theme: Theme, wanted: number, labelled: boolean): Shade {
  const surface = palette.surfaces[theme].chart;
  const [dark, light] = INKS[theme];
  const legible = (fill: string) => Math.max(contrast(dark, fill), contrast(light, fill));
  let amount = labelled && theme === 'dark' ? wanted * darkRoom(base) : wanted;
  let fill = mix(base, surface, amount);
  const gray = (hex: string) => {
    const [, a, b] = toOklab(hex);
    return Math.hypot(a, b) < MIN_CHROMA;
  };
  // Entre la tinta clara y la oscura hay una franja donde ninguna se lee: se vuelve hacia el tono.
  // También si la mezcla lo deja en gris.
  while (labelled && amount > 0 && (legible(fill) < MIN_CONTRAST || gray(fill))) {
    amount = Math.max(0, amount - 0.02);
    fill = mix(base, surface, amount);
  }
  const ink =
    contrast(dark, fill) >= MIN_CONTRAST || contrast(dark, fill) >= contrast(light, fill)
      ? dark
      : light;
  // Al señalar, hacia el lado contrario de la tinta: el rótulo gana contraste, nunca lo pierde.
  return { fill, ink, hover: mix(fill, luminance(ink) < 0.5 ? WHITE : NIGHT, HOVER_MIX) };
}

const cache = new Map<string, Tint>();

function tint(category: keyof typeof palette.categories, amount: number, labelled: boolean): Tint {
  const key = `${category}:${amount.toFixed(3)}:${labelled}`;
  const known = cache.get(key);
  if (known !== undefined) return known;
  const [light, dark] = THEMES.map((theme) =>
    shade(palette.categories[category][theme].toLowerCase(), theme, amount, labelled),
  ) as [Shade, Shade];
  const made = { light, dark };
  cache.set(key, made);
  return made;
}

/** Lo que aporta una carpeta a la mezcla de las suyas: su puesto entre las de su categoría. */
export function siblingStep(depth: number, place: number): number {
  return (depth === 1 ? 0.09 : 0.035) * (place % SIBLING_STEPS);
}

/**
 * Color de una pieza a `depth` niveles de la carpeta que se mira; `steps` es la suma de los puestos
 * de ella y de las carpetas que la contienen. `null` en lo que no es una categoría de la paleta.
 */
export function tintOf(
  category: Category,
  depth: number,
  steps: number,
  small: boolean,
): Tint | null {
  if (category === 'unaccounted' || category === 'free') return null;
  if (small) return tint(category, SMALL_MIX, false);
  const level = LEVEL_MIX[Math.min(LEVEL_MIX.length, Math.max(1, depth)) - 1] ?? 0;
  return tint(category, Math.min(MAX_MIX, level + steps), true);
}
