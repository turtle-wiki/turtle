<script lang="ts">
  /*
   * Everything that can act as the signed-in Member, in one list: apps they
   * connected through OAuth and Tokens they made by hand. Both are Tokens
   * underneath; disconnecting revokes it, and an app's access ends with it.
   */
  import TokenForm from '../components/TokenForm.svelte'
  import { pieces } from '../lib/connect'
  import { t, type MessageKey } from '../lib/i18n.svelte'
  import { router } from '../lib/router.svelte'
  import { access, revokeOnceSure, type Revoking } from '../lib/connectedApps'
  import { call } from '../lib/ops'
  import { providerStartAddress } from '../lib/providerSignIn'
  import { session } from '../lib/session.svelte'
  import type { TokenSummary } from '../lib/operations.gen'
  import { exactTime, nowInSeconds as now, relativeTime } from '../lib/time'

  let apps = $state.raw<TokenSummary[] | null>(null)
  let loadFailed = $state(false)
  const revoking = $state<Revoking>({ busy: false, error: null })

  call('list_tokens', {})
    .then(list => (apps = list.tokens))
    .catch(() => (loadFailed = true))

  $effect(() => {
    document.title = t('document.title', { screen: t('connected_apps_screen.title') })
  })

  // A Member's apps and Tokens stop together, when the Workspace wants a
  // more recent sign-in through the Identity Provider than theirs.
  const stopped = $derived(apps?.some(app => app.stopped_since) ?? false)
  const provider = $derived(session.identityProvider)

  let forDevelopers = $state<HTMLElement | null>(null)

  // The Connect AI page links straight to creating a Token by hand.
  $effect(() => {
    if (forDevelopers && location.hash === '#for-developers') forDevelopers.scrollIntoView({ block: 'start' })
  })

  const mcpAddress = `${location.origin}/mcp`

  async function disconnect(app: TokenSummary) {
    const question = {
      title: t('connected_apps_screen.disconnect_title', { name: app.name }),
      message: t('connected_apps_screen.disconnect_message'),
      action: t('connected_apps.disconnect'),
      destructive: true,
    }
    if (await revokeOnceSure(revoking, question, () => call('revoke_token', { id: app.id }))) {
      apps = apps?.filter(known => known.id !== app.id) ?? null
    }
  }
</script>

{#snippet when(key: MessageKey, at: number)}
  {#each pieces(key, { time: relativeTime(at, now()) }) as piece, index (index)}{#if piece.name}<time title={exactTime(at)}
        >{piece.text}</time
      >{:else}{piece.text}{/if}{/each}
{/snippet}

<main class="screen">
  <h1>{t('connected_apps_screen.title')}</h1>
  <p class="lede">
    {#each pieces('connected_apps_screen.lede', { link: t('connected_apps_screen.lede_link') }) as piece, index (index)}{#if piece.name}<a
        href="/settings/connect-ai" onclick={event => router.follow(event, '/settings/connect-ai')}>{piece.text}</a
      >{:else}{piece.text}{/if}{/each}
  </p>

  {#if loadFailed}
    <p class="muted section">{t('connected_apps_screen.load_failed')}</p>
  {:else if apps !== null}
    {#if revoking.error}
      <p class="error section" role="alert">{revoking.error}</p>
    {/if}

    {#if stopped}
      <section class="notice section" role="status">
        <strong>{t('connected_apps_screen.stopped_heading')}</strong>
        {#if provider}
          <p>{t('connected_apps_screen.stopped_text', { provider: provider.name })}</p>
          <p>
            <a class="btn primary" href={providerStartAddress(provider, '/settings/connected-apps')}
              >{t('provider_sign_in.sign_in_with', { provider: provider.name })}</a
            >
          </p>
        {:else}
          <p>{t('connected_apps_screen.stopped_text_no_provider')}</p>
        {/if}
      </section>
    {/if}

    {#if apps.length === 0}
      <p class="muted section">{t('connected_apps_screen.none_yet')}</p>
    {:else}
      <ul class="list section">
        {#each apps as app (app.id)}
          <li>
            <div class="item">
              <span class="item-name">{app.name}</span>
              <small class="hint">{access(app, now())}</small>
              <small class="hint">
                {#if app.last_used_at}
                  {@render when('connected_apps.last_used', app.last_used_at)}
                {:else}
                  {t('connected_apps.never_used')}
                {/if}
                ·
                {@render when(app.connected ? 'connected_apps.connected' : 'connected_apps.token_created', app.created_at)}
              </small>
            </div>
            <button type="button" class="btn" disabled={revoking.busy} onclick={() => disconnect(app)}>{t('connected_apps.disconnect')}</button>
          </li>
        {/each}
      </ul>
    {/if}

    <section class="section" id="for-developers" bind:this={forDevelopers}>
      <h2 class="section-title">{t('connected_apps_screen.for_developers')}</h2>
      <p class="muted">
        {#each pieces('connected_apps_screen.for_developers_text', { address: mcpAddress }) as piece, index (index)}{#if piece.name}<code
              >{piece.text}</code
            >{:else}{piece.text}{/if}{/each}
      </p>
      <div class="section">
        <TokenForm placeholder={t('connected_apps_screen.name_placeholder')} oncreated={token => (apps = [token, ...(apps ?? [])])} />
      </div>
    </section>
  {/if}
</main>
