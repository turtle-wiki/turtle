import { expect, test } from 'vitest'
import { listed } from './backlinks'
import type { Backlink } from './operations.gen'
import { pageAddress } from './routes'

function backlink(id: string, title: string, areaId: string, areaName: string, onlyInComments = false): Backlink {
  const area = { id: areaId, name: areaName, role: 'read' as const, personal: false, partial: false }
  return { id, title, area, only_in_comments: onlyInComments }
}

test('a linking Page names its Area only where it is not the Area of the Page being read', () => {
  const backlinks = [backlink('p1', 'FAQ', 'engineering', 'Engineering'), backlink('p2', 'Minutes', 'board', 'Board')]

  expect(listed(backlinks, 'engineering')).toEqual([
    { id: 'p1', title: 'FAQ', address: pageAddress('p1', 'FAQ'), areaName: null, inComment: false },
    { id: 'p2', title: 'Minutes', address: pageAddress('p2', 'Minutes'), areaName: 'Board', inComment: false },
  ])
})

test('a Page that links only in a Comment says so', () => {
  const backlinks = [backlink('p1', 'FAQ', 'engineering', 'Engineering', true), backlink('p2', 'Minutes', 'engineering', 'Engineering')]

  expect(listed(backlinks, 'engineering').map(listed => [listed.title, listed.inComment])).toEqual([
    ['FAQ', true],
    ['Minutes', false],
  ])
})
