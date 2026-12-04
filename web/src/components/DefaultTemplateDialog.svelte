<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { Area, OfferedTemplate } from '../lib/operations.gen'
  import { areaName } from '../lib/areaName'
  import { setDefaultTemplate, startsFrom } from '../lib/templates'
  import TemplateSelect from './TemplateSelect.svelte'

  /**
   * Where an Admin of an Area chooses the Template its new Pages start from,
   * among those offered there, or an empty Page again.
   */
  const { onchange }: { /** The Area as it is once the choice is saved. */ onchange: (area: Area) => void } = $props()

  let dialog: HTMLDialogElement
  let area = $state.raw<Area | null>(null)
  let templates = $state.raw<OfferedTemplate[]>([])
  /** The ID of the Template chosen; empty for an empty Page. */
  let templateId = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)

  export async function open(of: Area) {
    // Not templatesFor, which answers none when they cannot be listed: here
    // that would tell the Admin there is no Template to choose.
    let offered: OfferedTemplate[] = []
    let failed: string | null = null
    try {
      offered = (await call('list_templates', { area_id: of.id })).templates
    } catch (caught) {
      failed = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    }
    area = of
    templates = offered
    templateId = startsFrom(offered)
    error = failed
    dialog.showModal()
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (!area) return
    busy = true
    error = null
    try {
      onchange(await setDefaultTemplate(area.id, templateId || null))
      dialog.close()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }
</script>

<dialog bind:this={dialog} closedby="any" aria-label={t('templates.default_heading', { name: area ? areaName(area) : '' })}>
  <form class="dialog-body" onsubmit={submit}>
    {#if templates.length}
      <label>
        <span>{t('templates.default_heading', { name: area ? areaName(area) : '' })}</span>
        <TemplateSelect {templates} bind:value={templateId} />
      </label>
      <p class="hint">{t('templates.default_hint')}</p>
    {:else}
      <p class="heading">{t('templates.default_heading', { name: area ? areaName(area) : '' })}</p>
      {#if !error}
        <p class="hint">{t('templates.default_none')}</p>
      {/if}
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <div class="dialog-actions">
      {#if templates.length}
        <button type="button" class="btn" onclick={() => dialog.close()}>{t('common.cancel')}</button>
        <button type="submit" class="btn primary" disabled={busy}>{t('common.save')}</button>
      {:else}
        <button type="button" class="btn" onclick={() => dialog.close()}>{t('common.close')}</button>
      {/if}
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

  .heading {
    margin: 0;
    font-size: var(--text-s);
    font-weight: var(--weight-medium);
  }

  .hint {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-m);
  }

  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-m);
  }
</style>
