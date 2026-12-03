import { describe, expect, it } from 'vitest'
import { providerProblem, providerStartAddress } from './providerSignIn'

const provider = { name: 'Example ID', start_address: '/oidc/start', member_password_sign_in: true }

describe('signing in through the Identity Provider', () => {
  it('starts at the address Turtle names, saying where to land afterwards', () => {
    expect(providerStartAddress(provider, '/authorize?client_id=app&state=x')).toBe(
      '/oidc/start?return_to=%2Fauthorize%3Fclient_id%3Dapp%26state%3Dx',
    )
  })

  it('says what to do next when it did not work', () => {
    expect(providerProblem('no_account', 'Example ID')).toBe('There is no account for you here yet. Ask a Workspace Admin for an invitation.')
    expect(providerProblem('cancelled', 'Example ID')).toBe('Signing in with Example ID was cancelled. Try again, or sign in another way.')
  })

  it('shows nothing for a code it does not know, or none', () => {
    expect(providerProblem('Your account is locked, call 555-0100', 'Example ID')).toBeNull()
    expect(providerProblem(null, 'Example ID')).toBeNull()
  })
})
