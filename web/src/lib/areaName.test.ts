import { afterEach, expect, test } from 'vitest'
import { areaName } from './areaName'
import { chooseBrowserLanguage } from './i18n.svelte'

afterEach(() => chooseBrowserLanguage(null))

test('a Personal Area is named in the language shown, any other Area as it was named', () => {
  chooseBrowserLanguage('de')
  expect(areaName({ name: 'Personal', personal: true })).toBe('Persönlich')
  expect(areaName({ name: 'Personal', personal: false })).toBe('Personal')
  expect(areaName({ name: 'Handbook' })).toBe('Handbook')
  chooseBrowserLanguage('en')
  expect(areaName({ name: 'Personal', personal: true })).toBe('Personal')
})
