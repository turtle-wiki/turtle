<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import AccountForm from '../components/AccountForm.svelte'
  import Field from '../components/Field.svelte'
  import PasswordField from '../components/PasswordField.svelte'
  import ProviderSignIn from '../components/ProviderSignIn.svelte'
  import { call } from '../lib/ops'
  import { router } from '../lib/router.svelte'
  import { session } from '../lib/session.svelte'

  const { secret }: { secret: string } = $props()

  let name = $state('')
  let password = $state('')

  $effect(() => {
    document.title = t('document.title', { screen: t('invitation.title') })
  })

  const provider = $derived(session.identityProvider)

  function intro(): string {
    if (!provider) return t('invitation.intro')
    // A Member invitation cannot be accepted with a password then; a Guest invitation still can.
    if (!provider.member_password_sign_in)
      return t('invitation.intro_provider_only', { provider: provider.name })
    return t('invitation.intro_provider', { provider: provider.name })
  }

  async function join() {
    session.signedIn(await call('accept_invitation', { secret, name, password }))
    router.navigate('/')
  }
</script>

<AccountForm
  heading={t('invitation.heading')}
  intro={intro()}
  submitLabel={t('account.create')}
  onsubmit={join}
  quietSubmit={provider !== null}
>
  {#snippet lead()}
    {#if provider}
      <!-- The provider's address must be the invited one: the invitation is found by it. -->
      <ProviderSignIn {provider} returnTo="/" />
    {/if}
  {/snippet}
  <Field label={t('account.name')} autocomplete="name" bind:value={name} />
  <PasswordField label={t('account.password')} autocomplete="new-password" hint={t('account.password_hint')} meter bind:value={password} />
</AccountForm>
