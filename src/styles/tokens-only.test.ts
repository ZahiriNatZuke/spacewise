import { describe, expect, it } from 'vitest';

// Ningún color ni tamaño literal fuera de tokens.css (T27/T28). Las media queries quedan fuera.
const files = import.meta.glob('/src/**/*.css', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const COLOR = /#[0-9a-fA-F]{3,8}\b|\b(?:rgb|rgba|hsl|hsla|oklch|oklab|hwb)\(/;
const SIZE = /(?<![\w-])-?\d*\.?\d+(?:px|rem|em)\b/;

describe('CSS sin literales', () => {
  const others = Object.entries(files).filter(([path]) => !path.endsWith('/tokens.css'));

  it('hay hojas de estilo que revisar', () => {
    expect(others.length).toBeGreaterThan(0);
    // Vacías pasarían todas sin mirar nada.
    for (const [path, css] of Object.entries(files)) expect(css.length, path).toBeGreaterThan(0);
  });

  it.each(others)('%s solo usa variables de tokens.css', (path, css) => {
    const offenders = css
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .split('\n')
      .filter((line) => !line.trim().startsWith('@media'))
      .filter((line) => COLOR.test(line) || SIZE.test(line));
    expect(offenders, path).toEqual([]);
  });

  // 0.4.2: con columnas que reparte el navegador, desplegar algo mandaba bloques a otra columna.
  it.each(Object.entries(files))('%s no reparte bloques en columnas automáticas', (_path, css) => {
    expect(css.replace(/\/\*[\s\S]*?\*\//g, '')).not.toMatch(
      /(?:^|[\s;{])column(?:s|-count|-width)\s*:/,
    );
  });
});
