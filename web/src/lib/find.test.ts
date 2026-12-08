import { getSchema } from '@tiptap/core'
import { Slice } from '@tiptap/pm/model'
import { EditorState, Plugin, TextSelection, type Transaction } from '@tiptap/pm/state'
import { initProseMirrorDoc, prosemirrorJSONToYXmlFragment, updateYFragment, ySyncPluginKey } from '@tiptap/y-tiptap'
import { expect, test, vi } from 'vitest'
import * as Y from 'yjs'
import { contentExtensions } from './extensions'
import { asksForFind, findPlugin, found, replaceAll, replaceCurrent, setSearch, startAtSelection, stepMatch, closeSearch, type Search } from './find'
import { commentPassagesPlugin, passageBetween, placedPassages, showPassages } from './passages'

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

/** An editor around a state, changed as a view changes it. */
function editorOf(state: EditorState) {
  return {
    state,
    dispatch(tr: Transaction) {
      this.state = this.state.apply(tr)
    },
  }
}

/** The state after Replace all. */
function replacedAll(state: EditorState, replacement: string) {
  const editor = editorOf(state)
  expect(replaceAll(editor, replacement)).toBe(true)
  return editor.state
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
  state = state.apply(replaceCurrent(state, 'dog')!)
  expect(content(state)).toBe('cat dog cat')
  expect(shown(state)).toEqual(['cat', '[cat]'])
})

test('a replacement that holds what is looked for is not found again at once', () => {
  let state = searched(stateOf(paragraph(text('a b a'))), plain('a'))
  state = state.apply(replaceCurrent(state, 'aa')!)
  expect(content(state)).toBe('aa b a')
  expect(shown(state)).toEqual(['a', 'a', '[a]'])
})

test('Replace all changes every match in one change', () => {
  let state = searched(stateOf(paragraph(text('Cat and cat')), paragraph(text('a cat'))), plain('cat'))
  state = replacedAll(state, 'dog')
  expect(content(state)).toBe('dog and dog\na dog')
  expect(found(state).matches).toEqual([])
})

test('nothing is replaced while nothing is found', () => {
  const state = searched(stateOf(paragraph(text('one'))), plain('two'))
  expect(replaceCurrent(state, 'x')).toBeNull()
  expect(replaceAll(editorOf(state), 'x')).toBe(false)
})

test('the replacement takes the marks of the first character of the match', () => {
  let state = searched(stateOf(paragraph(text('a '), text('Bold', { type: 'bold' }), text('Plain'))), plain('boldplain'))
  state = replacedAll(state, 'Strong')
  expect(state.doc.toJSON().content[0].content).toEqual([text('a '), text('Strong', { type: 'bold' })])
})

test('a replacement is plain text, so it makes nothing Markdown would read otherwise', () => {
  let state = searched(stateOf(paragraph(text('x'))), plain('x'))
  state = replacedAll(state, '**not bold** [no](link)')
  expect(state.doc.toJSON().content[0].content).toEqual([text('**not bold** [no](link)')])
})

test('a replacement with nothing deletes the match', () => {
  let state = searched(stateOf(paragraph(text('a, b'))), plain(','))
  state = replacedAll(state, '')
  expect(content(state)).toBe('a b')
})

/**
 * A Page in its shared document, with an editor built from it, as
 * `passages.test.ts` does. Each change made in the editor is written into the
 * shared document as the editor's binding writes it: as soon as it is made,
 * comparing the content before and after it.
 */
function sharedEditor(...content: object[]) {
  const doc = new Y.Doc()
  const type = doc.getXmlFragment('default')
  prosemirrorJSONToYXmlFragment(schema, { type: 'doc', content }, type)
  const { doc: pm, meta } = initProseMirrorDoc(type, schema)
  const sync = new Plugin({ key: ySyncPluginKey, state: { init: () => ({ doc, type, binding: { mapping: meta.mapping } }), apply: (_tr, value) => value } })
  const editor = {
    state: EditorState.create({ doc: pm, plugins: [sync, commentPassagesPlugin(), findPlugin()] }),
    dispatch(tr: Transaction) {
      this.state = this.state.apply(tr)
      const next = this.state.doc
      doc.transact(() => updateYFragment(doc, type, next, meta), ySyncPluginKey)
    },
  }
  return { doc, type, editor }
}

/** The text of each Thread's passage, read afresh from the shared document as an editor opening the Page reads it. */
function passageTexts(doc: Y.Doc, ...passages: { anchor: { start: string; end: string }; quote: string }[]) {
  const type = doc.getXmlFragment('default')
  const { doc: pm, meta } = initProseMirrorDoc(type, schema)
  const sync = new Plugin({ key: ySyncPluginKey, state: { init: () => ({ doc, type, binding: { mapping: meta.mapping } }), apply: (_tr, value) => value } })
  const state = EditorState.create({ doc: pm, plugins: [sync, commentPassagesPlugin()] })
  const highlighted = state.apply(showPassages(state, passages.map((passage, index) => ({ threadId: `t${index}`, ...passage }))))
  return placedPassages(highlighted).map(({ from, to }) => highlighted.doc.textBetween(from, to))
}

/** Looks for this in the shared editor. */
function search(page: ReturnType<typeof sharedEditor>, search: Search) {
  page.editor.dispatch(setSearch(page.editor.state, search))
}

/** The Page's text as it stands in the shared document, one line a block. */
const shared = (page: ReturnType<typeof sharedEditor>) =>
  page.type
    .toArray()
    .map(block => (block as Y.XmlElement).toArray().join(''))
    .join('\n')

