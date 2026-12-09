/*
 * The pages of the Settings screen, in the order its navigation lists them:
 * first what concerns the person, then, for a Workspace Admin, what concerns
 * the whole Workspace (docs/settings-audit.md). The navigation, the command
 * palette and the addresses all come from this one list, so a new page is
 * one more entry here and its component in SettingsScreen.svelte.
 */
import type { MessageKey } from './i18n.svelte'
import type { Member } from './operations.gen'

export type SettingsSection = 'you' | 'workspace'

export type SettingsPageId =
  | 'profile'
  | 'language'
  | 'notifications'
  | 'password'
  | 'connect-ai'
  | 'connected-apps'
  | 'members'
  | 'signing-in'
  | 'groups'
  | 'all-connected-apps'
  | 'agents'
  | 'share-links'
  | 'pdf-styles'
  | 'deleted-areas'

export type SettingsPage = {
  id: SettingsPageId
  section: SettingsSection
  /** Its name in the navigation and as its heading. */
  name: MessageKey
  /** Its address; `null` for the Profile, whose entry leads to the person's own Profile. */
  address: string | null
  /** Listed only for someone who signs in with a password. */
  needsPassword?: true
}

export const SETTINGS_PAGES: readonly SettingsPage[] = [
  { id: 'profile', section: 'you', name: 'settings.profile', address: null },
  { id: 'language', section: 'you', name: 'settings.language', address: '/settings/you/language' },
  { id: 'notifications', section: 'you', name: 'settings.notifications', address: '/settings/you/notifications' },
  { id: 'password', section: 'you', name: 'settings.password', address: '/settings/you/password', needsPassword: true },
  // #261 merges these two into "AI and apps" at /settings/you/ai-and-apps.
  { id: 'connect-ai', section: 'you', name: 'connect_ai_screen.title', address: '/settings/connect-ai' },
  { id: 'connected-apps', section: 'you', name: 'connected_apps_screen.title', address: '/settings/connected-apps' },
  { id: 'members', section: 'workspace', name: 'members_screen.heading', address: '/settings/workspace/members' },
  { id: 'signing-in', section: 'workspace', name: 'sign_in_settings.heading', address: '/settings/workspace/signing-in' },
  { id: 'groups', section: 'workspace', name: 'groups_screen.heading', address: '/settings/workspace/groups' },
  // #261 moves this to "AI and apps" at /settings/workspace/ai-and-apps.
  { id: 'all-connected-apps', section: 'workspace', name: 'all_connected_apps_screen.title', address: '/settings/all-connected-apps' },
  { id: 'agents', section: 'workspace', name: 'agents_screen.title', address: '/settings/workspace/agents' },
  { id: 'share-links', section: 'workspace', name: 'settings.share_links', address: '/settings/workspace/share-links' },
  { id: 'pdf-styles', section: 'workspace', name: 'pdf_styles_screen.title', address: '/settings/workspace/pdf-styles' },
  { id: 'deleted-areas', section: 'workspace', name: 'deleted_areas_screen.heading', address: '/settings/workspace/deleted-areas' },
]

/** The page `/settings` itself shows on a wide screen: the first with an address of its own. */
export const FIRST_SETTINGS_PAGE = SETTINGS_PAGES.find(page => page.address !== null)!

/**
 * The pages someone sees in the navigation: the Workspace's only for a
 * Workspace Admin, and Password only for someone who signs in with one.
 */
export function settingsPagesFor(member: Pick<Member, 'workspace_admin'>, passwordSignIn = false): SettingsPage[] {
  return SETTINGS_PAGES.filter(
    page => (page.section === 'you' || member.workspace_admin) && (!page.needsPassword || passwordSignIn),
  )
}

/** The page at an address, if one is there. */
export function settingsPageAt(pathname: string): SettingsPage | undefined {
  return SETTINGS_PAGES.find(page => page.address === pathname)
}

/** Addresses the Workspace pages had before Settings was one screen, and where they are now. */
export const MOVED_SETTINGS: Readonly<Record<string, string>> = {
  '/settings/members': '/settings/workspace/members',
  '/settings/groups': '/settings/workspace/groups',
  '/settings/agents': '/settings/workspace/agents',
  '/settings/pdf-styles': '/settings/workspace/pdf-styles',
  '/settings/deleted-areas': '/settings/workspace/deleted-areas',
}
