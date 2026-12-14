import type { useI18n, MessageKey } from '../../i18n';
import type { Category } from '../../ipc/types';
import { untrustedLabel } from '../../lib/untrusted-text';
import type { Datum, Entry } from './layout';

type Translate = ReturnType<typeof useI18n>['t'];
type Numbers = ReturnType<typeof useI18n>['number'];

export const CATEGORY_LABEL: Record<Category, MessageKey> = {
  games: 'explorer.category.games',
  apps: 'explorer.category.apps',
  system: 'explorer.category.system',
  dev: 'explorer.category.dev',
  other: 'explorer.category.other',
  cache: 'explorer.category.cache',
  personal: 'explorer.category.personal',
  cloud: 'explorer.category.cloud',
  unaccounted: 'explorer.category.unaccounted',
  free: 'explorer.category.free',
};

export function nameOf(datum: Datum, t: Translate, number: Numbers): string {
  return datum.isOthers
    ? t('explorer.others', { count: number(datum.count) })
    : untrustedLabel(datum.name);
}

/** Parte de la carpeta que la contiene, en tanto por ciento. */
export function shareOf({ datum, parent }: Entry): number {
  const whole = parent?.datum.bytes ?? 0;
  return whole > 0 ? (datum.bytes / whole) * 100 : 0;
}
