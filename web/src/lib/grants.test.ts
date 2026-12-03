import { describe, expect, it } from 'vitest'
import { groupMembersLine, guestInvitedNotice, holderFromKey, holderKey, holderLabel, rolesFor, withoutGrant } from './grants'
import type { GrantList } from './operations.gen'

describe('holders in a choice', () => {
  it('turn into a key and back', () => {
    expect(holderFromKey(holderKey({ kind: 'member', member_id: 'ab12' }))).toEqual({ kind: 'member', member_id: 'ab12' })
    expect(holderFromKey(holderKey({ kind: 'all_members' }))).toEqual({ kind: 'all_members' })
    expect(holderFromKey(holderKey({ kind: 'agent', agent_id: 'r1' }))).toEqual({ kind: 'agent', agent_id: 'r1' })
    expect(holderFromKey(holderKey({ kind: 'group', group_id: 'g1' }))).toEqual({ kind: 'group', group_id: 'g1' })
  })
})

describe('how a holder is named', () => {
  it('marks an Agent, a Group and a Guest as such', () => {
    expect(holderLabel({ kind: 'agent', agent_id: 'r1' }, 'Reviewer')).toBe('Reviewer (Agent)')
    expect(holderLabel({ kind: 'group', group_id: 'g1' }, 'Platform')).toBe('Platform (Group)')
    expect(holderLabel({ kind: 'member', member_id: 'gus' }, 'Gus', true)).toBe('Gus (Guest)')
    expect(holderLabel({ kind: 'member', member_id: 'ken' }, 'Ken')).toBe('Ken')
  })
})

describe('whom a Role can still be given to', () => {
  const list: GrantList = {
    area: { id: 'a1', name: 'Engineering', role: 'admin', personal: false, partial: false },
    grants: [{ holder: { kind: 'member', member_id: 'grace' }, name: 'Grace', role: 'admin', area_admin: false, guest: false, group_members: null }],
    members: [
      { id: 'grace', name: 'Grace', guest: false },
      { id: 'gus', name: 'Gus', guest: true },
      { id: 'ken', name: 'Ken', guest: false },
    ],
    groups: [{ id: 'g1', name: 'Platform', member_count: 2 }],
    agents: [{ id: 'r1', name: 'Reviewer' }],
    invitations: [],
  }

  it('is all Members, then every Group, Member, Guest and Agent without a Grant yet, Groups and Guests marked', () => {
    expect(withoutGrant(list)).toEqual([
      { key: 'all_members', label: 'All Members', guest: false },
      { key: 'group:g1', label: 'Platform (Group)', guest: false },
      { key: 'member:gus', label: 'Gus (Guest)', guest: true },
      { key: 'member:ken', label: 'Ken', guest: false },
      { key: 'agent:r1', label: 'Reviewer (Agent)', guest: false },
    ])
  })

  it('leaves out all Members once they hold a Grant', () => {
    const allMembers = { holder: { kind: 'all_members' as const }, name: 'All Members', role: 'read' as const, area_admin: false, guest: false }
    const shared = { ...list, grants: [...list.grants, allMembers] }
    expect(withoutGrant(shared).map(choice => choice.key)).toEqual(['group:g1', 'member:gus', 'member:ken', 'agent:r1'])
  })

  it('leaves out a Group once it holds a Grant', () => {
    const platform = { holder: { kind: 'group' as const, group_id: 'g1' }, name: 'Platform', role: 'write' as const, area_admin: false, guest: false, group_members: ['Ken'] }
    const shared = { ...list, grants: [...list.grants, platform] }
    expect(withoutGrant(shared).map(choice => choice.key)).toEqual(['all_members', 'member:gus', 'member:ken', 'agent:r1'])
  })
})

describe('who holds a Role through a Group', () => {
  it('is counted and named', () => {
    expect(groupMembersLine(['Ken', 'Lin'])).toBe('2 Members: Ken, Lin')
    expect(groupMembersLine(['Ken'])).toBe('1 Member: Ken')
    expect(groupMembersLine([])).toBe('No active Members in it')
  })
})

describe('the Roles one can give', () => {
  it('are Read and Write for a Guest, and every Role for anyone else', () => {
    expect(rolesFor(true)).toEqual(['read', 'write'])
    expect(rolesFor(false)).toEqual(['read', 'write', 'admin'])
  })
})

describe('what inviting a Guest says', () => {
  const link = { address: '/join/abc', mailed_to: null, mail_failed_to: null, expires_at: 0 }

  it('names the Guest who got the Grant at once', () => {
    const grant = { holder: { kind: 'member' as const, member_id: 'gus' }, name: 'Gus', role: 'write' as const, area_admin: false, guest: true, group_members: null }
    expect(guestInvitedNotice('gus@example.org', { grant })).toBe('Gus already is a Guest and can now open it.')
  })

  it('says where the invitation was mailed, or that its link is to be passed on', () => {
    expect(guestInvitedNotice('gus@example.org', { link: { ...link, address: null, mailed_to: 'gus@example.org' } })).toBe(
      'Turtle has mailed an invitation to gus@example.org.',
    )
    expect(guestInvitedNotice('gus@example.org', { link: { ...link, mail_failed_to: 'gus@example.org' } })).toBe(
      'Turtle could not mail the invitation to gus@example.org. Pass this link on yourself.',
    )
    expect(guestInvitedNotice('gus@example.org', { link })).toBe('Pass this link on to gus@example.org.')
  })
})
