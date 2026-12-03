/*
 * The checks on the catalogues and on the texts of the web app: a
 * translation has only keys English has, with the same values to fill in;
 * every key the code uses exists; and, as far as a tool can tell, no
 * component or module writes a text for people itself instead of taking it
 * from the catalogue.
 */
import { describe, expect, it } from 'vitest'
import { LANGUAGES } from '../lib/language'
import { formatMessage, placeholders } from '../lib/message'
import { textsIn } from './texts'

const catalogues = import.meta.glob<Record<string, string>>('./*.json', { import: 'default', eager: true })

function catalogue(code: string): Record<string, string> {
  return catalogues[`./${code}.json`]
}

const en = catalogue('en')
const translations = LANGUAGES.filter(code => code !== 'en')

/** Every component and module of the web app but tests and generated code, by its path from src. */
const sources = Object.entries(
  import.meta.glob<string>(['../**/*.svelte', '../**/*.ts', '!../**/*.test.ts', '!../**/*.gen.ts'], {
    query: '?raw',
    import: 'default',
    eager: true,
  }),
).map(([path, code]) => ({ path: path.replace('../', ''), code }))

describe('the catalogues', () => {
  it('has a catalogue for every language and none besides', () => {
    const codes = Object.keys(catalogues).map(path => path.replace('./', '').replace('.json', ''))
    expect(codes.sort()).toEqual([...LANGUAGES].sort())
  })

  it('writes every English text so that it can be filled in', () => {
    const broken = Object.entries(en).flatMap(([key, text]) => {
      try {
        placeholders(text)
        return []
      } catch (error) {
        return [`${key}: ${(error as Error).message}`]
      }
    })
    expect(broken).toEqual([])
  })

  for (const code of translations) {
    describe(code, () => {
      const translation = catalogue(code)

      it('has no key that English lacks', () => {
        expect(Object.keys(translation).filter(key => !(key in en))).toEqual([])
      })

      it('fills in the same values as English', () => {
        const differing = Object.entries(translation).flatMap(([key, text]) => {
          if (!(key in en)) return []
          let theirs: Set<string>
          try {
            theirs = placeholders(text)
          } catch (error) {
            return [`${key}: ${(error as Error).message}`]
          }
          const ours = placeholders(en[key])
          const same = theirs.size === ours.size && [...ours].every(name => theirs.has(name))
          return same ? [] : [`${key}: {${[...theirs].join(', ')}} instead of {${[...ours].join(', ')}}`]
        })
        expect(differing).toEqual([])
      })
    })
  }
})

describe('German', () => {
  it('counts Pages as German does', () => {
    const de = catalogue('de')
    expect(formatMessage(de['common.page_count'], { count: 1 }, 'de')).toBe('1 Seite')
    expect(formatMessage(de['common.page_count'], { count: 2 }, 'de')).toBe('2 Seiten')
  })
})

describe('the texts of the web app', () => {
  it('uses only keys the English catalogue has', () => {
    const missing = sources.flatMap(({ path, code }) =>
      [...code.matchAll(/\bt\(\s*'([^'$]+)'/g)]
        .map(match => match[1])
        .filter(key => !(key in en))
        .map(key => `${path}: ${key}`),
    )
    expect(missing).toEqual([])
  })

  it('takes every text a person reads from the catalogue', () => {
    const written = sources.flatMap(({ path, code }) =>
      textsIn(code, path.endsWith('.svelte')).map(text => `${path}: ${text}`),
    )
    expect(written).toEqual([])
  })
})
