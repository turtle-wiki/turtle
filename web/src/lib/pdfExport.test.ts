import { expect, test } from 'vitest'
import type { Entry } from './operations.gen'
import { hasSubpages, pdfExportInput } from './pdfExport'

const entry = (kind: 'page' | 'folder', children: Entry[] = []) =>
  ({ id: `${kind}-1`, kind, title: 'Runbook', role: 'read', own_grants: false, children }) as Entry

test('only a Page with a Page or Folder beneath it may be exported without its subpages', () => {
  expect(hasSubpages(entry('page', [entry('page')]))).toBe(true)
  expect(hasSubpages(entry('page', [entry('folder')]))).toBe(true)
  expect(hasSubpages(entry('page'))).toBe(false)
  expect(hasSubpages(entry('folder', [entry('page')]))).toBe(false)
  // An Area has no Entry of its own.
  expect(hasSubpages(undefined)).toBe(false)
})

test('a PDF Export sends what was chosen and leaves out what was not', () => {
  expect(pdfExportInput({ area_id: 'a1' }, {})).toEqual({ area_id: 'a1' })
  expect(pdfExportInput({ area_id: 'a1', entry_id: 'p1' }, { subtitle: '  Draft ', pdf_style_id: 's2' })).toEqual({
    area_id: 'a1',
    entry_id: 'p1',
    subtitle: 'Draft',
    pdf_style_id: 's2',
  })
  expect(pdfExportInput({ area_id: 'a1', entry_id: 'p1' }, { subtitle: '   ' })).toEqual({ area_id: 'a1', entry_id: 'p1' })
})

test('subpages are left out only when the choice says so, and the default is not sent', () => {
  expect(pdfExportInput({ area_id: 'a1', entry_id: 'p1' }, { include_subpages: false })).toEqual({
    area_id: 'a1',
    entry_id: 'p1',
    include_subpages: false,
  })
  expect(pdfExportInput({ area_id: 'a1', entry_id: 'p1' }, { include_subpages: true })).toEqual({ area_id: 'a1', entry_id: 'p1' })
})
