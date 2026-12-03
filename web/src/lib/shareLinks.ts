/*
 * Share Links as the web app shows them: their full address, what they
 * show, when they expire, and who may make them.
 */
import type { Area, ShareLink, SharedRoot } from './operations.gen'
import { isAdminOfArea } from './entryMenu'
import { locale, t } from './i18n.svelte'

/** The fewest characters a Share Link's password has, as the server asks. */
export const MIN_PASSWORD = 10

/** The address to give out. Without Turtle's public address the server gives a path, which goes after the address this page is open at. */
export function fullAddress(link: Pick<ShareLink, 'address'>, origin: string = location.origin): string {
  return link.address.startsWith('/') ? origin + link.address : link.address
}

/** A day as the app writes dates, such as 24 Dec 2026. */
function day(at: number): string {
  return new Date(at * 1000).toLocaleDateString(locale(), { day: 'numeric', month: 'short', year: 'numeric' })
}

/** Whether and when a link stops working. */
export function expiryNote(link: Pick<ShareLink, 'expires_at' | 'expired'>): string {
  if (link.expires_at == null) return t('share_links.never_expires')
  return t(link.expired ? 'share_links.expired' : 'share_links.expires', { day: day(link.expires_at) })
}

/** The end of the day a date field holds (YYYY-MM-DD) in the reader's time zone, in seconds; null for no date. */
export function expiryFromDate(date: string): number | null {
  const [year, month, dayOfMonth] = date.split('-').map(Number)
  if (!year || !month || !dayOfMonth) return null
  return new Date(year, month - 1, dayOfMonth + 1).getTime() / 1000
}

/** The day a link expires at the end of, as a date field holds it; empty for none. */
export function expiryDate(expiresAt: number | null | undefined): string {
  if (expiresAt == null) return ''
  // It ends at midnight, which belongs to the day before.
  const last = new Date((expiresAt - 1) * 1000)
  const two = (value: number) => String(value).padStart(2, '0')
  return `${last.getFullYear()}-${two(last.getMonth() + 1)}-${two(last.getDate())}`
}

/** What a link shows, as the Area's list names it. */
export function rootLabel(root: SharedRoot): string {
  return root.kind === 'area' ? t('share_links.whole_area') : root.title
}

/** Whether someone may share an Area or what is in it: Admin of the whole Area, not Personal, and not in a Demo. */
export function mayShare(area: Pick<Area, 'role' | 'partial' | 'personal'>, demo: boolean): boolean {
  return isAdminOfArea(area) && !demo
}
