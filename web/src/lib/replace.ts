/*
 * Replacing text across Pages (`replace_in_pages`): what to find, given a
 * search query; which Pages and matches of a listing to confirm; and what a
 * run did, in words.
 */
import { t } from './i18n.svelte'
import type { Confirmed, Replaced } from './operations.gen'

/** The most matches replaced at once, as the operation has it. */
export const MOST_REPLACEMENTS = 1000

/**
 * The text to find that a search query suggests: its words and phrases,
 * without what only the Search syntax reads, such as `tag:`, `-` or `OR`.
 */
export function findFromQuery(query: string): string {
  const tokens = query.match(/-?((tag|title|area):)?"[^"]*"?|\S+/gi) ?? []
  const words: string[] = []
  for (let at = 0; at < tokens.length; at++) {
    const token = tokens[at]
    if (token === 'NOT') at++
    else if (token !== 'OR' && !/^(-|#|(tag|title|area):)/i.test(token)) words.push(token.replace(/^"|"$/g, ''))
  }
  return words.join(' ').trim()
}

/** What the person leaves out of a listing: whole Pages, and single matches by Page. */
export type LeftOut = { pages: Set<string>; matches: Map<string, Set<number>> }

export function nothingLeftOut(): LeftOut {
  return { pages: new Set(), matches: new Map() }
}

/** The Pages of a listing to confirm: those that may be changed and are not left out, with the matches left out. */
export function confirmed(listing: Replaced, leftOut: LeftOut): Confirmed[] {
  return listing.pages
    .filter(page => page.may_change && !leftOut.pages.has(page.page_id))
    .map(page => ({ page_id: page.page_id, digest: page.digest, leave_out: [...(leftOut.matches.get(page.page_id) ?? [])].sort((a, b) => a - b) }))
}

/** How many matches confirming would replace. */
export function replacing(listing: Replaced, leftOut: LeftOut): number {
  const counts = new Map(listing.pages.map(page => [page.page_id, page.count]))
  return confirmed(listing, leftOut).reduce((sum, page) => sum + (counts.get(page.page_id) ?? 0) - (page.leave_out?.length ?? 0), 0)
}

/** What a run did, sentence by sentence: what was replaced, then what was not and why. */
export function summary(done: Replaced): string[] {
  const of = (outcome: string) => done.pages.filter(page => page.outcome === outcome)
  const changed = of('changed')
  const matches = changed.reduce((sum, page) => sum + page.replaced, 0)
  const lines = [t('replace_dialog.replaced', { count: matches, pages: changed.length })]
  const readOnly = of('read_only').length
  if (readOnly) lines.push(t('replace_dialog.skipped_read_only', { count: readOnly }))
  const stale = of('changed_since_listed').length
  if (stale) lines.push(t('replace_dialog.skipped_changed', { count: stale }))
  const failed = of('failed').length
  if (failed) lines.push(t('replace_dialog.failed', { count: failed }))
  return lines
}
