import { t, type MessageKey } from './i18n.svelte'
import type { GrantHolder, GrantList, GuestInvited, Role } from './operations.gen'

/** A holder as the value of a choice in a form. */
export function holderKey(holder: GrantHolder): string {
  switch (holder.kind) {
    case 'all_members':
      return 'all_members'
    case 'member':
      return `member:${holder.member_id}`
    case 'agent':
      return `agent:${holder.agent_id}`
    case 'group':
      return `group:${holder.group_id}`
  }
}

export function holderFromKey(key: string): GrantHolder {
  if (key === 'all_members') return { kind: 'all_members' }
  if (key.startsWith('agent:')) return { kind: 'agent', agent_id: key.slice('agent:'.length) }
  if (key.startsWith('group:')) return { kind: 'group', group_id: key.slice('group:'.length) }
  return { kind: 'member', member_id: key.slice('member:'.length) }
}

/** How a holder is named in the list, an Agent, a Group and a Guest always recognisable as such. */
export function holderLabel(holder: GrantHolder, name: string, guest = false): string {
  // The server names all Members in English; they are named in the language shown.
  if (holder.kind === 'all_members') return t('grants.all_members')
  if (holder.kind === 'agent') return t('grants.holder_agent', { name })
  if (holder.kind === 'group') return t('grants.holder_group', { name })
  return guest ? t('grants.holder_guest', { name }) : name
}

const ROLE_NAMES: Record<Role, MessageKey> = { read: 'grants.role_read', write: 'grants.role_write', admin: 'grants.role_admin' }

/** A Role's name, such as Read. */
export function roleName(role: Role): string {
  return t(ROLE_NAMES[role])
}

/** The Roles one can give: a Guest never holds Admin. */
export function rolesFor(guest: boolean): Role[] {
  return guest ? ['read', 'write'] : ['read', 'write', 'admin']
}

/**
 * Whom a Role can be given to that holds no Grant there yet: a key, what to
 * show, and whether it is a Guest.
 */
export function withoutGrant(list: GrantList): { key: string; label: string; guest: boolean }[] {
  const granted = new Set(list.grants.map(grant => holderKey(grant.holder)))
  const choice = (holder: GrantHolder, name: string, guest = false) => ({
    key: holderKey(holder),
    label: holderLabel(holder, name, guest),
    guest,
  })
  const choices = [
    choice({ kind: 'all_members' }, ''),
    ...list.groups.map(group => choice({ kind: 'group', group_id: group.id }, group.name)),
    ...list.members.map(member => choice({ kind: 'member', member_id: member.id }, member.name, member.guest)),
    ...list.agents.map(agent => choice({ kind: 'agent', agent_id: agent.id }, agent.name)),
  ]
  return choices.filter(choice => !granted.has(choice.key))
}

/** Who holds a Role through a Group's Grant, as said beneath it. */
export function groupMembersLine(names: string[]): string {
  return t('grants.group_members', { count: names.length, names: names.join(', ') })
}

/** What inviting a Guest at this address did, said to the Admin who invited them. */
export function guestInvitedNotice(email: string, invited: GuestInvited): string {
  if (invited.grant) return t('grants.guest_already', { name: invited.grant.name })
  if (invited.link?.mailed_to) return t('grants.invitation_mailed', { email: invited.link.mailed_to })
  if (invited.link?.mail_failed_to) return t('grants.invitation_mail_failed', { email: invited.link.mail_failed_to })
  return t('grants.pass_link_on', { email })
}
