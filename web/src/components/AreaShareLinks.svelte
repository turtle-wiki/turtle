<script lang="ts">
  /*
   * Every Share Link of an Area, for its Admins: what each shows, its label,
   * whether it has a password, its expiry, who made it, and copying,
   * changing and revoking it, and making a new one, in Area settings.
   * While Share Links are off for the Workspace it says so; a Workspace
   * Admin turns them on again in Settings.
   */
  import { untrack } from 'svelte'
  import { pieces } from '../lib/connect'
  import { t } from '../lib/i18n.svelte'
  import { call } from '../lib/ops'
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

  let list = $state.raw<ShareLinks | null>(null)
  let loadFailed = $state(false)

  $effect(() => {
    void sharing.changes
    call('list_share_links', { area_id })
      .then(found => (list = found))
      .catch(() => (loadFailed = true))
  })

  const SHARE_LINKS_SETTINGS = '/settings/workspace/share-links'
</script>

<section class="section stack" aria-labelledby="share-links-title">
  <h2 class="section-title" id="share-links-title">{t('area_share_links.heading')}</h2>
  {#if loadFailed}
    <p class="muted">{t('area_share_links.load_failed')}</p>
  {:else if list}
    {#if list.turned_off}
      <!-- One span, since a notice lays out each of its children as a row. -->
      <p class="notice" role="status">
        <span>
          {t('share_links.turned_off')}
          {#if session.member?.workspace_admin}
            {#each pieces('settings.share_links_where', { link: t('settings.share_links_where_link') }) as piece, index (index)}{#if piece.name}<a
                  href={SHARE_LINKS_SETTINGS}
                  onclick={event => router.follow(event, SHARE_LINKS_SETTINGS)}>{piece.text}</a
                >{:else}{piece.text}{/if}{/each}
          {/if}
        </span>
      </p>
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
</style>
