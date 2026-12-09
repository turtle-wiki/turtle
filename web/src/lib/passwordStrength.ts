/*
 * A rough estimate of how hard a new password is to guess, for the meter
 * beside it (ASVS 4.0.3 2.1.8). It only advises: the server decides what it
 * accepts, by length and the list of common passwords. Small on purpose,
 * where zxcvbn would add hundreds of kilobytes to every page.
 */

/** The fewest characters an account password has, as the server asks (ASVS 4.0.3 2.1.1). */
export const MIN_ACCOUNT_PASSWORD = 12

export type PasswordStrength = 'too_short' | 'weak' | 'fair' | 'strong'

/** Bits below which a password is weak, and below which it is fair. */
const WEAK_BELOW = 60
const FAIR_BELOW = 75

/** How many characters each kind offers someone guessing. */
const KINDS: [RegExp, number][] = [
  [/\p{Ll}/u, 26],
  [/\p{Lu}/u, 26],
  [/\p{Nd}/u, 10],
  [/[^\p{Ll}\p{Lu}\p{Nd}]/u, 33],
]

/**
 * How strong `password` looks: too short under `min` characters, else weak,
 * fair or strong by its length and the kinds of characters in it. A
 * character repeating the one before it, carrying on a run such as "abc" or
 * "321", or following the one before it as it already did earlier on, as in
 * a chunk said over and over, counts for a quarter. So "aaaaaaaaaaaa",
 * "abcdefghijkl" and "Qz1!Qz1!Qz1!" are weak however long.
 */
export function passwordStrength(password: string, min: number = MIN_ACCOUNT_PASSWORD): PasswordStrength {
  const characters = [...password]
  if (characters.length < min) return 'too_short'

  const pool = KINDS.reduce((sum, [kind, size]) => (kind.test(password) ? sum + size : sum), 0)

  let length = 0
  let previous: number | null = null
  let previousStep: number | null = null
  const pairs = new Set<string>()
  for (const character of characters) {
    const point = character.codePointAt(0)!
    const step = previous === null ? null : point - previous
    const repeats = step === 0
    const carriesOnRun = step !== null && Math.abs(step) === 1 && step === previousStep
    const pair = previous === null ? null : `${previous},${point}`
    const pairSeen = pair !== null && pairs.has(pair)
    if (pair !== null) pairs.add(pair)
    length += repeats || carriesOnRun || pairSeen ? 0.25 : 1
    previous = point
    previousStep = step
  }

  const bits = length * Math.log2(pool)
  if (bits < WEAK_BELOW) return 'weak'
  if (bits < FAIR_BELOW) return 'fair'
  return 'strong'
}
