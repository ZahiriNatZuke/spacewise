import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { UntrustedText } from './UntrustedText';
import { hasSuspiciousChars, untrustedLabel, untrustedText } from './untrusted-text';

// Los caracteres invisibles se construyen por código para que el fichero no los lleve dentro.
const ch = (...codes: number[]) => String.fromCodePoint(...codes);
const RLO = ch(0x202e);
const BEL = ch(0x07);
const open = ch(0x27e8);
const close = ch(0x27e9);
const marked = (hex: string) => `${open}U+${hex}${close}`;

const HOSTILE = [
  '<img src=x onerror=alert(1)>',
  '{{7*7}}',
  '${x}',
  `fa${RLO}gpj.exe`,
  `bell${BEL}name`,
];

describe('untrustedText', () => {
  it('deja intacto el texto con marcas HTML, plantillas e interpolaciones', () => {
    expect(untrustedText('<img src=x onerror=alert(1)>')).toBe('<img src=x onerror=alert(1)>');
    expect(untrustedText('{{7*7}}')).toBe('{{7*7}}');
    expect(untrustedText('${x}')).toBe('${x}');
  });

  it('muestra U+202E y BEL con su marca visible', () => {
    expect(untrustedText(`fa${RLO}gpj.exe`)).toBe(`fa${marked('202E')}gpj.exe`);
    expect(untrustedText(`a${BEL}b`)).toBe(`a${marked('0007')}b`);
  });

  it('neutraliza LRI, RLI, PDI, BOM, DEL, C1 y separador de línea; deja acentos y emoji', () => {
    const input = ch(0x2066, 0x2067, 0x2069, 0xfeff, 0x7f, 0x85, 0x2028);
    expect(untrustedText(input)).toBe(
      ['2066', '2067', '2069', 'FEFF', '007F', '0085', '2028'].map(marked).join(''),
    );
    const clean = `Año ñandu ${ch(0x1f468, 0x200d, 0x1f469)}`;
    expect(untrustedText(clean)).toBe(clean);
  });

  it('untrustedLabel hace lo mismo para aria-label y title', () => {
    expect(untrustedLabel(`x${RLO}y`)).toBe(`x${marked('202E')}y`);
  });

  it('hasSuspiciousChars es estable entre llamadas', () => {
    expect(hasSuspiciousChars(`a${RLO}b`)).toBe(true);
    expect(hasSuspiciousChars(`a${RLO}b`)).toBe(true);
    expect(hasSuspiciousChars('normal.txt')).toBe(false);
  });
});

describe('UntrustedText', () => {
  it.each(HOSTILE)('pinta %j como texto, sin crear elementos', (name) => {
    const { container } = render(<UntrustedText value={name} />);
    expect(container.querySelector('img')).toBeNull();
    expect(container.querySelectorAll('*')).toHaveLength(1);
    expect(container.textContent).toBe(untrustedText(name));
  });

  it('el nombre con RLO no lleva el carácter bidi en el DOM', () => {
    render(<UntrustedText value={`fa${RLO}gpj.exe`} />);
    expect(screen.getByText(/gpj\.exe/).textContent).not.toContain(RLO);
  });
});
