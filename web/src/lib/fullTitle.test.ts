import { expect, test } from 'vitest'
import { fullTitleWhenCut } from './fullTitle'

/** Just enough of an element: its text, how wide it is and how wide its text would be. */
function fakeTitle(text: string, clientWidth: number, scrollWidth: number) {
  const listeners = new Map<string, () => void>()
  const attributes = new Map<string, string>()
  const element = {
    textContent: text,
    clientWidth,
    scrollWidth,
    addEventListener: (type: string, listener: () => void) => void listeners.set(type, listener),
    removeEventListener: (type: string) => void listeners.delete(type),
    setAttribute: (name: string, value: string) => void attributes.set(name, value),
    removeAttribute: (name: string) => void attributes.delete(name),
  }
  return { element, listeners, attributes, point: () => listeners.get('pointerenter')?.() }
}

test('a title cut off with an ellipsis shows whole when pointed at', () => {
  const title = fakeTitle('A rather long title of a Page deep in the tree', 120, 310)
  fullTitleWhenCut(title.element as unknown as HTMLElement)
  title.point()
  expect(title.attributes.get('title')).toBe('A rather long title of a Page deep in the tree')
})

test('a title that fits gets no tooltip, nor keeps one from when it was cut off', () => {
  const title = fakeTitle('Short', 120, 310)
  fullTitleWhenCut(title.element as unknown as HTMLElement)
  title.point()
  title.element.scrollWidth = 40
  title.point()
  expect(title.attributes.has('title')).toBe(false)
})

test('it stops listening once the title is gone', () => {
  const title = fakeTitle('Gone', 10, 40)
  const stop = fullTitleWhenCut(title.element as unknown as HTMLElement)
  stop()
  expect(title.listeners.size).toBe(0)
})
