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
import { relativePositionToAbsolutePosition, ySyncPluginKey } from '@tiptap/y-tiptap'
import * as Y from 'yjs'
import type { Anchor } from './operations.gen'

/** The passage of a Thread, as listed with it. */
export type ThreadPassage = { threadId: string; anchor: Anchor }

/** Where a passage is in the editor now. */
export type Placed = { threadId: string; from: number; to: number }

type Known = { threadId: string; start: Y.RelativePosition; end: Y.RelativePosition }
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
      handleClick(view, position) {
        const passage = placedPassages(view.state).find(passage => passage.from <= position && position <= passage.to)
        if (passage) onchoose(passage.threadId)
        return false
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
  const known = passages.flatMap(({ threadId, anchor }) => {
    const start = decode(anchor.start)
    const end = decode(anchor.end)
    return start && end ? [{ threadId, start, end }] : []
  })
  return state.tr.setMeta(key, { passages: known } satisfies Meta).setMeta('addToHistory', false)
}

/** Brings out the passage of this Thread, or none. */
export function choosePassage(state: EditorState, threadId: string | null): Transaction {
  return state.tr.setMeta(key, { chosen: threadId } satisfies Meta).setMeta('addToHistory', false)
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

type Mapping = Map<Y.AbstractType<unknown>, Node | Node[]>

/**
 * A relative position at a place in running text: sticking to the character
 * after it (`assoc` 0), as a passage's start does, or to the one before it
 * (`assoc` -1), as its end does.
 */
function relativeAt(doc: Node, mapping: Mapping, position: number, assoc: 0 | -1): Y.RelativePosition | null {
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

/** Where each passage is in the editor now: those whose text is gone are left out. */
function place(state: EditorState, known: Known[]): Placed[] {
  const sync = ySyncPluginKey.getState(state)
  if (!sync?.binding) return []
  const { doc, type, binding } = sync
  return known.flatMap(({ threadId, start, end }) => {
    const from = relativePositionToAbsolutePosition(doc, type, start, binding.mapping)
    const to = relativePositionToAbsolutePosition(doc, type, end, binding.mapping)
    if (from === null || to === null || from >= to || to > state.doc.content.size) return []
    // Only text left between them keeps a passage in the Page.
    const left = textBetween(state.doc, from, to)
    return left.start < left.end ? [{ threadId, from, to }] : []
  })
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
