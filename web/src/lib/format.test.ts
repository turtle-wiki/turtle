import { afterEach, expect, test, vi } from 'vitest'

// Node reports the platform it runs on; the test is of a computer that is not a Mac.
vi.hoisted(() => vi.stubGlobal('navigator', { platform: 'Linux x86_64' }))
import { shortcut } from './format'
import { chooseBrowserLanguage } from './i18n.svelte'

afterEach(() => chooseBrowserLanguage(null))

test('a shortcut names its keys in the language shown', () => {
  chooseBrowserLanguage('en')
  expect(shortcut('Mod+Shift+Z')).toBe('Ctrl+Shift+Z')
  chooseBrowserLanguage('de')
  expect(shortcut('Mod+Shift+Z')).toBe('Strg+Umschalt+Z')
})
