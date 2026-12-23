// Contrast of what is not text (audit-0-8-1: REQ-043, REQ-048), computed from the tokens. Windows'
// accent only tints the greys and keeps their lightness, so these ratios hold with it.
import { describe, expect, it } from 'vitest';

import { contrast } from '../lib/accent';
import global from './global.css?raw';
import tokens from './tokens.css?raw';

/** The custom properties declared in the block that opens after `selector`. */
function block(selector: string): Record<string, string> {
  const start = tokens.indexOf('{', tokens.indexOf(selector));
  const body = tokens.slice(start + 1, tokens.indexOf('}', start));
  return Object.fromEntries(
    [...body.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1]!, m[2]!.trim()]),
  );
}

const light = block(':root {');
const THEMES = {
  light,
  dark: { ...light, ...block(":root[data-tema='oscuro']") },
  'dark by Windows': { ...light, ...block(":root:not([data-tema='claro'])") },
};

/** The token a declaration of `global.css` takes its value from, in the rule for `selector`. */
function used(selector: RegExp, property: string): string {
  const rule = new RegExp(`${selector.source}\\s*\\{([^}]*)\\}`).exec(global);
  const value = new RegExp(`(?:^|[\\s;])${property}:[^;]*var\\((--[\\w-]+)\\)`).exec(rule![1]!);
  return value![1]!;
}

describe.each(Object.entries(THEMES))('%s', (_, theme) => {
  it.each(['--color-rail', '--color-rail-hover', '--color-rail-active'])(
    'the focus ring of the rail and the title bar reads on %s (REQ-043)',
    (background) => {
      const ring = used(/\.rail,\s*\.titlebar/, '--color-focus');
      expect(contrast(theme[ring]!, theme[background]!)).toBeGreaterThanOrEqual(3);
    },
  );

  it.each(['--color-bg', '--color-surface', '--color-content-bg'])(
    'the border of text fields and lists reads on %s (REQ-048)',
    (background) => {
      const border = used(/:where\(input\[type='text'\][^{]*/, 'border');
      expect(contrast(theme[border]!, theme[background]!)).toBeGreaterThanOrEqual(3);
    },
  );
});
