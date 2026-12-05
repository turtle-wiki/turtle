import { t } from './i18n.svelte'
import type { Author, NamedAuthor, VersionSummary } from './operations.gen'

/**
 * The authors of a Version as a sentence lists them, every Agent recognisable
 * as one: "Ada, Linus via Claude and Reviewer (Agent)".
 */
export function authorNames(authors: Author[]): string {
  const names = authors.map(authorName)
  if (names.length === 0) return t('versions.unknown')
  if (names.length === 1) return names[0]
  return t('versions.and', { rest: names.slice(0, -1).join(', '), last: names[names.length - 1] })
}

/** What a Version is called in the list, saying which one a restore brought back. */
export function versionTitle(version: Pick<VersionSummary, 'number' | 'restored_from'>): string {
  // A Version's number is a name, written without a thousands separator.
  const number = String(version.number)
  return version.restored_from == null
    ? t('versions.title', { number })
    : t('versions.title_restored', { number, from: String(version.restored_from) })
}

/** The number of the Version recorded just before the given one, in a list that is newest first. */
export function previousNumber(versions: Pick<VersionSummary, 'number'>[], number: number): number | null {
  const index = versions.findIndex(version => version.number === number)
  return index < 0 ? null : (versions[index + 1]?.number ?? null)
}

/**
 * One author as a sentence names them, an Agent recognisable as one: "Ada
 * via Claude". Also who wrote a Comment an import brought in, of whom only
 * the name is known.
 */
export function authorName(author: Author | NamedAuthor): string {
  switch (author.kind) {
    case 'member':
      return author.name
    case 'agent_for_member':
      return t('versions.agent_for_member', { member: author.member_name, agent: author.name })
    case 'agent':
      return t('versions.agent', { name: author.name })
  }
}
