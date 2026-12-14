// Rótulos de las piezas (REQ-018): nombre desde 56 px de arco y tamaño desde 110; en el mosaico,
// desde 72 × 28 px. Se miden con la letra de verdad.
import { polar, radiusAt, type Geo, type Radii } from './layout';

export const ARC_NAME_MIN = 56;
export const ARC_SIZE_MIN = 110;
export const TILE_MIN_WIDTH = 72;
export const TILE_MIN_HEIGHT = 28;
/** Lado mínimo para que quepa el candado. */
export const LOCK_MIN = 24;

/** La misma letra que `.explorer-label`, sin el estrechado: el lienzo no lo aplica. */
const FONT = "600 11px 'Archivo', 'Segoe UI Variable Text', sans-serif";
const NARROW = 0.93;
/** Sin lienzo (pruebas), ancho medio de una letra. */
const AVERAGE = 6.2;

let ruler: CanvasRenderingContext2D | null | undefined;
const widths = new Map<string, number>();

function widthOf(text: string): number {
  const known = widths.get(text);
  if (known !== undefined) return known;
  if (ruler === undefined) {
    ruler =
      typeof CanvasRenderingContext2D === 'undefined'
        ? null
        : document.createElement('canvas').getContext('2d');
    if (ruler !== null) ruler.font = FONT;
  }
  const width = ruler === null ? text.length * AVERAGE : ruler.measureText(text).width * NARROW;
  if (widths.size > 5000) widths.clear();
  widths.set(text, width);
  return width;
}

/** Al cargar la letra, lo medido con la de reserva no vale. */
export function forgetWidths(): void {
  widths.clear();
}

/** Recorta con puntos suspensivos; cadena vacía si no cabe nada que se entienda. */
export function fit(text: string, room: number): string {
  if (widthOf(text) <= room) return text;
  const letters = Array.from(text);
  let low = 0;
  let high = letters.length - 1;
  while (low < high) {
    const mid = Math.ceil((low + high) / 2);
    if (widthOf(`${letters.slice(0, mid).join('')}…`) <= room) low = mid;
    else high = mid - 1;
  }
  return low > 2 ? `${letters.slice(0, low).join('').trimEnd()}…` : '';
}

export interface TextLine {
  text: string;
  kind: 'name' | 'size';
  /** Arco por el que corre el texto; sin él, va en `x`, `y`. */
  path?: string;
  x?: number;
  y?: number;
  end?: boolean;
}

export function arcLabel(geo: Geo, radii: Radii, name: string, size: string): TextLine[] {
  const [a, b, ring] = geo;
  const middle = (radiusAt(radii, ring) + radiusAt(radii, ring + 1)) / 2;
  const length = (b - a) * middle;
  if (length < ARC_NAME_MIN) return [];
  const half = (a + b) / 2;
  // Abajo, el texto corre al revés para no quedar boca abajo.
  const below = half > Math.PI / 2 && half < Math.PI * 1.5;
  const base = below ? 4 : -4;
  const line = (text: string, radius: number, kind: TextLine['kind']): TextLine[] => {
    const cut = fit(text, (b - a) * radius - 9);
    if (cut === '') return [];
    const from = a + 0.0001;
    const to = Math.min(b, a + Math.PI * 2 - 0.001);
    const large = to - from > Math.PI ? 1 : 0;
    const r = radius.toFixed(2);
    const path = below
      ? `M${polar(radius, to)}A${r},${r} 0 ${large} 0 ${polar(radius, from)}`
      : `M${polar(radius, from)}A${r},${r} 0 ${large} 1 ${polar(radius, to)}`;
    return [{ text: cut, kind, path }];
  };
  if (length < ARC_SIZE_MIN) return line(name, middle + base, 'name');
  const apart = below ? 7 : -7;
  return [
    ...line(name, middle + base - apart, 'name'),
    ...line(size, middle + base + apart, 'size'),
  ];
}

/** `header`: bloque de primer nivel con contenido; su rótulo va en la franja de arriba. */
export function tileLabel(geo: Geo, header: boolean, name: string, size: string): TextLine[] {
  const [x, y, width, height] = geo;
  if (width < TILE_MIN_WIDTH || height < TILE_MIN_HEIGHT) return [];
  const beside = width >= 130;
  const lines: TextLine[] = [];
  const put = (text: string, room: number, rest: Omit<TextLine, 'text'>) => {
    const cut = fit(text, room);
    if (cut !== '') lines.push({ text: cut, ...rest });
  };
  put(name, width - (beside ? 76 : 16), { kind: 'name', x: x + 8, y: y + 17 });
  if (beside) put(size, 62, { kind: 'size', x: x + width - 8, y: y + 17, end: true });
  else if (height >= 42 && !header) put(size, width - 16, { kind: 'size', x: x + 8, y: y + 32 });
  return lines;
}
