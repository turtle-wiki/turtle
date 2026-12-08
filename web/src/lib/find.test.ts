import { getSchema } from '@tiptap/core'
import { Slice } from '@tiptap/pm/model'
import { EditorState, Plugin, TextSelection, type Transaction } from '@tiptap/pm/state'
import { initProseMirrorDoc, prosemirrorJSONToYXmlFragment, relativePositionToAbsolutePosition, updateYFragment, ySyncPluginKey } from '@tiptap/y-tiptap'
import { expect, test, vi } from 'vitest'
import * as Y from 'yjs'
import { contentExtensions } from './extensions'
import { asksForFind, findPlugin, found, replaceAll, replaceCurrent, setSearch, startAtSelection, stepMatch, closeSearch, type Search } from './find'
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

/** The state after Replace all, through a stand-in for the editor's view. */
function allReplaced(state: EditorState, replacement: string) {
  const view = { state, dispatch: (tr: Transaction) => (view.state = view.state.apply(tr)) }
  replaceAll(view, replacement)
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
  const changes: Transaction[] = []
  const view = { state, dispatch: (tr: Transaction) => (changes.push(tr), (view.state = view.state.apply(tr))) }
  expect(replaceAll(view, 'dog')).toBe(true)
  // One change for each match a paragraph holds, at most: the first paragraph holds two.
  expect(changes).toHaveLength(2)
  state = view.state
  expect(content(state)).toBe('dog and dog\na dog')
  expect(found(state).matches).toEqual([])
})

test('Replace all finds its matches after another plugin changed the Page along with a replacement', () => {
  // Writes a mark at the start of the Page whenever it changes, as a plugin may.
  const marking = new Plugin({
    appendTransaction: (trs, _old, state) => (trs.some(tr => tr.docChanged) ? state.tr.insertText('!', 1) : null),
  })
  const start = EditorState.create({ doc: docOf(paragraph(text('a X b X c'))), plugins: [findPlugin(), marking] })
  const state = allReplaced(searched(start, plain('X')), 'YY')
  expect(content(state)).toBe('!!a YY b YY c')
})

test('nothing is replaced while nothing is found', () => {
  const state = searched(stateOf(paragraph(text('one'))), plain('two'))
  expect(replaceCurrent(state, 'x')).toBeNull()
  const view = { state, dispatch: vi.fn() }
  expect(replaceAll(view, 'x')).toBe(false)
  expect(view.dispatch).not.toHaveBeenCalled()
})

test('the replacement takes the marks of the first character of the match', () => {
  let state = searched(stateOf(paragraph(text('a '), text('Bold', { type: 'bold' }), text('Plain'))), plain('boldplain'))
  state = allReplaced(state, 'Strong')
  expect(state.doc.toJSON().content[0].content).toEqual([text('a '), text('Strong', { type: 'bold' })])
})

test('a replacement is plain text, so it makes nothing Markdown would read otherwise', () => {
  let state = searched(stateOf(paragraph(text('x'))), plain('x'))
  state = allReplaced(state, '**not bold** [no](link)')
  expect(state.doc.toJSON().content[0].content).toEqual([text('**not bold** [no](link)')])
})

test('a replacement with nothing deletes the match', () => {
  let state = searched(stateOf(paragraph(text('a, b'))), plain(','))
  state = allReplaced(state, '')
  expect(content(state)).toBe('a b')
})

/** A Page in its shared document, with the editor's state built from it, as `passages.test.ts` does. */
function sharedEditor(...content: object[]) {
  const doc = new Y.Doc()
  const type = doc.getXmlFragment('default')
  prosemirrorJSONToYXmlFragment(schema, { type: 'doc', content }, type)
  const { doc: pm, meta } = initProseMirrorDoc(type, schema)
  const sync = new Plugin({ key: ySyncPluginKey, state: { init: () => ({ doc, type, binding: { mapping: meta.mapping } }), apply: (_tr, value) => value } })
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
  state = allReplaced(state, 'release')
  page.write(state)
  expect(page.type.toString()).toContain('Deploy the release on Monday.')
  expect(passageText(page.doc, passage)).toEqual(['the release on Monday'])
})

