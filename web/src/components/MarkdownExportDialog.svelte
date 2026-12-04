<script lang="ts">
  /*
   * Asks whether an Export as Markdown holds the Comments on its Pages,
   * then exports it and saves the ZIP. They are left out unless chosen: an
   * Export is often handed to others, and Comments are what a team said
   * among itself.
   */
  import { exportToFile } from '../lib/exporting'
  import { t } from '../lib/i18n.svelte'

  let dialog: HTMLDialogElement
  let target = $state<{ area_id: string; entry_id?: string; title: string } | null>(null)
  let comments = $state(false)
  let busy = $state(false)

  /** Opens the dialog for an Area, or for the Subtree of an Entry in it; `title` names what is exported. */
  export function open(area_id: string, entry_id: string | undefined, title: string) {
    target = { area_id, entry_id, title }
    comments = false
    dialog.showModal()
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (!target || busy) return
    busy = true
    try {
      const { area_id, entry_id, title } = target
      // A failure is told in a toast, which names what was exported.
      await exportToFile({ area_id, ...(entry_id ? { entry_id } : {}), comments }, title)
      dialog.close()
    } finally {
      busy = false
    }
  }
</script>

<dialog
  bind:this={dialog}
  closedby="any"
  aria-label={target ? t('markdown_export_dialog.heading', { title: target.title }) : t('markdown_export_dialog.label')}
>
  <form class="dialog-body" onsubmit={submit}>
    <p class="heading">{t('markdown_export_dialog.heading', { title: target?.title ?? '' })}</p>
    <label class="check"><input type="checkbox" bind:checked={comments} /> {t('markdown_export_dialog.comments')}</label>
    <p class="hint">{t('markdown_export_dialog.comments_hint')}</p>
    <div class="dialog-actions">
      <button type="button" class="btn" onclick={() => dialog.close()}>{t('common.cancel')}</button>
      <button type="submit" class="btn primary" disabled={busy}>
        {busy ? t('markdown_export_dialog.exporting') : t('markdown_export_dialog.export')}
      </button>
    </div>
  </form>
</dialog>

<style>
  .heading {
    margin: 0;
    font-weight: var(--weight-strong);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .hint {
    margin: 0;
  }
</style>
