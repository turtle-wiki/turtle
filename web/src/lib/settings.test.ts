import { expect, test } from 'vitest'
import { FIRST_SETTINGS_PAGE, SETTINGS_PAGES, settingsPagesFor } from './settings'

const member = { guest: false, workspace_admin: false }
const guest = { guest: true, workspace_admin: false }
const admin = { guest: false, workspace_admin: true }

const ids = (pages: readonly { id: string }[]) => pages.map(page => page.id)

test('a Member and a Guest see the pages about themselves, starting with their Profile', () => {
  const yours = ['profile', 'language', 'notifications', 'ai-and-apps']
  expect(ids(settingsPagesFor(member))).toEqual(yours)
  expect(ids(settingsPagesFor(guest))).toEqual(yours)
})

test('someone who signs in with a password also sees Password, after Notifications', () => {
  expect(ids(settingsPagesFor(member, true))).toEqual(['profile', 'language', 'notifications', 'password', 'ai-and-apps'])
  expect(ids(settingsPagesFor(guest, true))).toContain('password')
  expect(ids(settingsPagesFor(admin, false))).not.toContain('password')
})

test('a Workspace Admin sees the Workspace pages too, Members, Signing in and Groups first', () => {
  expect(ids(settingsPagesFor(admin))).toEqual([
    'profile',
    'language',
    'notifications',
    'ai-and-apps',
    'members',
    'signing-in',
    'groups',
    'workspace-ai-and-apps',
    'agents',
    'share-links',
    'pdf-styles',
    'backup',
    'deleted-areas',
  ])
  expect(settingsPagesFor(admin).filter(page => page.section === 'workspace')[0].id).toBe('members')
})

test('every page but the Profile has an address of its own under /settings', () => {
  for (const page of SETTINGS_PAGES) {
    if (page.id === 'profile') expect(page.address).toBeNull()
    else expect(page.address, page.id).toMatch(/^\/settings\/[a-z-]+(\/[a-z-]+)?$/)
  }
  const addresses = SETTINGS_PAGES.map(page => page.address).filter(Boolean)
  expect(new Set(addresses).size).toBe(addresses.length)
})

test('Settings opens on Language and appearance, the first page it has an address for', () => {
  expect(FIRST_SETTINGS_PAGE.id).toBe('language')
  expect(FIRST_SETTINGS_PAGE.address).toBe('/settings/you/language')
})

test('AI and apps is a page under You and one under Workspace, each at an address of its section', () => {
  const at = (id: string) => SETTINGS_PAGES.find(page => page.id === id)
  expect(at('ai-and-apps')).toMatchObject({ section: 'you', address: '/settings/you/ai-and-apps' })
  expect(at('workspace-ai-and-apps')).toMatchObject({ section: 'workspace', address: '/settings/workspace/ai-and-apps' })
})
