import { expect, test } from 'vitest'
import { placeholderOf, placeholderSource } from './placeholder'

test('a placeholder is read from the directive it is written as', () => {
  expect(placeholderOf(":placeholder[Today's date]{fill=date}")).toEqual({ label: "Today's date", fill: 'date' })
  expect(placeholderOf(':placeholder[Your name]{fill=creator}')).toEqual({ label: 'Your name', fill: 'creator' })
  expect(placeholderOf(':placeholder[Your \\[full\\] name]{fill="creator"}')).toEqual({ label: 'Your [full] name', fill: 'creator' })
  expect(placeholderOf(':placeholder{fill=date}')).toEqual({ label: '', fill: 'date' })
})

test('a placeholder whose fill Turtle does not know is still one, and never filled in', () => {
  expect(placeholderOf(':placeholder[Later]{fill=tomorrow}')).toEqual({ label: 'Later', fill: null })
  expect(placeholderOf(':placeholder[Someone]')).toEqual({ label: 'Someone', fill: null })
  expect(placeholderOf(':placeholder[x]{refill=date}')).toEqual({ label: 'x', fill: null })
  expect(placeholderOf(':placeholder[x]{note="a fill=date"}')).toEqual({ label: 'x', fill: null })
})

test('a placeholder is read as the server reads it, which fills it in', () => {
  expect(placeholderOf(":placeholder[x]{fill='date'}")).toEqual({ label: 'x', fill: 'date' })
  expect(placeholderOf(':placeholder[a [b] c]{fill=date}')).toEqual({ label: 'a [b] c', fill: 'date' })
  expect(placeholderOf(':placeholder[x]{.note fill=creator}')).toBeNull()
  expect(placeholderOf(':placeholder[x]{bare fill=creator}')).toEqual({ label: 'x', fill: 'creator' })
  expect(placeholderOf(':placeholder[x\\y \\a]')).toEqual({ label: 'x\\y \\a', fill: null })
  expect(placeholderOf(':placeholder[x]{fill=}')).toBeNull()
  expect(placeholderOf(':placeholder[x]{fill=date')).toBeNull()
})

test('another directive is no placeholder', () => {
  expect(placeholderOf(':acme.placeholder[x]{fill=date}')).toBeNull()
  expect(placeholderOf(':status[x]{color=green}')).toBeNull()
  expect(placeholderOf(':placeholders[x]{fill=date}')).toBeNull()
  expect(placeholderOf(':placeholder')).toBeNull()
  expect(placeholderOf(':::placeholder{fill=date}\n:::')).toBeNull()
})

test('a placeholder is written so that it reads back the same', () => {
  expect(placeholderSource("Today's date", 'date')).toBe(":placeholder[Today's date]{fill=date}")
  const odd = placeholderSource('Name [in full] a|b\nc \\', 'creator')
  expect(odd).toBe(':placeholder[Name \\[in full\\] a/b c \\\\]{fill=creator}')
  expect(placeholderOf(odd)).toEqual({ label: 'Name [in full] a/b c \\', fill: 'creator' })
})
