// Texto no confiable (REQ-056): nombres de archivo y rutas vienen del disco y pueden llevar
// caracteres de control o de dirección bidi (RLO, LRI...). Esta función no escapa HTML (React ya
// pinta todo como texto); neutraliza lo que reordena o esconde texto y lo deja visible como
// «U+202E» entre ángulos. Se usa en lista, explorador, tooltip, SVG <title>, aria-label y vista
// previa.

// Rangos de code points neutralizados: C0 y DEL, C1, separadores de línea y párrafo, marcas y
// controles bidi, espacios de ancho cero, BOM y otros caracteres de formato invisibles.
const RANGES: ReadonlyArray<readonly [number, number]> = [
  [0x0000, 0x001f],
  [0x007f, 0x009f],
  [0x061c, 0x061c],
  [0x180e, 0x180e],
  [0x200b, 0x200b],
  [0x200e, 0x200f],
  [0x2028, 0x2029],
  [0x202a, 0x202e],
  [0x2060, 0x2069],
  [0xfeff, 0xfeff],
];

const OPEN = String.fromCodePoint(0x27e8);
const CLOSE = String.fromCodePoint(0x27e9);

function isNeutralized(code: number): boolean {
  return RANGES.some(([from, to]) => code >= from && code <= to);
}

/** Devuelve `value` con los caracteres de control y bidi sustituidos por su marca visible. */
export function untrustedText(value: string): string {
  let out = '';
  for (const char of value) {
    const code = char.codePointAt(0) ?? 0;
    out += isNeutralized(code)
      ? `${OPEN}U+${code.toString(16).toUpperCase().padStart(4, '0')}${CLOSE}`
      : char;
  }
  return out;
}

/** Igual que `untrustedText`, para `aria-label`, `title` y `<title>` de SVG. */
export const untrustedLabel = untrustedText;

/** ¿Contiene `value` algún carácter que `untrustedText` neutralizaría? */
export function hasSuspiciousChars(value: string): boolean {
  for (const char of value) {
    if (isNeutralized(char.codePointAt(0) ?? 0)) return true;
  }
  return false;
}
