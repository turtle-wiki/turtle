<script lang="ts">
  /*
   * The Pages that link to a Page, under its Attachments, so a reader can
   * follow a subject both ways. Only Pages the person may read are listed,
   * and nothing shows when there is none. One that links only in a Comment
   * says so, since its content shows no link. Loaded once, with the Page.
   */
  import { listed, type ListedBacklink } from '../lib/backlinks'
  import { t } from '../lib/i18n.svelte'
  import { call } from '../lib/ops'
  import { router } from '../lib/router.svelte'
  import { reportFailure } from '../lib/toasts'

  const { pageId, areaId }: { pageId: string; areaId: string } = $props()

  let backlinks = $state.raw<ListedBacklink[]>([])

  $effect(() => {
    const [id, area] = [pageId, areaId]
    // An answer for a Page or Area already left behind is ignored, so the
    // one asked for last is the one shown, whichever arrives last.
    let current = true
    call('list_backlinks', { page_id: id })
      .then(found => {
        if (current) backlinks = listed(found.pages, area)
      })
      .catch(caught => {
        if (current) reportFailure(caught, t('backlinks.not_loaded'))
      })
    return () => {
      current = false
    }
  })
</script>

{#if backlinks.length}
  <section class="section stack" aria-labelledby="backlinks-title">
    <h2 class="section-title" id="backlinks-title">{t('backlinks.heading')}</h2>
    <ul class="list">
      {#each backlinks as backlink (backlink.id)}
        <li>
          <a class="item-name" href={backlink.address} onclick={event => router.follow(event, backlink.address)}>{backlink.title}</a>
          {#if backlink.areaName}
            <span class="hint">{backlink.areaName}</span>
          {/if}
          {#if backlink.inComment}
            <span class="hint">{t('backlinks.in_comment')}</span>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}
