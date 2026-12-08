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

/** Replace all in an editor at this state, with each change it makes; null when it makes none. */
function replacedAll(state: EditorState, replacement: string, each: (state: EditorState) => void = () => {}) {
  const editor = {
    state,
    dispatch(tr: Transaction) {
      editor.state = editor.state.apply(tr)
      each(editor.state)
    },
  }
  return replaceAll(editor, replacement) ? editor.state : null
}

test('Replace all changes every match, one a block in each change', () => {
  const state = searched(stateOf(paragraph(text('Cat and cat')), paragraph(text('a cat')), paragraph(text('cat cat cat'))), plain('cat'))
  const changes: string[] = []
  const after = replacedAll(state, 'dog', changed => changes.push(content(changed)))!
  expect(changes).toEqual(['Cat and dog\na dog\ncat cat dog', 'dog and dog\na dog\ncat dog dog', 'dog and dog\na dog\ndog dog dog'])
  expect(content(after)).toBe('dog and dog\na dog\ndog dog dog')
  expect(found(after).matches).toEqual([])
})

test('Replace all with one match a block is one change', () => {
  const state = searched(stateOf(paragraph(text('one cat')), paragraph(text('two cat'))), plain('cat'))
  const changes: string[] = []
  replacedAll(state, 'dog', changed => changes.push(content(changed)))
  expect(changes).toEqual(['one dog\ntwo dog'])
})

test('Replace all with a replacement that holds what is looked for replaces each match once', () => {
  const state = searched(stateOf(paragraph(text('a a a')), paragraph(text('a'))), plain('a'))
  expect(content(replacedAll(state, 'aa')!)).toBe('aa aa aa\naa')
})

test('nothing is replaced while nothing is found', () => {
  const state = searched(stateOf(paragraph(text('one'))), plain('two'))
  expect(replaceCurrent(state, 'x')).toBeNull()
  expect(replacedAll(state, 'x')).toBeNull()
})

test('the replacement takes the marks of the first character of the match', () => {
  let state = searched(stateOf(paragraph(text('a '), text('Bold', { type: 'bold' }), text('Plain'))), plain('boldplain'))
  state = replacedAll(state, 'Strong')!
  expect(state.doc.toJSON().content[0].content).toEqual([text('a '), text('Strong', { type: 'bold' })])
})

test('a replacement is plain text, so it makes nothing Markdown would read otherwise', () => {
  let state = searched(stateOf(paragraph(text('x'))), plain('x'))
  state = replacedAll(state, '**not bold** [no](link)')!
  expect(state.doc.toJSON().content[0].content).toEqual([text('**not bold** [no](link)')])
})

test('a replacement with nothing deletes the match', () => {
  let state = searched(stateOf(paragraph(text('a, b'))), plain(','))
  state = replacedAll(state, '')!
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
  const state = searched(page.state, plain('build'))
  replacedAll(state, 'release', page.write)
  expect(page.type.toString()).toContain('Deploy the release on Monday.')
  expect(passageText(page.doc, passage)).toEqual(['the release on Monday'])
})

test('a commented passage keeps its edges when only the middle of a word changes', () => {
  const page = sharedEditor(paragraph(text('colour of the sky')))
  // "colour" runs from 1 to 7.
  const passage = passageBetween(page.state, 1, 7)!
  const state = searched(page.state, plain('colour'))
  replacedAll(state, 'color', page.write)
  expect(passageText(page.doc, passage)).toEqual(['color'])
})

/** The passage of a word in the shared Page, where it first stands. */
function passageOf(page: ReturnType<typeof sharedEditor>, words: string) {
  let from = -1
  page.state.doc.descendants((node, position) => {
    if (from < 0 && node.isText && node.text!.includes(words)) from = position + node.text!.indexOf(words)
    return from < 0
  })
  return passageBetween(page.state, from, from + words.length)!
}

/** Replace all in the shared Page, each change written into the shared document as the editor's binding writes it. */
function replaceAllShared(page: ReturnType<typeof sharedEditor>, query: string, replacement: string) {
  replacedAll(searched(page.state, plain(query, { matchCase: true })), replacement, page.write)
}

test.each([
  ['a longer replacement', 'YY', 'alpha YY beta YY gamma'],
  ['a shorter replacement', 'Y', 'alpha Y beta Y gamma'],
  ['an empty replacement', '', 'alpha  beta  gamma'],
])('a commented passage between two matches in one paragraph keeps to its text with %s', (_, replacement, after) => {
  // "beta" stands twice, so only the passage's own positions can tell which is meant.
  const page = sharedEditor(paragraph(text('alpha XX beta XX gamma')), paragraph(text('beta')))
  const passage = passageOf(page, 'beta')
  replaceAllShared(page, 'XX', replacement)
  expect(page.type.toString()).toContain(after)
  expect(passageText(page.doc, passage)).toEqual(['beta'])
})

test('commented passages in both gaps between three matches in one paragraph keep to their text', () => {
  const page = sharedEditor(paragraph(text('one X two X three X four')), paragraph(text('five X nine X seven')), paragraph(text('two three nine')))
  const passages = ['two', 'three', 'nine'].map(words => passageOf(page, words))
  replaceAllShared(page, 'X', 'Zed')
  expect(page.type.toString()).toContain('one Zed two Zed three Zed four')
  expect(page.type.toString()).toContain('five Zed nine Zed seven')
  expect(passages.map(passage => passageText(page.doc, passage))).toEqual([['two'], ['three'], ['nine']])
})

test('Replace on the second match only leaves a commented passage before it in place', () => {
  const page = sharedEditor(paragraph(text('alpha X beta X gamma')), paragraph(text('beta')))
  const passage = passageOf(page, 'beta')
  let state = searched(page.state, plain('X'))
  state = state.apply(stepMatch(state, 1))
  state = state.apply(replaceCurrent(state, 'YY')!)
  page.write(state)
  expect(page.type.toString()).toContain('alpha X beta YY gamma')
  expect(passageText(page.doc, passage)).toEqual(['beta'])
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
