import { getSchema } from '@tiptap/core'
import { EditorState, TextSelection } from '@tiptap/pm/state'
import { expect, test, vi } from 'vitest'
import { contentExtensions } from './extensions'
import { findMatches, findPlugin, findShortcut, found, replaceAll, replaceCurrent, search, selectCurrent, step, type Search } from './find'

// A Page link in the schema is followed through the router, which reads the
// address bar as it loads; these tests never follow one.
vi.mock('./router.svelte', () => ({ router: {} }))

const schema = getSchema(contentExtensions())
const text = (words: string, ...marks: object[]) => ({ type: 'text', text: words, ...(marks.length ? { marks } : {}) })
const paragraph = (...content: object[]) => ({ type: 'paragraph', content })
const docOf = (...content: object[]) => schema.nodeFromJSON({ type: 'doc', content })

const plainly: Search = { query: '', matchCase: false, wholeWord: false }

/** The text each match covers. */
function matched(doc: ReturnType<typeof docOf>, wanted: Partial<Search>) {
  return findMatches(doc, { ...plainly, ...wanted }).map(({ from, to }) => doc.textBetween(from, to))
}

/** An editor's state of this content with a search running, the cursor at the start. */
function searching(doc: ReturnType<typeof docOf>, wanted: Partial<Search>) {
  const state = EditorState.create({ doc, plugins: [findPlugin()] })
  return state.apply(search(state, { ...plainly, ...wanted }))
}

/** The text of each block, as a reader sees the content. */
const blocks = (state: EditorState) => {
  const lines: string[] = []
  state.doc.descendants(node => {
    if (!node.isTextblock) return true
    lines.push(node.textContent)
    return false
  })
  return lines
}

test('a match is found wherever its text stands, and only where it stands as typed when case matters', () => {
  const doc = docOf(paragraph(text('Deploy on Monday. monday is fine, MONDAY too.')))
  expect(matched(doc, { query: 'monday' })).toEqual(['Monday', 'monday', 'MONDAY'])
  expect(matched(doc, { query: 'Monday', matchCase: true })).toEqual(['Monday'])
  // "Deploy on " starts at 1: "Monday" runs from 11 to 17.
  expect(findMatches(doc, { ...plainly, query: 'Monday', matchCase: true })).toEqual([{ from: 11, to: 17 }])
  expect(matched(doc, { query: '' })).toEqual([])
})

test('a whole word does not match inside a longer word', () => {
  const doc = docOf(paragraph(text('cat, cats, concat, Cat_1, (cat) and café-cat.')))
  expect(matched(doc, { query: 'cat' })).toHaveLength(6)
  expect(matched(doc, { query: 'cat', wholeWord: true })).toEqual(['cat', 'cat', 'cat'])
  expect(matched(doc, { query: 'caf', wholeWord: true })).toEqual([])
})

test('matches do not overlap', () => {
  expect(matched(docOf(paragraph(text('aaaaa'))), { query: 'aa' })).toEqual(['aa', 'aa'])
})

test('text is found across marks, in code blocks, table cells, Callouts and list items', () => {
  const doc = docOf(
    paragraph(text('Ship '), text('to', { type: 'bold' }), text('day', { type: 'link', attrs: { href: 'https://today.example' } })),
    { type: 'codeBlock', content: [text('let today = 1')] },
    { type: 'table', content: [{ type: 'tableRow', content: [{ type: 'tableCell', content: [paragraph(text('Due today'))] }] }] },
    { type: 'callout', attrs: { kind: 'note' }, content: [paragraph(text('Today only'))] },
    { type: 'bulletList', content: [{ type: 'listItem', content: [paragraph(text('Plan for today'))] }] },
  )
  expect(matched(doc, { query: 'today' })).toEqual(['today', 'today', 'today', 'Today', 'today'])
})

