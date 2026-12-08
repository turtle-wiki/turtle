import { getSchema } from '@tiptap/core'
import { Slice } from '@tiptap/pm/model'
import { EditorState, Plugin, TextSelection, type Transaction } from '@tiptap/pm/state'
import { initProseMirrorDoc, prosemirrorJSONToYXmlFragment, updateYFragment, ySyncPluginKey } from '@tiptap/y-tiptap'
import { expect, test, vi } from 'vitest'
import * as Y from 'yjs'
import { contentExtensions } from './extensions'
import { asksForFind, findPlugin, found, replaceAll, replaceCurrent, setSearch, startAtSelection, stepMatch, closeSearch, type Editing, type Search } from './find'
import { commentPassagesPlugin, decode, passageBetween, placedPassages, showPassages } from './passages'

// A Page link is followed through the router, which reads the address bar as it loads.
vi.mock('./router.svelte', () => ({ router: {} }))

const schema = getSchema(contentExtensions())
const text = (words: string, ...marks: object[]) => ({ type: 'text', text: words, ...(marks.length ? { marks } : {}) })
const paragraph = (...content: object[]) => ({ type: 'paragraph', content })
const docOf = (...content: object[]) => schema.nodeFromJSON({ type: 'doc', content })

const plain = (query: string, options: Partial<Search> = {}): Search => ({ query, matchCase: false, wholeWord: false, ...options })

function stateOf(...content: object[]) {
  return EditorState.create({ doc: docOf(...content), plugins: [findPlugin()] })
}

/** The text of each match, with the current one in brackets. */
function shown(state: EditorState) {
  const { matches, current } = found(state)
  return matches.map((match, index) => {
    const words = state.doc.textBetween(match.from, match.to)
    return index === current ? `[${words}]` : words
  })
}

const searched = (state: EditorState, search: Search) => state.apply(setSearch(state, search))

/** The state after a replacement, made as the find bar makes it, through the editor's view. */
function replaced(state: EditorState, replace: (editing: Editing) => boolean): EditorState {
  const view = { state, dispatch: (tr: Transaction) => void (view.state = view.state.apply(tr)) }
  expect(replace(view)).toBe(true)
  return view.state
}

/** The Page's content as text, one line a block. */
const content = (state: EditorState) => state.doc.textBetween(0, state.doc.content.size, '\n', '◆')

test('a search finds every match, whatever its case, unless case is to match', () => {
  const state = stateOf(paragraph(text('Deploy, deploy, DEPLOY.')))
  expect(shown(searched(state, plain('deploy')))).toEqual(['[Deploy]', 'deploy', 'DEPLOY'])
  expect(shown(searched(state, plain('deploy', { matchCase: true })))).toEqual(['[deploy]'])
})

test('a whole word is not found inside a longer one', () => {
  const state = stateOf(paragraph(text('cat, cats, concat, cat_x, café cat')))
  expect(shown(searched(state, plain('cat', { wholeWord: true })))).toEqual(['[cat]', 'cat'])
  expect(shown(searched(state, plain('caf', { wholeWord: true })))).toEqual([])
  expect(shown(searched(state, plain('cat')))).toHaveLength(5)
  // A word found within a longer one does not hide the whole word that starts inside it.
  expect(shown(searched(stateOf(paragraph(text('xa-a-a'))), plain('a-a', { wholeWord: true })))).toEqual(['[a-a]'])
  expect(shown(searched(stateOf(paragraph(text('xaa aa'))), plain('aa', { wholeWord: true })))).toEqual(['[aa]'])
})

test('what is typed is found as it stands, with no pattern in it', () => {
  const state = stateOf(paragraph(text('a.b axb (c) a*')))
  expect(shown(searched(state, plain('a.b')))).toEqual(['[a.b]'])
  expect(shown(searched(state, plain('(c)')))).toEqual(['[(c)]'])
  expect(shown(searched(state, plain('a*')))).toEqual(['[a*]'])
})

