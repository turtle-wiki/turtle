import { describe, expect, it } from 'vitest'
import { addableMembers, deleteGroupMessage, filledByHand, memberCount, tieGroupMessage, withGroup } from './groups'
import type { Group, MemberEntry } from './operations.gen'

const platform: Group = {
  id: 'g1',
  name: 'Platform',
  members: [{ id: 'ken', name: 'Ken', active: true }],
  granted_on: 2,
}

function person(id: string, extra: Partial<MemberEntry> = {}): MemberEntry {
  return { id, name: id, email: `${id}@example.org`, workspace_admin: false, guest: false, active: true, picture: null, personal_area_to_hand_over: false, ...extra }
}

describe('deleting a Group', () => {
  it('says on how many Areas and Subtrees it holds a Role', () => {
    expect(deleteGroupMessage(platform)).toBe(
      'It holds a Role on 2 Areas and Subtrees. Those Roles are removed, and the Members in it lose at once what only the Group gave them.',
    )
    expect(deleteGroupMessage({ ...platform, granted_on: 1 })).toMatch(/^It holds a Role on one Area or Subtree\./)
    expect(deleteGroupMessage({ ...platform, granted_on: 0 })).toBe('It holds no Role anywhere, so nobody loses access.')
  })
})

describe('a Group in the list', () => {
  it('counts its Members', () => {
    expect(memberCount(platform)).toBe('1 Member')
    expect(memberCount({ ...platform, members: [] })).toBe('0 Members')
  })

  it('takes its place by name, whatever the case', () => {
    const design = { ...platform, id: 'g2', name: 'design' }
    expect(withGroup([platform], design).map(group => group.name)).toEqual(['design', 'Platform'])
    expect(withGroup([platform, design], { ...platform, name: 'Apps' }).map(group => group.name)).toEqual(['Apps', 'design'])
  })
})

describe('whom a Group can take in', () => {
  it('is every active Member not in it yet, never a Guest', () => {
    const members = [person('ken'), person('lin'), person('gus', { guest: true }), person('old', { active: false })]
    expect(addableMembers(platform, members).map(member => member.id)).toEqual(['lin'])
  })
})

describe('tying a Group to the Identity Provider', () => {
  it('says that the Members in it stay until each next signs in', () => {
    const decides = 'From then on Acme ID decides who is in it, each time someone signs in with it, and nobody changes its Members by hand.'
    expect(tieGroupMessage(platform, 'Acme ID')).toBe(`The Member in it now stays until each next signs in with Acme ID. ${decides}`)
    const two = { ...platform, members: [...platform.members, { id: 'lin', name: 'Lin', active: true }] }
    expect(tieGroupMessage(two, 'Acme ID')).toBe(`The 2 Members in it now stay until each next signs in with Acme ID. ${decides}`)
    expect(tieGroupMessage({ ...platform, members: [] }, 'Acme ID')).toBe(decides)
  })

  it('leaves its Members to the provider', () => {
    expect(filledByHand(platform)).toBe(true)
    expect(filledByHand({ ...platform, provider_group: null })).toBe(true)
    expect(filledByHand({ ...platform, provider_group: 'platform-team' })).toBe(false)
  })
})
