import { getSchema } from '@tiptap/core'
import { EditorState, Plugin, TextSelection, type Transaction } from '@tiptap/pm/state'
import StarterKit from '@tiptap/starter-kit'
import { initProseMirrorDoc, prosemirrorJSONToYXmlFragment, ySyncPluginKey } from '@tiptap/y-tiptap'
import { expect, test } from 'vitest'
import * as Y from 'yjs'
import { OperationError } from './ops'
import { commentPassagesPlugin, sendOnPassage, decode, encode, passageBetween, placedPassages, showPassages } from './passages'

const schema = getSchema([StarterKit])
const text = (words: string, ...marks: object[]) => ({ type: 'text', text: words, ...(marks.length ? { marks } : {}) })
const paragraph = (...content: object[]) => ({ type: 'paragraph', content })

/** A Page in its shared document, as Turtle keeps it. */
function shared(...content: object[]) {
  const doc = new Y.Doc()
  prosemirrorJSONToYXmlFragment(schema, { type: 'doc', content }, doc.getXmlFragment('default'))
  return doc
}

/**
 * The editor's state of a shared document as it is now, as the editor builds
 * it from the document: the sync plugin's state carries what a passage is
 * read through.
 */
function editorOf(doc: Y.Doc, onchoose?: (threadId: string) => void) {
  const type = doc.getXmlFragment('default')
  const { doc: content, meta } = initProseMirrorDoc(type, schema)
  // A change that arrived brings the mapping of the content made from it, as the binding's is by then.
  const apply = (tr: Transaction, value: object) => {
    const mapping = (tr.getMeta(ySyncPluginKey) as { mapping?: unknown } | undefined)?.mapping
    return mapping ? { ...value, binding: { mapping } } : value
  }
  const sync = new Plugin({ key: ySyncPluginKey, state: { init: () => ({ doc, type, binding: { mapping: meta.mapping } }), apply } })
  return EditorState.create({ doc: content, plugins: [sync, commentPassagesPlugin(onchoose)] })
}

/** Someone else's copy of the document, and a way to bring their changes in. */
function copyOf(doc: Y.Doc) {
  const other = new Y.Doc()
  Y.applyUpdate(other, Y.encodeStateAsUpdate(doc))
  return { other, sync: () => Y.applyUpdate(doc, Y.encodeStateAsUpdate(other, Y.encodeStateVector(doc))) }
}

/** The text of each highlighted passage. */
function highlighted(state: EditorState) {
  return placedPassages(state).map(({ threadId, from, to }) => [threadId, state.doc.textBetween(from, to, '\n')])
}

/** The text of the first paragraph of a shared document. */
const firstText = (doc: Y.Doc) => (doc.getXmlFragment('default').get(0) as Y.XmlElement).get(0) as Y.XmlText

test('a passage is kept as where its text starts and ends, with the text it holds', () => {
  // "Deploy on Monday." starts at 1: "Monday" runs from 11 to 17.
  const state = editorOf(shared(paragraph(text('Deploy on '), text('Monday', { type: 'bold' }), text('.'))))
  const passage = passageBetween(state, 11, 17)
  expect(passage?.quote).toBe('Monday')
  expect(highlighted(state.apply(showPassages(state, [{ threadId: 't1', ...passage! }])))).toEqual([['t1', 'Monday']])
})

test("a selection's edges where blocks open and close are left out", () => {
  // "One" runs from 1 to 4 and "Two" from 6 to 9; the selection takes both whole paragraphs.
  const state = editorOf(shared(paragraph(text('One')), paragraph(text('Two'))))
  const passage = passageBetween(state, 0, 10)
  expect(passage?.quote).toBe('One\nTwo')
  expect(highlighted(state.apply(showPassages(state, [{ threadId: 't1', ...passage! }])))).toEqual([['t1', 'One\nTwo']])
  expect(passageBetween(state, 4, 6)).toBeNull()
})

