import { t } from './i18n.svelte'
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
      return t('provider_sign_in.problem_again')
    case 'cancelled':
      return t('provider_sign_in.problem_cancelled', { provider: providerName })
    case 'unreachable':
      return t('provider_sign_in.problem_unreachable', { provider: providerName })
    case 'failed':
      return t('provider_sign_in.problem_failed', { provider: providerName })
    case 'no_account':
      return t('provider_sign_in.problem_no_account')
    case 'unverified_email':
      return t('provider_sign_in.problem_unverified_email', { provider: providerName })
    case 'deactivated':
      return t('provider_sign_in.problem_deactivated')
    case 'address_taken':
      return t('provider_sign_in.problem_address_taken', { provider: providerName })
    default:
      return null
  }
}
