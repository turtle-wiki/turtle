/*
 * The passages of a Page that open Threads are about, highlighted in the
 * editor.
 *
 * A passage is not content: nothing of it is in the Page. It is two Yjs
 * relative positions in the Page's collaborative document, its start sticking
 * to its first character and its end to its last, so it keeps to its text
 * while anyone edits around or inside it. The server makes and reads the same
 * positions (`server/src/passage.rs`). The editor draws a passage as a
 * decoration, as `agent-changes.ts` draws its marks.
 */
import { Extension } from '@tiptap/core'
import type { Node } from '@tiptap/pm/model'
import { Plugin, PluginKey, type EditorState, type Transaction } from '@tiptap/pm/state'
import { Decoration, DecorationSet } from '@tiptap/pm/view'
import { relativePositionToAbsolutePosition, ySyncPluginKey, type ProsemirrorMapping } from '@tiptap/y-tiptap'
import * as Y from 'yjs'
import type { Anchor } from './operations.gen'
import { OperationError } from './ops'

/** The passage of a Thread, as listed with it. */
export type ThreadPassage = { threadId: string; anchor: Anchor; quote: string }

/** Where a passage is in the editor now. */
export type Placed = { threadId: string; from: number; to: number }

type Known = { threadId: string; start: Y.RelativePosition; end: Y.RelativePosition; quote: string }
/** What was seen of a passage when it was last in the Page: what stood right before and after it, and whether its quote stood nowhere else. */
type Seen = { before: string; after: string; stoodOnce: boolean }
/** `gone` holds what was seen of each passage this editor saw go from the Page, by Thread. */
type State = { known: Known[]; placed: Placed[]; chosen: string | null; gone: Record<string, Seen> }
type Meta = { passages: Known[] } | { chosen: string | null }

const key = new PluginKey<State>('commentPassages')

export function commentPassagesPlugin(onchoose: (threadId: string) => void = () => {}): Plugin<State> {
  return new Plugin<State>({
    key,
    state: {
      init: () => ({ known: [], placed: [], chosen: null, gone: {} }),
      apply(tr, value, old, state) {
        const meta = tr.getMeta(key) as Meta | undefined
        const known = meta && 'passages' in meta ? meta.passages : value.known
        const chosen = meta && 'chosen' in meta ? meta.chosen : value.chosen
        // A change that arrived over the connection is already in the shared
        // document: each passage is read from it again. One made here is not
        // yet, and moves the passages as it moves the text.
        const arrived = tr.getMeta(ySyncPluginKey) !== undefined
        if ((meta && 'passages' in meta) || arrived) return { ...place(state, known, { state: old, placed: value.placed, gone: value.gone }), chosen }
        const placed = value.placed
          .map(passage => ({ ...passage, from: tr.mapping.map(passage.from, 1), to: tr.mapping.map(passage.to, -1) }))
          .filter(passage => passage.from < passage.to)
        return { known, placed, chosen, gone: value.gone }
      },
    },
    props: {
      decorations: state => decorations(state),
      // Where the Page can be edited, a click puts the cursor in the passage
      // as in any other text; the way to its Thread is `passageAt` and Alt+Enter.
      handleClick(view, position) {
        if (view.editable) return false
        const passage = passageAt(view.state, position)
        if (passage) onchoose(passage.threadId)
        return false
      },
      handleKeyDown(view, event) {
        if (!event.altKey || event.key !== 'Enter' || !view.state.selection.empty) return false
        const passage = passageAt(view.state, view.state.selection.from)
        if (!passage) return false
        onchoose(passage.threadId)
        return true
      },
    },
  })
}

/** The editor extension around `commentPassagesPlugin`. */
export const CommentPassages = Extension.create<{ onchoose: (threadId: string) => void }>({
  name: 'commentPassages',
  addOptions: () => ({ onchoose: () => {} }),
  addProseMirrorPlugins() {
    return [commentPassagesPlugin(this.options.onchoose)]
  },
})

