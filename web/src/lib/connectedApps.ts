import { ask, type Question } from './confirm.svelte'
import { t, type MessageKey } from './i18n.svelte'
import { areaName } from './areaName'
import type { MembersToken, TokenOwner, TokenSummary } from './operations.gen'
import { OperationError } from './ops'
import { exactTime } from './time'

/** One Member's apps and Tokens, as a Workspace Admin sees them. */
export type MembersApps = { member: TokenOwner; apps: TokenSummary[] }

/** Every Member's apps and Tokens, under the Member, keeping the order they came in. */
export function byMember(entries: MembersToken[]): MembersApps[] {
  const grouped: MembersApps[] = []
  for (const { member, token } of entries) {
    const last = grouped.at(-1)
    if (last?.member.id === member.id) last.apps.push(token)
    else grouped.push({ member, apps: [token] })
  }
  return grouped
}

/**
 * What an app or Token may do, in a few words: "Read-only · Only Handbook".
 * `everywhere` is the key of what reaching every Area means for its owner.
 */
export function access(token: TokenSummary, now: number, everywhere: MessageKey = 'connected_apps.all_your_areas'): string {
  const reach = token.areas
    ? t('connected_apps.only_areas', {
        areas: token.areas.map(area => areaName(area)).join(', ') || t('connected_apps.areas_no_longer_readable'),
      })
    : t(everywhere)
  const parts = [t(token.read_only ? 'connected_apps.read_only' : 'connected_apps.read_and_write'), reach]
  if (token.expires_at) {
    const time = exactTime(token.expires_at)
    parts.push(token.expires_at < now ? t('connected_apps.expired', { time }) : t('connected_apps.until', { time }))
  }
  if (token.stopped_since) parts.push(t('connected_apps.stopped', { time: exactTime(token.stopped_since) }))
  return parts.join(' · ')
}

/** Whether a list of apps or Tokens is busy revoking one, and why the last try failed. */
export type Revoking = { busy: boolean; error: string | null }

/**
 * Revokes an app or Token once the Member confirms `question`, keeping
 * `revoking` up to date for the list. Says whether it was revoked.
 */
export async function revokeOnceSure(revoking: Revoking, question: Question, revoke: () => Promise<unknown>): Promise<boolean> {
  if (!(await ask(question))) return false
  revoking.busy = true
  revoking.error = null
  try {
    await revoke()
    return true
  } catch (caught) {
    revoking.error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    return false
  } finally {
    revoking.busy = false
  }
}
