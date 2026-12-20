// Números, tamaños y fechas con el formato del idioma activo (REQ-038). Tamaños en base 1024.

import { LANGUAGES, type Language } from './languages';

export type { Language } from './languages';

const LOCALE = Object.fromEntries(LANGUAGES.map((l) => [l.code, l.locale])) as Record<
  Language,
  string
>;
const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'] as const;
export type SizeUnit = (typeof UNITS)[number];

export function localeOf(lang: Language): string {
  return LOCALE[lang];
}

/** Building an `Intl.NumberFormat` is slow and this runs for every figure on screen: keep them. */
const NUMBER_FORMATS = new Map<string, Intl.NumberFormat>();

export function formatNumber(value: number, lang: Language, maxFractionDigits = 1): string {
  const key = `${lang}:${String(maxFractionDigits)}`;
  let format = NUMBER_FORMATS.get(key);
  if (format === undefined) {
    format = new Intl.NumberFormat(LOCALE[lang], { maximumFractionDigits: maxFractionDigits });
    NUMBER_FORMATS.set(key, format);
  }
  return format.format(value);
}

/** Divide `bytes` por potencias de 1024 y devuelve el valor y la unidad. */
export function splitBytes(bytes: number): { value: number; unit: SizeUnit } {
  let value = Math.max(0, bytes);
  let index = 0;
  while (value >= 1024 && index < UNITS.length - 1) {
    value /= 1024;
    index += 1;
  }
  return { value, unit: UNITS[index] ?? 'B' };
}

/** `1610612736` → `1,5 GB` (es) o `1.5 GB` (en). La unidad es la misma en ambos idiomas. */
export function formatBytes(bytes: number, lang: Language): string {
  const { value, unit } = splitBytes(bytes);
  const digits = unit === 'B' ? 0 : 1;
  return `${formatNumber(value, lang, digits)} ${unit}`;
}

export function formatDateTime(date: Date | number, lang: Language): string {
  return new Intl.DateTimeFormat(LOCALE[lang], { dateStyle: 'medium', timeStyle: 'short' }).format(
    date,
  );
}

export function formatDate(date: Date | number, lang: Language): string {
  return new Intl.DateTimeFormat(LOCALE[lang], { dateStyle: 'medium' }).format(date);
}

/**
 * Picks from a `name_es`/`name_en` pair of the engine (REQ-038). The other languages read English:
 * what has its own text in them is looked up before (`rule-name.ts`).
 */
export function pickLocalized(pair: { es: string; en: string }, lang: Language): string {
  return lang === 'es' ? pair.es : pair.en;
}
