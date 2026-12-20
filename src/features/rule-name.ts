import type { Language, MessageKey } from '../i18n';
import { pickLocalized } from '../i18n/format';
import type { CandidateDto } from '../ipc/types';
import { ruleText } from './rule-texts';

interface RuleText {
  name: MessageKey;
  loses: MessageKey;
}

// Respaldo por rule_id cuando el contrato no trae nombre o «qué se pierde» en los dos idiomas.
export const RULES: Record<string, RuleText> = {
  'temp-usuario': { name: 'summary.rule.tempUser', loses: 'summary.loses.tempUser' },
  'cache-npm': { name: 'summary.rule.cacheNpm', loses: 'summary.loses.cacheNpm' },
  'windows-update': { name: 'summary.rule.windowsUpdate', loses: 'summary.loses.windowsUpdate' },
  'descargas-antiguas': { name: 'summary.rule.oldDownloads', loses: 'summary.loses.oldDownloads' },
  hibernacion: { name: 'summary.rule.hibernation', loses: 'summary.loses.hibernation' },
  'docker-prune': { name: 'summary.rule.dockerPrune', loses: 'summary.loses.dockerPrune' },
};

/**
 * Nombre de la regla: el del contrato si viene en los dos idiomas; si no, el i18n por `rule_id`;
 * y si tampoco hay, el propio `rule_id` (texto no confiable: se pinta con `UntrustedText`).
 */
export function ruleName(
  c: Pick<CandidateDto, 'rule_id' | 'name_es' | 'name_en'>,
  lang: Language,
  t: (key: MessageKey) => string,
): string {
  const own = ruleText(c.rule_id, lang, 'name');
  if (own !== undefined) return own;
  if (c.name_es !== undefined && c.name_en !== undefined) {
    return pickLocalized({ es: c.name_es, en: c.name_en }, lang);
  }
  const text = RULES[c.rule_id];
  return text === undefined ? c.rule_id : t(text.name);
}

/**
 * Qué se pierde al limpiar: el del contrato si viene en los dos idiomas; si no, el i18n por
 * `rule_id`; `null` si no hay nada (el llamador pone el texto de «desconocido»). Texto no
 * confiable: se pinta con `UntrustedText`.
 */
export function ruleLoses(
  c: Pick<CandidateDto, 'rule_id' | 'loss_es' | 'loss_en'>,
  lang: Language,
  t: (key: MessageKey) => string,
): string | null {
  const own = ruleText(c.rule_id, lang, 'loss');
  if (own !== undefined) return own;
  if (c.loss_es !== undefined && c.loss_en !== undefined) {
    return pickLocalized({ es: c.loss_es, en: c.loss_en }, lang);
  }
  const text = RULES[c.rule_id];
  return text === undefined ? null : t(text.loses);
}
