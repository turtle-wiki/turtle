/*
 * Every text the web app shows comes from here: `t("sign_in.heading")`
 * looks the key up in the catalogue of the language shown, src/i18n/<code>.json,
 * falls back to English for a key the translation lacks, and fills in the
 * values. Calling it in markup or in $derived makes the text follow a change
 * of language. TypeScript refuses a key that src/i18n/en.json does not have.
 */
import de from '../i18n/de.json'
import en from '../i18n/en.json'
import { known, resolveLanguage, type Language } from './language'
import { formatMessage, type Values } from './message'

export type MessageKey = keyof typeof en

const CATALOGUES: Record<Language, Partial<Record<MessageKey, string>>> = { en, de }

const KEY = 'turtle-language'

function kept(): Language | null {
  try {
    return known(localStorage.getItem(KEY))
  } catch {
    // Without storage nothing was kept.
    return null
  }
}

function browserLanguages(): readonly string[] {
  return typeof navigator === 'undefined' ? [] : (navigator.languages ?? [navigator.language])
}

const chosen = $state({ account: null as Language | null, browser: kept() })

/** The language the web app is shown in, and the choices that decide it. */
export const language = {
  /** The language shown now. */
  get current(): Language {
    return resolveLanguage(chosen.account, chosen.browser, browserLanguages())
  },
  /** The language chosen on the signed-in account; null follows this browser. */
  get account(): Language | null {
    return chosen.account
  },
  /** The language chosen in this browser, for whoever is not signed in; null follows the browser's settings. */
  get browser(): Language | null {
    return chosen.browser
  },
}

/** Takes in the language the account chose, as the session tells it, or null when nobody is signed in or they follow the browser. */
export function setAccountLanguage(code: string | null | undefined) {
  chosen.account = known(code)
}

/** Chooses the language in this browser, at once and for the next visit; null follows the browser's settings. */
export function chooseBrowserLanguage(choice: Language | null) {
  chosen.browser = choice
  try {
    if (choice === null) localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, choice)
  } catch {
    // It still holds while the page is open.
  }
}

/** The text of a key in the language shown, with its values filled in. */
export function t(key: MessageKey, values: Values = {}): string {
  const shown = language.current
  // An empty text is one the translation has not filled in yet.
  const message = CATALOGUES[shown][key] || en[key]
  return formatMessage(message, values, shown)
}

/**
 * The locale to write dates, times and numbers in for the language shown,
 * for `toLocaleString` and `Intl`: English writes dates the British way,
 * "3 Dec 2026", which reads the same everywhere.
 */
export function locale(): string {
  return language.current === 'en' ? 'en-GB' : language.current
}