test('where a link leads, Page links, Mentions, Statuses and directives are not searched', () => {
  const doc = docOf(
    paragraph(
      text('Read', { type: 'link', attrs: { href: 'https://plan.example' } }),
      text(' '),
      { type: 'pageLink', attrs: { id: 'p1', title: 'plan' } },
      text(' '),
      { type: 'mention', attrs: { id: 'u1', label: 'plan' } },
      text(' '),
      { type: 'status', attrs: { text: 'plan', color: 'green' } },
      text(' '),
      { type: 'unknownDirective', attrs: { source: ':plan' } },
      text(' the plan'),
    ),
  )
  expect(matched(doc, { query: 'plan' })).toEqual(['plan'])
})

test('a match runs neither from one block into the next nor across an element in running text', () => {
  const doc = docOf(
    paragraph(text('Mon')),
    paragraph(text('day')),
    paragraph(text('Mon'), { type: 'mention', attrs: { id: 'u1', label: 'x' } }, text('day')),
    paragraph(text('Mon'), { type: 'hardBreak' }, text('day')),
  )
  expect(matched(doc, { query: 'Monday' })).toEqual([])
  expect(matched(doc, { query: 'day' })).toEqual(['day', 'day', 'day'])
})

test('with the cursor at the start the first match is current, and stepping wraps round at either end', () => {
  const doc = docOf(paragraph(text('one two one two one')))
  let state = searching(doc, { query: 'one' })
  expect(found(state).matches).toHaveLength(3)
  expect(found(state).current).toBe(0)
  state = state.apply(step(state, 1))
  state = state.apply(step(state, 1))
  expect(found(state).current).toBe(2)
  state = state.apply(step(state, 1))
  expect(found(state).current).toBe(0)
  state = state.apply(step(state, -1))
  expect(found(state).current).toBe(2)
})

test('a new search starts at the cursor', () => {
  const doc = docOf(paragraph(text('one two one two one')))
  // "one two " runs from 1 to 9: the cursor stands before the second "one".
  const placed = EditorState.create({ doc, plugins: [findPlugin()], selection: TextSelection.create(doc, 9) })
  const state = placed.apply(search(placed, { ...plainly, query: 'one' }))
  expect(found(state).current).toBe(1)
})

test('highlights follow edits: a match typed in shows, one changed away goes', () => {
  let state = searching(docOf(paragraph(text('Deploy on Monday.'))), { query: 'Monday' })
  expect(found(state).matches).toEqual([{ from: 11, to: 17 }])
  state = state.apply(state.tr.insertText('Monday, ', 1))
  expect(found(state).matches.map(({ from, to }) => state.doc.textBetween(from, to))).toEqual(['Monday', 'Monday'])
  state = state.apply(state.tr.delete(1, 4))
  expect(state.doc.textContent).toBe('day, Deploy on Monday.')
  expect(found(state).matches).toHaveLength(1)
})

test('the current match keeps its place while text is typed before it', () => {
  let state = searching(docOf(paragraph(text('one two one'))), { query: 'one' })
  state = state.apply(step(state, 1))
  state = state.apply(state.tr.insertText('zero ', 1))
  expect(found(state).current).toBe(1)
})

test('replacing the current match changes only it, and the next one becomes current', () => {
  let state = searching(docOf(paragraph(text('cat and cat and cat'))), { query: 'cat' })
  state = state.apply(step(state, 1))
  state = state.apply(replaceCurrent(state, 'dog')!)
  expect(state.doc.textContent).toBe('cat and dog and cat')
  expect(found(state).matches).toHaveLength(2)
  expect(state.doc.textBetween(found(state).matches[found(state).current].from, found(state).matches[found(state).current].to)).toBe('cat')
  expect(found(state).matches[found(state).current].from).toBe(17)
})

test('a replacement that holds the search again moves on rather than matching itself', () => {
  let state = searching(docOf(paragraph(text('cat cat'))), { query: 'cat' })
  state = state.apply(replaceCurrent(state, 'cats')!)
  expect(state.doc.textContent).toBe('cats cat')
  state = state.apply(replaceCurrent(state, 'cats')!)
  expect(state.doc.textContent).toBe('cats cats')
})

