import { afterEach, beforeEach, expect, test, vi } from 'vitest'

function fakeStorage(stored: Record<string, string> = {}) {
  const storage = new Map(Object.entries(stored))
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => void storage.set(key, value),
    removeItem: (key: string) => void storage.delete(key),
  })
  return storage
}

/** A fresh copy of the module, so it reads the browser it starts in. */
const load = () => import('./sidebarWidth.svelte')

beforeEach(() => vi.resetModules())
afterEach(() => vi.unstubAllGlobals())

test('without a choice the sidebar is 280px wide, between 200 and 480', async () => {
  fakeStorage()
  const { sidebar, SIDEBAR_DEFAULT, SIDEBAR_MIN, SIDEBAR_MAX } = await load()
  expect(sidebar.width).toBe(280)
  expect([SIDEBAR_MIN, SIDEBAR_DEFAULT, SIDEBAR_MAX]).toEqual([200, 280, 480])
})

test('a width chosen earlier in this browser is the one in force', async () => {
  fakeStorage({ 'turtle-sidebar-width': '360' })
  const { sidebar } = await load()
  expect(sidebar.width).toBe(360)
})

test('a kept value that is not a width counts as no choice, one out of bounds is brought within them', async () => {
  fakeStorage({ 'turtle-sidebar-width': 'wide' })
  expect((await load()).sidebar.width).toBe(280)
  vi.resetModules()
  fakeStorage({ 'turtle-sidebar-width': '9000' })
  expect((await load()).sidebar.width).toBe(480)
  vi.resetModules()
  fakeStorage({ 'turtle-sidebar-width': '12' })
  expect((await load()).sidebar.width).toBe(200)
})

test('setting a width keeps it in the browser, in whole pixels and within the bounds', async () => {
  const storage = fakeStorage()
  const { sidebar, setSidebarWidth } = await load()
  setSidebarWidth(333.6)
  expect(sidebar.width).toBe(334)
  expect(storage.get('turtle-sidebar-width')).toBe('334')
  setSidebarWidth(1000)
  expect(sidebar.width).toBe(480)
  setSidebarWidth(-5)
  expect(sidebar.width).toBe(200)
  expect(storage.get('turtle-sidebar-width')).toBe('200')
})

test('going back to the default forgets the choice', async () => {
  const storage = fakeStorage({ 'turtle-sidebar-width': '400' })
  const { sidebar, resetSidebarWidth, setSidebarWidth } = await load()
  resetSidebarWidth()
  expect(sidebar.width).toBe(280)
  expect(storage.has('turtle-sidebar-width')).toBe(false)
  setSidebarWidth(280)
  expect(storage.has('turtle-sidebar-width')).toBe(false)
})

test('without storage the width still changes while the page is open', async () => {
  vi.stubGlobal('localStorage', {
    getItem: () => {
      throw new Error('blocked')
    },
    setItem: () => {
      throw new Error('blocked')
    },
    removeItem: () => {
      throw new Error('blocked')
    },
  })
  const { sidebar, setSidebarWidth } = await load()
  expect(sidebar.width).toBe(280)
  setSidebarWidth(300)
  expect(sidebar.width).toBe(300)
})

test('the keys of the edge move the width by a step, or to either bound', async () => {
  fakeStorage({ 'turtle-sidebar-width': '300' })
  const { widthForKey } = await load()
  expect(widthForKey('ArrowRight', 300)).toBe(316)
  expect(widthForKey('ArrowLeft', 300)).toBe(284)
  expect(widthForKey('Home', 300)).toBe(200)
  expect(widthForKey('End', 300)).toBe(480)
  expect(widthForKey('Enter', 300)).toBeNull()
})

test('in a window narrower than twice the widest sidebar, the edge stops at half the window', async () => {
  fakeStorage()
  const { widest, widthForKey } = await load()
  expect(widest(1280)).toBe(480)
  expect(widest(900)).toBe(450)
  expect(widest(300)).toBe(200)
  expect(widthForKey('End', 300, 450)).toBe(450)
  expect(widthForKey('ArrowRight', 440, 450)).toBe(450)
  expect(widthForKey('ArrowLeft', 450, 450)).toBe(434)
})

test('a width only shown, as during a drag, is not kept until it is set', async () => {
  const storage = fakeStorage()
  const { sidebar, setSidebarWidth, showSidebarWidth } = await load()
  showSidebarWidth(350)
  expect(sidebar.width).toBe(350)
  expect(storage.has('turtle-sidebar-width')).toBe(false)
  setSidebarWidth(sidebar.width)
  expect(storage.get('turtle-sidebar-width')).toBe('350')
})
