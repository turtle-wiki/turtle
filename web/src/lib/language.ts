/*
 * Which language the web app speaks. English is the language it is written
 * in; every other one is a translation of it, in a catalogue file in
 * src/i18n. CONTRIBUTING.md says how to add one.
 */

/** The languages Turtle has, English first; each has a catalogue src/i18n/<code>.json. */
export const LANGUAGES = ['en', 'de'] as const
export type Language = (typeof LANGUAGES)[number]

/** Each language's name in itself, as a choice of language shows it. */
export const LANGUAGE_NAMES: Record<Language, string> = {
  en: 'English',
  de: 'Deutsch',
}

/** The language a code names, such as "de" or "de-AT", if Turtle has it. */
export function known(code: string | null | undefined): Language | null {
  if (!code) return null
  const base = code.toLowerCase().split('-')[0]
  return LANGUAGES.find(language => language === base) ?? null
}

/**
 * The language to show: the one chosen on the account, else the one chosen
 * in this browser, else the first of the browser's languages Turtle has,
 * else English.
 */
export function resolveLanguage(
  account: string | null | undefined,
  browserChoice: string | null | undefined,
  browserLanguages: readonly string[],
): Language {
  return (
    known(account) ??
    known(browserChoice) ??
    browserLanguages.map(known).find(language => language !== null) ??
    'en'
  )
}