test('the highlight keeps to its passage while someone else types before, inside and after it', () => {
  const doc = shared(paragraph(text('Deploy on Monday after the review.')))
  // "Monday after" runs from 11 to 23.
  const passage = passageBetween(editorOf(doc), 11, 23)!
  const { other, sync } = copyOf(doc)
  other.transact(() => {
    firstText(other).insert(22, ' noon')
    firstText(other).insert(16, ' just')
    firstText(other).insert(9, ' next')
    firstText(other).insert(0, 'Please: ')
  })
  sync()
  const state = editorOf(doc)
  expect(highlighted(state.apply(showPassages(state, [{ threadId: 't1', ...passage }])))).toEqual([['t1', 'Monday just after']])
})

test('a passage whose text is deleted is no longer highlighted', () => {
  const doc = shared(paragraph(text('Deploy on Monday.')))
  const passage = passageBetween(editorOf(doc), 11, 17)!
  firstText(doc).delete(9, 7)
  const state = editorOf(doc)
  expect(state.doc.textContent).toBe('Deploy on.')
  expect(highlighted(state.apply(showPassages(state, [{ threadId: 't1', ...passage }])))).toEqual([])
})

test('typing here moves the highlight with its text', () => {
  const state = editorOf(shared(paragraph(text('Deploy on Monday.'))))
  const shown = state.apply(showPassages(state, [{ threadId: 't1', ...passageBetween(state, 11, 17)! }]))
  // At the passage's edges and inside it.
  let typed = shown.apply(shown.tr.insertText('!', 17))
  typed = typed.apply(typed.tr.insertText('(', 11))
  typed = typed.apply(typed.tr.insertText('-', 15))
  expect(highlighted(typed)).toEqual([['t1', 'Mon-day']])
})

test('choosing a highlighted passage names its Thread', () => {
  const chosen: string[] = []
  const state = editorOf(shared(paragraph(text('Deploy on Monday.'))), threadId => chosen.push(threadId))
  const shown = state.apply(showPassages(state, [{ threadId: 't1', ...passageBetween(state, 11, 17)! }]))
  const plugin = commentPassagesPlugin(threadId => chosen.push(threadId))
  const click = plugin.props.handleClick!
  // Through the plugin's own handler, as a click on the editor's view reaches it: in a Page that can only be read.
  click.call(undefined as never, { state: shown, editable: false } as never, 13, new Event('click') as never)
  click.call(undefined as never, { state: shown, editable: false } as never, 3, new Event('click') as never)
  expect(chosen).toEqual(['t1'])
  // Where it can be edited, a click only puts the cursor there; Alt+Enter with the cursor in the passage goes to its Thread.
  click.call(undefined as never, { state: shown, editable: true } as never, 13, new Event('click') as never)
  expect(chosen).toEqual(['t1'])
  const press = plugin.props.handleKeyDown!
  const at = (position: number) => shown.apply(shown.tr.setSelection(TextSelection.create(shown.doc, position)))
  const altEnter = { key: 'Enter', altKey: true } as KeyboardEvent
  expect(press.call(undefined as never, { state: at(13), editable: true } as never, altEnter)).toBe(true)
  expect(press.call(undefined as never, { state: at(3), editable: true } as never, altEnter)).toBe(false)
  expect(press.call(undefined as never, { state: at(13), editable: true } as never, { key: 'Enter' } as KeyboardEvent)).toBe(false)
  expect(chosen).toEqual(['t1', 't1'])
})

test('a position is encoded as the server stores it', () => {
  // The server's `an_anchor_is_stored_as_the_editor_encodes_a_relative_position` writes the same bytes.
  const position = new Y.RelativePosition(null, null, Y.createID(1, 5), -1)
  expect(Array.from(Y.encodeRelativePosition(position))).toEqual([0, 1, 5, 0x41])
  expect(encode(position)).toBe(btoa(String.fromCharCode(0, 1, 5, 0x41)))
  expect(decode(encode(position))).toEqual(position)
  expect(decode('not base64!')).toBeNull()
})

/** Splits a paragraph of the shared document before the character at `at`, as the editor does: the rest moves into a new paragraph, made anew. */
function split(doc: Y.Doc, block: number, at: number) {
  const fragment = doc.getXmlFragment('default')
  const text = (fragment.get(block) as Y.XmlElement).get(0) as Y.XmlText
  const rest = text.toString().slice(at)
  doc.transact(() => {
    text.delete(at, text.length - at)
    const paragraph = new Y.XmlElement('paragraph')
    fragment.insert(block + 1, [paragraph])
    const moved = new Y.XmlText()
    paragraph.insert(0, [moved])
    moved.insert(0, rest)
  })
}

