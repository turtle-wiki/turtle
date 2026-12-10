import { flushSync } from 'svelte'
import { beforeEach, expect, test, vi } from 'vitest'
import type { Area, Member } from './operations.gen'

// The palette reads where the person is from the address, which a test has no browser for.
const pushState = vi.hoisted(() => vi.fn())
vi.hoisted(() => {
  vi.stubGlobal('location', { pathname: '/a/a1/engineering', search: '', hash: '', origin: 'https://turtle.example' })
  vi.stubGlobal('window', { addEventListener() {} })
  vi.stubGlobal('history', { pushState })
})
const call = vi.hoisted(() => vi.fn())
vi.mock('./ops', async original => ({ ...(await original<typeof import('./ops')>()), call }))
vi.mock('svelte-sonner', () => ({ toast: Object.assign(vi.fn(), { error: vi.fn() }) }))

import { navigation } from './navigation.svelte'
import { commandPalette } from './palette.svelte'
import { session } from './session.svelte'

let area = { id: 'a1', name: 'Engineering', role: 'admin', personal: false, partial: false } as Area

function field() {
  let value = $state('')
  const palette = commandPalette({ get value() { return value }, set: to => (value = to) }, vi.fn())
  return {
    palette,
    type(text: string) {
      value = text
      palette.typed()
      flushSync()
    },
    options: () => palette.groups.flatMap(group => group.options.map(option => option.name)),
  }
}

beforeEach(async () => {
  vi.clearAllMocks()
  call.mockImplementation(async (operation: string) => (operation === 'list_areas' ? { areas: [area] } : {}))
  session.signedIn({ guest: false, workspace_admin: false } as Member)
  await navigation.refreshAreas()
})

test('Area settings opens the settings of the Area being looked at', async () => {
  const searching = field()
  searching.type('>area settings')
  expect(searching.options()).toEqual(['Area settings'])

  searching.palette.keydown({ key: 'Enter', preventDefault() {} } as KeyboardEvent)
  await vi.waitFor(() => expect(pushState).toHaveBeenCalledWith(null, '', '/a/a1/engineering/settings'))
  expect(call).not.toHaveBeenCalledWith('rename_area', expect.anything())
})

test('Area settings is not offered to someone who is not Admin of the Area', async () => {
  area = { ...area, role: 'write' }
  await navigation.refreshAreas()
  const searching = field()
  searching.type('>area settings')
  expect(searching.options()).toEqual([])
})
