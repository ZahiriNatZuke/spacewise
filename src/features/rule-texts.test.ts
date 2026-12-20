import { describe, expect, it } from 'vitest';

import seed from '../../docs/rules/disk-rules-seed.json';
import zonesRs from '../../src-tauri/src/ipc/zones.rs?raw';
import { LANGUAGES } from '../i18n/languages';
import { ruleName } from './rule-name';
import { ruleText, zoneKey } from './rule-texts';

describe('rule texts in the languages the engine does not send', () => {
  it.each(LANGUAGES.map((l) => l.code).filter((code) => code !== 'es' && code !== 'en'))(
    '%s has the name, the loss and the steps of every rule',
    (lang) => {
      const missing = seed.filter(
        (rule) =>
          ruleText(rule.id, lang, 'name') === undefined ||
          ruleText(rule.id, lang, 'loss') === undefined ||
          'steps_en' in rule !== (ruleText(rule.id, lang, 'steps') !== undefined),
      );
      expect(missing.map((rule) => rule.id)).toEqual([]);
    },
  );

  it('an unknown rule reads the English the engine sent', () => {
    const rule = { rule_id: 'constructor', name_es: 'Nueva', name_en: 'New' };
    expect(ruleName(rule, 'fr', String)).toBe('New');
    expect(ruleName(rule, 'es', String)).toBe('Nueva');
  });

  it('names every protected zone the engine names', () => {
    const friendly = [...zonesRs.matchAll(/^\s+"([^"]+)" => \("/gm)].map((found) => found[1] ?? '');
    expect(friendly.length).toBeGreaterThan(10);
    expect(friendly.filter((name) => zoneKey(name) === undefined)).toEqual([]);
    expect(zoneKey('otra')).toBeUndefined();
  });
});
