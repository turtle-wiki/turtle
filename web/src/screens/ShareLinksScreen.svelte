<script lang="ts">
  /*
   * Share Links on or off for the whole Workspace, for a Workspace Admin,
   * whether or not they are Admin of any Area. The Share Links themselves
   * belong to each Area. A Demo has none.
   */
  import { ask } from '../lib/confirm.svelte'
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import { session } from '../lib/session.svelte'
  import { sharing } from '../lib/sharing.svelte'

  /** Whether Share Links are on; `null` until it is known. */
  let on = $state<boolean | null>(null)
  let loadFailed = $state(false)
  let busy = $state(false)
  let error = $state<string | null>(null)

  if (!session.demo) {
    call('get_share_links_switch', {})
      .then(found => (on = found.on))
      .catch(() => (loadFailed = true))
  }

  $effect(() => {
    document.title = t('document.title', { screen: t('settings.share_links') })
  })

  async function turn(wanted: boolean) {
    if (!wanted) {
      const sure = await ask({
        title: t('settings.share_links_turn_off_title'),
        message: t('settings.share_links_turn_off_message'),
        action: t('settings.share_links_turn_off'),
        destructive: true,
      })
      if (!sure) return
    }
    busy = true
    error = null
    try {
      await call('set_share_links', { on: wanted })
      on = wanted
      // An Area's list of Share Links says whether they are off.
      sharing.changed()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }
</script>

<main class="screen">
  <h1>{t('settings.share_links')}</h1>
  <p class="lede">{t('settings.share_links_lede')}</p>

  {#if session.demo}
    <p class="muted">{t('settings.share_links_demo')}</p>
  {:else if loadFailed}
    <p class="muted">{t('settings.share_links_load_failed')}</p>
  {:else if on !== null}
    <div class="stack">
      {#if on}
        <p class="muted" role="status">{t('settings.share_links_on')}</p>
        <div class="controls">
          <button type="button" class="btn" disabled={busy} onclick={() => turn(false)}>{t('settings.share_links_turn_off_button')}</button>
        </div>
      {:else}
        <p class="notice" role="status">{t('share_links.turned_off')}</p>
        <div class="controls">
          <button type="button" class="btn primary" disabled={busy} onclick={() => turn(true)}>{t('settings.share_links_turn_on')}</button>
        </div>
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
    </div>
  {/if}
</main>

<style>
  .muted,
  .notice,
  .error {
    margin: 0;
  }

  .error {
    color: var(--color-danger);
  }
</style>