/**
 * The text between a passage's two positions in the shared document, read
 * afresh: without the search for its quote that places a passage whose
 * positions no longer hold it.
 */
function anchoredText(doc: Y.Doc, passage: { anchor: { start: string; end: string } }) {
  const type = doc.getXmlFragment('default')
  const { doc: pm, meta } = initProseMirrorDoc(type, schema)
  const [from, to] = [passage.anchor.start, passage.anchor.end].map(edge => relativePositionToAbsolutePosition(doc, type, decode(edge)!, meta.mapping))
  return from === null || to === null || from > to ? null : pm.textBetween(from, to)
}

/** Stands in for the editor's view: each change is written into the shared document as the editor's binding writes it. */
function sharedView(page: ReturnType<typeof sharedEditor>, state: EditorState) {
  const view = {
    state,
    dispatch(tr: Transaction) {
      view.state = view.state.apply(tr)
      page.doc.transact(() => page.write(view.state), ySyncPluginKey)
    },
  }
  return view
}

/** Replaces every match of the query in a Page with one Thread on each of the passages given, and reads back what each passage covers. */
function replacedAround(words: string, passages: [number, number][], query: string, replacement: string) {
  const page = sharedEditor(paragraph(text(words)))
  const threads = passages.map(([from, to]) => passageBetween(page.state, from, to)!)
  const view = sharedView(page, searched(page.state, plain(query)))
  expect(replaceAll(view, replacement)).toBe(true)
  return { content: content(view.state), passages: threads.map(thread => anchoredText(page.doc, thread)) }
}

test('a commented passage between two matches in one paragraph keeps to its text when all are replaced', () => {
  // "beta" runs from 9 to 13.
  expect(replacedAround('alpha X beta X gamma', [[9, 13]], 'X', 'YY')).toEqual({ content: 'alpha YY beta YY gamma', passages: ['beta'] })
})

test('a commented passage between two matches keeps to its text when the replacement is shorter', () => {
  // "beta" runs from 10 to 14.
  expect(replacedAround('alpha XX beta XX gamma', [[10, 14]], 'XX', 'Y')).toEqual({ content: 'alpha Y beta Y gamma', passages: ['beta'] })
})

test('a commented passage between two matches keeps to its text when the matches are deleted', () => {
  expect(replacedAround('alpha X beta X gamma', [[9, 13]], 'X', '')).toEqual({ content: 'alpha  beta  gamma', passages: ['beta'] })
})

test('commented passages in both gaps between three matches keep to their text', () => {
  // "two" runs from 7 to 10, "three" from 13 to 18.
  expect(replacedAround('one X two X three X four', [[7, 10], [13, 18]], 'X', 'YY')).toEqual({
    content: 'one YY two YY three YY four',
    passages: ['two', 'three'],
  })
})

test('commented passages keep to their text when several paragraphs hold several matches each', () => {
  const page = sharedEditor(paragraph(text('a X b X c')), paragraph(text('d X e X f X g')))
  // "b" stands at 5, "e" at 16 and "f" at 20.
  const threads = [passageBetween(page.state, 5, 6)!, passageBetween(page.state, 16, 17)!, passageBetween(page.state, 20, 21)!]
  const view = sharedView(page, searched(page.state, plain('X')))
  replaceAll(view, 'ZZZ')
  expect(content(view.state)).toBe('a ZZZ b ZZZ c\nd ZZZ e ZZZ f ZZZ g')
  expect(threads.map(thread => anchoredText(page.doc, thread))).toEqual(['b', 'e', 'f'])
})

test('Replace on the second match of a paragraph leaves a commented passage before it in place', () => {
  const page = sharedEditor(paragraph(text('alpha X beta X gamma')))
  const thread = passageBetween(page.state, 9, 13)!
  let state = searched(page.state, plain('X'))
  state = state.apply(stepMatch(state, 1))
  const view = sharedView(page, state)
  view.dispatch(replaceCurrent(view.state, 'YY')!)
  expect(content(view.state)).toBe('alpha X beta YY gamma')
  expect(anchoredText(page.doc, thread)).toBe('beta')
})

