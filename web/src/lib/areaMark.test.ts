import { expect, test } from 'vitest'
import { AREA_COLORS, AREA_ICONS, areaColor, areaInitial, iconFiles, markColor, markIcon } from './areaMark'
import type { AreaColor, AreaIcon } from './operations.gen'

test('an Area keeps its colour, and the colour is one of the palette', () => {
  const ids = ['08d56e1b8f78c9e6e8ac7f7bf7718d88', 'a', 'b', 'area-engineering', '']
  for (const id of ids) {
    expect(areaColor(id)).toBe(areaColor(id))
    expect(areaColor(id)).toBeGreaterThanOrEqual(1)
    expect(areaColor(id)).toBeLessThanOrEqual(AREA_COLORS)
  }
})

test('different Areas spread over the palette', () => {
  const used = new Set(Array.from({ length: 60 }, (_, index) => areaColor(`area-${index}`)))
  expect(used.size).toBe(AREA_COLORS)
})

test('the mark shows the first letter or digit of the name as a capital', () => {
  expect(areaInitial('engineering')).toBe('E')
  expect(areaInitial('  Acme Engineering')).toBe('A')
  expect(areaInitial('🚀 launch')).toBe('L')
  expect(areaInitial('2026 plans')).toBe('2')
  expect(areaInitial('ödland')).toBe('Ö')
  expect(areaInitial('—')).toBe('·')
})

test('a chosen colour is the one of its name, and without one the colour comes from the ID', () => {
  const id = 'area-engineering'
  expect(markColor({ id, color: 'green' })).toBe(1)
  expect(markColor({ id, color: 'teal' })).toBe(6)
  expect(markColor({ id, color: null })).toBe(areaColor(id))
  expect(markColor({ id })).toBe(areaColor(id))
  // A name a newer server offers counts as none chosen.
  expect(markColor({ id, color: 'magenta' as AreaColor })).toBe(areaColor(id))
})

test('every icon of the palette has its Lucide file, and no other file is there', () => {
  expect(iconFiles()).toEqual([...AREA_ICONS].sort())
  expect(new Set(AREA_ICONS).size).toBe(AREA_ICONS.length)
})

test('a chosen icon is drawn from its file, and one this web app does not have is no icon', () => {
  expect(markIcon({ icon: 'rocket' })).toMatch(/^<path d="M12 15v5s3\.03/)
  expect(markIcon({ icon: 'rocket' })).not.toContain('<svg')
  expect(markIcon({ icon: null })).toBeUndefined()
  expect(markIcon({ icon: 'unicorn' as AreaIcon })).toBeUndefined()
})
