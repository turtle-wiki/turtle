<script lang="ts">
  /*
   * AI and apps under You: first how to connect an AI client, then
   * everything that can act as the signed-in person, in one list: apps they
   * connected through OAuth and Tokens they made by hand, and last where
   * developers make such a Token. Both are Tokens underneath; disconnecting
   * revokes it, and an app's access ends with it.
   */
  import ConnectingAi from '../components/ConnectingAi.svelte'
  import TokenForm from '../components/TokenForm.svelte'
  import { pieces } from '../lib/connect'
  import { t, type MessageKey } from '../lib/i18n.svelte'
  import { access, revokeOnceSure, type Revoking } from '../lib/connectedApps'
  import { call } from '../lib/ops'
  import { providerStartAddress } from '../lib/providerSignIn'
  import { session } from '../lib/session.svelte'
  import type { Connecting, TokenSummary } from '../lib/operations.gen'
  import { exactTime, nowInSeconds as now, relativeTime } from '../lib/time'

  let apps = $state.raw<TokenSummary[] | null>(null)
  let loadFailed = $state(false)
  const revoking = $state<Revoking>({ busy: false, error: null })

  call('list_tokens', {})
    .then(list => (apps = list.tokens))
    .catch(() => (loadFailed = true))

  let connecting = $state<Connecting | null>(null)
  let connectingFailed = $state(false)
  call('describe_connecting', {})
    .then(found => (connecting = found))
    .catch(() => (connectingFailed = true))

  $effect(() => {
    document.title = t('document.title', { screen: t('settings.ai_and_apps') })
  })

  // A Member's apps and Tokens stop together, when the Workspace wants a
  // more recent sign-in through the Identity Provider than theirs.
  const stopped = $derived(apps?.some(app => app.stopped_since) ?? false)
  const provider = $derived(session.identityProvider)

  /**
   * The parts an address may lead to, by its fragment: Connected apps, where
   * `/settings/connected-apps` now leads, and Tokens for developers, also by
   * the name it had before.
   */
  const PARTS: Record<string, string> = {
    '#connected-apps': 'connected-apps',
    '#tokens-for-developers': 'tokens-for-developers',
    '#for-developers': 'tokens-for-developers',
  }

  // Once, when both lists have answered and nothing more comes in above it,
  // the part the address names is scrolled to. Disconnecting or a new Token
  // later leaves the page where the reader is.
  const loaded = $derived((apps !== null || loadFailed) && (connecting !== null || connectingFailed))
  $effect(() => {
    if (!loaded) return
    const part = PARTS[location.hash]
    if (part) document.getElementById(part)?.scrollIntoView({ block: 'start' })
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
  <h1>{t('settings.ai_and_apps')}</h1>
  <p class="lede">{t('ai_and_apps.lede')}</p>

  <section class="section">
    <h2 class="section-title">{t('ai_and_apps.connect_heading')}</h2>
    <p class="muted">{t('ai_and_apps.connect_text')}</p>
    <ConnectingAi {connecting} failed={connectingFailed} />
  </section>

  <section class="section" id="connected-apps">
    <h2 class="section-title">{t('connected_apps_screen.title')}</h2>
    <p class="muted">{t('connected_apps_screen.lede')}</p>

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
              <a class="btn primary" href={providerStartAddress(provider, '/settings/you/ai-and-apps')}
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
    {/if}
  </section>

  <!-- Always there, so the links from the connecting steps find it while the
       list is still loading or could not be loaded. -->
  <section class="section" id="tokens-for-developers">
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
</main>