test('Replace all is one step to undo in the shared document, and undoing it brings back the passage', () => {
  const page = sharedEditor(paragraph(text('alpha X beta X gamma')))
  const thread = passageBetween(page.state, 9, 13)!
  const undo = new Y.UndoManager(page.type, { trackedOrigins: new Set([ySyncPluginKey]) })
  const updates: Uint8Array[] = []
  page.doc.on('update', (update: Uint8Array) => updates.push(update))
  replaceAll(sharedView(page, searched(page.state, plain('X'))), 'YY')
  // Others receive it as one change.
  expect(updates).toHaveLength(1)
  expect(undo.undoStack).toHaveLength(1)
  undo.undo()
  expect(page.type.toString()).toContain('alpha X beta X gamma')
  expect(anchoredText(page.doc, thread)).toBe('beta')
})

test('a commented passage keeps its edges when only the middle of a word changes', () => {
  const page = sharedEditor(paragraph(text('colour of the sky')))
  // "colour" runs from 1 to 7.
  const passage = passageBetween(page.state, 1, 7)!
  let state = searched(page.state, plain('colour'))
  state = allReplaced(state, 'color')
  page.write(state)
  expect(passageText(page.doc, passage)).toEqual(['color'])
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
  expect(asksForFind(key('f', 'KeyF', { ctrlKey: true }), false, true)).toBe('find')
  expect(asksForFind(key('h', 'KeyH', { ctrlKey: true }), false, true)).toBe('replace')
  expect(asksForFind(key('f', 'KeyF', { metaKey: true }), false, true)).toBeNull()
  expect(asksForFind(key('F', 'KeyF', { ctrlKey: true, shiftKey: true }), false, true)).toBeNull()
  expect(asksForFind(key('f', 'KeyF'), false, true)).toBeNull()
  expect(asksForFind(key('g', 'KeyG', { ctrlKey: true }), false, true)).toBeNull()
})

test('⌘F finds and ⌘⌥F replaces on a Mac, whatever letter Alt makes of the key', () => {
  expect(asksForFind(key('f', 'KeyF', { metaKey: true }), true, true)).toBe('find')
  expect(asksForFind(key('ƒ', 'KeyF', { metaKey: true, altKey: true }), true, true)).toBe('replace')
  expect(asksForFind(key('f', 'KeyF', { ctrlKey: true }), true, true)).toBeNull()
  // Ctrl+H on a Mac deletes a character backwards in text.
  expect(asksForFind(key('h', 'KeyH', { ctrlKey: true }), true, true)).toBeNull()
})

test('someone who can only read the Page finds with the same keys, and the keys for replacing stay the browser’s', () => {
  expect(asksForFind(key('f', 'KeyF', { ctrlKey: true }), false, false)).toBe('find')
  expect(asksForFind(key('h', 'KeyH', { ctrlKey: true }), false, false)).toBeNull()
  expect(asksForFind(key('f', 'KeyF', { metaKey: true }), true, false)).toBe('find')
  expect(asksForFind(key('ƒ', 'KeyF', { metaKey: true, altKey: true }), true, false)).toBeNull()
})

test('finding, stepping through the matches and closing change nothing in the Page, so someone who can only read can do it', () => {
  const state = stateOf(paragraph(text('Restart the service, then restart the queue.')))
  const steps = [
    (state: EditorState) => setSearch(state, plain('restart')),
    (state: EditorState) => stepMatch(state, 1),
    (state: EditorState) => stepMatch(state, -1),
    (state: EditorState) => startAtSelection(state),
    (state: EditorState) => closeSearch(state),
  ]
  let now = state
  const counted: number[] = []
  for (const step of steps) {
    const tr = step(now)
    expect(tr.docChanged).toBe(false)
    now = now.apply(tr)
    counted.push(found(now).matches.length)
  }
  expect(counted).toEqual([2, 2, 2, 2, 0])
  expect(now.doc.eq(state.doc)).toBe(true)
})
