<script lang="ts">
  /*
   * Who has access to a Page or Folder. An Admin of its Area breaks its
   * Inheritance, giving it Grants of its own that start as a copy of the ones
   * it inherited and then change apart from the Area, or restores it. The
   * Admin of a Page or Folder with Grants of its own changes them.
   */
  import { ask } from '../lib/confirm.svelte'
  import { areaName } from '../lib/areaName'
  import { t } from '../lib/i18n.svelte'
  import { navigation } from '../lib/navigation.svelte'
  import { isAdminOfArea } from '../lib/entryMenu'
  import { call, OperationError } from '../lib/ops'
  import type { Area, Entry } from '../lib/operations.gen'
  import { reportFailure } from '../lib/toasts'
  import Grants from './Grants.svelte'

  let dialog: HTMLDialogElement
  let target = $state.raw<{ entry: Entry; area: Area } | null>(null)
  /** Whether it has Grants of its own, as far as this dialog knows. */
  let own = $state(false)
  let busy = $state(false)
  let error = $state<string | null>(null)
  /** Changes so that the Grants are loaded anew after breaking or restoring Inheritance. */
  let shown = $state(0)

  const adminOfArea = $derived(!!target && isAdminOfArea(target.area))

  export function open(entry: Entry, area: Area) {
    target = { entry, area }
    own = entry.own_grants
    error = null
    shown += 1
    dialog.showModal()
  }

  async function treeChanged() {
    if (!target) return
    try {
      await navigation.loadTree(target.area.id)
    } catch (caught) {
      reportFailure(caught, t('common.tree_not_reloaded'))
    }
  }

  async function run(change: () => Promise<unknown>, ownAfterwards: boolean) {
    busy = true
    error = null
    try {
      await change()
      own = ownAfterwards
      shown += 1
      await treeChanged()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }

  function breakInheritance() {
    if (!target) return
    const entry_id = target.entry.id
    return run(() => call('break_inheritance', { entry_id }), true)
  }

  async function restoreInheritance() {
    if (!target) return
    const { entry, area } = target
    const yes = await ask({
      title: t('access_dialog.restore_title', { title: entry.title }),
      message: t('access_dialog.restore_message', { area: areaName(area) }),
      action: t('access_dialog.restore'),
    })
    if (yes) await run(() => call('restore_inheritance', { entry_id: entry.id }), false)
  }

  /** The caller is no longer Admin of it: they have nothing left to change here. */
  async function lostAdmin() {
    dialog.close()
    await treeChanged()
  }
</script>

<dialog bind:this={dialog} closedby="any" aria-label={target ? t('access_dialog.heading', { title: target.entry.title }) : t('access_dialog.label')}>
  {#if target}
    <div class="dialog-body">
      <p class="heading">{t('access_dialog.heading', { title: target.entry.title })}</p>
      {#if own}
        <p class="muted">{t('access_dialog.own', { area: areaName(target.area) })}</p>
        {#key shown}
          <Grants areaId={target.area.id} entryId={target.entry.id} onrolechange={lostAdmin} />
        {/key}
      {:else}
        <p class="muted">{t('access_dialog.inherits', { area: areaName(target.area) })}</p>
      {/if}
      {#if error}
        <p class="error" role="alert">{error}</p>
      {/if}
      <div class="dialog-actions">
        {#if adminOfArea && own}
          <button type="button" class="btn" disabled={busy} onclick={restoreInheritance}>{t('access_dialog.restore')}</button>
        {:else if adminOfArea}
          <button type="button" class="btn" disabled={busy} onclick={breakInheritance}>{t('access_dialog.break')}</button>
        {/if}
        <button type="button" class="btn primary" onclick={() => dialog.close()}>{t('common.done')}</button>
      </div>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(var(--width-dialog-wide), var(--width-floating-max));
  }

  .heading {
    margin: 0;
    font-weight: var(--weight-strong);
  }

  .muted {
    margin: 0;
  }

  .error {
    margin: 0;
    color: var(--color-danger);
  }
</style>
