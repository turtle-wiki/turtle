<script lang="ts">
  /*
   * How people sign in, for a Workspace Admin, once an Identity Provider is
   * set up: the email domains whose people become Members the first time
   * they sign in through it, and whether Members may still use a password.
   */
  import { ask } from '../lib/confirm.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { SignInSettings } from '../lib/operations.gen'
  import { session } from '../lib/session.svelte'

  let settings = $state.raw<SignInSettings | null>(null)
  let loadFailed = $state(false)
  let domains = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  let saved = $state(false)

  call('get_sign_in_settings', {})
    .then(show)
    .catch(() => (loadFailed = true))

  function show(found: SignInSettings) {
    settings = found
    domains = found.allowed_email_domains.join(', ')
  }

  async function attempt(run: () => Promise<void>) {
    busy = true
    error = null
    saved = false
    try {
      await run()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : 'Something went wrong. Try again.'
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
        title: 'Turn off password sign-in for Members?',
        message: `Members then sign in only with ${settings?.identity_provider}. Guests keep their passwords. Members’ passwords are kept, so turning it on again works as before.`,
        action: 'Turn off',
        destructive: true,
      })
      if (!sure) return
    }
    await attempt(async () => {
      show(await call('set_member_password_sign_in', { on }))
      await session.load()
    })
  }
</script>

<section class="section stack" aria-labelledby="sign-in-title">
  <h2 class="section-title" id="sign-in-title">Signing in</h2>
  {#if loadFailed}
    <p class="muted">How people sign in could not be loaded. Reload the page to try again.</p>
  {:else if settings?.identity_provider}
    {@const name = settings.identity_provider}
    <p class="muted">People can sign in with {name}. Whoever runs Turtle sets up the connection to it.</p>
    <form class="stack" onsubmit={saveDomains}>
      <label class="stack" for="allowed-domains">
        <strong>Email domains that may join</strong>
        <small class="hint">
          Someone whose {name} address is in one of these domains becomes a Member the first time they sign in. Leave it
          empty to let in only people you invite.
        </small>
      </label>
      <div class="controls">
        <input id="allowed-domains" class="input grow" placeholder="example.org" autocomplete="off" bind:value={domains} />
        <button type="submit" class="btn" disabled={busy}>Save</button>
      </div>
      {#if saved}<small class="hint" role="status">Saved.</small>{/if}
    </form>
    <div class="stack">
      <strong>Password sign-in for Members</strong>
      {#if settings.member_password_sign_in}
        <small class="hint">On: Members can sign in with {name} or with a password.</small>
        <div class="controls">
          <button type="button" class="btn" disabled={busy || !settings.signed_in_through_provider} onclick={() => setPasswords(false)}>
            Turn off password sign-in for Members
          </button>
        </div>
        {#if !settings.signed_in_through_provider}
          <small class="hint">To turn it off, sign out and sign in with {name} first. That shows it works, so nobody is locked out.</small>
        {/if}
      {:else}
        <small class="hint">Off: Members sign in only with {name}. Guests sign in with their passwords.</small>
        <div class="controls">
          <button type="button" class="btn" disabled={busy} onclick={() => setPasswords(true)}>Turn on password sign-in for Members</button>
        </div>
      {/if}
    </div>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  {/if}
</section>

<style>
  .error {
    margin: 0;
    color: var(--color-danger);
  }
</style>
