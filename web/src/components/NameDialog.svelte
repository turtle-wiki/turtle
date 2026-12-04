<script lang="ts">
  import { tick } from 'svelte'
  import { t } from '../lib/i18n.svelte'
  import { OperationError } from '../lib/ops'
  import type { OfferedTemplate } from '../lib/operations.gen'
  import { groupTemplates } from '../lib/templates'

  /**
   * A small dialog that asks for one name and acts on it: a new Area, Page or
   * Folder, or a new name for one. For a new Page it also offers what to start
   * from, an empty Page or one of the Templates, when there are any.
   */
  const {
    label,
    action,
    onsubmit,
  }: {
    /** What the name is for. */
    label: string
    /** What the button says. */
    action: string
    /** Runs the operation, with the Template chosen to start from, if any. If it fails the dialog stays open and says why. */
    onsubmit: (name: string, templateId?: string) => Promise<void>
  } = $props()

  let dialog: HTMLDialogElement
  let input: HTMLInputElement
  let name = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  let templates = $state.raw<OfferedTemplate[]>([])
  /** The ID of the Template to start from; empty for an empty Page. */
  let templateId = $state('')
  const grouped = $derived(groupTemplates(templates))

  /**
   * Opens the dialog. A name given here is filled in and selected, so typing
   * replaces it. `offered` are the Templates to choose from; with none, only
   * the name is asked for.
   */
  export async function open(initial = '', offered: OfferedTemplate[] = []) {
    name = initial
    templates = offered
    templateId = ''
    error = null
    dialog.showModal()
    // The name reaches the field once Svelte has updated it.
    await tick()
    input.select()
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = null
    try {
      await onsubmit(name.trim(), templateId || undefined)
      dialog.close()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }
</script>

<dialog bind:this={dialog} closedby="any">
  <form class="dialog-body" onsubmit={submit}>
    <label>
      <span>{label}</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:this={input} bind:value={name} autocomplete="off" autofocus />
    </label>
    {#if templates.length}
      <label>
        <span>{t('templates.start_from')}</span>
        <select class="input" bind:value={templateId}>
          <option value="">{t('templates.empty_page')}</option>
          {#if grouped.area.length}
            <optgroup label={t('templates.of_area')}>
              {#each grouped.area as template (template.id)}
                <option value={template.id}>{template.title}</option>
              {/each}
            </optgroup>
          {/if}
          {#if grouped.workspace.length}
            <optgroup label={t('templates.of_workspace')}>
              {#each grouped.workspace as template (template.id)}
                <option value={template.id}>{t('templates.option_in_area', { title: template.title, area: template.area_name })}</option>
              {/each}
            </optgroup>
          {/if}
        </select>
      </label>
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <div class="dialog-actions">
      <button type="button" class="btn" onclick={() => dialog.close()}>{t('common.cancel')}</button>
      <button type="submit" class="btn primary" disabled={busy || !name.trim()}>{action}</button>
    </div>
  </form>
</dialog>

<style>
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

  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-m);
  }
</style>
