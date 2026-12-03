<script lang="ts">
  import AccountForm from '../components/AccountForm.svelte'
  import Field from '../components/Field.svelte'
  import ProviderSignIn from '../components/ProviderSignIn.svelte'
  import { call } from '../lib/ops'
  import { router } from '../lib/router.svelte'
  import { session } from '../lib/session.svelte'

  const { secret }: { secret: string } = $props()

  let name = $state('')
  let password = $state('')

  $effect(() => {
    document.title = 'Join · Turtle'
  })

  const provider = $derived(session.identityProvider)

  function intro(): string {
    if (!provider) return 'You have been invited to Turtle. Choose your name and a password to create your account.'
    // A Member invitation cannot be accepted with a password then; a Guest invitation still can.
    if (!provider.member_password_sign_in)
      return `You have been invited to Turtle. Sign in with ${provider.name} to create your account. Invited as a Guest? Choose your name and a password instead.`
    return `You have been invited to Turtle. Sign in with ${provider.name}, or choose your name and a password to create your account.`
  }

  async function join() {
    session.signedIn(await call('accept_invitation', { secret, name, password }))
    router.navigate('/')
  }
</script>

<AccountForm
  heading="Join Turtle"
  intro={intro()}
  submitLabel="Create account"
  onsubmit={join}
  quietSubmit={provider !== null}
>
  {#snippet lead()}
    {#if provider}
      <!-- The provider's address must be the invited one: the invitation is found by it. -->
      <ProviderSignIn {provider} returnTo="/" />
    {/if}
  {/snippet}
  <Field label="Name" autocomplete="name" bind:value={name} />
  <Field label="Password" type="password" autocomplete="new-password" hint="At least 10 characters." bind:value={password} />
</AccountForm>
