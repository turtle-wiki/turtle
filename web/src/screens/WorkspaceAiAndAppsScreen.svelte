<script lang="ts">
  /*
   * AI and apps of the Workspace, for a Workspace Admin: whether connecting AI
   * is on, then every Member's connected apps and Tokens: whose each is, what
   * it may do and when it was last used, and a way to disconnect any of them,
   * say when a laptop is lost or someone leaves.
   */
  import { ask } from '../lib/confirm.svelte'
  import { pieces } from '../lib/connect'
  import { t, type MessageKey } from '../lib/i18n.svelte'
  import { router } from '../lib/router.svelte'
  import { access, byMember, revokeOnceSure, type Revoking } from '../lib/connectedApps'
  import { call, OperationError } from '../lib/ops'
  import type { Connecting, MembersToken } from '../lib/operations.gen'
  import { session } from '../lib/session.svelte'
  import { exactTime, nowInSeconds as now, relativeTime } from '../lib/time'

  let entries = $state.raw<MembersToken[] | null>(null)
  let loadError = $state<string | null>(null)
  const revoking = $state<Revoking>({ busy: false, error: null })

  call('list_members_tokens', {})
    .then(list => (entries = list.tokens))
    .catch(caught => {
      loadError =
        caught instanceof OperationError && caught.kind === 'not_permitted'
          ? t('all_connected_apps_screen.not_permitted')
          : t('all_connected_apps_screen.load_failed')
    })

  $effect(() => {
    document.title = t('document.title', { screen: t('settings.workspace_ai_and_apps') })
  })

  let connecting = $state<Connecting | null>(null)
  let connectingFailed = $state(false)
  call('describe_connecting', {})
    .then(found => (connecting = found))
    .catch(() => (connectingFailed = true))

  let switching = $state(false)
  let switchError = $state<string | null>(null)

  /** Turns connecting AI on or off for the whole Workspace. */
  async function setConnectingAi(on: boolean) {
    if (!on) {
      const sure = await ask({
        title: t('connect_ai_screen.turn_off_title'),
        message: t('connect_ai_screen.turn_off_message'),
        action: t('connect_ai_screen.turn_off'),
        destructive: true,
      })
      if (!sure) return
    }
    switching = true
    switchError = null
    try {
      await call('set_connecting_ai', { on })
      connecting = await call('describe_connecting', {})
    } catch (caught) {
      switchError = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      switching = false
    }
  }

  const AGENTS = '/settings/workspace/agents'

  const members = $derived(entries ? byMember(entries) : [])

  async function disconnect({ member, token }: MembersToken) {
    const question = {
      title: t('all_connected_apps_screen.disconnect_title', { name: token.name, member: member.name }),
      message: t('all_connected_apps_screen.disconnect_message', { member: member.name }),
      action: t('connected_apps.disconnect'),
      destructive: true,
    }
    if (await revokeOnceSure(revoking, question, () => call('revoke_token', { id: token.id, member_id: member.id }))) {
      entries = entries?.filter(known => known.token.id !== token.id) ?? null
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
  <p class="lede">{t('workspace_ai_and_apps.lede')}</p>
  <p class="muted">
    {t('agents.explained')}
    {#each pieces('workspace_ai_and_apps.agents_where', { link: t('agents_screen.title') }) as piece, index (index)}{#if piece.name}<a
        href={AGENTS}
        onclick={event => router.follow(event, AGENTS)}>{piece.text}</a
      >{:else}{piece.text}{/if}{/each}
  </p>

  <section class="section stack">
    <h2 class="section-title">{t('workspace_ai_and_apps.connecting_heading')}</h2>
    {#if connectingFailed}
      <p class="error" role="alert">{t('workspace_ai_and_apps.connecting_load_failed')}</p>
    {:else if connecting?.turned_off}
      <p class="muted">{t('connect_ai_screen.off_text')}</p>
      <div class="controls">
        <button type="button" class="btn primary" disabled={switching} onclick={() => setConnectingAi(true)}>{t('connect_ai_screen.turn_on_button')}</button>
      </div>
    {:else if connecting}
      <p class="muted">{t('connect_ai_screen.on_text')}</p>
      <div class="controls">
        <button type="button" class="btn" disabled={switching} onclick={() => setConnectingAi(false)}>{t('connect_ai_screen.turn_off_button')}</button>
      </div>
    {/if}
    {#if switchError}
      <p class="error" role="alert">{switchError}</p>
    {/if}
  </section>

  <section class="section">
    <h2 class="section-title">{t('all_connected_apps_screen.title')}</h2>
    <p class="muted">
      {#each pieces('all_connected_apps_screen.lede', { link: t('all_connected_apps_screen.lede_link') }) as piece, index (index)}{#if piece.name}<a
          href="/settings/workspace/members" onclick={event => router.follow(event, '/settings/workspace/members')}>{piece.text}</a
        >{:else}{piece.text}{/if}{/each}
    </p>

    {#if loadError}
      <p class="muted section">{loadError}</p>
    {:else if entries !== null}
      {#if revoking.error}
        <p class="error section" role="alert">{revoking.error}</p>
      {/if}

      {#if members.length === 0}
        <p class="muted section">{t('all_connected_apps_screen.none_yet')}</p>
      {/if}

      {#each members as { member, apps } (member.id)}
        <section class="section">
          <h3 class="subsection-title">{member.name}</h3>
          {#if apps.some(app => app.stopped_since)}
            <p class="muted">
              {session.identityProvider
                ? t('all_connected_apps_screen.stopped', { member: member.name, provider: session.identityProvider.name })
                : t('all_connected_apps_screen.stopped_no_provider', { member: member.name })}
            </p>
          {/if}
          <ul class="list">
            {#each apps as app (app.id)}
              <li>
                <div class="item">
                  <span class="item-name">{app.name}</span>
                  <small class="hint">{access(app, now(), 'all_connected_apps_screen.all_their_areas')}</small>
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
                <button
                  type="button"
                  class="btn"
                  disabled={revoking.busy}
                  aria-label={t('all_connected_apps_screen.disconnect_label', { name: app.name, member: member.name })}
                  onclick={() => disconnect({ member, token: app })}>{t('connected_apps.disconnect')}</button
                >
              </li>
            {/each}
          </ul>
        </section>
      {/each}
    {/if}
  </section>
</main>

