/*
 * Finding and replacing text in the Page being edited.
 *
 * What is found is shown as decorations, as `passages.ts` shows its
 * passages: nothing of a search is written into the Page. A replacement is an
 * ordinary change to the content, so it is edited live with the others and
 * undone like any other change (ADR-0001). It is inserted as plain text, so
 * it cannot make anything Markdown cannot hold (ADR-0006).
 *
 * Only the text of text nodes is searched, block by block. A link target, a
 * Page link, a Mention, a Status, a directive or anything else that is not
 * text is not, and a match never reaches across one of them or from one
 * block into the next.
 */
import { Extension } from '@tiptap/core'
import type { Node } from '@tiptap/pm/model'
import { Plugin, PluginKey, type EditorState, type Transaction } from '@tiptap/pm/state'
import { Mapping } from '@tiptap/pm/transform'
import { Decoration, DecorationSet } from '@tiptap/pm/view'
import { ySyncPluginKey } from '@tiptap/y-tiptap'

/** How the text looked for is matched. */
export type FindOptions = { matchCase: boolean; wholeWord: boolean }

/** What is looked for. */
export type Search = FindOptions & { query: string }

/** A stretch of the content that matches, from its first character to just after its last. */
export type Match = { from: number; to: number }

/** The search in a Page, what it finds, and which of that is the current match: -1 for none. */
export type Found = { search: Search; matches: Match[]; current: number }

/** What can stand in a word; whatever else ends it. */
const WORD = '[\\p{L}\\p{M}\\p{N}_]'

/** Where a search is no longer worth highlighting: that many matches are counted but not all drawn. */
export const MOST_HIGHLIGHTED = 1000

/** Every stretch of the content's text that matches, in order. */
export function findMatches(doc: Node, search: Search): Match[] {
  if (!search.query) return []
  const escaped = search.query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  // The start of a word is checked by hand: Safari before 16.4 cannot look behind in a pattern.
  const source = search.wholeWord ? `${escaped}(?!${WORD})` : escaped
  const pattern = new RegExp(source, search.matchCase ? 'gu' : 'giu')
  const wordEnd = new RegExp(`${WORD}$`, 'u')
  const { wholeWord } = search
  const matches: Match[] = []
  doc.descendants((node, position) => {
    if (!node.isTextblock) return true
    // A run of text nodes side by side, broken wherever something that is not text stands.
    let run = ''
    let start = 0
    const search = () => {
      pattern.lastIndex = 0
      for (let found = pattern.exec(run); found; found = pattern.exec(run)) {
        if (wholeWord && wordEnd.test(run.slice(Math.max(0, found.index - 2), found.index))) {
          // Inside a word: the next match may start within this one.
          pattern.lastIndex = found.index + 1
          continue
        }
        matches.push({ from: start + found.index, to: start + found.index + found[0].length })
      }
    }
    node.forEach((child, offset) => {
      const at = position + 1 + offset
      if (child.isText) {
        if (!run) start = at
        run += child.text ?? ''
        return
      }
      search()
      run = ''
    })
    search()
    return false
  })
  return matches
}

type Meta = { search: Search; at?: number } | { at: number } | { step: 1 | -1 } | { close: true }

/** `at` is where the current match is looked for: the first one from there on, as the content changes. */
type State = Found & { at: number; open: boolean }

const key = new PluginKey<State>('find')

const NOTHING: Search = { query: '', matchCase: false, wholeWord: false }

/** The match from a position on, starting over at the top past the last one. */
function currentFrom(matches: Match[], at: number): number {
  if (!matches.length) return -1
  const index = matches.findIndex(match => match.from >= at)
  return index < 0 ? 0 : index
}

/**
 * Where a position stands after a change. A change from the shared document,
 * someone else's or an undo, replaces the whole content at once, which would
 * take every position to the top; there the position is kept by what changed
 * between the old content and the new.
 */
