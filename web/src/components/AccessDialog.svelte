<script lang="ts">
  /*
   * Who has access to a Page or Folder. An Admin of its Area breaks its
   * Inheritance, giving it Grants of its own that start as a copy of the ones
   * it inherited and then change apart from the Area, or restores it. The
   * Admin of a Page or Folder with Grants of its own changes them.
   */
  import { ask } from '../lib/confirm.svelte'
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
      reportFailure(caught, 'The change was saved, but the tree could not be loaded again. Reload the page to see it.')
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
      error = caught instanceof OperationError ? caught.message : 'Something went wrong. Try again.'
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
      title: `Restore the Inheritance of ${entry.title}?`,
      message: `Its own Grants are removed. It and what is beneath it take the Grants of what is above it in ${area.name} again.`,
      action: 'Restore Inheritance',
    })
    if (yes) await run(() => call('restore_inheritance', { entry_id: entry.id }), false)
  }

  /** The caller is no longer Admin of it: they have nothing left to change here. */
  async function lostAdmin() {
    dialog.close()
    await treeChanged()
  }
</script>

<dialog bind:this={dialog} closedby="any" aria-label={target ? `Access to ${target.entry.title}` : 'Access'}>
  {#if target}
    <div class="dialog-body">
      <p class="heading">Access to {target.entry.title}</p>
      {#if own}
        <p class="muted">
          It has Grants of its own: only those listed here can open it and what is beneath it. Admins of {target.area.name} always can.
        </p>
        {#key shown}
          <Grants areaId={target.area.id} entryId={target.entry.id} onrolechange={lostAdmin} />
        {/key}
      {:else}
        <p class="muted">
          It inherits the Grants of what is above it in {target.area.name}. Breaking its Inheritance gives it Grants of its own, starting as a copy of those.
        </p>
      {/if}
      {#if error}
        <p class="error" role="alert">{error}</p>
      {/if}
      <div class="dialog-actions">
        {#if adminOfArea && own}
          <button type="button" class="btn" disabled={busy} onclick={restoreInheritance}>Restore Inheritance</button>
        {:else if adminOfArea}
          <button type="button" class="btn" disabled={busy} onclick={breakInheritance}>Break Inheritance</button>
        {/if}
        <button type="button" class="btn primary" onclick={() => dialog.close()}>Done</button>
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
