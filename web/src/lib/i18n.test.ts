import { afterEach, describe, expect, it, vi } from 'vitest'
import { chooseBrowserLanguage, setAccountLanguage, t } from './i18n.svelte'

// A German catalogue that has translated one text and not yet the others:
// one lacks its key, and one a translation tool left empty.
vi.mock('../i18n/de.json', () => ({ default: { 'common.cancel': 'Abbrechen', 'common.delete': '' } }))

afterEach(() => {
  chooseBrowserLanguage(null)
  setAccountLanguage(null)
})

describe('a text', () => {
  it('is in the language chosen', () => {
    chooseBrowserLanguage('de')
    expect(t('common.cancel')).toBe('Abbrechen')
  })

  it('is in English where the translation lacks its key', () => {
    chooseBrowserLanguage('de')
    expect(t('common.save')).toBe('Save')
  })

  it('is in English where the translation left it empty', () => {
    chooseBrowserLanguage('de')
    expect(t('common.delete')).toBe('Delete')
  })

  it('follows the account’s language before the browser’s choice', () => {
    chooseBrowserLanguage('en')
    setAccountLanguage('de')
    expect(t('common.cancel')).toBe('Abbrechen')
  })

  it('counts in the language’s plural forms', () => {
    expect(t('common.page_count', { count: 1 })).toBe('1 Page')
    expect(t('common.page_count', { count: 2 })).toBe('2 Pages')
  })
})