/** Highlights these passages, and no others. */
export function showPassages(state: EditorState, passages: ThreadPassage[]): Transaction {
  const known = passages.flatMap(({ threadId, anchor, quote }) => {
    const start = decode(anchor.start)
    const end = decode(anchor.end)
    return start && end ? [{ threadId, start, end, quote }] : []
  })
  return state.tr.setMeta(key, { passages: known } satisfies Meta).setMeta('addToHistory', false)
}

/** Brings out the passage of this Thread, or none. */
export function choosePassage(state: EditorState, threadId: string | null): Transaction {
  return state.tr.setMeta(key, { chosen: threadId } satisfies Meta).setMeta('addToHistory', false)
}

/** The passage in the Page at a position, from just before its first character to just after its last. */
export function passageAt(state: EditorState, position: number): Placed | undefined {
  return placedPassages(state).find(passage => passage.from <= position && position <= passage.to)
}

/** The passages that are in the Page now, and where. */
export function placedPassages(state: EditorState): Placed[] {
  return key.getState(state)?.placed ?? []
}

/**
 * The passage between two positions, as a Thread about it keeps it: where it
 * is and the text it holds, from its first character to its last. None when
 * no text lies between them.
 */
export function passageBetween(state: EditorState, from: number, to: number): { anchor: Anchor; quote: string } | null {
  const sync = ySyncPluginKey.getState(state)
  if (!sync?.binding) return null
  const { start, end } = textBetween(state.doc, Math.min(from, to), Math.max(from, to))
  if (start >= end) return null
  const quote = state.doc.textBetween(start, end, '\n', '').trim()
  const mapping = sync.binding.mapping
  const first = relativeAt(state.doc, mapping, start, 0)
  const last = relativeAt(state.doc, mapping, end, -1)
  if (!quote || !first || !last) return null
  return { anchor: { start: encode(first), end: encode(last) }, quote }
}

/** Where the text between two positions starts and ends: leaving out where blocks open and close. */
function textBetween(doc: Node, from: number, to: number) {
  let start = -1
  let end = -1
  doc.nodesBetween(from, to, (node, position) => {
    if (!node.isInline) return true
    const nodeStart = Math.max(from, position)
    const nodeEnd = Math.min(to, position + node.nodeSize)
    if (nodeStart < nodeEnd) {
      if (start < 0) start = nodeStart
      end = nodeEnd
    }
    return false
  })
  return { start, end }
}

/**
 * A relative position at a place in running text: sticking to the character
 * after it (`assoc` 0), as a passage's start does, or to the one before it
 * (`assoc` -1), as its end does.
 */
function relativeAt(doc: Node, mapping: ProsemirrorMapping, position: number, assoc: 0 | -1): Y.RelativePosition | null {
  const $position = doc.resolve(position)
  const block = $position.parent
  let element: Y.XmlElement | null = null
  for (const [type, node] of mapping) {
    if (node === block && type instanceof Y.XmlElement) element = type
  }
  if (!element) return null
  // The character the position sticks to, counted within its block.
  const wanted = assoc === 0 ? $position.parentOffset : $position.parentOffset - 1
  let offset = 0
  const children = element.toArray()
  for (let index = 0; index < children.length; index++) {
    const child = children[index]
    const length = child instanceof Y.XmlText ? child.length : 1
    if (wanted < offset + length) {
      if (child instanceof Y.XmlText) return Y.createRelativePositionFromTypeIndex(child, wanted - offset + (assoc === 0 ? 0 : 1), assoc)
      // An element in running text, such as a Mention, is one character.
      return Y.createRelativePositionFromTypeIndex(element, assoc === 0 ? index : index + 1, assoc)
    }
    offset += length
  }
  return null
}

/**
 * Where each passage is in the editor now. Its positions decide while they
 * hold any of its text. A paragraph that is split or joined has its moved
 * text made anew, and positions in it are lost: then the passage is where
 * its quote stands, if what was seen of it `before` this change tells that
 * place apart from others that say the same, and a move from a deletion.
 * Either the quote stood once and stands once, or it stands at exactly one
 * place between what stood right before and after the passage. A passage
 * found this way gets positions there, so the next change moves it from
 * them. One this editor has never placed is only found where its quote
 * stands once. Those in none of these places are left out, and what was
 * seen of them is kept: a highlight on the wrong place is worse than none.
 * The server follows passages the same way (`passage::Followed`) and sends
 * the positions it finds.
 */
