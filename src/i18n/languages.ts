// The only list of interface languages. Everything else (the `Language` type, the catalogs, the
// `Intl` locale and the Settings picker) is derived from it. Adding a language starts here.

export const LANGUAGES = [
  { code: 'es', locale: 'es-ES', name: 'Español' },
  { code: 'en', locale: 'en-US', name: 'English' },
] as const;

export type Language = (typeof LANGUAGES)[number]['code'];

export function isLanguage(value: unknown): value is Language {
  return LANGUAGES.some((language) => language.code === value);
}