test('replace all changes every match in one transaction, and finds none of the search after', () => {
  const state = searching(
    docOf(paragraph(text('Ship on Friday.')), { type: 'codeBlock', content: [text('deploy("friday")')] }, paragraph(text('FRIDAY!'))),
    { query: 'friday' },
  )
  const tr = replaceAll(state, 'Monday')!
  const after = state.apply(tr)
  expect(blocks(after)).toEqual(['Ship on Monday.', 'deploy("Monday")', 'Monday!'])
  expect(found(after).matches).toEqual([])
  expect(replaceAll(after, 'Monday')).toBeNull()
  expect(replaceCurrent(after, 'Monday')).toBeNull()
})

test('a replacement takes the marks of the first character it replaces', () => {
  const state = searching(docOf(paragraph(text('Due '), text('Friday', { type: 'bold' }), text('.'))), { query: 'friday' })
  const after = state.apply(replaceAll(state, 'next week')!)
  const json = after.doc.toJSON()
  expect(json.content[0].content).toEqual([text('Due '), text('next week', { type: 'bold' }), text('.')])
})

test('a replacement is written as plain text on one line', () => {
  const state = searching(docOf(paragraph(text('a TODO b'))), { query: 'TODO' })
  const after = state.apply(replaceAll(state, '**done**\n# now')!)
  expect(blocks(after)).toEqual(['a **done** # now b'])
  expect(after.doc.childCount).toBe(1)
  expect(after.doc.firstChild!.content.childCount).toBe(1)
})

test('replacing changes only the characters that differ, so text around them is left in place', () => {
  // "The " starts at 1, "colour" at 5: to make it "color" only the "u" goes, from 9 to 10.
  const state = searching(docOf(paragraph(text('The colour.'))), { query: 'colour' })
  const tr = replaceCurrent(state, 'color')!
  expect(tr.steps).toHaveLength(1)
  expect(tr.mapping.map(5, -1)).toBe(5)
  expect(tr.mapping.map(9, -1)).toBe(9)
  expect(tr.mapping.map(10, 1)).toBe(9)
  expect(tr.mapping.map(11, 1)).toBe(10)
  expect(tr.doc.textContent).toBe('The color.')
  // A replacement with nothing in common replaces the match whole.
  expect(state.apply(replaceCurrent(state, 'hue')!).doc.textContent).toBe('The hue.')
  // An empty one deletes it.
  expect(state.apply(replaceCurrent(state, '')!).doc.textContent).toBe('The .')
})

test('a search the editor is done with leaves the current match selected', () => {
  let state = searching(docOf(paragraph(text('one two one'))), { query: 'one' })
  state = state.apply(step(state, 1))
  state = state.apply(selectCurrent(state)!)
  expect([state.selection.from, state.selection.to]).toEqual([9, 12])
  state = state.apply(search(state, plainly))
  expect(found(state).matches).toEqual([])
  expect(selectCurrent(state)).toBeNull()
})

test('the shortcuts: ⌘F and ⌘⌥F on a Mac, Ctrl+F and Ctrl+H elsewhere', () => {
  const press = (key: string, modifiers: Partial<KeyboardEvent> = {}) => ({
    key,
    code: `Key${key.toUpperCase()}`,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    ...modifiers,
  })
  expect(findShortcut(press('f', { metaKey: true }), true)).toBe('find')
  expect(findShortcut({ ...press('ƒ', { metaKey: true, altKey: true }), code: 'KeyF' }, true)).toBe('replace')
  expect(findShortcut(press('h', { metaKey: true }), true)).toBeNull()
  expect(findShortcut(press('f', { ctrlKey: true }), true)).toBeNull()
  expect(findShortcut(press('f', { ctrlKey: true }), false)).toBe('find')
  expect(findShortcut(press('F', { ctrlKey: true }), false)).toBe('find')
  expect(findShortcut(press('h', { ctrlKey: true }), false)).toBe('replace')
  expect(findShortcut(press('f', { ctrlKey: true, shiftKey: true }), false)).toBeNull()
  expect(findShortcut(press('f', { ctrlKey: true, altKey: true }), false)).toBeNull()
  expect(findShortcut(press('f'), false)).toBeNull()
})