function place(state: EditorState, known: Known[], before: { state: EditorState; placed: Placed[]; gone: Record<string, Seen> }): Pick<State, 'known' | 'placed' | 'gone'> {
  const sync = ySyncPluginKey.getState(state)
  if (!sync?.binding) return { known, placed: [], gone: before.gone }
  const { doc, type, binding } = sync
  let flat: Flat | null = null
  let flatBefore: Flat | null = null
  const placed: Placed[] = []
  const gone: Record<string, Seen> = {}
  const now = known.map(passage => {
    const { threadId, start, end, quote } = passage
    const from = relativePositionToAbsolutePosition(doc, type, start, binding.mapping)
    const to = relativePositionToAbsolutePosition(doc, type, end, binding.mapping)
    let kept: Placed | null = null
    if (from !== null && to !== null && from < to && to <= state.doc.content.size) {
      // Only text left between them keeps a passage in the Page.
      const left = textBetween(state.doc, from, to)
      if (left.start < left.end) kept = { threadId, from, to }
    }
    if (kept && collapse(state.doc.textBetween(kept.from, kept.to, '\n', '')) === collapse(quote)) {
      placed.push(kept)
      return passage
    }
    flat ??= flatten(state.doc)
    const found = occurrences(flat, quote)
    const was = before.placed.find(passage => passage.threadId === threadId)
    let seen: Seen | undefined = before.gone[threadId]
    if (was) {
      flatBefore ??= flatten(before.state.doc)
      seen = { ...surroundings(flatBefore, was.from, was.to), stoodOnce: occurrences(flatBefore, quote).length === 1 }
    }
    let again: { from: number; to: number } | undefined
    if (kept) {
      // Text left at its positions is the passage, edited inside, unless the
      // quote stands again from where it starts or up to where it ends, as
      // after a split through it: one end is lost, the other marks the place.
      const { from, to } = kept
      again = seen ? found.find(place => place.from === from || place.to === to) : found.length === 1 && found[0].from === from ? found[0] : undefined
      if (!again) {
        placed.push(kept)
        return passage
      }
    } else if (!seen || (seen.stoodOnce && found.length === 1)) {
      if (found.length === 1) again = found[0]
    } else {
      const around = seen
      const between = found.filter(place => {
        const here = surroundings(flat!, place.from, place.to)
        return here.before === around.before && here.after === around.after
      })
      if (between.length === 1) again = between[0]
    }
    if (!again) {
      if (seen) gone[threadId] = seen
      return passage
    }
    placed.push({ threadId, ...again })
    const first = relativeAt(state.doc, binding.mapping, again.from, 0)
    const last = relativeAt(state.doc, binding.mapping, again.to, -1)
    return first && last ? { ...passage, start: first, end: last } : passage
  })
  return { known: now, placed, gone }
}

/** How much of what stands before and after a passage tells its place apart, as on the server. */
const SURROUNDINGS_LENGTH = 32

/**
 * What stands right before and after the text between two positions: its
 * characters without spaces and line breaks, so that splitting or joining
 * blocks changes none of it.
 */
function surroundings({ text, at }: Flat, from: number, to: number): { before: string; after: string } {
  // Read outward from the passage only as far as needed: a common word is
  // placed at each of its occurrences, and the Page may be long.
  const counts = (index: number) => at[index] >= 0 && !/\s/.test(text[index])
  const first = firstAtOrAfter(at, from)
  let before = ''
  for (let index = first - 1; index >= 0 && before.length < SURROUNDINGS_LENGTH; index--) {
    if (counts(index)) before = text[index] + before
  }
  let after = ''
  for (let index = firstAtOrAfter(at, to, first); index < text.length && after.length < SURROUNDINGS_LENGTH; index++) {
    if (counts(index)) after += text[index]
  }
  return { before, after }
}

