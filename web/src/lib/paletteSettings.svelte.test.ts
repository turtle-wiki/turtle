import { flushSync } from 'svelte'
import { beforeEach, expect, test, vi } from 'vitest'
import type { Member } from './operations.gen'

// The palette reads where the person is from the address, which a test has no browser for.
const pushState = vi.hoisted(() => vi.fn())
vi.hoisted(() => {
  vi.stubGlobal('location', { pathname: '/', search: '', hash: '', origin: 'https://turtle.example' })
  vi.stubGlobal('window', { addEventListener() {} })
  vi.stubGlobal('history', { pushState })
})
const call = vi.hoisted(() => vi.fn())
vi.mock('./ops', async original => ({ ...(await original<typeof import('./ops')>()), call }))
vi.mock('svelte-sonner', () => ({ toast: Object.assign(vi.fn(), { error: vi.fn() }) }))

import { setAccountLanguage } from './i18n.svelte'
import { commandPalette } from './palette.svelte'
import { session } from './session.svelte'

const member = { id: 'm1', name: 'Grace', guest: false, workspace_admin: false } as Member
const admin = { ...member, workspace_admin: true } as Member

/** A search field with its palette, as the person signed in has it. */
function searching(who: Member) {
  session.signedIn(who)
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

beforeEach(() => {
  vi.clearAllMocks()
  call.mockResolvedValue({ areas: [] })
  setAccountLanguage(null)
})

test('the palette lists every Settings page a Workspace Admin has, by "Settings" and the page', () => {
  const field = searching(admin)
  field.type('>settings')
  expect(field.options()).toEqual([
    'Settings: Profile',
    'Settings: Language and appearance',
    'Settings: Notifications',
    'Settings: AI and apps',
    'Settings: Members',
    'Settings: Signing in',
    'Settings: Groups',
    'Settings: AI and apps of the Workspace',
    'Settings: Agents',
    'Settings: Share Links',
    'Settings: PDF Styles',
    'Settings: Backup to Git',
    'Settings: Deleted Areas',
  ])
})

test('a Member finds no Workspace page in the palette', () => {
  const field = searching(member)
  field.type('>settings members')
  expect(field.options()).toEqual([])
  field.type('>notifications')
  expect(field.options()).toEqual(['Settings: Notifications'])
})

test('a Member finds their own AI and apps, and only a Workspace Admin that of the Workspace', () => {
  const field = searching(member)
  field.type('>ai and apps')
  expect(field.options()).toEqual(['Settings: AI and apps'])
  field.palette.keydown({ key: 'Enter', preventDefault() {} } as KeyboardEvent)
  expect(pushState).toHaveBeenCalledWith(null, '', '/settings/you/ai-and-apps')
  const admins = searching(admin)
  admins.type('>ai and apps')
  expect(admins.options()).toEqual(['Settings: AI and apps', 'Settings: AI and apps of the Workspace'])
})

test('a Settings page is found by its name alone, and choosing it opens it', () => {
  const field = searching(admin)
  field.type('>share links')
  expect(field.options()).toEqual(['Settings: Share Links'])
  field.palette.keydown({ key: 'Enter', preventDefault() {} } as KeyboardEvent)
  expect(pushState).toHaveBeenCalledWith(null, '', '/settings/workspace/share-links')
})

test('the Profile entry opens the person’s own Profile', () => {
  const field = searching(admin)
  field.type('>profile')
  field.palette.keydown({ key: 'Enter', preventDefault() {} } as KeyboardEvent)
  expect(pushState).toHaveBeenCalledWith(null, '', '/u/m1/grace')
})

test('in German the pages are listed as "Einstellungen" and the page', () => {
  setAccountLanguage('de')
  const field = searching(admin)
  field.type('>einstellungen')
  expect(field.options()).toContain('Einstellungen: Mitglieder')
  expect(field.options()).toContain('Einstellungen: Sprache und Darstellung')
  expect(field.options()).toContain('Einstellungen: KI und Apps')
  expect(field.options()).toContain('Einstellungen: KI und Apps des Workspace')
})
