import { beforeEach, expect, test, vi } from 'vitest'

// The router reads and writes the address, which a test has no browser for.
const place = vi.hoisted(() => ({ pathname: '/', search: '', hash: '' }))
const replaceState = vi.hoisted(() =>
  vi.fn((_state: unknown, _title: string, to: string) => {
    const url = new URL(to, 'https://turtle.example')
    Object.assign(place, { pathname: url.pathname, search: url.search, hash: url.hash })
  }),
)
vi.hoisted(() => {
  vi.stubGlobal('location', place)
  vi.stubGlobal('window', { addEventListener() {} })
  vi.stubGlobal('history', { replaceState, pushState() {} })
})

import { router } from './router.svelte'

beforeEach(() => {
  replaceState.mockClear()
  Object.assign(place, { pathname: '/settings/connected-apps', search: '', hash: '' })
})

test('a corrected address keeps its query and fragment', () => {
  Object.assign(place, { search: '?x=1', hash: '#tokens-for-developers' })
  router.replace('/settings/you/ai-and-apps')
  expect(replaceState).toHaveBeenCalledWith(null, '', '/settings/you/ai-and-apps?x=1#tokens-for-developers')
})

test('a moved address leads to the part it names when the old one named none', () => {
  router.replace('/settings/you/ai-and-apps#connected-apps')
  expect(replaceState).toHaveBeenCalledWith(null, '', '/settings/you/ai-and-apps#connected-apps')
})

test('the fragment of the old address wins over the one the new address names', () => {
  place.hash = '#for-developers'
  router.replace('/settings/you/ai-and-apps#connected-apps')
  expect(replaceState).toHaveBeenCalledWith(null, '', '/settings/you/ai-and-apps#for-developers')
})
