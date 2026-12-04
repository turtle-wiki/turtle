import { expect, test } from 'vitest'
import { listed } from './backlinks'
import type { Backlink } from './operations.gen'
import { pageAddress } from './routes'

function backlink(id: string, title: string, areaId: string, areaName: string): Backlink {
  return { id, title, area: { id: areaId, name: areaName, role: 'read', personal: false, partial: false } }
}

test('a linking Page names its Area only where it is not the Area of the Page being read', () => {
  const backlinks = [backlink('p1', 'FAQ', 'engineering', 'Engineering'), backlink('p2', 'Minutes', 'board', 'Board')]

  expect(listed(backlinks, 'engineering')).toEqual([
    { id: 'p1', title: 'FAQ', address: pageAddress('p1', 'FAQ'), areaName: null },
    { id: 'p2', title: 'Minutes', address: pageAddress('p2', 'Minutes'), areaName: 'Board' },
  ])
})
