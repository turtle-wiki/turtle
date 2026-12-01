import { expect, test } from 'vitest'
import { expiryDate, expiryFromDate, expiryNote, fullAddress, mayShare, rootLabel } from './shareLinks'

test('an address without Turtle’s public address gets the address this page is open at', () => {
  expect(fullAddress({ address: '/s/abc' }, 'https://wiki.example.org')).toBe('https://wiki.example.org/s/abc')
  expect(fullAddress({ address: 'https://turtle.example.org/s/abc' }, 'http://localhost:4100')).toBe('https://turtle.example.org/s/abc')
})

test('a link says whether and when it expires, and whether it has expired', () => {
  const day = Date.UTC(2026, 11, 24, 12) / 1000
  expect(expiryNote({ expires_at: null, expired: false })).toBe('Never expires')
  expect(expiryNote({ expires_at: day, expired: false })).toBe('Expires 24 Dec 2026')
  expect(expiryNote({ expires_at: day, expired: true })).toBe('Expired 24 Dec 2026')
})

test('an expiry date chosen in the date field lasts to the end of that day, and reads back as that day', () => {
  const end = expiryFromDate('2026-12-24')
  expect(end).toBe(new Date(2026, 11, 25).getTime() / 1000)
  expect(expiryDate(end)).toBe('2026-12-24')
  expect(expiryFromDate('')).toBeNull()
  expect(expiryDate(null)).toBe('')
})

test('a link names what it shows', () => {
  expect(rootLabel({ kind: 'area', id: 'a1', title: 'Handbook' })).toBe('The whole Area')
  expect(rootLabel({ kind: 'folder', id: 'f1', title: 'Guides' })).toBe('Guides')
})

test('only an Admin of a whole Area that is not Personal shares it, and never in a Demo', () => {
  const area = { role: 'admin', partial: false, personal: false } as const
  expect(mayShare(area, false)).toBe(true)
  expect(mayShare(area, true)).toBe(false)
  expect(mayShare({ ...area, personal: true }, false)).toBe(false)
  expect(mayShare({ ...area, partial: true }, false)).toBe(false)
  expect(mayShare({ ...area, role: 'write' }, false)).toBe(false)
})
