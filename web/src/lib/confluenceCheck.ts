/*
 * What a check of a Confluence export tells, before anything is imported:
 * what does not come across exactly, and the words for it. The server names
 * Confluence content in English, as the Import report does; the names the
 * web app has in its catalogue are shown in the person's language.
 */
import en from '../i18n/en.json'
import { t, type MessageKey } from './i18n.svelte'
import type { Coverage, Found, Outcome } from './operations.gen'

/** The key of each text the server says about Confluence content, by its English. */
const KEYS = new Map(
  Object.entries(en)
    .filter(([key]) => key.startsWith('confluence_content.'))
    .map(([key, english]) => [english, key as MessageKey]),
)

/**
 * A name of Confluence content, what becomes of it, or something that is not
 * imported, in the person's language; as the server says it where the web
 * app has no words of its own for it. A macro keeps its own name.
 */
export function contentText(english: string): string {
  const key = KEYS.get(english)
  if (key) return t(key)
  const named = /^(.+) macro$/.exec(english)
  return named ? t('confluence_check.macro', { name: named[1] }) : english
}

/** The ways content comes across other than exactly, the least well kept first. */
const NOT_EXACT = ['left_out', 'placeholder', 'approximate'] as const satisfies Outcome[]

/**
 * Content that comes across in one of these ways. `becomes` is what all of it
 * becomes, told once, when that is the same for several, as for every macro
 * Turtle does not know; null when each becomes something else.
 */
export type NotExact = { outcome: (typeof NOT_EXACT)[number]; elements: Found[]; becomes: string | null }

/** The content found that does not come across exactly, by how it does; a way nothing comes across in is left out. */
export function notExact(coverage: Coverage): NotExact[] {
  return NOT_EXACT.flatMap(outcome => {
    const elements = coverage.elements.filter(found => found.outcome === outcome)
    if (elements.length === 0) return []
    const same = elements.length > 1 && elements.every(found => found.becomes === elements[0].becomes)
    return [{ outcome, elements, becomes: same ? elements[0].becomes : null }]
  })
}

/** Whether anything of the space's pages and attachments would come across other than exactly. */
export function needsALook(coverage: Coverage): boolean {
  return coverage.too_large.length > 0 || notExact(coverage).length > 0
}
