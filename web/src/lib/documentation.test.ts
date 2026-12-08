import { expect, test } from 'vitest'
import { SEARCH_DOCUMENTATION } from './documentation'
import { parseAddress } from './routes'

test('the search help links the "Search" Page of the documentation', () => {
  expect(SEARCH_DOCUMENTATION).toBe('https://docs.turtle-wiki.app/p/6591cc00b48c90ab35723c1b32a25627/search')
})

test('the link reaches the Page by its ID, whatever its title becomes', () => {
  const link = new URL(SEARCH_DOCUMENTATION)
  expect(link.origin).toBe('https://docs.turtle-wiki.app')
  expect(parseAddress(link.pathname)).toEqual({ screen: 'page', id: '6591cc00b48c90ab35723c1b32a25627' })
})
