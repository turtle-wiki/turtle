<script lang="ts">
  /*
   * Every Share Link of an Area, for its Admins: what each shows, its label,
   * whether it has a password, its expiry, who made it, and copying,
   * changing and revoking it, and making a new one, in Area settings. A
   * Workspace Admin turns Share Links off or on for the whole Workspace here.
   */
  import { untrack } from 'svelte'
  import { ask } from '../lib/confirm.svelte'
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { ShareLinks } from '../lib/operations.gen'
  import { router } from '../lib/router.svelte'
  import { session } from '../lib/session.svelte'
  import { sharing } from '../lib/sharing.svelte'
  import ShareLinkItem from './ShareLinkItem.svelte'

  const props: {
    areaId: string
    /** Asks for a new Share Link of the Area. */
    onshare: () => void
  } = $props()
  const area_id = untrack(() => props.areaId)

  const WORKSPACE_SHARE_LINKS = '/settings/workspace/share-links'

  let list = $state.raw<ShareLinks | null>(null)
  let loadFailed = $state(false)
  let switching = $state(false)
  let switchError = $state<string | null>(null)

  $effect(() => {
    void sharing.changes
    call('list_share_links', { area_id })
      .then(found => (list = found))
      .catch(() => (loadFailed = true))
  })

  async function setShareLinks(on: boolean) {
    if (!on) {
      const sure = await ask({
        title: t('area_share_links.turn_off_title'),
        message: t('area_share_links.turn_off_message'),
        action: t('area_share_links.turn_off'),
        destructive: true,
      })
      if (!sure) return
    }
    switching = true
    switchError = null
    try {
      await call('set_share_links', { on })
      sharing.changed()
    } catch (caught) {
      switchError = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      switching = false
    }
  }
</script>

<section class="section stack" aria-labelledby="share-links-title">
  <h2 class="section-title" id="share-links-title">{t('area_share_links.heading')}</h2>
  {#if loadFailed}
    <p class="muted">{t('area_share_links.load_failed')}</p>
  {:else if list}
    {#if list.turned_off}
      <p class="notice" role="status">{t('share_links.turned_off')}</p>
      {#if session.member?.workspace_admin}
        <!-- The Workspace's settings for Share Links, at the address #260 gives them. -->
        <p class="notice">
          <a href={WORKSPACE_SHARE_LINKS} onclick={event => router.follow(event, WORKSPACE_SHARE_LINKS)}>{t('area_share_links.workspace_settings')}</a>
        </p>
      {/if}
    {/if}
    {#if list.links.length === 0}
      <p class="muted">{t('area_share_links.empty')}</p>
    {:else}
      <ul class="links">
        {#each list.links as link (link.id)}
          <ShareLinkItem {link} showRoot />
        {/each}
      </ul>
    {/if}
    <button type="button" class="btn" onclick={props.onshare}>{t('area_share_links.new')}</button>
    {#if session.member?.workspace_admin}
      <div class="controls">
        {#if list.turned_off}
          <button type="button" class="btn" disabled={switching} onclick={() => setShareLinks(true)}>{t('area_share_links.turn_on')}</button>
        {:else}
          <button type="button" class="btn" disabled={switching} onclick={() => setShareLinks(false)}>{t('area_share_links.turn_off_workspace')}</button>
        {/if}
      </div>
      {#if switchError}<p class="error" role="alert">{switchError}</p>{/if}
    {/if}
  {/if}
</section>

<style>
  .links {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .notice,
  .muted {
    margin: 0;
  }

  .error {
    margin: 0;
    color: var(--color-danger);
  }
</style>
