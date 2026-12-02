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
  }
}

export function holderFromKey(key: string): GrantHolder {
  if (key === 'all_members') return { kind: 'all_members' }
  if (key.startsWith('agent:')) return { kind: 'agent', agent_id: key.slice('agent:'.length) }
  return { kind: 'member', member_id: key.slice('member:'.length) }
}

/** How a holder is named in the list, an Agent and a Guest always recognisable as such. */
export function holderLabel(holder: GrantHolder, name: string, guest = false): string {
  if (holder.kind === 'agent') return `${name} (Agent)`
  return guest ? `${name} (Guest)` : name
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
    choice({ kind: 'all_members' }, 'All Members'),
    ...list.members.map(member => choice({ kind: 'member', member_id: member.id }, member.name, member.guest)),
    ...list.agents.map(agent => choice({ kind: 'agent', agent_id: agent.id }, agent.name)),
  ]
  return choices.filter(choice => !granted.has(choice.key))
}

/** What inviting a Guest at this address did, said to the Admin who invited them. */
export function guestInvitedNotice(email: string, invited: GuestInvited): string {
  if (invited.grant) return `${invited.grant.name} already is a Guest and can now open it.`
  if (invited.link?.mailed_to) return `Turtle has mailed an invitation to ${invited.link.mailed_to}.`
  if (invited.link?.mail_failed_to) {
    return `Turtle could not mail the invitation to ${invited.link.mail_failed_to}. Pass this link on yourself.`
  }
  return `Pass this link on to ${email}.`
}
