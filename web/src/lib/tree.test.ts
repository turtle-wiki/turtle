import { afterEach, expect, test, vi } from 'vitest'
import type { Entry } from './operations.gen'
import { above, createEntry, entryIds, findEntry, foldable, visibleRows } from './tree'

const page = (id: string, children: Entry[] = []): Entry => ({ id, kind: 'page', title: id, role: 'write', own_grants: false, children })
const folder = (id: string, children: Entry[] = []): Entry => ({ id, kind: 'folder', title: id, role: 'write', own_grants: false, children })

// Runbooks
//   Deploying
//     Rollback
//   Empty
// Glossary
const tree = [folder('runbooks', [page('deploying', [page('rollback')]), folder('empty')]), page('glossary')]

const shown = (unfolded: string[]) =>
  visibleRows(tree, new Set(unfolded)).map(row => `${row.depth} ${row.entry.id}${row.entry.children.length > 0 && !row.open ? ' (folded)' : ''}`)

test('with nothing unfolded, only the top of the Area shows, folded', () => {
  expect(shown([])).toEqual(['0 runbooks (folded)', '0 glossary'])
})

test('with everything unfolded, every Entry is a row, indented by how deep it sits', () => {
  expect(shown(['runbooks', 'deploying'])).toEqual(['0 runbooks', '1 deploying', '2 rollback', '1 empty', '0 glossary'])
})

test('unfolding an Entry shows what is beneath it, still folded unless it was unfolded too', () => {
  expect(shown(['runbooks'])).toEqual(['0 runbooks', '1 deploying (folded)', '1 empty', '0 glossary'])
})

test('what is unfolded beneath a folded Entry stays hidden until that is unfolded', () => {
  expect(shown(['deploying'])).toEqual(['0 runbooks (folded)', '0 glossary'])
})

test('only Entries with something beneath them can fold', () => {
  expect(foldable(tree)).toEqual(['runbooks', 'deploying'])
})

test('every Entry of a tree is named, at any depth', () => {
  expect(entryIds(tree)).toEqual(['runbooks', 'deploying', 'rollback', 'empty', 'glossary'])
})

test('the Entries above one are named from the top down', () => {
  expect(above(tree, 'rollback')).toEqual(['runbooks', 'deploying'])
  expect(above(tree, 'glossary')).toEqual([])
})

test('an Entry that is not in the tree has nothing above it', () => {
  expect(above(tree, 'elsewhere')).toEqual([])
})

test('an Entry is found wherever it sits in the tree', () => {
  expect(findEntry(tree, 'rollback')?.title).toBe('rollback')
  expect(findEntry(tree, 'elsewhere')).toBeUndefined()
})

afterEach(() => vi.unstubAllGlobals())

test('a new Page starts from the Template chosen, and a Folder never sends one', async () => {
  const fetch = vi.fn(async (_address: string, _init: RequestInit) => new Response(JSON.stringify({ id: 'n1' }), { status: 200, headers: { 'content-type': 'application/json' } }))
  vi.stubGlobal('fetch', fetch)

  await createEntry('page', { area_id: 'a1', title: 'Outage', template_id: 't1' })
  await createEntry('folder', { area_id: 'a1', title: 'Outages', template_id: 't1' })
  await createEntry('page', { area_id: 'a1', title: 'Empty' })

  const sent = fetch.mock.calls.map(([address, init]) => [address, JSON.parse(init.body as string)])
  expect(sent).toEqual([
    ['/api/create_page', { area_id: 'a1', title: 'Outage', template_id: 't1' }],
    ['/api/create_folder', { area_id: 'a1', title: 'Outages' }],
    ['/api/create_page', { area_id: 'a1', title: 'Empty' }],
  ])
})
