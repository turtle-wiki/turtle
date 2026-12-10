import { describe, expect, it } from 'vitest'
import { passwordStrength } from './passwordStrength'

describe('passwordStrength', () => {
  it('says a password under 12 characters is too short, however varied', () => {
    expect(passwordStrength('')).toBe('too_short')
    expect(passwordStrength('aB3$xY9!qW2')).toBe('too_short')
  })

  it('counts characters, not bytes, as the server does', () => {
    // Eleven umlauts are 22 bytes in UTF-8, but still eleven characters.
    expect(passwordStrength('ääääääääääö')).toBe('too_short')
  })

  it('finds one character repeated weak', () => {
    expect(passwordStrength('aaaaaaaaaaaa')).toBe('weak')
    expect(passwordStrength('111111111111111111111111')).toBe('weak')
  })

  it('finds a run along the alphabet or the digits weak', () => {
    expect(passwordStrength('abcdefghijkl')).toBe('weak')
    expect(passwordStrength('123456789012')).toBe('weak')
    expect(passwordStrength('zyxwvutsrqpo')).toBe('weak')
  })

  it('finds a short chunk said over and over weak', () => {
    expect(passwordStrength('abcabcabcabc')).toBe('weak')
    expect(passwordStrength('Qz1!Qz1!Qz1!')).toBe('weak')
  })

  it('finds 12 lowercase letters weak: enough for the server, little to guess', () => {
    expect(passwordStrength('qwmzpxlrtvbn')).toBe('weak')
  })

  it('finds 12 characters of every kind fair', () => {
    expect(passwordStrength('Summer2024!!')).toBe('fair')
  })

  it('finds a long passphrase strong', () => {
    expect(passwordStrength('correct horse battery staple')).toBe('strong')
    expect(passwordStrength('sunflower meadow')).toBe('strong')
  })

  it('finds a long mix of kinds strong', () => {
    expect(passwordStrength('t7#Kq9!vRw2$mZ')).toBe('strong')
  })
})
