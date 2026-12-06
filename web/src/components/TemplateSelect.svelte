<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import type { OfferedTemplate } from '../lib/operations.gen'
  import { groupTemplates } from '../lib/templates'

  /**
   * Chooses what a new Page starts from: an empty Page, or one of the
   * Templates offered, the Area's own apart from those of the whole
   * Workspace. The Area's default Template says that it is.
   */
  let {
    templates,
    value = $bindable(),
  }: {
    templates: OfferedTemplate[]
    /** The ID of the Template chosen; empty for an empty Page. */
    value: string
  } = $props()

  const grouped = $derived(groupTemplates(templates))

  function name(template: OfferedTemplate, title: string): string {
    return template.is_default ? t('templates.option_default', { title }) : title
  }
</script>

<select class="input" bind:value>
  <option value="">{t('templates.empty_page')}</option>
  {#if grouped.area.length}
    <optgroup label={t('templates.of_area')}>
      {#each grouped.area as template (template.id)}
        <option value={template.id}>{name(template, template.title)}</option>
      {/each}
    </optgroup>
  {/if}
  {#if grouped.workspace.length}
    <optgroup label={t('templates.of_workspace')}>
      {#each grouped.workspace as template (template.id)}
        <option value={template.id}>{name(template, t('templates.option_in_area', { title: template.title, area: template.area_name }))}</option>
      {/each}
    </optgroup>
  {/if}
</select>

<style>
  select {
    height: var(--space-8);
    font-size: var(--text-base);
  }

  select:focus {
    outline: none;
    border-color: var(--color-focus);
    box-shadow: 0 0 0 var(--ring) var(--color-focus-soft);
  }
</style>
