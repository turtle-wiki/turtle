<script lang="ts">
  import AccountForm from '../components/AccountForm.svelte'
  import DemoSignIn from '../components/DemoSignIn.svelte'
  import Field from '../components/Field.svelte'
  import ProviderSignIn from '../components/ProviderSignIn.svelte'
  import type { Credentials } from '../lib/operations.gen'
  import { call } from '../lib/ops'
  import { providerProblem } from '../lib/providerSignIn'
  import { router } from '../lib/router.svelte'
  import { session } from '../lib/session.svelte'

  const { returnTo }: { returnTo: string } = $props()

  let email = $state('')
  let password = $state('')

  $effect(() => {
    document.title = 'Sign in · Turtle'
  })

  const demoAccount = $derived(session.demo?.account ?? null)
  const provider = $derived(session.identityProvider)
  /** Why signing in through the provider did not work, as Turtle sent the browser back. */
  const problem = $derived(provider ? providerProblem(new URLSearchParams(location.search).get('problem'), provider.name) : null)
  /** Whether only Guests sign in with a password here. */
  const guestsOnly = $derived(provider !== null && !provider.member_password_sign_in)

  function intro(): string {
    if (demoAccount) return 'Open the demo, or sign in with another account.'
    if (guestsOnly) return `Members sign in with ${provider?.name}. Guests sign in with their email address and password.`
    return 'Sign in to your Workspace.'
  }

  async function signIn(credentials: Credentials) {
    session.signedIn(await call('sign_in', credentials))
    router.navigate(returnTo)
  }
</script>

<AccountForm
  heading="Sign in"
  intro={intro()}
  submitLabel={guestsOnly ? 'Sign in as a Guest' : 'Sign in'}
  onsubmit={() => signIn({ email, password })}
  quietSubmit={demoAccount !== null || provider !== null}
>
  {#snippet lead()}
    {#if demoAccount}
      <DemoSignIn account={demoAccount} onopen={() => signIn(demoAccount)} />
    {:else if provider}
      <ProviderSignIn {provider} {returnTo} {problem} />
    {/if}
  {/snippet}
  <Field label="Email address" type="email" autocomplete="username" bind:value={email} />
  <Field label="Password" type="password" autocomplete="current-password" bind:value={password} />
  {#if session.sendsMail}
    <a class="hint" href="/forgot-password" onclick={event => router.follow(event, '/forgot-password')}>Forgot your password?</a>
  {/if}
</AccountForm>
