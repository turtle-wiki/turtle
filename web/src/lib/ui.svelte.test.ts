import { afterEach, beforeEach, expect, test, vi } from 'vitest'

function fakeStorage(stored: Record<string, string> = {}) {
  const storage = new Map(Object.entries(stored))
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => void storage.set(key, value),
    removeItem: (key: string) => void storage.delete(key),
    get length() {
      return storage.size
    },
    key: (index: number) => [...storage.keys()][index] ?? null,
  })
  return storage
}

/** A fresh copy of the module, as after a reload. */
const load = async () => (await import('./ui.svelte')).folding

beforeEach(() => vi.resetModules())
afterEach(() => vi.unstubAllGlobals())

test('an Area nobody has touched has everything folded', async () => {
  fakeStorage()
  const folding = await load()
  expect([...folding.unfolded('a1')]).toEqual([])
})

test('what is unfolded in an Area is there again after a reload, and only in that Area', async () => {
  const storage = fakeStorage()
  const before = await load()
  before.unfold('a1', ['runbooks', 'deploying'])
  before.toggle('a1', 'deploying')
  before.toggle('a2', 'glossary')

  vi.resetModules()
  const after = await load()
  expect([...after.unfolded('a1')]).toEqual(['runbooks'])
  expect([...after.unfolded('a2')]).toEqual(['glossary'])
  expect(JSON.parse(storage.get('turtle.unfolded.a1')!)).toEqual(['runbooks'])
})

test('folding everything leaves nothing kept for the Area', async () => {
  const storage = fakeStorage({ 'turtle.unfolded.a1': '["runbooks","deploying"]' })
  const folding = await load()
  folding.fold('a1', ['runbooks', 'deploying'])
  expect([...folding.unfolded('a1')]).toEqual([])
  expect(storage.has('turtle.unfolded.a1')).toBe(false)
})

test('Entries that can no longer fold are dropped from what is kept', async () => {
  const storage = fakeStorage({ 'turtle.unfolded.a1': '["runbooks","deleted"]' })
  const folding = await load()
  folding.keepOnly('a1', ['runbooks', 'deploying'])
  expect([...folding.unfolded('a1')]).toEqual(['runbooks'])
  expect(JSON.parse(storage.get('turtle.unfolded.a1')!)).toEqual(['runbooks'])
})

test('what is kept but unreadable counts as nothing unfolded', async () => {
  fakeStorage({ 'turtle.unfolded.a1': 'not json', 'turtle.unfolded.a2': '{"a":1}' })
  const folding = await load()
  expect([...folding.unfolded('a1')]).toEqual([])
  expect([...folding.unfolded('a2')]).toEqual([])
})

test('without storage, folding still works while the page is open', async () => {
  vi.stubGlobal('localStorage', {
    getItem: () => {
      throw new Error('blocked')
    },
    setItem: () => {
      throw new Error('blocked')
    },
    removeItem: () => {
      throw new Error('blocked')
    },
    get length(): number {
      throw new Error('blocked')
    },
  })
  const folding = await load()
  folding.unfold('a1', ['runbooks'])
  expect([...folding.unfolded('a1')]).toEqual(['runbooks'])
})
