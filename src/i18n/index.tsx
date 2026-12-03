import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import type { ReactNode } from 'react';

import en from './en.json';
import es from './es.json';
import { formatBytes, formatDate, formatDateTime, formatNumber, type Language } from './format';

export type { Language } from './format';

type Catalog = typeof es;
type Join<K extends string, P extends string> = `${K}.${P}`;
type Paths<T> = {
  [K in keyof T & string]: T[K] extends string ? K : Join<K, Paths<T[K]>>;
}[keyof T & string];
export type MessageKey = Paths<Catalog>;

const CATALOGS: Record<Language, Catalog> = { es, en };
export const STORAGE_KEY = 'spacewise.language';

/** `es`, `es-UY`, `es_419` → español; todo lo demás → inglés (REQ-037). */
export function detectLanguage(tag: string | undefined | null): Language {
  return /^es([-_]|$)/i.test(tag ?? '') ? 'es' : 'en';
}

function lookup(catalog: Catalog, key: string): string | undefined {
  let node: unknown = catalog;
  for (const part of key.split('.')) {
    if (node === null || typeof node !== 'object') return undefined;
    node = (node as Record<string, unknown>)[part];
  }
  return typeof node === 'string' ? node : undefined;
}

export function translate(
  lang: Language,
  key: MessageKey,
  params?: Record<string, string | number>,
): string {
  const template = lookup(CATALOGS[lang], key) ?? key;
  if (params === undefined) return template;
  return template.replace(/\{(\w+)\}/g, (whole, name: string) =>
    name in params ? String(params[name]) : whole,
  );
}

function initialLanguage(): Language {
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    if (saved === 'es' || saved === 'en') return saved;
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

export function I18nProvider({ children, initial }: { children: ReactNode; initial?: Language }) {
  const [lang, setLangState] = useState<Language>(initial ?? initialLanguage);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  const setLang = useCallback((next: Language) => {
    setLangState(next);
    try {
      window.localStorage.setItem(STORAGE_KEY, next);
    } catch {
      // Se aplica igual en esta sesión.
    }
  }, []);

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
