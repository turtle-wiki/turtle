import { describe, expect, it } from 'vitest'
import type { Area } from './operations.gen'
import { areaToStartIn } from './start'

const area = (id: string, personal = false): Area => ({ id, name: id, role: 'read', personal, partial: false })

describe('the Area to start in', () => {
  it('is the only Area of a Guest or of someone reading a Public Turtle', () => {
    expect(areaToStartIn([area('engineering')], { guest: true, reader: false })?.id).toBe('engineering')
    expect(areaToStartIn([area('handbook')], { guest: false, reader: true })?.id).toBe('handbook')
  })

  it('is none for a Member, who starts with their Quick Notes', () => {
    expect(areaToStartIn([area('personal', true)], { guest: false, reader: false })).toBeNull()
  })

  it('is none when there are several Areas or none', () => {
    expect(areaToStartIn([area('a'), area('b')], { guest: true, reader: false })).toBeNull()
    expect(areaToStartIn([], { guest: true, reader: false })).toBeNull()
  })
})
