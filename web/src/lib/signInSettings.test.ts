import { expect, test } from 'vitest'
import { wantedDays } from './signInSettings'

test('a whole number of days from 1 to 3650 is taken, spaces around it aside', () => {
  expect(wantedDays('30')).toBe(30)
  expect(wantedDays(' 1 ')).toBe(1)
  expect(wantedDays('3650')).toBe(3650)
})

test('anything else is no number of days', () => {
  for (const typed of ['', '0', '3651', '12345', '-5', '1.5', '30 days', '1e2']) {
    expect(wantedDays(typed), typed).toBeNull()
  }
})