test('a commented passage around a replaced word keeps to its text in the shared document', () => {
  const page = sharedEditor(paragraph(text('Deploy the build on Monday.')))
  // "the build on Monday" runs from 8 to 27.
  const passage = passageBetween(page.editor.state, 8, 27)!
  search(page, plain('build'))
  replaceAll(page.editor, 'release')
  expect(shared(page)).toBe('Deploy the release on Monday.')
  expect(passageTexts(page.doc, passage)).toEqual(['the release on Monday'])
})

test('a commented passage keeps its edges when only the middle of a word changes', () => {
  const page = sharedEditor(paragraph(text('colour of the sky')))
  // "colour" runs from 1 to 7.
  const passage = passageBetween(page.editor.state, 1, 7)!
  search(page, plain('colour'))
  replaceAll(page.editor, 'color')
  expect(passageTexts(page.doc, passage)).toEqual(['color'])
})

// In the tests below the quote of each passage stands again in another
// paragraph, so a passage whose positions were lost would not be found by it.

test('Replace all keeps a commented passage between two matches in one paragraph on its text', () => {
  const page = sharedEditor(paragraph(text('alpha X beta X gamma')), paragraph(text('beta')))
  // "beta" runs from 9 to 13.
  const passage = passageBetween(page.editor.state, 9, 13)!
  search(page, plain('X', { matchCase: true }))
  replaceAll(page.editor, 'YY')
  expect(shared(page)).toBe('alpha YY beta YY gamma\nbeta')
  expect(passageTexts(page.doc, passage)).toEqual(['beta'])
})

test('Replace all with something shorter keeps a passage between two matches on its text', () => {
  const page = sharedEditor(paragraph(text('alpha XX beta XX gamma')), paragraph(text('beta')))
  // "beta" runs from 10 to 14.
  const passage = passageBetween(page.editor.state, 10, 14)!
  search(page, plain('XX', { matchCase: true }))
  replaceAll(page.editor, 'Y')
  expect(shared(page)).toBe('alpha Y beta Y gamma\nbeta')
  expect(passageTexts(page.doc, passage)).toEqual(['beta'])
})

test('Replace all with nothing keeps a passage between two matches on its text', () => {
  const page = sharedEditor(paragraph(text('alpha X beta X gamma')), paragraph(text('beta')))
  const passage = passageBetween(page.editor.state, 9, 13)!
  search(page, plain('X', { matchCase: true }))
  replaceAll(page.editor, '')
  expect(shared(page)).toBe('alpha  beta  gamma\nbeta')
  expect(passageTexts(page.doc, passage)).toEqual(['beta'])
})

test('Replace all keeps passages in both gaps between three matches on their text', () => {
  const page = sharedEditor(paragraph(text('alpha X beta X gamma X delta')), paragraph(text('beta gamma')))
  // "beta" runs from 9 to 13, "gamma" from 16 to 21.
  const beta = passageBetween(page.editor.state, 9, 13)!
  const gamma = passageBetween(page.editor.state, 16, 21)!
  search(page, plain('X', { matchCase: true }))
  replaceAll(page.editor, 'YY')
  expect(shared(page)).toBe('alpha YY beta YY gamma YY delta\nbeta gamma')
  expect(passageTexts(page.doc, beta, gamma)).toEqual(['beta', 'gamma'])
})

test('Replace all keeps passages on their text in several paragraphs with several matches each', () => {
  const page = sharedEditor(paragraph(text('a X b X c')), paragraph(text('X d X e X')), paragraph(text('b d')))
  // "b" runs from 5 to 6; "d" from 14 to 15.
  const b = passageBetween(page.editor.state, 5, 6)!
  const d = passageBetween(page.editor.state, 14, 15)!
  search(page, plain('X', { matchCase: true }))
  replaceAll(page.editor, 'YYY')
  expect(shared(page)).toBe('a YYY b YYY c\nYYY d YYY e YYY\nb d')
  expect(passageTexts(page.doc, b, d)).toEqual(['b', 'd'])
})

test('Replace on the second match keeps a passage between it and the first on its text', () => {
  const page = sharedEditor(paragraph(text('alpha X beta X gamma')), paragraph(text('beta')))
  const passage = passageBetween(page.editor.state, 9, 13)!
  search(page, plain('X', { matchCase: true }))
  page.editor.dispatch(stepMatch(page.editor.state, 1))
  page.editor.dispatch(replaceCurrent(page.editor.state, 'YY')!)
  expect(shared(page)).toBe('alpha X beta YY gamma\nbeta')
  expect(passageTexts(page.doc, passage)).toEqual(['beta'])
})

test('one undo takes back a whole Replace all, and the passage stays on its text', () => {
  const page = sharedEditor(paragraph(text('alpha X beta X gamma')), paragraph(text('beta')))
  const passage = passageBetween(page.editor.state, 9, 13)!
  const undo = new Y.UndoManager(page.type, { trackedOrigins: new Set([ySyncPluginKey]) })
  search(page, plain('X', { matchCase: true }))
  // As the find bar makes a replacement one step to undo.
  undo.stopCapturing()
  replaceAll(page.editor, 'YY')
  undo.stopCapturing()
  undo.undo()
  expect(shared(page)).toBe('alpha X beta X gamma\nbeta')
  expect(passageTexts(page.doc, passage)).toEqual(['beta'])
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
