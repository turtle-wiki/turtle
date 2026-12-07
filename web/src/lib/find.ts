/*
 * Finding and replacing text in the one Page being edited.
 *
 * Matches are not content: they are drawn as decorations, so nothing of a
 * search is written into the Page or reaches the others. A replacement is an
 * ordinary edit, a transaction the editor sends to the collaborative
 * document like typing, so it merges with the others' edits and undo takes
 * it back.
 *
 * Only the text of text nodes is searched: in paragraphs, headings, code
 * blocks, table cells, Callouts and list items, and the text of a link but
 * not where it leads. Elements in running text, such as a Page link, a
 * Mention, a Status or a directive, are skipped, and a match runs neither
 * across one of them nor from one block into the next.
 */
import { Extension } from '@tiptap/core'
import type { Node } from '@tiptap/pm/model'
import { Plugin, PluginKey, TextSelection, type EditorState, type Transaction } from '@tiptap/pm/state'
import { Decoration, DecorationSet } from '@tiptap/pm/view'

/** What is searched for, and how. */
export type Search = { query: string; matchCase: boolean; wholeWord: boolean }

/** Where a match is: from just before its first character to just after its last. */
export type Match = { from: number; to: number }

/** The search, its matches in the Page now, and which of them is the current one (-1 for none). */
export type Found = { search: Search; matches: Match[]; current: number }

type Meta = { search: Search } | { step: 1 | -1 } | { after: number }

const NO_SEARCH: Search = { query: '', matchCase: false, wholeWord: false }

const key = new PluginKey<Found>('find')

/** A letter, digit or underscore: what a whole word is made of and must not run on into. */
const WORD = /[\p{L}\p{N}\p{M}_]/u

/**
 * A text in lower case, one UTF-16 unit for one, so that an index in it is the
 * same index in the text. A character whose lower case is longer stays as it is.
 */
function fold(text: string): string {
  let folded = ''
  for (const unit of text) {
    const lower = unit.toLowerCase()
    folded += lower.length === unit.length ? lower : unit
  }
  return folded
}

/** Every match of the search in the content, in the order they stand, none overlapping another. */
export function findMatches(doc: Node, search: Search): Match[] {
  const { query, matchCase, wholeWord } = search
  if (!query) return []
  const wanted = matchCase ? query : fold(query)
  const matches: Match[] = []
  // Runs of text standing side by side, each searched on its own.
  const searchRun = (text: string, start: number) => {
    const haystack = matchCase ? text : fold(text)
    for (let index = haystack.indexOf(wanted); index >= 0; ) {
      const end = index + wanted.length
      const bounded = !wholeWord || (!WORD.test(text[index - 1] ?? '') && !WORD.test(text[end] ?? ''))
      if (bounded) {
        matches.push({ from: start + index, to: start + end })
        index = haystack.indexOf(wanted, end)
      } else index = haystack.indexOf(wanted, index + 1)
    }
  }
  doc.descendants((node, position) => {
    if (!node.isTextblock) return true
    let text = ''
    let start = position + 1
    node.forEach((child, offset) => {
      if (child.isText) {
        if (!text) start = position + 1 + offset
        text += child.text
        return
      }
      searchRun(text, start)
      text = ''
    })
    searchRun(text, start)
    return false
  })
  return matches
}

/** The first match at or after a position, wrapping round to the first of all. */
function firstFrom(matches: Match[], position: number): number {
  if (!matches.length) return -1
  const index = matches.findIndex(match => match.from >= position)
  return index < 0 ? 0 : index
}

export function findPlugin(): Plugin<Found> {
  return new Plugin<Found>({
    key,
    state: {
      init: () => ({ search: NO_SEARCH, matches: [], current: -1 }),
      apply(tr, value, _old, state) {
        const meta = tr.getMeta(key) as Meta | undefined
        if (meta && 'search' in meta) {
          const matches = findMatches(state.doc, meta.search)
          // A new search starts from where the cursor is.
          return { search: meta.search, matches, current: firstFrom(matches, state.selection.from) }
        }
        if (meta && 'step' in meta) {
          const count = value.matches.length
          if (!count) return value
          return { ...value, current: (value.current + meta.step + count) % count }
        }
        if (!value.search.query || (!tr.docChanged && !(meta && 'after' in meta))) return value
        // The content changed, here or by anyone else: the matches are found
        // again, and the current one is the one where it was, or the next.
        const matches = findMatches(state.doc, value.search)
        const was = value.matches[value.current]
        const position = meta && 'after' in meta ? meta.after : was ? tr.mapping.map(was.from, -1) : state.selection.from
        return { ...value, matches, current: firstFrom(matches, position) }
      },
    },
    props: {
      decorations(state) {
        const found = key.getState(state)
        if (!found?.matches.length) return null
        return DecorationSet.create(
          state.doc,
          found.matches.map(({ from, to }, index) =>
            Decoration.inline(from, to, { class: index === found.current ? 'find-match current' : 'find-match' }),
          ),
        )
      },
    },
  })
}

