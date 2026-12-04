/** The most days Turtle lets Tokens go without a sign-in through the Identity Provider. */
const MAX_DAYS = 3650

/**
 * The number of days a Workspace Admin typed for how long Tokens work
 * without a sign-in through the Identity Provider, or null if it is none
 * Turtle takes: a whole number from 1 to 3650.
 */
export function wantedDays(typed: string): number | null {
  const text = typed.trim()
  if (!/^\d{1,4}$/.test(text)) return null
  const days = Number(text)
  return days >= 1 && days <= MAX_DAYS ? days : null
}
