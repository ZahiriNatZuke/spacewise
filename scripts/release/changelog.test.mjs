// Prueba de extractSection. Uso: node --test scripts/release/changelog.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { extractSection } from './changelog.mjs';

const sample = [
  '# Changelog',
  '',
  '## [Unreleased]',
  '',
  '## [0.2.0] - 2027-01-01',
  '',
  '### Added',
  '- B',
  '',
  '## [0.1.0] - 2026-12-03',
  '',
  '### Added',
  '- A',
  '',
  '[0.2.0]: https://example.invalid/0.2.0',
  '[0.1.0]: https://example.invalid/0.1.0',
  '',
].join('\n');

test('devuelve solo el cuerpo de la versión pedida', () => {
  assert.equal(extractSection(sample, '0.2.0'), '### Added\n- B');
});

test('la última versión se corta en los enlaces de referencia', () => {
  assert.equal(extractSection(sample, '0.1.0'), '### Added\n- A');
});

test('tolera CRLF', () => {
  assert.equal(extractSection(sample.replace(/\n/g, '\r\n'), '0.1.0'), '### Added\n- A');
});

test('falla con mensaje claro si falta la sección', () => {
  assert.throws(() => extractSection(sample, '9.9.9'), /no tiene la sección "## \[9\.9\.9\]"/);
});

test('falla si la sección está vacía', () => {
  assert.throws(() => extractSection('## [1.0.0] - x\n\n## [0.9.0]\n- a\n', '1.0.0'), /está vacía/);
});

test('el CHANGELOG real tiene la sección 0.1.0', () => {
  const real = readFileSync(new URL('../../CHANGELOG.md', import.meta.url), 'utf8');
  assert.match(extractSection(real, '0.1.0'), /Known limitations/);
});
