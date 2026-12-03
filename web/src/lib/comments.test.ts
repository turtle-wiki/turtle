import { describe, expect, it } from 'vitest'
import { commentInFragment, followable, oneLine, startsMention, withMention } from './comments'

describe('a link in a Comment', () => {
  it('is followed to a web or mail address, or within Turtle', () => {
    expect(followable('https://example.org/a')).toBe('https://example.org/a')
    expect(followable('mailto:ada@example.org')).toBe('mailto:ada@example.org')
    expect(followable('/p/abc/deploy')).toBe('/p/abc/deploy')
  })

  it('is not followed anywhere else', () => {
    expect(followable('javascript:alert(1)')).toBeNull()
    expect(followable('//evil.example.org')).toBeNull()
    expect(followable('/\\evil.example.org/login')).toBeNull()
    expect(followable('/\t/evil.example.org')).toBeNull()
    expect(followable('data:text/html,hi')).toBeNull()
    expect(followable('not an address')).toBeNull()
  })
})

describe('mentioning someone in a Comment', () => {
  it('starts with an @ at the start of a word', () => {
    expect(startsMention('@', 0)).toBe(true)
    expect(startsMention('Ask @', 4)).toBe(true)
    expect(startsMention('(@', 1)).toBe(true)
    expect(startsMention('ada@', 3)).toBe(false)
    expect(startsMention('Ask a', 4)).toBe(false)
  })

  it('puts the Mention where the @ was and the caret after it', () => {
    const person = { id: 'member-ken', name: 'Ken [Ops]' }
    expect(withMention('Ask @ now', 4, person)).toEqual({
      text: 'Ask [@Ken \\[Ops\\]](turtle:member/member-ken)  now',
      caret: 'Ask [@Ken \\[Ops\\]](turtle:member/member-ken) '.length,
    })
    expect(withMention('Ask ', 4, { id: 'member-ada', name: 'Ada' }).text).toBe('Ask [@Ada](turtle:member/member-ada) ')
  })
})

describe('the address of a Comment', () => {
  it('names the Comment in its fragment', () => {
    expect(commentInFragment('#comment-0a1b2c')).toBe('0a1b2c')
    expect(commentInFragment('#section')).toBeNull()
    expect(commentInFragment('')).toBeNull()
  })
})

describe('a Comment on one line', () => {
  it('drops formatting and keeps what links and Mentions show', () => {
    const text = { bold: false, italic: false, strike: false, code: false }
    expect(
      oneLine(
        [
          [{ kind: 'text', text: 'Checked it ', ...text }, { kind: 'text', text: 'today', ...text, italic: true }, { kind: 'break' }, { kind: 'text', text: 'with', ...text }],
          [{ kind: 'mention', person_id: 'p', name: 'Ken' }, { kind: 'text', text: ' in ', ...text }, { kind: 'page_link', page_id: 'x', title: null }],
        ],
        'No access',
      ),
    ).toBe('Checked it today with @Ken in No access')
  })
})