test('text is found across marks, in code blocks, tables, callouts and lists', () => {
  const state = stateOf(
    paragraph(text('Mon'), text('day', { type: 'bold' })),
    { type: 'codeBlock', content: [text('let Monday = 1')] },
    { type: 'table', content: [{ type: 'tableRow', content: [{ type: 'tableHeader', content: [paragraph(text('Monday'))] }] }] },
    { type: 'callout', attrs: { kind: 'note' }, content: [paragraph(text('Monday'))] },
    { type: 'bulletList', content: [{ type: 'listItem', content: [paragraph(text('Monday'))] }] },
  )
  expect(shown(searched(state, plain('monday')))).toEqual(['[Monday]', 'Monday', 'Monday', 'Monday', 'Monday'])
})

test('a link target, a Page link, a Mention and a Status are not searched, and nothing is matched across them', () => {
  const state = stateOf(
    paragraph(
      text('see', { type: 'link', attrs: { href: 'https://example.com/report' } }),
      text(' re'),
      { type: 'pageLink', attrs: { page: '0193b3a4-0000-7000-8000-000000000001' } },
      text('port '),
      { type: 'mention', attrs: { person: '0193b3a4-0000-7000-8000-000000000002' } },
      text(' '),
      { type: 'status', attrs: { text: 'report', color: 'green' } },
    ),
  )
  expect(shown(searched(state, plain('report')))).toEqual([])
  expect(shown(searched(state, plain('example')))).toEqual([])
  expect(shown(searched(state, plain('see')))).toEqual(['[see]'])
})

test('a match does not reach from one block into the next', () => {
  const state = stateOf(paragraph(text('end of one')), paragraph(text('start of two')))
  expect(shown(searched(state, plain('one start')))).toEqual([])
  expect(shown(searched(state, plain('onestart')))).toEqual([])
})

test('a search starts at the first match from the cursor, and steps round at either end', () => {
  const start = stateOf(paragraph(text('a1 a2 a3')))
  const state = start.apply(start.tr.setSelection(TextSelection.create(start.doc, 4)))
  let current = searched(state, plain('a'))
  expect(shown(current)).toEqual(['a', '[a]', 'a'])
  current = current.apply(stepMatch(current, 1))
  expect(shown(current)).toEqual(['a', 'a', '[a]'])
  current = current.apply(stepMatch(current, 1))
  expect(shown(current)).toEqual(['[a]', 'a', 'a'])
  current = current.apply(stepMatch(current, -1))
  expect(shown(current)).toEqual(['a', 'a', '[a]'])
  // Changing what is looked for keeps the place.
  current = searched(current, plain('a3'))
  expect(shown(current)).toEqual(['[a3]'])
})

test('text selected while a search is open is looked for from where it is', () => {
  let state = searched(stateOf(paragraph(text('foo bar foo bar'))), plain('foo'))
  expect(shown(state)).toEqual(['[foo]', 'foo'])
  state = state.apply(state.tr.setSelection(TextSelection.create(state.doc, 13, 16)))
  state = state.apply(startAtSelection(state))
  expect(shown(searched(state, plain('bar')))).toEqual(['bar', '[bar]'])
})

test('a search writes nothing into the Page, and closing it highlights nothing', () => {
  const state = stateOf(paragraph(text('Monday')))
  const tr = setSearch(state, plain('mon'))
  expect(tr.docChanged).toBe(false)
  const open = state.apply(tr)
  expect(found(open).matches).toHaveLength(1)
  const closed = open.apply(closeSearch(open))
  expect(found(closed).matches).toEqual([])
  expect(found(closed).search.query).toBe('')
})

test('what is found follows a change to the content', () => {
  let state = searched(stateOf(paragraph(text('one two'))), plain('two'))
  state = state.apply(state.tr.insertText(' two', state.doc.content.size - 1))
  expect(shown(state)).toEqual(['[two]', 'two'])
  state = state.apply(state.tr.delete(5, 8))
  expect(shown(state)).toEqual(['[two]'])
})

test('the current match keeps its place when the shared document replaces the whole content', () => {
  let state = searched(stateOf(paragraph(text('one two one'), text(' one'))), plain('one'))
  state = state.apply(stepMatch(state, 1))
  expect(shown(state)).toEqual(['one', '[one]', 'one'])
  // Someone else types at the start; y-tiptap hands over the whole content anew.
  const after = docOf(paragraph(text('Now one two one'), text(' one')))
  const tr = state.tr.replace(0, state.doc.content.size, new Slice(after.content, 0, 0)).setMeta(ySyncPluginKey, { isChangeOrigin: true })
  expect(shown(state.apply(tr))).toEqual(['one', '[one]', 'one'])
})

