<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import AccountForm from '../components/AccountForm.svelte'
  import BrowserLanguageChoice from '../components/BrowserLanguageChoice.svelte'
  import Field from '../components/Field.svelte'
  import Logo from '../components/Logo.svelte'
  import { call } from '../lib/ops'
  import { router } from '../lib/router.svelte'

  let email = $state('')
  /** The address a link was asked for, once it was. */
  let askedFor = $state<string | null>(null)

  $effect(() => {
    document.title = t('document.title', { screen: t('forgot_password.title') })
  })

  async function ask() {
    await call('request_password_reset', { email })
    askedFor = email.trim()
  }
</script>

{#if askedFor === null}
  <AccountForm
    heading={t('forgot_password.heading')}
    intro={t('forgot_password.intro')}
    submitLabel={t('forgot_password.submit')}
    onsubmit={ask}
  >
    <Field label={t('account.email')} type="email" autocomplete="username" bind:value={email} />
    <a class="hint" href="/sign-in" onclick={event => router.follow(event, '/sign-in')}>{t('forgot_password.back')}</a>
  </AccountForm>
{:else}
  <main class="standalone">
    <div class="standalone-card">
      <div>
        <strong class="wordmark"><Logo size="var(--size-mark)" />Turtle</strong>
        <h1>{t('forgot_password.sent_heading')}</h1>
        <p class="muted" role="status">
          {t('forgot_password.sent', { email: askedFor })}
        </p>
      </div>
      <a class="btn" href="/sign-in" onclick={event => router.follow(event, '/sign-in')}>{t('forgot_password.back')}</a>
      <BrowserLanguageChoice />
    </div>
  </main>
{/if}
