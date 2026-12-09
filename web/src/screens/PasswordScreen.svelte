<script lang="ts">
  /*
   * Changing the password the signed-in person signs in with, by giving the
   * current one. Their other browser sessions end; this one, their Tokens
   * and their connected apps stay. Someone who signs in without a password,
   * through the Identity Provider, is told there is none to change.
   */
  import Field from '../components/Field.svelte'
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import { session } from '../lib/session.svelte'

  let current = $state('')
  let next = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  let changed = $state(false)

  $effect(() => {
    document.title = t('document.title', { screen: t('settings.password') })
  })

  async function change(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = null
    changed = false
    try {
      await call('change_password', { current_password: current, new_password: next })
      current = ''
      next = ''
      changed = true
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }
</script>

<main class="screen">
  <h1>{t('settings.password')}</h1>
  {#if session.passwordSignIn}
    <p class="lede">{t(session.sendsMail ? 'password_screen.lede_mail' : 'password_screen.lede')}</p>
    <!-- Once #297 (PasswordField, with a show button and a strength meter) is in, it replaces Field here, with `meter` on the new password. -->
    <form class="stack" onsubmit={change}>
      <Field label={t('password_screen.current')} type="password" autocomplete="current-password" bind:value={current} />
      <Field label={t('password_screen.new')} type="password" autocomplete="new-password" hint={t('account.password_hint')} bind:value={next} />
      <div class="controls">
        <button type="submit" class="btn primary" disabled={busy}>{t('password_screen.submit')}</button>
      </div>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {#if changed}<small class="hint" role="status">{t('password_screen.changed')}</small>{/if}
    </form>
  {:else}
    <p class="lede">{t('password_screen.none')}</p>
  {/if}
</main>

<style>
  form {
    max-width: var(--width-form);
  }
</style>
