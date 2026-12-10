import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { navigation } from './navigation.svelte'
import { renameByTitle } from './pageTitle'

const toast = vi.hoisted(() => Object.assign(vi.fn(), { error: vi.fn() }))
vi.mock('svelte-sonner', () => ({ toast }))

const page = { id: 'p1', area: { id: 'a1' } }
const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } })

/** Answers each operation as Turtle would, and keeps what was sent. */
function turtle(answers: Record<string, () => Response>) {
  const fetch = vi.fn(async (address: string, _init: RequestInit) => answers[address.replace('/api/', '')]?.() ?? json(404, {}))
  vi.stubGlobal('fetch', fetch)
  return () => fetch.mock.calls.map(([address, init]) => [address, JSON.parse(init.body as string)])
}

beforeEach(() => toast.error.mockClear())
afterEach(() => {
  vi.unstubAllGlobals()
  navigation.forget()
})

test('an empty title is refused without asking Turtle', async () => {
  const sent = turtle({})
  expect(await renameByTitle(page, 'Deploying', '')).toEqual({ kind: 'empty' })
  expect(await renameByTitle(page, 'Deploying', '   ')).toEqual({ kind: 'empty' })
  expect(sent()).toEqual([])
})

test('a title left as it was, spaces aside, renames nothing', async () => {
  const sent = turtle({})
  expect(await renameByTitle(page, 'Deploying', ' Deploying ')).toEqual({ kind: 'unchanged' })
  expect(sent()).toEqual([])
})

test('a new title is sent trimmed, and the title Turtle kept is the one shown', async () => {
  const sent = turtle({ rename_page: () => json(200, { id: 'p1', kind: 'page', title: 'Deploying to production', role: 'write', own_grants: false, children: [] }) })
  expect(await renameByTitle(page, 'Deploying', '  Deploying to production ')).toEqual({ kind: 'renamed', title: 'Deploying to production' })
  expect(sent()).toEqual([['/api/rename_page', { id: 'p1', title: 'Deploying to production' }]])
})

test('the sidebar shows the new title: the tree of the Area is loaded again', async () => {
  let title = 'Deploying'
  const tree = () => json(200, { entries: [{ id: 'p1', kind: 'page', title, role: 'write', own_grants: false, children: [] }] })
  turtle({
    get_tree: tree,
    rename_page: () => {
      title = 'Rollback'
      return json(200, { id: 'p1', kind: 'page', title, role: 'write', own_grants: false, children: [] })
    },
  })
  await navigation.loadTree('a1')

  await renameByTitle(page, 'Deploying', 'Rollback')

  expect(navigation.tree('a1')?.[0].title).toBe('Rollback')
})

test('a rename Turtle refuses says why and leaves the title as it was', async () => {
  turtle({ rename_page: () => json(403, { error: { kind: 'not_permitted', message: 'Only someone with the Write Role can rename this.' } }) })
  expect(await renameByTitle(page, 'Deploying', 'Rollback')).toEqual({ kind: 'failed' })
  expect(toast.error).toHaveBeenCalledWith('Only someone with the Write Role can rename this.')
})