/** The editor extension around `findPlugin`. */
export const Find = Extension.create({
  name: 'find',
  addProseMirrorPlugins: () => [findPlugin()],
})

/** The search and its matches in the Page now. */
export function found(state: EditorState): Found {
  return key.getState(state) ?? { search: NO_SEARCH, matches: [], current: -1 }
}

/** Searches for this, highlighting every match; an empty query highlights none. */
export function search(state: EditorState, wanted: Search): Transaction {
  return state.tr.setMeta(key, { search: wanted } satisfies Meta).setMeta('addToHistory', false)
}

/** Makes the next match, or with -1 the one before, the current one, wrapping round at either end. */
export function step(state: EditorState, direction: 1 | -1): Transaction {
  return state.tr.setMeta(key, { step: direction } satisfies Meta).setMeta('addToHistory', false)
}

/** Selects the current match, if any, as the place to go on editing once the search is done. */
export function selectCurrent(state: EditorState): Transaction | null {
  const { matches, current } = found(state)
  const match = matches[current]
  return match ? state.tr.setSelection(TextSelection.create(state.doc, match.from, match.to)) : null
}

/**
 * A replacement as it can stand in the content: on one line, since a line
 * break would start a new block, and as plain text, so it never makes what
 * Markdown cannot hold (ADR-0006).
 */
function plain(replacement: string): string {
  return replacement.replace(/\r\n|[\r\n]/g, ' ')
}

/**
 * Replaces one match within a transaction. Only the characters that differ
 * are changed, so a Comment's passage that starts or ends in the part that
 * stays keeps to it. What is written takes the marks of the match's first
 * character.
 */
function replaceIn(tr: Transaction, match: Match, replacement: string) {
  const was = tr.doc.textBetween(match.from, match.to)
  let same = 0
  while (same < was.length && same < replacement.length && was[same] === replacement[same]) same++
  let sameEnd = 0
  while (
    sameEnd < was.length - same &&
    sameEnd < replacement.length - same &&
    was[was.length - 1 - sameEnd] === replacement[replacement.length - 1 - sameEnd]
  )
    sameEnd++
  const from = match.from + same
  const to = match.to - sameEnd
  const text = replacement.slice(same, replacement.length - sameEnd)
  if (!text) {
    if (from < to) tr.delete(from, to)
    return
  }
  const marks = tr.doc.nodeAt(match.from)?.marks ?? []
  tr.replaceWith(from, to, tr.doc.type.schema.text(text, marks))
}

/** Replaces the current match, and makes the next one the current one; null when there is none. */
export function replaceCurrent(state: EditorState, replacement: string): Transaction | null {
  const { matches, current } = found(state)
  const match = matches[current]
  if (!match) return null
  const text = plain(replacement)
  const tr = state.tr
  replaceIn(tr, match, text)
  // The current match moves past what was written, even where it matches again.
  return tr.setMeta(key, { after: tr.mapping.map(match.from, -1) + text.length } satisfies Meta)
}

/** Replaces every match, as one change; null when there is none. */
export function replaceAll(state: EditorState, replacement: string): Transaction | null {
  const { matches } = found(state)
  if (!matches.length) return null
  const text = plain(replacement)
  const tr = state.tr
  // From the last to the first, so the positions of those still to come stay as they were.
  for (const match of [...matches].reverse()) replaceIn(tr, match, text)
  return tr
}

/**
 * Which find shortcut a key press is: ⌘F or Ctrl+F off a Mac for finding,
 * ⌘⌥F on a Mac or Ctrl+H off one for replacing.
 */
export function findShortcut(
  event: Pick<KeyboardEvent, 'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>,
  mac: boolean,
): 'find' | 'replace' | null {
  const command = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey
  if (!command || event.shiftKey) return null
  const key = event.key.toLowerCase()
  // ⌥ changes the key a Mac reports (⌥F types ƒ), so there the physical key decides.
  if (mac && event.altKey) return event.code === 'KeyF' ? 'replace' : null
  if (event.altKey) return null
  if (key === 'f') return 'find'
  if (key === 'h' && !mac) return 'replace'
  return null
}
