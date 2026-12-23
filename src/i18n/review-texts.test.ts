// Texts whose wording is a promise to the user: what can be recovered (REQ-055) and counter
// summaries that must read well with a single item (REQ-056).
import { describe, expect, it } from 'vitest';

import { translate } from './index';

const WORDS = [
  { language: 'es', tools: 'herramientas', admin: 'administrador' },
  { language: 'en', tools: 'tools', admin: 'administrator' },
  { language: 'pt', tools: 'ferramentas', admin: 'administrador' },
  { language: 'fr', tools: 'outils', admin: 'administrateur' },
  { language: 'it', tools: 'strumenti', admin: 'amministratore' },
] as const;

describe('recovery promises', () => {
  it.each(WORDS)(
    '$language: tour and welcome say what tools and admin cleanups do',
    ({ language, tools, admin }) => {
      for (const key of ['tour.step.clean-bin.text', 'welcome.never'] as const) {
        const text = translate(language, key);
        expect(text).toContain(tools);
        expect(text).toContain(admin);
      }
    },
  );
});

describe('counter summaries with a single item', () => {
  it.each([
    ['es', 'Borrados: 1 · Conservados: 0 · Con error: 0', 'Hechos: 1 de 1 · Saltados: 1'],
    ['en', 'Deleted: 1 · Kept: 0 · With errors: 0', 'Done: 1 of 1 · Skipped: 1'],
    ['pt', 'Apagados: 1 · Mantidos: 0 · Com erro: 0', 'Feitos: 1 de 1 · Ignorados: 1'],
    ['fr', 'Supprimés : 1 · Conservés : 0 · En erreur : 0', 'Traités : 1 sur 1 · Ignorés : 1'],
    ['it', 'Eliminati: 1 · Conservati: 0 · Con errori: 0', 'Completati: 1 di 1 · Saltati: 1'],
  ] as const)('%s', (language, elevated, scheduled) => {
    expect(translate(language, 'cleanup.elevated.detail', { deleted: 1, kept: 0, failed: 0 })).toBe(
      elevated,
    );
    expect(
      translate(language, 'schedule.result.movedBytes', {
        size: '1 GB',
        done: 1,
        total: 1,
        skipped: 1,
      }),
    ).toContain(scheduled);
  });
});
