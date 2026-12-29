import { afterEach, expect, test } from 'vitest'
// What the import does with Confluence content, written from the importer's own list, which a server test holds the page to.
import page from '../../../docs/confluence-import.md?raw'
import { contentText, needsALook, notExact } from './confluenceCheck'
import { chooseBrowserLanguage } from './i18n.svelte'
import type { Coverage, Found } from './operations.gen'

afterEach(() => chooseBrowserLanguage(null))

function found(name: string, outcome: Found['outcome'], count = 1): Found {
  return { name, outcome, becomes: 'Something.', count, pages: ['Runbook'] }
}

function coverage(extra: Partial<Coverage> = {}): Coverage {
  return {
    space: 'Knowledge Base',
    pages: 86,
    folders: 22,
    attachments: 212,
    exact_pages: 53,
    exact_percent: 97,
    kept_percent: 99,
    elements: [],
    not_imported: [],
    too_large: [],
    attachment_limit_bytes: 25 * 1024 * 1024,
    ...extra,
  }
}

test('what does not come across exactly is told by how it comes across, what is left out first, and what does is not listed', () => {
  const elements = [found('missing attachment', 'left_out'), found('toc macro', 'placeholder', 4), found('panel macro', 'approximate', 14), found('date', 'approximate'), found('paragraph', 'exact', 3323)]

  expect(notExact(coverage({ elements })).map(({ outcome, elements }) => [outcome, elements.map(each => each.name)])).toEqual([
    ['left_out', ['missing attachment']],
    ['placeholder', ['toc macro']],
    ['approximate', ['panel macro', 'date']],
  ])
})

test('what several kinds of content all become is told once, and otherwise with each', () => {
  const elements = [found('toc macro', 'placeholder'), found('jira macro', 'placeholder'), found('date', 'approximate'), { ...found('underline', 'approximate'), becomes: 'Else.' }]

  expect(notExact(coverage({ elements })).map(({ becomes }) => becomes)).toEqual(['Something.', null])
  expect(notExact(coverage({ elements: [found('toc macro', 'placeholder')] }))[0].becomes).toBeNull()
})

test('a space needs no look when all its content comes across exactly and no attachment is too large, whatever stays in Confluence', () => {
  const exact = coverage({ elements: [found('paragraph', 'exact')], not_imported: [{ what: 'Comments', count: 5 }] })

  expect(needsALook(exact)).toBe(false)
  expect(needsALook({ ...exact, too_large: [{ file: 'Deploy/video.mp4', bytes: 1 }] })).toBe(true)
  expect(needsALook({ ...exact, elements: [found('date', 'approximate')] })).toBe(true)
})

test('a macro Turtle does not know is named by its own name in both languages', () => {
  expect(contentText('toc macro')).toBe('toc macro')
  chooseBrowserLanguage('de')
  expect(contentText('toc macro')).toBe('Makro „toc“')
  expect(contentText('A placeholder naming the macro, followed by what it held.')).toBe('Ein Platzhalter mit dem Namen des Makros, gefolgt von dessen Inhalt.')
})

test('what the server says about content is shown as it is where the web app has no words of its own for it', () => {
  chooseBrowserLanguage('de')
  expect(contentText('something new')).toBe('something new')
})

test('everything the import knows, what becomes of it and what is not imported has German words', () => {
  const list = page.split('<!-- what comes across')[1].split('<!-- end of what comes across')[0]
  const rows = [...list.matchAll(/^\| (.+?) \| (.+) \|$/gm)].filter(([, name]) => name !== 'Confluence content' && name !== '---')
  const names = rows.map(([, name]) => name[0].toLowerCase() + name.slice(1))
  const becomes = rows.map(([, , what]) => what)
  const notImported = [...list.matchAll(/^- (.+)$/gm)].map(([, what]) => what)
  expect([names.length, notImported.length]).toEqual([54, 13])

  chooseBrowserLanguage('de')
  const untranslated = [...names, ...becomes, ...notImported].filter(text => contentText(text) === text)

  // The same word in both languages, but for how German writes nouns.
  expect(untranslated).toEqual(['Whiteboards'])
})
