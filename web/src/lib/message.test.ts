import { describe, expect, it } from 'vitest'
import { formatMessage, placeholders } from './message'

describe('a catalogue text', () => {
  it('fills in a value', () => {
    expect(formatMessage('Move “{title}”', { title: 'Plans' }, 'en')).toBe('Move “Plans”')
  })

  it('takes the plural form the language uses for the number', () => {
    const en = '{count, plural, one {# Page} other {# Pages}}'
    const de = '{count, plural, one {# Seite} other {# Seiten}}'
    expect(formatMessage(en, { count: 1 }, 'en')).toBe('1 Page')
    expect(formatMessage(en, { count: 2 }, 'en')).toBe('2 Pages')
    expect(formatMessage(de, { count: 1 }, 'de')).toBe('1 Seite')
    expect(formatMessage(de, { count: 2 }, 'de')).toBe('2 Seiten')
  })

  it('prefers an exact number to the plural form', () => {
    const message = '{count, plural, =0 {No Pages} one {# Page} other {# Pages}}'
    expect(formatMessage(message, { count: 0 }, 'en')).toBe('No Pages')
  })

  it('writes numbers as the language does', () => {
    expect(formatMessage('{count, plural, other {# Pages}}', { count: 1234 }, 'en')).toBe('1,234 Pages')
    expect(formatMessage('{count, plural, other {# Seiten}}', { count: 1234 }, 'de')).toBe('1.234 Seiten')
    expect(formatMessage('{size} MB', { size: 1.5 }, 'de')).toBe('1,5 MB')
  })

  it('chooses by a word', () => {
    const message = '{kind, select, folder {Folder “{title}”} other {Page “{title}”}}'
    expect(formatMessage(message, { kind: 'folder', title: 'Plans' }, 'en')).toBe('Folder “Plans”')
    expect(formatMessage(message, { kind: 'page', title: 'Plans' }, 'en')).toBe('Page “Plans”')
  })

  it('keeps an apostrophe, and quotes a brace after one', () => {
    expect(formatMessage("Don't wait", {}, 'en')).toBe("Don't wait")
    expect(formatMessage("Type '{' to start", {}, 'en')).toBe('Type { to start')
  })

  it('names the values it uses', () => {
    expect(placeholders('{name} has {count, plural, one {# Page in {area}} other {# Pages}}')).toEqual(
      new Set(['name', 'count', 'area']),
    )
  })

  it('refuses a text that is not well formed', () => {
    expect(() => placeholders('{count, plural, one {# Page}}')).toThrow()
    expect(() => placeholders('Unclosed {name')).toThrow()
  })
})
