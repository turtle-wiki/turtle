import { expect, test } from 'vitest'

// Node gives the machine's languages, such as ["en-US"] or ["de-DE"], never
// just ["en"]: only test-setup.ts does, so this fails on every machine,
// CI too, if vite.config.ts stops running it.
test('the tests run in a browser that speaks English, whatever the machine speaks', () => {
  expect(navigator.languages).toEqual(['en'])
  expect(navigator.language).toBe('en')
})
