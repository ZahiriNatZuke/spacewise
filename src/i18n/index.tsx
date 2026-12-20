import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import type { ReactNode } from 'react';

import en from './en.json';
import es from './es.json';
import fr from './fr.json';
import it from './it.json';
import pt from './pt.json';
import { formatBytes, formatDate, formatDateTime, formatNumber, localeOf } from './format';
import { isLanguage, type Language } from './languages';

export type { Language } from './languages';
export { LANGUAGES } from './languages';

/** A message with one text per plural category (`Intl.PluralRules`); `other` is the fallback. */
type PluralMessage = { other: string } & Partial<Record<Intl.LDMLPluralRule, string>>;

type Catalog = typeof es;
type Join<K extends string, P extends string> = `${K}.${P}`;
/** Dotted keys of the catalog; a plural object counts as one key, never as `key.one`/`key.other`. */
type Paths<T> = {
  [K in keyof T & string]: T[K] extends string
    ? K
    : T[K] extends PluralMessage
      ? [keyof T[K]] extends [Intl.LDMLPluralRule]
        ? K
        : Join<K, Paths<T[K]>>
      : Join<K, Paths<T[K]>>;
}[keyof T & string];
export type MessageKey = Paths<Catalog>;

const CATALOGS: Record<Language, Catalog> = { es, en, pt, fr, it };
/** Clave vieja: el idioma ahora vive en los ajustes del backend; solo se lee para migrarlo una vez. */
export const STORAGE_KEY = 'spacewise.language';

/** `es`, `es-UY`, `es_419` → Spanish, and so on; a language we do not have → English (REQ-006). */
export function detectLanguage(tag: string | undefined | null): Language {
  const code = (tag ?? '').toLowerCase().split(/[-_]/)[0];
  return isLanguage(code) ? code : 'en';
}

const PLURAL_CATEGORIES: readonly string[] = ['zero', 'one', 'two', 'few', 'many', 'other'];

/** A plural message has `other` and nothing but plural categories (a group may have an `other` too). */
function isPlural(node: unknown): node is PluralMessage {
  return (
    node !== null &&
    typeof node === 'object' &&
    typeof (node as Record<string, unknown>)['other'] === 'string' &&
    Object.keys(node).every((form) => PLURAL_CATEGORIES.includes(form))
  );
}

function lookup(catalog: Catalog, key: string): string | PluralMessage | undefined {
  let node: unknown = catalog;
  for (const part of key.split('.')) {
    if (node === null || typeof node !== 'object') return undefined;
    node = (node as Record<string, unknown>)[part];
  }
  return typeof node === 'string' || isPlural(node) ? node : undefined;
}

const PLURAL_RULES = new Map<Language, Intl.PluralRules>();

/** Text of a plural message for `count` in the rules of `lang`; without a count, the `other` form. */
function pluralForm(lang: Language, message: PluralMessage, count: unknown): string {
  if (typeof count !== 'number' || !Number.isFinite(count)) return message.other;
  let rules = PLURAL_RULES.get(lang);
  if (rules === undefined) {
    rules = new Intl.PluralRules(localeOf(lang));
    PLURAL_RULES.set(lang, rules);
  }
  return message[rules.select(count)] ?? message.other;
}

/**
 * Looks up `key` and fills in `{name}` placeholders. A plural message picks its form from
 * `params.count` and, when `count` is a number, writes it with the language's number format.
 */
export function translate(
  lang: Language,
  key: MessageKey,
  params?: Record<string, string | number>,
): string {
  const found = lookup(CATALOGS[lang], key);
  if (found === undefined) return key;
  const values = { ...params };
  let template: string;
  if (typeof found === 'string') {
    template = found;
  } else {
    template = pluralForm(lang, found, values['count']);
    const count = values['count'];
    if (typeof count === 'number') values['count'] = formatNumber(count, lang);
  }
  if (params === undefined) return template;
  return template.replace(/\{(\w+)\}/g, (whole, name: string) =>
    name in values ? String(values[name]) : whole,
  );
}

function initialLanguage(): Language {
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    if (isLanguage(saved)) return saved;
  } catch {
    // Sin almacenamiento: se usa el idioma de Windows.
  }
  return detectLanguage(typeof navigator === 'undefined' ? undefined : navigator.language);
}

export interface I18n {
  lang: Language;
  setLang: (lang: Language) => void;
  t: (key: MessageKey, params?: Record<string, string | number>) => string;
  bytes: (value: number) => string;
  number: (value: number, maxFractionDigits?: number) => string;
  date: (value: Date | number) => string;
  dateTime: (value: Date | number) => string;
}

const I18nContext = createContext<I18n | null>(null);

export function I18nProvider({
  children,
  initial,
  onChange,
}: {
  children: ReactNode;
  initial?: Language;
  /** Se llama al elegir otro idioma: quien monta el proveedor lo guarda en el backend. */
  onChange?: (lang: Language) => void;
}) {
  const [lang, setLangState] = useState<Language>(initial ?? initialLanguage);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  const setLang = useCallback(
    (next: Language) => {
      setLangState(next);
      onChange?.(next);
    },
    [onChange],
  );

  const value = useMemo<I18n>(
    () => ({
      lang,
      setLang,
      t: (key, params) => translate(lang, key, params),
      bytes: (n) => formatBytes(n, lang),
      number: (n, digits) => formatNumber(n, lang, digits),
      date: (d) => formatDate(d, lang),
      dateTime: (d) => formatDateTime(d, lang),
    }),
    [lang, setLang],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18n {
  const ctx = useContext(I18nContext);
  if (ctx === null) throw new Error('useI18n fuera de I18nProvider');
  return ctx;
}
