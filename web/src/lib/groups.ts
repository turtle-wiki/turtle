import type { Group, MemberEntry } from './operations.gen'

/** What deleting a Group asks first: how many Areas and Subtrees lose its Roles. */
export function deleteGroupMessage(group: Group): string {
  const held = group.granted_on ?? 0
  if (held === 0) return 'It holds no Role anywhere, so nobody loses access.'
  const places = held === 1 ? 'one Area or Subtree' : `${held} Areas and Subtrees`
  return `It holds a Role on ${places}. Those Roles are removed, and the Members in it lose at once what only the Group gave them.`
}

/** How many Members are in a Group, as said beside its name. */
export function memberCount(group: Group): string {
  const count = group.members.length
  return count === 1 ? '1 Member' : `${count} Members`
}

/** Whom a Workspace Admin can put in a Group: active Members not in it yet. Guests are never in a Group. */
export function addableMembers(group: Group, members: MemberEntry[]): MemberEntry[] {
  const inside = new Set(group.members.map(member => member.id))
  return members.filter(member => member.active && !member.guest && !inside.has(member.id))
}

/** Puts a new or changed Group into the list, kept in order of name. */
export function withGroup(groups: Group[], group: Group): Group[] {
  const others = groups.filter(known => known.id !== group.id)
  return [...others, group].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }))
}

/** What tying a Group to a group at the Identity Provider asks first: who is in it now stays until they next sign in. */
export function tieGroupMessage(group: Group, provider: string): string {
  const after = `From then on ${provider} decides who is in it, each time someone signs in with it, and nobody changes its Members by hand.`
  const count = group.members.length
  if (count === 0) return after
  const now = count === 1 ? 'The Member in it now stays' : `The ${count} Members in it now stay`
  return `${now} until each next signs in with ${provider}. ${after}`
}

/** Whether a Workspace Admin changes the Members of a Group by hand: not while it is tied to the Identity Provider. */
export function filledByHand(group: Group): boolean {
  return group.provider_group == null
}
