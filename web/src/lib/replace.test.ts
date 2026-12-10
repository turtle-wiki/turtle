import { expect, test } from 'vitest'
import type { PageMatches, Replaced } from './operations.gen'
import { confirmed, findFromQuery, nothingLeftOut, replacing, summary } from './replace'

function page(page_id: string, count: number, changes: Partial<PageMatches> = {}): PageMatches {
  return {
    page_id,
    title: page_id,
    area_id: 'a1',
    path: [],
    may_change: true,
    digest: `d-${page_id}`,
    count,
    matches: [],
    outcome: null,
    replaced: 0,
    version: null,
    ...changes,
  }
}

function listing(...pages: PageMatches[]): Replaced {
  return { applied: false, pages, count: pages.reduce((sum, page) => sum + page.count, 0), too_many: false }
}

test('the text to find is the query’s words and phrases without the Search syntax', () => {
  expect(findFromQuery('rollback step')).toBe('rollback step')
  expect(findFromQuery('"rollback step" tag:ops -draft area:Engineering')).toBe('rollback step')
  expect(findFromQuery('#ops title:Deploy NOT old')).toBe('')
  expect(findFromQuery('deploy NOT legacy')).toBe('deploy')
  expect(findFromQuery('deploy NOT "old way"')).toBe('deploy')
  expect(findFromQuery('rollback area:"Team notes" title:"blue green" -tag:"on call"')).toBe('rollback')
})

test('confirming takes every Page that may be changed and is not left out, with its matches left out', () => {
  const found = listing(page('p1', 3), page('p2', 1), page('p3', 2, { may_change: false }))
  const leftOut = nothingLeftOut()
  leftOut.pages.add('p2')
  leftOut.matches.set('p1', new Set([3, 1]))

  expect(confirmed(found, leftOut)).toEqual([{ page_id: 'p1', digest: 'd-p1', leave_out: [1, 3] }])
  expect(replacing(found, leftOut)).toBe(1)
  expect(replacing(found, nothingLeftOut())).toBe(4)
})

test('a run says what it replaced, then each reason Pages were skipped', () => {
  const done: Replaced = {
    ...listing(
      page('p1', 2, { outcome: 'changed', replaced: 2 }),
      page('p2', 1, { outcome: 'changed', replaced: 1 }),
      page('p3', 1, { outcome: 'read_only' }),
      page('p4', 1, { outcome: 'changed_since_listed' }),
      page('p5', 1, { outcome: 'left_out' }),
    ),
    applied: true,
  }

  expect(summary(done)).toEqual([
    'Replaced 3 matches in 2 Pages.',
    '1 Page was skipped because you may only read it.',
    '1 Page was skipped because its matches changed since they were listed.',
  ])
})