test('Replace changes the current match and moves on to the next', () => {
  let state = searched(stateOf(paragraph(text('cat cat cat'))), plain('cat'))
  state = state.apply(stepMatch(state, 1))
  state = replaced(state, view => replaceCurrent(view, 'dog'))
  expect(content(state)).toBe('cat dog cat')
  expect(shown(state)).toEqual(['cat', '[cat]'])
})

test('a replacement that holds what is looked for is not found again at once', () => {
  let state = searched(stateOf(paragraph(text('a b a'))), plain('a'))
  state = replaced(state, view => replaceCurrent(view, 'aa'))
  expect(content(state)).toBe('aa b a')
  expect(shown(state)).toEqual(['a', 'a', '[a]'])
})

test('Replace all changes every match in one change', () => {
  let state = searched(stateOf(paragraph(text('Cat and cat')), paragraph(text('a cat'))), plain('cat'))
  const changes: Transaction[] = []
  const view = { state, dispatch: (tr: Transaction) => void (changes.push(tr), (view.state = view.state.apply(tr))) }
  expect(replaceAll(view, 'dog')).toBe(true)
  expect(changes).toHaveLength(1)
  state = view.state
  expect(content(state)).toBe('dog and dog\na dog')
  expect(found(state).matches).toEqual([])
})

test('nothing is replaced while nothing is found', () => {
  const state = searched(stateOf(paragraph(text('one'))), plain('two'))
  const view = { state, dispatch: () => expect.unreachable('nothing is to change') }
  expect(replaceCurrent(view, 'x')).toBe(false)
  expect(replaceAll(view, 'x')).toBe(false)
})

test('the replacement takes the marks of the first character of the match', () => {
  let state = searched(stateOf(paragraph(text('a '), text('Bold', { type: 'bold' }), text('Plain'))), plain('boldplain'))
  state = replaced(state, view => replaceAll(view, 'Strong'))
  expect(state.doc.toJSON().content[0].content).toEqual([text('a '), text('Strong', { type: 'bold' })])
})

test('a replacement is plain text, so it makes nothing Markdown would read otherwise', () => {
  let state = searched(stateOf(paragraph(text('x'))), plain('x'))
  state = replaced(state, view => replaceAll(view, '**not bold** [no](link)'))
  expect(state.doc.toJSON().content[0].content).toEqual([text('**not bold** [no](link)')])
})

test('a replacement with nothing deletes the match', () => {
  let state = searched(stateOf(paragraph(text('a, b'))), plain(','))
  state = replaced(state, view => replaceAll(view, ''))
  expect(content(state)).toBe('a b')
})

/** A Page in its shared document, with the editor's state built from it, as `passages.test.ts` does. */
function sharedEditor(...content: object[]) {
  const doc = new Y.Doc()
  const type = doc.getXmlFragment('default')
  prosemirrorJSONToYXmlFragment(schema, { type: 'doc', content }, type)
  const { doc: pm, meta } = initProseMirrorDoc(type, schema)
  const sync = new Plugin({ key: ySyncPluginKey, state: { init: () => ({ doc, type, binding: { mapping: meta.mapping, mux: (write: () => void) => write() } }), apply: (_tr, value) => value } })
  const state = EditorState.create({ doc: pm, plugins: [sync, commentPassagesPlugin(), findPlugin()] })
  /** Writes the editor's content into the shared document, as the editor's binding does. */
  const write = (next: EditorState) => updateYFragment(doc, type, next.doc, meta)
  return { doc, type, state, write }
}