/** Joins a paragraph to the one before, as the editor does: its text is made anew at the end of the one before. */
function join(doc: Y.Doc, block: number) {
  const fragment = doc.getXmlFragment('default')
  const before = (fragment.get(block - 1) as Y.XmlElement).get(0) as Y.XmlText
  const joined = (fragment.get(block) as Y.XmlElement).get(0) as Y.XmlText
  doc.transact(() => {
    before.insert(before.length, joined.toString())
    fragment.delete(block, 1)
  })
}

/** What is highlighted of a passage made before `change`, once `change` arrived. */
function highlightedAfter(doc: Y.Doc, from: number, to: number, change: () => void) {
  const passage = passageBetween(editorOf(doc), from, to)!
  change()
  const state = editorOf(doc)
  return highlighted(state.apply(showPassages(state, [{ threadId: 't1', ...passage }])))
}

test('a passage whose paragraph is split or joined is highlighted again where its quote stands once', () => {
  // "We deploy on Monday after the review." starts at 1: "Monday after the review" runs from 14 to 37.
  const sentence = () => shared(paragraph(text('We deploy on Monday after the review.')))
  let doc = sentence()
  expect(highlightedAfter(doc, 14, 37, () => split(doc, 0, 13))).toEqual([['t1', 'Monday after the review']])
  doc = sentence()
  expect(highlightedAfter(doc, 14, 37, () => split(doc, 0, 26))).toEqual([['t1', 'Monday after \nthe review']])
  // "First." takes 8 positions, so the sentence starts at 9.
  doc = shared(paragraph(text('First.')), paragraph(text('We deploy on Monday after the review.')))
  expect(highlightedAfter(doc, 22, 45, () => join(doc, 1))).toEqual([['t1', 'Monday after the review']])
})

test('a lost passage whose quote stands twice is no longer highlighted', () => {
  const doc = shared(paragraph(text('We deploy on Monday.')), paragraph(text('Backups run daily.')))
  // "on Monday" runs from 11 to 20.
  const highlights = highlightedAfter(doc, 11, 20, () => {
    ;((doc.getXmlFragment('default').get(1) as Y.XmlElement).get(0) as Y.XmlText).insert(0, 'Not on Monday. ')
    split(doc, 0, 10)
  })
  expect(highlights).toEqual([])
})

test('a passage edited inside stays highlighted where it is though its quote stands once elsewhere', () => {
  // "Run it" runs from 1 to 7, and stands again in the second paragraph.
  const doc = shared(paragraph(text('Run it now.')), paragraph(text('Later, Run it again.')))
  expect(highlightedAfter(doc, 1, 7, () => firstText(doc).insert(4, 'x'))).toEqual([['t1', 'Run xit']])
})

test('a lost passage whose quote stands twice, overlapping, is no longer highlighted', () => {
  // "na na" runs from 1 to 6, and stands again from 4 to 9 once the paragraph is split before it.
  const doc = shared(paragraph(text('na na na')))
  expect(highlightedAfter(doc, 1, 6, () => split(doc, 0, 0))).toEqual([])
})

/** The editor's state once a change to the shared document arrived: its content is replaced by the document's, as the binding does. */
function arrived(state: EditorState, doc: Y.Doc) {
  const { doc: content, meta } = initProseMirrorDoc(doc.getXmlFragment('default'), schema)
  return state.apply(state.tr.replaceWith(0, state.doc.content.size, content.content).setMeta(ySyncPluginKey, { isChangeOrigin: true, mapping: meta.mapping }))
}

/** Where each highlighted passage starts, with its text. */
const highlightedFrom = (state: EditorState) => placedPassages(state).map(({ from, to }) => [from, state.doc.textBetween(from, to, '\n')])

/** An editor showing a passage on the second "Run" of a sentence that says it three times, with its shared document. */
function secondRun() {
  // The sentence starts at 1: the three "Run" start at 1, 18 and 36.
  const doc = shared(paragraph(text('Run it now. Then Run it again. And Run it later.')))
  const state = editorOf(doc)
  return { doc, state: state.apply(showPassages(state, [{ threadId: 't1', ...passageBetween(state, 18, 21)! }])) }
}

