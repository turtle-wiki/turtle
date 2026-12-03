import type { OfferedProvider } from './operations.gen'

/** Where the browser goes to sign in through the Identity Provider, landing on `returnTo` afterwards. */
export function providerStartAddress(provider: OfferedProvider, returnTo: string): string {
  return `${provider.start_address}?${new URLSearchParams({ return_to: returnTo })}`
}

/**
 * What the sign-in screen says when signing in through the Identity Provider
 * did not work, by the code Turtle sends the browser back with. Null for a
 * code it does not know, so a made-up address shows nothing.
 */
export function providerProblem(code: string | null, providerName: string): string | null {
  switch (code) {
    case 'again':
      return 'Signing in did not finish. Try again.'
    case 'cancelled':
      return `Signing in with ${providerName} was cancelled. Try again, or sign in another way.`
    case 'unreachable':
      return `Turtle cannot reach ${providerName} right now. Try again in a few minutes.`
    case 'failed':
      return `Signing in with ${providerName} did not work. Try again, and if it keeps failing, tell a Workspace Admin.`
    case 'no_account':
      return 'There is no account for you here yet. Ask a Workspace Admin for an invitation.'
    case 'unverified_email':
      return `${providerName} has not confirmed your email address, so Turtle cannot tell which account is yours. Ask a Workspace Admin for help.`
    case 'deactivated':
      return 'Your account has been deactivated. Ask a Workspace Admin if you need it again.'
    case 'address_taken':
      return `Your email address belongs to an account already linked to someone else at ${providerName}. Ask a Workspace Admin for help.`
    default:
      return null
  }
}