/** The text of a Thread's passage, read afresh from the shared document as an editor opening the Page reads it. */
function passageText(doc: Y.Doc, passage: { anchor: { start: string; end: string }; quote: string }) {
  const type = doc.getXmlFragment('default')
  const { doc: pm, meta } = initProseMirrorDoc(type, schema)
  const sync = new Plugin({ key: ySyncPluginKey, state: { init: () => ({ doc, type, binding: { mapping: meta.mapping } }), apply: (_tr, value) => value } })
  const state = EditorState.create({ doc: pm, plugins: [sync, commentPassagesPlugin()] })
  const highlighted = state.apply(showPassages(state, [{ threadId: 't1', ...passage }]))
  return placedPassages(highlighted).map(({ from, to }) => highlighted.doc.textBetween(from, to))
}

test('a commented passage around a replaced word keeps to its text in the shared document', () => {
  const page = sharedEditor(paragraph(text('Deploy the build on Monday.')))
  // "the build on Monday" runs from 8 to 27.
  const passage = passageBetween(page.state, 8, 27)!
  let state = searched(page.state, plain('build'))
  state = replaced(state, view => replaceAll(view, 'release'))
  page.write(state)
  expect(page.type.toString()).toContain('Deploy the release on Monday.')
  expect(passageText(page.doc, passage)).toEqual(['the release on Monday'])
})

test('a commented passage keeps its edges when only the middle of a word changes', () => {
  const page = sharedEditor(paragraph(text('colour of the sky')))
  // "colour" runs from 1 to 7.
  const passage = passageBetween(page.state, 1, 7)!
  let state = searched(page.state, plain('colour'))
  state = replaced(state, view => replaceAll(view, 'color'))
  page.write(state)
  expect(passageText(page.doc, passage)).toEqual(['color'])
})

/** A commented passage on the first place a word stands in a Page of one paragraph. */
function passageOn(state: EditorState, word: string) {
  const from = 1 + state.doc.textContent.indexOf(word)
  return passageBetween(state, from, from + word.length)!
}

/**
 * The text a passage's positions hold in the shared document, read from the
 * positions alone: the quote, which places a passage whose positions are lost,
 * plays no part.
 */
function anchored(doc: Y.Doc, passage: { anchor: { start: string; end: string } }) {
  const start = Y.createAbsolutePositionFromRelativePosition(decode(passage.anchor.start)!, doc)
  const end = Y.createAbsolutePositionFromRelativePosition(decode(passage.anchor.end)!, doc)
  if (!start || !end || start.type !== end.type || !(start.type instanceof Y.Text)) return null
  const runs = start.type.toDelta() as { insert: unknown }[]
  return runs.map(run => (typeof run.insert === 'string' ? run.insert : '◆')).join('').slice(start.index, end.index)
}

/** Replaces every match of `query` in a shared Page and writes the editor's content into the shared document. */
function replacedAllShared(content: string, query: string, replacement: string, words: string[]) {
  const page = sharedEditor(paragraph(text(content)))
  const passages = words.map(word => passageOn(page.state, word))
  const state = replaced(searched(page.state, plain(query, { matchCase: true })), view => replaceAll(view, replacement))
  page.write(state)
  return { text: page.type.toString(), held: passages.map(passage => anchored(page.doc, passage)) }
}

test('a commented passage between two matches in one paragraph keeps to its text', () => {
  expect(replacedAllShared('alpha X beta X gamma', 'X', 'YY', ['beta'])).toEqual({
    text: '<paragraph>alpha YY beta YY gamma</paragraph>',
    held: ['beta'],
  })
})

test('a commented passage between two matches keeps to its text when the replacement is shorter', () => {
  expect(replacedAllShared('alpha XX beta XX gamma', 'XX', 'Y', ['beta'])).toEqual({
    text: '<paragraph>alpha Y beta Y gamma</paragraph>',
    held: ['beta'],
  })
})

test('a commented passage between two matches keeps to its text when they are replaced with nothing', () => {
  expect(replacedAllShared('alpha X beta X gamma', 'X', '', ['beta'])).toEqual({
    text: '<paragraph>alpha  beta  gamma</paragraph>',
    held: ['beta'],
  })
})

test('commented passages in both gaps between three matches keep to their text', () => {
  expect(replacedAllShared('alpha X beta X gamma X delta', 'X', 'YY', ['beta', 'gamma', 'alpha X beta'])).toEqual({
    text: '<paragraph>alpha YY beta YY gamma YY delta</paragraph>',
    held: ['beta', 'gamma', 'alpha YY beta'],
  })
})