/**
 * The first index from `low` on whose position is at or after `position`.
 * Positions rise from index to index, but for the -1 where a block ends,
 * which is read as the position of the character before it.
 */
function firstAtOrAfter(at: number[], position: number, low = 0): number {
  const positionOf = (index: number) => {
    while (index > 0 && at[index] < 0) index--
    return at[index]
  }
  let high = at.length
  while (low < high) {
    const middle = (low + high) >> 1
    if (positionOf(middle) < position) low = middle + 1
    else high = middle
  }
  return low
}

/** The Page's text in one line, with the position of each character; -1 where a block ends. */
type Flat = { text: string; at: number[] }

function flatten(doc: Node): Flat {
  let text = ''
  const at: number[] = []
  doc.descendants((node, position) => {
    if (node.isText) {
      text += node.text
      for (let index = 0; index < node.nodeSize; index++) at.push(position + index)
      return false
    }
    if (node.type.name === 'hardBreak') {
      text += '\n'
      at.push(position)
      return false
    }
    // An element in running text, such as a Mention, is in no quote.
    if (node.isInline) return false
    // A block ends a line, so a quote never runs two blocks together.
    if (text) {
      text += '\n'
      at.push(-1)
    }
    return true
  })
  return { text, at }
}

/** A text with each run of whitespace as one space, trimmed. */
const collapse = (text: string) => text.replace(/\s+/g, ' ').trim()

/** Where the quote stands in the Page, read as `collapse` reads both. */
function occurrences({ text, at }: Flat, quote: string): { from: number; to: number }[] {
  const wanted = collapse(quote)
  if (!wanted) return []
  // The line with each run of whitespace as one space, and where each of its characters came from.
  let line = ''
  const from: number[] = []
  for (let index = 0; index < text.length; index++) {
    if (/\s/.test(text[index])) {
      if (line.endsWith(' ')) continue
      line += ' '
    } else line += text[index]
    from.push(at[index])
  }
  const found: { from: number; to: number }[] = []
  for (let index = line.indexOf(wanted); index >= 0; index = line.indexOf(wanted, index + 1)) {
    found.push({ from: from[index], to: from[index + wanted.length - 1] + 1 })
  }
  return found
}

function decorations(state: EditorState): DecorationSet | null {
  const pluginState = key.getState(state)
  if (!pluginState?.placed.length) return null
  return DecorationSet.create(
    state.doc,
    pluginState.placed.map(({ threadId, from, to }) =>
      Decoration.inline(from, to, {
        class: threadId === pluginState.chosen ? 'comment-passage chosen' : 'comment-passage',
        'data-thread': threadId,
      }),
    ),
  )
}

/** A relative position as Yjs encodes it, in Base64, as the server keeps it. */
export function encode(position: Y.RelativePosition): string {
  let binary = ''
  for (const byte of Y.encodeRelativePosition(position)) binary += String.fromCharCode(byte)
  return btoa(binary)
}

export function decode(encoded: string): Y.RelativePosition | null {
  try {
    return Y.decodeRelativePosition(Uint8Array.from(atob(encoded), character => character.charCodeAt(0)))
  } catch {
    return null
  }
}

/**
 * How long to wait before sending a Comment on a passage once more: the
 * server checks that the passage says its quote, and the last edits here
 * may not have reached it yet.
 */
export const PASSAGE_RETRY_MS = 1_000

/** Sends a Comment on a passage, and once more after a moment if the server finds the passage does not say its quote. */
export async function sendOnPassage<T>(
  send: () => Promise<T>,
  wait: (ms: number) => Promise<void> = ms => new Promise(resolve => setTimeout(resolve, ms)),
): Promise<T> {
  try {
    return await send()
  } catch (caught) {
    if (!(caught instanceof OperationError) || caught.kind !== 'invalid_input') throw caught
    await wait(PASSAGE_RETRY_MS)
    return send()
  }
}
