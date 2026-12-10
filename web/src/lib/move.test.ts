import { expect, test } from 'vitest'
import { accessAfterMove, dropPlace, newPlace, placesBeneath, topPlace, writableAreas } from './move'
import type { Area, Entry } from './operations.gen'

const page = (id: string, children: Entry[] = []): Entry => ({ id, kind: 'page', title: id, role: 'write', own_grants: false, children })
const folder = (id: string, children: Entry[] = []): Entry => ({ id, kind: 'folder', title: id, role: 'write', own_grants: false, children })

// runbooks
//   deploying
//     rollback
//   empty
// glossary
// faq
const tree = [folder('runbooks', [page('deploying', [page('rollback')]), folder('empty')]), page('glossary'), page('faq')]

test('dropped before a row, an Entry goes before it among that row’s siblings', () => {
  expect(dropPlace(tree, 'faq', 'glossary', 'before')).toEqual({ parent_id: undefined, before_id: 'glossary' })
  expect(dropPlace(tree, 'faq', 'empty', 'before')).toEqual({ parent_id: 'runbooks', before_id: 'empty' })
})

test('dropped after a row, an Entry goes before the next sibling, or last when there is none', () => {
  expect(dropPlace(tree, 'faq', 'runbooks', 'after')).toEqual({ parent_id: undefined, before_id: 'glossary' })
  expect(dropPlace(tree, 'glossary', 'empty', 'after')).toEqual({ parent_id: 'runbooks', before_id: undefined })
  // Right after the sibling before it, an Entry stays where it is.
  expect(dropPlace(tree, 'glossary', 'runbooks', 'after')).toBeNull()
})

test('dropped onto a row, an Entry goes last beneath it', () => {
  expect(dropPlace(tree, 'glossary', 'deploying', 'inside')).toEqual({ parent_id: 'deploying', before_id: undefined })
})

test('an Entry cannot be dropped onto itself or anything beneath it', () => {
  expect(dropPlace(tree, 'runbooks', 'runbooks', 'inside')).toBeNull()
  expect(dropPlace(tree, 'runbooks', 'rollback', 'before')).toBeNull()
  expect(dropPlace(tree, 'runbooks', 'empty', 'after')).toBeNull()
})

test('a drop that leaves an Entry where it is moves nothing', () => {
  expect(dropPlace(tree, 'glossary', 'faq', 'before')).toBeNull()
  expect(dropPlace(tree, 'faq', 'glossary', 'after')).toBeNull()
  expect(dropPlace(tree, 'faq', 'faq', 'before')).toBeNull()
  expect(dropPlace(tree, 'empty', 'runbooks', 'inside')).toBeNull()
})

test('an Entry from another Area goes before, after or beneath the row it is dropped on', () => {
  expect(dropPlace(tree, 'elsewhere', 'glossary', 'before')).toEqual({ parent_id: undefined, before_id: 'glossary' })
  expect(dropPlace(tree, 'elsewhere', 'runbooks', 'after')).toEqual({ parent_id: undefined, before_id: 'glossary' })
  expect(dropPlace(tree, 'elsewhere', 'faq', 'after')).toEqual({ parent_id: undefined, before_id: undefined })
  expect(dropPlace(tree, 'elsewhere', 'deploying', 'inside')).toEqual({ parent_id: 'deploying', before_id: undefined })
})

test('dropped on the head of an Area, an Entry goes to its top', () => {
  expect(topPlace(tree, 'elsewhere')).toEqual({ parent_id: undefined, before_id: 'runbooks' })
  expect(topPlace(tree, 'glossary')).toEqual({ parent_id: undefined, before_id: 'runbooks' })
  expect(topPlace(tree, 'rollback')).toEqual({ parent_id: undefined, before_id: 'runbooks' })
  expect(topPlace([], 'elsewhere')).toEqual({ parent_id: undefined, before_id: undefined })
})

test('an Entry already at the top of its Area is not moved by a drop on the Area', () => {
  expect(topPlace(tree, 'runbooks')).toBeNull()
})

test('the places to move an Entry beneath leave out the Entry and everything beneath it', () => {
  const places = placesBeneath(tree, 'deploying').map(place => `${place.depth} ${place.entry.id}`)
  expect(places).toEqual(['0 runbooks', '1 empty', '0 glossary', '0 faq'])
})

const area = (id: string, role: Area['role'], personal = false): Area => ({ id, name: id, role, personal, partial: false })

test('an Entry can be moved only to Areas where the person holds Write', () => {
  const areas = [area('personal', 'admin', true), area('engineering', 'write'), area('board', 'read')]
  expect(writableAreas(areas).map(each => each.id)).toEqual(['personal', 'engineering'])
})

test('after a move, its new place is named by its Area and what it is beneath', () => {
  const sales = area('Sales', 'write')
  const guides = { id: 'g', kind: 'folder' as const, title: 'Guides' }
  const handbook = { id: 'h', kind: 'page' as const, title: 'Handbook' }
  expect(newPlace({ area: sales, path: [guides, handbook] })).toBe('Sales / Guides / Handbook')
  expect(newPlace({ area: sales, path: [] })).toBe('the top of Sales')
})

test('a move says what it did to who can read the Entry, and nothing when it did nothing', () => {
  const engineering = area('Engineering', 'admin')
  expect(accessAfterMove({ area: engineering, dropped_own_grants: false, readers: null })).toBeUndefined()
  expect(accessAfterMove({ area: engineering, dropped_own_grants: false, readers: ['Grace', 'Lin'] })).toBe('Who can read it now: Grace, Lin.')
  expect(accessAfterMove({ area: engineering, dropped_own_grants: true, readers: ['All Members'] })).toBe(
    'Grants of its own in what was moved were dropped: it inherits those of Engineering. Who can read it now: All Members.',
  )
})
