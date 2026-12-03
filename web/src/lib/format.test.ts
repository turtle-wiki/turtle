import { afterEach, expect, test } from 'vitest'
import { shortcut } from './format'
import { chooseBrowserLanguage } from './i18n.svelte'

afterEach(() => chooseBrowserLanguage(null))

// Off a Mac, which is where the tests run.
test('a shortcut names its keys in the language shown', () => {
  chooseBrowserLanguage('en')
  expect(shortcut('Mod+Shift+Z')).toBe('Ctrl+Shift+Z')
  chooseBrowserLanguage('de')
  expect(shortcut('Mod+Shift+Z')).toBe('Strg+Umschalt+Z')
})
