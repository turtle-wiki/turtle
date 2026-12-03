import { describe, expect, it } from 'vitest'
import { resolveLanguage } from './language'

describe('the language shown', () => {
  it('is the one chosen on the account first', () => {
    expect(resolveLanguage('de', 'en', ['en-US'])).toBe('de')
  })

  it('is the one chosen in this browser when the account follows the browser', () => {
    expect(resolveLanguage(null, 'de', ['en-US'])).toBe('de')
  })

  it('is the first of the browser’s languages that Turtle has', () => {
    expect(resolveLanguage(null, null, ['fr-FR', 'de-AT', 'en'])).toBe('de')
  })

  it('is English when Turtle has none of the browser’s languages', () => {
    expect(resolveLanguage(null, null, ['fr-FR', 'it'])).toBe('en')
  })
})