function mapped(tr: Transaction, old: Node, at: number): number {
  const shared = (tr.getMeta(ySyncPluginKey) as { isChangeOrigin?: boolean } | undefined)?.isChangeOrigin
  if (!shared) return tr.mapping.map(at, -1)
  const start = old.content.findDiffStart(tr.doc.content)
  if (start === null || at <= start) return at
  const end = old.content.findDiffEnd(tr.doc.content)
  if (!end) return at
  // Where the change repeats what stands before it, both ends are found too early.
  const overlap = Math.max(0, start - Math.min(end.a, end.b))
  return at >= end.a + overlap ? at + end.b - end.a : start
}

export function findPlugin(): Plugin<State> {
  // Drawn once for each state of the search, not again on every move of the cursor.
  const drawn = new WeakMap<State, DecorationSet>()
  return new Plugin<State>({
    key,
    state: {
      init: () => ({ search: NOTHING, matches: [], current: -1, at: 0, open: false }),
      apply(tr, value, old, state) {
        const meta = tr.getMeta(key) as Meta | undefined
        if (meta && 'close' in meta) return { search: NOTHING, matches: [], current: -1, at: 0, open: false }
        if (meta && 'step' in meta) {
          const count = value.matches.length
          if (!count) return value
          const current = (value.current + meta.step + count) % count
          return { ...value, current, at: value.matches[current].from }
        }
        if (meta && 'search' in meta) {
          const at = meta.at ?? mapped(tr, old.doc, value.at)
          const matches = findMatches(state.doc, meta.search)
          return { search: meta.search, matches, at, current: currentFrom(matches, at), open: true }
        }
        const at = meta && 'at' in meta ? meta.at : mapped(tr, old.doc, value.at)
        if (!tr.docChanged && !(meta && 'at' in meta)) return value
        // Others' edits change what is found as they arrive.
        const matches = tr.docChanged ? findMatches(state.doc, value.search) : value.matches
        return { ...value, matches, at, current: currentFrom(matches, at) }
      },
    },
    props: {
      decorations(state) {
        const found = key.getState(state)
        if (!found?.matches.length) return null
        const known = drawn.get(found)
        if (known) return known
        const shown = found.matches.length > MOST_HIGHLIGHTED ? [found.matches[found.current]] : found.matches
        const decorations = DecorationSet.create(
          state.doc,
          shown.map(match =>
            Decoration.inline(match.from, match.to, { class: match === found.matches[found.current] ? 'find-match current' : 'find-match' }),
          ),
        )
        drawn.set(found, decorations)
        return decorations
      },
    },
  })
}

/** The editor extension around `findPlugin`. */
export const Find = Extension.create({
  name: 'find',
  addProseMirrorPlugins() {
    return [findPlugin()]
  },
})

/** What the search in the Page finds now. */
export function found(state: EditorState): Found {
  const value = key.getState(state)
  return value ? { search: value.search, matches: value.matches, current: value.current } : { search: NOTHING, matches: [], current: -1 }
}

const searchOnly = (tr: Transaction) => tr.setMeta('addToHistory', false)

/**
 * Looks for this. A search just opened starts at the first match from the
 * cursor on; a changed one keeps its place.
 */
export function setSearch(state: EditorState, search: Search): Transaction {
  const at = key.getState(state)?.open ? undefined : state.selection.from
  return searchOnly(state.tr.setMeta(key, { search, at } satisfies Meta))
}

/** Makes the search, as it changes next, start over at the cursor: for text just selected to look for. */
export function startAtSelection(state: EditorState): Transaction {
  return searchOnly(state.tr.setMeta(key, { at: state.selection.from } satisfies Meta))
}

/** Makes the next match, or with -1 the one before, the current one, starting over at either end. */
export function stepMatch(state: EditorState, step: 1 | -1): Transaction {
  return searchOnly(state.tr.setMeta(key, { step } satisfies Meta))
}

