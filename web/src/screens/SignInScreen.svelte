<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import AccountForm from '../components/AccountForm.svelte'
  import DemoSignIn from '../components/DemoSignIn.svelte'
  import Field from '../components/Field.svelte'
  import PasswordField from '../components/PasswordField.svelte'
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
    document.title = t('document.title', { screen: t('sign_in.title') })
  })

  const demoAccount = $derived(session.demo?.account ?? null)
  const provider = $derived(session.identityProvider)
  /** Why signing in through the provider did not work, as Turtle sent the browser back. */
  const problem = $derived(provider ? providerProblem(new URLSearchParams(location.search).get('problem'), provider.name) : null)
  /** Whether only Guests sign in with a password here. */
  const guestsOnly = $derived(provider !== null && !provider.member_password_sign_in)

  function intro(): string {
    if (demoAccount) return t('sign_in.intro_demo')
    if (guestsOnly) return t('sign_in.intro_guests_only', { provider: provider?.name ?? '' })
    return t('sign_in.intro')
  }

  async function signIn(credentials: Credentials) {
    session.signedIn(await call('sign_in', credentials))
    router.navigate(returnTo)
  }
</script>

<AccountForm
  heading={t('sign_in.title')}
  intro={intro()}
  submitLabel={guestsOnly ? t('sign_in.submit_guest') : t('sign_in.submit')}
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
  <Field label={t('account.email')} type="email" autocomplete="username" bind:value={email} />
  <PasswordField label={t('account.password')} autocomplete="current-password" bind:value={password} />
  {#if session.sendsMail}
    <a class="hint" href="/forgot-password" onclick={event => router.follow(event, '/forgot-password')}>{t('sign_in.forgot')}</a>
  {/if}
</AccountForm>
