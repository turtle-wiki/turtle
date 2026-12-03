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
type State = { known: Known[]; placed: Placed[]; chosen: string | null }
type Meta = { passages: Known[] } | { chosen: string | null }

const key = new PluginKey<State>('commentPassages')

export function commentPassagesPlugin(onchoose: (threadId: string) => void = () => {}): Plugin<State> {
  return new Plugin<State>({
    key,
    state: {
      init: () => ({ known: [], placed: [], chosen: null }),
      apply(tr, value, _old, state) {
        const meta = tr.getMeta(key) as Meta | undefined
        const known = meta && 'passages' in meta ? meta.passages : value.known
        const chosen = meta && 'chosen' in meta ? meta.chosen : value.chosen
        // A change that arrived over the connection is already in the shared
        // document: each passage is read from it again. One made here is not
        // yet, and moves the passages as it moves the text.
        const arrived = tr.getMeta(ySyncPluginKey) !== undefined
        const placed =
          (meta && 'passages' in meta) || arrived
            ? place(state, known)
            : value.placed
                .map(passage => ({ ...passage, from: tr.mapping.map(passage.from, 1), to: tr.mapping.map(passage.to, -1) }))
                .filter(passage => passage.from < passage.to)
        return { known, placed, chosen }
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
 * Where each passage is in the editor now: at its positions while they hold
 * the text it quoted; else where that text stands once in the Page, as after
 * its paragraph was split or joined, which makes the moved text anew and
 * loses positions in it; else at its positions while any of its text is
 * left. Those in none of these places are left out. The server places them
 * the same way (`passage::place`).
 */
function place(state: EditorState, known: Known[]): Placed[] {
  const sync = ySyncPluginKey.getState(state)
  if (!sync?.binding) return []
  const { doc, type, binding } = sync
  let flat: Flat | null = null
  return known.flatMap(({ threadId, start, end, quote }) => {
    const from = relativePositionToAbsolutePosition(doc, type, start, binding.mapping)
    const to = relativePositionToAbsolutePosition(doc, type, end, binding.mapping)
    let kept: Placed | null = null
    if (from !== null && to !== null && from < to && to <= state.doc.content.size) {
      // Only text left between them keeps a passage in the Page.
      const left = textBetween(state.doc, from, to)
      if (left.start < left.end) kept = { threadId, from, to }
    }
    if (kept && collapse(state.doc.textBetween(kept.from, kept.to, '\n', '')) === collapse(quote)) return [kept]
    flat ??= flatten(state.doc)
    const found = occurrences(flat, quote)
    // Text left at its positions is the passage, edited inside, unless the
    // quote stands again from where it starts, as after a split.
    if (found.length === 1 && (!kept || found[0].from === kept.from)) return [{ threadId, ...found[0] }]
    return kept ? [kept] : []
  })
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