/** Ends the search: nothing is highlighted any more. */
export function closeSearch(state: EditorState): Transaction {
  return searchOnly(state.tr.setMeta(key, { close: true } satisfies Meta))
}

/**
 * Puts the replacement in place of a match, changing only the characters that
 * differ, so that what stands around them, such as the edge of a commented
 * passage, stays where it is. The new characters take the marks of the
 * match's first character.
 */
function replaceIn(tr: Transaction, match: Match, replacement: string) {
  const old = tr.doc.textBetween(match.from, match.to)
  let same = 0
  while (same < old.length && same < replacement.length && old[same] === replacement[same]) same++
  let end = 0
  while (end < old.length - same && end < replacement.length - same && old[old.length - 1 - end] === replacement[replacement.length - 1 - end]) end++
  const from = match.from + same
  const to = match.to - end
  const text = replacement.slice(same, replacement.length - end)
  if (!text) {
    if (from < to) tr.delete(from, to)
    return
  }
  const marks = tr.doc.nodeAt(match.from)?.marks ?? []
  tr.replaceWith(from, to, tr.doc.type.schema.text(text, marks))
}

/**
 * Replaces the current match and makes the next one current. Null when there
 * is no current match.
 */
export function replaceCurrent(state: EditorState, replacement: string): Transaction | null {
  const { matches, current } = found(state)
  const match = matches[current]
  if (!match) return null
  const tr = state.tr
  replaceIn(tr, match, replacement)
  return tr.setMeta(key, { at: tr.mapping.map(match.to, 1) } satisfies Meta)
}

/** Where an editor's changes go: its state now, and how a change is made to it. */
export type Changing = { readonly state: EditorState; dispatch(tr: Transaction): void }

/**
 * Replaces every match. False when there is none.
 *
 * The shared document takes a change to a block's text as one difference
 * over all of it, from the first character that changed to the last, so a
 * commented passage between two replaced matches would lose its place. Each
 * change therefore holds at most one match of a block: the last of each in
 * the first change, the one before it in the next, and so on. A Page with
 * one match a block is replaced in one change. Taken back, the changes go as
 * one step only together: the caller keeps them apart from what was typed
 * before and after (`stopCapturing`), as for any replacement.
 */
export function replaceAll(editor: Changing, replacement: string): boolean {
  const { matches } = found(editor.state)
  if (!matches.length) return false
  const rounds: Match[][] = []
  const inBlock = new Map<number, number>()
  // From the last to the first, so each change replaces its matches from the end of the Page.
  for (const match of [...matches].reverse()) {
    const block = editor.state.doc.resolve(match.from).start()
    const round = inBlock.get(block) ?? 0
    inBlock.set(block, round + 1)
    ;(rounds[round] ??= []).push(match)
  }
  // Where the matches stand after the changes made so far.
  const moved = new Mapping()
  for (const round of rounds) {
    const tr = editor.state.tr
    for (const match of round) replaceIn(tr, { from: moved.map(match.from, 1), to: moved.map(match.to, -1) }, replacement)
    moved.appendMapping(tr.mapping)
    editor.dispatch(tr)
  }
  return true
}

/**
 * Whether a key press asks for the find bar, and with the replace row: ⌘F
 * and Ctrl+F off a Mac find, Ctrl+H, and ⌘⌥F on a Mac, replace.
 */
export function asksForFind(
  event: Pick<KeyboardEvent, 'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>,
  mac: boolean,
): 'find' | 'replace' | null {
  if (event.shiftKey) return null
  // With Alt, a Mac types another letter, so the key is told by where it is.
  const letter = event.code?.startsWith('Key') ? event.code.slice(3).toLowerCase() : event.key.toLowerCase()
  if (mac) {
    if (!event.metaKey || event.ctrlKey || letter !== 'f') return null
    return event.altKey ? 'replace' : 'find'
  }
  if (!event.ctrlKey || event.metaKey || event.altKey) return null
  if (letter === 'f') return 'find'
  if (letter === 'h') return 'replace'
  return null
}
