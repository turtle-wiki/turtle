<script lang="ts">
  /*
   * How people sign in, for a Workspace Admin. Once an Identity Provider is
   * set up: the email domains whose people become Members the first time
   * they sign in through it, whether Members may still use a password, and
   * after how long without a sign-in through it a Member's Tokens stop.
   * Without one, whoever runs Turtle sets it up, which the page says.
   */
  import { ask } from '../lib/confirm.svelte'
  import { pieces } from '../lib/connect'
  import { IDENTITY_PROVIDER_DOCUMENTATION } from '../lib/documentation'
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import { wantedDays } from '../lib/signInSettings'
  import type { SignInSettings } from '../lib/operations.gen'
  import { session } from '../lib/session.svelte'

  let settings = $state.raw<SignInSettings | null>(null)
  let loadFailed = $state(false)
  let domains = $state('')
  let days = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  let saved = $state(false)

  if (session.identityProvider) {
    call('get_sign_in_settings', {})
      .then(show)
      .catch(() => (loadFailed = true))
  }

  $effect(() => {
    document.title = t('document.title', { screen: t('sign_in_settings.heading') })
  })

  function show(found: SignInSettings) {
    settings = found
    domains = found.allowed_email_domains.join(', ')
    days = found.tokens_need_sign_in_days?.toString() ?? ''
  }

  async function attempt(run: () => Promise<void>) {
    busy = true
    error = null
    saved = false
    try {
      await run()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }

  function saveDomains(event: SubmitEvent) {
    event.preventDefault()
    const list = domains.split(/[\s,;]+/).filter(domain => domain !== '')
    return attempt(async () => {
      show(await call('set_allowed_email_domains', { domains: list }))
      saved = true
    })
  }

  async function setPasswords(on: boolean) {
    if (!on) {
      const sure = await ask({
        title: t('sign_in_settings.turn_off_title'),
        message: t('sign_in_settings.turn_off_message', { provider: settings?.identity_provider ?? '' }),
        action: t('sign_in_settings.turn_off_action'),
        destructive: true,
      })
      if (!sure) return
    }
    await attempt(async () => {
      show(await call('set_member_password_sign_in', { on }))
      await session.load()
    })
  }

  async function setDays(event: SubmitEvent) {
    event.preventDefault()
    const wanted = wantedDays(days)
    if (wanted === null) {
      error = t('sign_in_settings.tokens_days_invalid')
      return
    }
    const provider = settings?.identity_provider ?? ''
    const sure = await ask({
      title: t('sign_in_settings.tokens_set_title', { days: wanted }),
      message: t('sign_in_settings.tokens_set_message', { provider }),
      action: t('sign_in_settings.tokens_set'),
      destructive: true,
    })
    if (!sure) return
    await attempt(async () => show(await call('set_tokens_need_sign_in', { days: wanted })))
  }

  function neverStop() {
    return attempt(async () => show(await call('set_tokens_need_sign_in', {})))
  }
</script>

<main class="screen">
  <h1>{t('sign_in_settings.heading')}</h1>
  <p class="lede">{t('settings.signing_in_lede')}</p>
  {#if !session.identityProvider}
    <p class="muted">
      {#each pieces('settings.no_identity_provider', { link: t('settings.no_identity_provider_link') }) as piece, index (index)}{#if piece.name}<a
          href={IDENTITY_PROVIDER_DOCUMENTATION} target="_blank" rel="noopener">{piece.text}</a
        >{:else}{piece.text}{/if}{/each}
    </p>
  {:else if loadFailed}
    <p class="muted">{t('sign_in_settings.load_failed')}</p>
  {:else if settings?.identity_provider}
    {@const name = settings.identity_provider}
    <div class="stack">
      <p class="muted">{t('sign_in_settings.intro', { provider: name })}</p>
      <form class="stack" onsubmit={saveDomains}>
        <label class="stack" for="allowed-domains">
          <strong>{t('sign_in_settings.domains_label')}</strong>
          <small class="hint">{t('sign_in_settings.domains_hint', { provider: name })}</small>
        </label>
        <div class="controls">
          <input id="allowed-domains" class="input grow" placeholder={t('sign_in_settings.domains_placeholder')} autocomplete="off" bind:value={domains} />
          <button type="submit" class="btn" disabled={busy}>{t('common.save')}</button>
        </div>
        {#if saved}<small class="hint" role="status">{t('sign_in_settings.saved')}</small>{/if}
      </form>
      <div class="stack">
        <strong>{t('sign_in_settings.passwords_label')}</strong>
        {#if settings.member_password_sign_in}
          <small class="hint">{t('sign_in_settings.passwords_on', { provider: name })}</small>
          <div class="controls">
            <button type="button" class="btn" disabled={busy || !settings.signed_in_through_provider} onclick={() => setPasswords(false)}>
              {t('sign_in_settings.turn_off')}
            </button>
          </div>
          {#if !settings.signed_in_through_provider}
            <small class="hint">{t('sign_in_settings.sign_in_first', { provider: name })}</small>
          {/if}
        {:else}
          <small class="hint">{t('sign_in_settings.passwords_off', { provider: name })}</small>
          <div class="controls">
            <button type="button" class="btn" disabled={busy} onclick={() => setPasswords(true)}>{t('sign_in_settings.turn_on')}</button>
          </div>
        {/if}
      </div>
      <form class="stack" onsubmit={setDays}>
        <strong>{t('sign_in_settings.tokens_label')}</strong>
        <small class="hint">
          {settings.tokens_need_sign_in_days
            ? t('sign_in_settings.tokens_on', { days: settings.tokens_need_sign_in_days, provider: name })
            : t('sign_in_settings.tokens_off')}
        </small>
        <small class="hint">{t('sign_in_settings.tokens_hint', { provider: name })}</small>
        <div class="controls">
          <input
            class="input days"
            inputmode="numeric"
            autocomplete="off"
            aria-label={t('sign_in_settings.tokens_days_label', { provider: name })}
            placeholder={t('sign_in_settings.tokens_days_placeholder')}
            bind:value={days}
          />
          <span class="muted">{t('sign_in_settings.tokens_days_label', { provider: name })}</span>
        </div>
        <div class="controls">
          <button type="submit" class="btn" disabled={busy}>{t('sign_in_settings.tokens_set')}</button>
          {#if settings.tokens_need_sign_in_days}
            <button type="button" class="btn" disabled={busy} onclick={neverStop}>{t('sign_in_settings.tokens_turn_off')}</button>
          {/if}
        </div>
      </form>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
    </div>
  {/if}
</main>

<style>
  .days {
    width: calc(2 * var(--space-12));
  }

  .muted,
  .error {
    margin: 0;
  }

  .error {
    color: var(--color-danger);
  }
</style>
