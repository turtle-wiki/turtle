<script lang="ts">
  import { untrack } from 'svelte'
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { Area, OfferedTemplate } from '../lib/operations.gen'
  import { areaName } from '../lib/areaName'
  import { setDefaultTemplate, startsFrom } from '../lib/templates'
  import TemplateSelect from './TemplateSelect.svelte'

  /**
   * Where an Admin of an Area chooses, in Area settings, the Template its new
   * Pages start from, among those offered there, or an empty Page again.
   */
  const props: {
    area: Area
    /** The Area as it is once the choice is saved. */
    onchange: (area: Area) => void
  } = $props()
  const areaId = untrack(() => props.area.id)

  let templates = $state.raw<OfferedTemplate[] | null>(null)
  /** The ID of the Template chosen; empty for an empty Page. */
  let templateId = $state('')
  /** What is saved, to tell whether there is a change to save. */
  let saved = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)

  async function load() {
    // Not templatesFor, which answers none when they cannot be listed: here
    // that would tell the Admin there is no Template to choose.
    try {
      const offered = (await call('list_templates', { area_id: areaId })).templates
      templates = offered
      templateId = saved = startsFrom(offered)
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    }
  }
  void load()

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = null
    try {
      props.onchange(await setDefaultTemplate(areaId, templateId || null))
      saved = templateId
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }
</script>

<section class="section stack" aria-labelledby="default-template-title">
  <h2 class="section-title" id="default-template-title">{t('area_settings.template_heading')}</h2>
  {#if templates?.length}
    <form class="stack" onsubmit={submit}>
      <label>
        <span>{t('templates.default_heading', { name: areaName(props.area) })}</span>
        <TemplateSelect {templates} bind:value={templateId} />
      </label>
      <p class="hint">{t('templates.default_hint')}</p>
      <button type="submit" class="btn" disabled={busy || templateId === saved}>{t('common.save')}</button>
    </form>
  {:else if templates}
    <p class="muted">{t('templates.default_none')}</p>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
</section>

<style>
  label {
    display: grid;
    gap: var(--space-2);
    font-size: var(--text-s);
    font-weight: var(--weight-medium);
  }

  form > p,
  .error {
    margin: 0;
  }
</style>
