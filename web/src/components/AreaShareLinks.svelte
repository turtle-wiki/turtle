<script lang="ts">
  /*
   * Every Share Link of an Area, for its Admins: what each shows, its label,
   * whether it has a password, its expiry, who made it, and copying,
   * changing and revoking it. A Workspace Admin turns Share Links off or on
   * for the whole Workspace here.
   */
  import { untrack } from 'svelte'
  import { ask } from '../lib/confirm.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { ShareLinks } from '../lib/operations.gen'
  import { session } from '../lib/session.svelte'
  import { sharing } from '../lib/sharing.svelte'
  import ShareLinkItem from './ShareLinkItem.svelte'

  const props: { areaId: string } = $props()
  const area_id = untrack(() => props.areaId)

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
        title: 'Turn off Share Links?',
        message: 'No Share Link of any Area works until they are turned on again. They are kept, and then work as before.',
        action: 'Turn off',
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
      switchError = caught instanceof OperationError ? caught.message : 'Something went wrong. Try again.'
    } finally {
      switching = false
    }
  }
</script>

<section class="section stack" aria-labelledby="share-links-title">
  <h2 class="section-title" id="share-links-title">Share Links</h2>
  {#if loadFailed}
    <p class="muted">The Share Links could not be loaded. Reload the page to try again.</p>
  {:else if list}
    {#if list.turned_off}
      <p class="notice" role="status">A Workspace Admin has turned off Share Links. None of them works until they are turned on again.</p>
    {/if}
    {#if list.links.length === 0}
      <p class="muted">No Share Links yet. Share the Area, or a Page or Folder from its menu, to give people outside Turtle something to read.</p>
    {:else}
      <ul class="links">
        {#each list.links as link (link.id)}
          <ShareLinkItem {link} showRoot />
        {/each}
      </ul>
    {/if}
    {#if session.member?.workspace_admin}
      <div class="controls">
        {#if list.turned_off}
          <button type="button" class="btn" disabled={switching} onclick={() => setShareLinks(true)}>Turn on Share Links</button>
        {:else}
          <button type="button" class="btn" disabled={switching} onclick={() => setShareLinks(false)}>Turn off Share Links for the Workspace</button>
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