test('a passage of a word that stands several times stays highlighted where it is as a split and a join arrive', () => {
  const { doc, state } = secondRun()
  expect(highlightedFrom(state)).toEqual([[18, 'Run']])
  // Someone presses Enter before "Then": a new paragraph opens there, so everything after is 2 further on.
  split(doc, 0, 12)
  const afterSplit = arrived(state, doc)
  expect(highlightedFrom(afterSplit)).toEqual([[20, 'Run']])
  // A change elsewhere arrives while the positions are still the lost ones.
  firstText(doc).insert(0, 'Run first. ')
  const afterTyping = arrived(afterSplit, doc)
  expect(highlightedFrom(afterTyping)).toEqual([[31, 'Run']])
  // Backspace at the start of the new paragraph joins it to the one before.
  join(doc, 1)
  expect(highlightedFrom(arrived(afterTyping, doc))).toEqual([[29, 'Run']])
})

test('a passage of a word that stands several times stays highlighted after splitting here, as the next change arrives', () => {
  const doc = shared(paragraph(text('Run it now. Then Run it again. And Run it later.')), paragraph(text('The pipeline takes about ten minutes to finish.')))
  const state = editorOf(doc)
  const shown = state.apply(showPassages(state, [{ threadId: 't1', ...passageBetween(state, 18, 21)! }]))
  // Enter here before "Then": the editor moves the highlight with its text, and the binding makes the moved text anew.
  const here = shown.apply(shown.tr.split(13))
  split(doc, 0, 12)
  expect(highlightedFrom(here)).toEqual([[20, 'Run']])
  // Someone else's change arrives, at the end of the Page: what stands around the passage is as it was.
  const { other, sync } = copyOf(doc)
  const last = (other.getXmlFragment('default').get(2) as Y.XmlElement).get(0) as Y.XmlText
  last.insert(last.length, ' Run it once more.')
  sync()
  const after = arrived(here, doc)
  expect(after.doc.textContent.endsWith('to finish. Run it once more.')).toBe(true)
  expect(highlightedFrom(after)).toEqual([[20, 'Run']])
})

test('a passage that is deleted is no longer highlighted though its word stands elsewhere', () => {
  const { doc, state } = secondRun()
  // "Then Run it again. " goes; "Run" still stands twice.
  firstText(doc).delete(12, 19)
  const gone = arrived(state, doc)
  expect(gone.doc.textContent).toBe('Run it now. And Run it later.')
  expect(highlightedFrom(gone)).toEqual([])
  // Also when it then stands only once.
  firstText(doc).delete(12, 17)
  expect(highlightedFrom(arrived(gone, doc))).toEqual([])
})

test('a passage whose surroundings stand twice is no longer highlighted once its positions are lost', () => {
  // Sixteen times the same sentence: around the eighth "Run" stands what stands around the seventh and the ninth.
  const doc = shared(paragraph(text(Array(16).fill('Run it.').join(' '))))
  const state = editorOf(doc)
  const shown = state.apply(showPassages(state, [{ threadId: 't1', ...passageBetween(state, 57, 60)! }]))
  expect(highlightedFrom(shown)).toEqual([[57, 'Run']])
  split(doc, 0, 8)
  expect(highlightedFrom(arrived(shown, doc))).toEqual([])
})

test('a Comment on a passage the server finds changed is sent once more after a moment, and only once', async () => {
  const waited: number[] = []
  const wait = async (ms: number) => void waited.push(ms)
  let tries = 0
  const settlesLate = () => (++tries === 1 ? Promise.reject(new OperationError('invalid_input', 'Select the passage again.')) : Promise.resolve('written'))
  expect(await sendOnPassage(settlesLate, wait)).toBe('written')
  expect(waited).toHaveLength(1)

  tries = 0
  const neverSays = () => (++tries, Promise.reject(new OperationError('invalid_input', 'Select the passage again.')))
  await expect(sendOnPassage(neverSays, wait)).rejects.toThrow('Select the passage again.')
  expect(tries).toBe(2)

  tries = 0
  const gone = () => (++tries, Promise.reject(new OperationError('not_found', 'There is no such Page.')))
  await expect(sendOnPassage(gone, wait)).rejects.toThrow('There is no such Page.')
  expect(tries).toBe(1)
})
