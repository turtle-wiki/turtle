<script lang="ts">
  /*
   * The imports into an Area in a dialog, for whoever reads the Area but is
   * not its Admin; its Admins find them in Area settings.
   */
  import { areaName } from '../lib/areaName'
  import { t } from '../lib/i18n.svelte'
  import type { Area } from '../lib/operations.gen'
  import ImportsList from './ImportsList.svelte'

  const { onundone }: { /** Called once an import was undone, to load the tree again. */ onundone?: () => void } = $props()

  let dialog: HTMLDialogElement
  let area = $state.raw<Area | null>(null)
  /** Counts the openings, so the list loads anew each time. */
  let opened = $state(0)

  /** Opens the dialog for an Area and loads its imports. */
  export function open(of: Area) {
    area = of
    opened++
    dialog.showModal()
  }
</script>

<dialog bind:this={dialog} closedby="any" aria-labelledby="imports-title">
  <div class="dialog-body">
    <h2 id="imports-title">{t('imports_dialog.heading', { area: area ? areaName(area) : '' })}</h2>
    {#if area}
      {#key opened}
        <ImportsList areaId={area.id} {onundone} onleave={() => dialog.close()} />
      {/key}
    {/if}
    <div class="dialog-actions">
      <button type="button" class="btn" onclick={() => dialog.close()}>{t('common.close')}</button>
    </div>
  </div>
</dialog>

<style>
  h2 {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
