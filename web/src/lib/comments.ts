import type { Piece, Profile } from './operations.gen'

/**
 * Where a link in a Comment may lead when it is followed: a web or mail
 * address, or an address in this Turtle. Anything else, such as a
 * `javascript:` address, is shown as plain text.
 */
export function followable(address: string): string | null {
  // A browser reads `//host` and `/\host` as another site; the address must stay on this one.
  if (address.startsWith('/')) {
    const here = 'https://turtle.invalid'
    try {
      return new URL(address, here).origin === here ? address : null
    } catch {
      return null
    }
  }
  try {
    const { protocol } = new URL(address)
    return protocol === 'https:' || protocol === 'http:' || protocol === 'mailto:' ? address : null
  } catch {
    return null
  }
}

/** Whether an `@` typed at `at` in the text starts a word, and so asks for someone to mention. */
export function startsMention(text: string, at: number): boolean {
  return text[at] === '@' && (at === 0 || /\s|[([{"']/.test(text[at - 1]))
}

/**
 * The text with a Mention of the person where the `@` at `at` was, as its
 * Markdown writes it, and where the caret goes after it. Without an `@`
 * there, the Mention goes in at `at`.
 */
export function withMention(text: string, at: number, person: Pick<Profile, 'id' | 'name'>): { text: string; caret: number } {
  const name = person.name.replace(/[[\]\\]/g, '\\$&')
  const mention = `[@${name}](turtle:member/${person.id}) `
  const end = text[at] === '@' ? at + 1 : at
  return { text: text.slice(0, at) + mention + text.slice(end), caret: at + mention.length }
}

/** The ID of the Comment an address's fragment points at, as a mail about it links to the Page. */
export function commentInFragment(hash: string): string | null {
  const match = hash.match(/^#comment-([0-9a-f]+)$/)
  return match ? match[1] : null
}

/** A Comment's text on one line without formatting, as a list shows it: Page titles and names as shown, `@` before a name. */
export function oneLine(paragraphs: Piece[][], noAccess: string): string {
  const piece = (piece: Piece) => {
    switch (piece.kind) {
      case 'text':
        return piece.text
      case 'page_link':
        return piece.title ?? noAccess
      case 'mention':
        return piece.name ? `@${piece.name}` : ''
      case 'break':
        return ' '
    }
  }
  return paragraphs
    .map(pieces => pieces.map(piece).join(''))
    .join(' ')
    .replace(/\s+/g, ' ')
    .trim()
}
