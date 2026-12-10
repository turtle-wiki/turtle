<script lang="ts">
  /*
   * Every Member's connected apps and Tokens, for a Workspace Admin: whose
   * each is, what it may do and when it was last used, and a way to
   * disconnect any of them, say when a laptop is lost or someone leaves.
   */
  import { pieces } from '../lib/connect'
  import { t, type MessageKey } from '../lib/i18n.svelte'
  import { router } from '../lib/router.svelte'
  import { access, byMember, revokeOnceSure, type Revoking } from '../lib/connectedApps'
  import { call, OperationError } from '../lib/ops'
  import type { MembersToken } from '../lib/operations.gen'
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
    document.title = t('document.title', { screen: t('all_connected_apps_screen.title') })
  })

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
  <h1>{t('all_connected_apps_screen.title')}</h1>
  <p class="lede">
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
        <h2 class="section-title">{member.name}</h2>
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
</main>
