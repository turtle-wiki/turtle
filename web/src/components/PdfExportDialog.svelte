<script lang="ts">
  /*
   * Asks for what a PDF Export needs besides what to export, the PDF Style
   * and the subtitle on its cover, and for a Page with entries beneath it
   * whether they come along, then exports it and saves the PDF.
   */
  import { tick } from 'svelte'
  import { exportPdfToFile } from '../lib/exporting'
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { PdfStyle } from '../lib/operations.gen'
  import { defaultPdfStyleId } from '../lib/pdfStyles'

  let dialog: HTMLDialogElement
  let input: HTMLInputElement
  let target = $state<{ area_id: string; entry_id?: string; title: string; subpages: boolean } | null>(null)
  let subtitle = $state('')
  let includeSubpages = $state(true)
  let styles = $state.raw<PdfStyle[]>([])
  let styleId = $state<string | undefined>(undefined)
  let busy = $state(false)
  let error = $state<string | null>(null)

  /**
   * Opens the dialog for an Area, or for the Subtree of an Entry in it;
   * `title` names what is exported. `subpages` says the Entry is a Page with
   * entries beneath it, which may be left out.
   */
  export async function open(area_id: string, entry_id: string | undefined, title: string, subpages = false) {
    target = { area_id, entry_id, title, subpages }
    subtitle = ''
    // Ticked each time: the last choice is not remembered.
    includeSubpages = true
    error = null
    dialog.showModal()
    await tick()
    input.focus()
    try {
      styles = (await call('list_pdf_styles', {})).pdf_styles
      styleId = defaultPdfStyleId(styles)
    } catch {
      // Without the list, the PDF is made with the default PDF Style.
      styles = []
      styleId = undefined
    }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (!target) return
    busy = true
    error = null
    try {
      const { area_id, entry_id, subpages } = target
      const shown = subtitle.trim()
      await exportPdfToFile({
        area_id,
        ...(entry_id ? { entry_id } : {}),
        ...(subpages ? { include_subpages: includeSubpages } : {}),
        ...(shown ? { subtitle: shown } : {}),
        ...(styleId ? { pdf_style_id: styleId } : {}),
      })
      dialog.close()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }
</script>

<dialog bind:this={dialog} closedby="any" aria-label={target ? t('pdf_export_dialog.heading', { title: target.title }) : t('pdf_export_dialog.label')}>
  <form class="dialog-body" onsubmit={submit}>
    <p class="heading">{t('pdf_export_dialog.heading', { title: target?.title ?? '' })}</p>
    <label>
      <span>{t('pdf_export_dialog.subtitle')} <span class="muted">{t('pdf_export_dialog.optional')}</span></span>
      <input bind:this={input} bind:value={subtitle} autocomplete="off" />
    </label>
    {#if styles.length > 0}
      <label>
        <span>{t('pdf_export_dialog.pdf_style')}</span>
        <select bind:value={styleId}>
          {#each styles as style (style.id)}
            <option value={style.id}>{style.is_default ? t('pdf_export_dialog.default_style', { name: style.name }) : style.name}</option>
          {/each}
        </select>
      </label>
    {/if}
    {#if target?.subpages}
      <label class="check"><input type="checkbox" bind:checked={includeSubpages} /> {t('pdf_export_dialog.include_subpages')}</label>
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <div class="dialog-actions">
      <button type="button" class="btn" onclick={() => dialog.close()}>{t('common.cancel')}</button>
      <button type="submit" class="btn primary" disabled={busy}>{busy ? t('pdf_export_dialog.exporting') : t('pdf_export_dialog.export')}</button>
    </div>
  </form>
</dialog>

<style>
  .heading {
    margin: 0;
    font-weight: var(--weight-strong);
  }

  label {
    display: grid;
    gap: var(--space-2);
    font-size: var(--text-s);
    font-weight: var(--weight-medium);
  }

  input,
  select {
    height: var(--space-8);
    font-size: var(--text-base);
  }

  input:focus,
  select:focus {
    outline: none;
    border-color: var(--color-focus);
    box-shadow: 0 0 0 var(--ring) var(--color-focus-soft);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-base);
    font-weight: normal;
  }

  .check input {
    height: auto;
  }

  .muted {
    font-weight: normal;
  }

  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-m);
  }
</style>