test('Replace on the second match only leaves the passages on either side of it in place', () => {
  const page = sharedEditor(paragraph(text('alpha X beta X gamma X delta')))
  const passages = ['beta', 'gamma'].map(word => passageOn(page.state, word))
  let state = searched(page.state, plain('X', { matchCase: true }))
  state = state.apply(stepMatch(state, 1))
  state = replaced(state, view => replaceCurrent(view, 'YY'))
  page.write(state)
  expect(page.type.toString()).toBe('<paragraph>alpha X beta YY gamma X delta</paragraph>')
  expect(passages.map(passage => anchored(page.doc, passage))).toEqual(['beta', 'gamma'])
  expect(shown(state)).toEqual(['X', '[X]'])
})

test('in the shared document a replacement takes the marks of the first character of its match, and the editor has nothing left to write', () => {
  const page = sharedEditor(paragraph(text('a '), text('X', { type: 'bold' }), text(' b X c')))
  const passage = passageOn(page.state, 'b')
  const state = replaced(searched(page.state, plain('X', { matchCase: true })), view => replaceAll(view, 'YY'))
  const written = vi.fn()
  page.doc.on('update', written)
  page.write(state)
  expect(written).not.toHaveBeenCalled()
  expect(page.type.toString()).toBe('<paragraph>a <bold>YY</bold> b YY c</paragraph>')
  expect(anchored(page.doc, passage)).toBe('b')
})

test('Replace all is undone in one step, and others see the passage where it was', () => {
  const page = sharedEditor(paragraph(text('alpha X beta X gamma')))
  const passage = passageOn(page.state, 'beta')
  const undo = new Y.UndoManager(page.type, { trackedOrigins: new Set([ySyncPluginKey]) })
  const other = new Y.Doc()
  Y.applyUpdate(other, Y.encodeStateAsUpdate(page.doc))
  page.doc.on('update', (update: Uint8Array) => Y.applyUpdate(other, update))
  const state = replaced(searched(page.state, plain('X', { matchCase: true })), view => replaceAll(view, 'YY'))
  page.write(state)
  expect(other.getXmlFragment('default').toString()).toBe('<paragraph>alpha YY beta YY gamma</paragraph>')
  expect(anchored(other, passage)).toBe('beta')
  expect(undo.undoStack).toHaveLength(1)
  undo.undo()
  expect(page.type.toString()).toBe('<paragraph>alpha X beta X gamma</paragraph>')
  expect(anchored(page.doc, passage)).toBe('beta')
  expect(anchored(other, passage)).toBe('beta')
})

const key = (key: string, code: string, modifiers: Partial<Record<'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey', boolean>> = {}) => ({
  key,
  code,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  ...modifiers,
})

test('Ctrl+F finds and Ctrl+H replaces off a Mac', () => {
  expect(asksForFind(key('f', 'KeyF', { ctrlKey: true }), false)).toBe('find')
  expect(asksForFind(key('h', 'KeyH', { ctrlKey: true }), false)).toBe('replace')
  expect(asksForFind(key('f', 'KeyF', { metaKey: true }), false)).toBeNull()
  expect(asksForFind(key('F', 'KeyF', { ctrlKey: true, shiftKey: true }), false)).toBeNull()
  expect(asksForFind(key('f', 'KeyF'), false)).toBeNull()
  expect(asksForFind(key('g', 'KeyG', { ctrlKey: true }), false)).toBeNull()
})

test('⌘F finds and ⌘⌥F replaces on a Mac, whatever letter Alt makes of the key', () => {
  expect(asksForFind(key('f', 'KeyF', { metaKey: true }), true)).toBe('find')
  expect(asksForFind(key('ƒ', 'KeyF', { metaKey: true, altKey: true }), true)).toBe('replace')
  expect(asksForFind(key('f', 'KeyF', { ctrlKey: true }), true)).toBeNull()
  // Ctrl+H on a Mac deletes a character backwards in text.
  expect(asksForFind(key('h', 'KeyH', { ctrlKey: true }), true)).toBeNull()
})

