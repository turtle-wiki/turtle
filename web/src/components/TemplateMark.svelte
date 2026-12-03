<script lang="ts">
  /* The mark beside the title of a Page that is a Template, saying for what. */
  import Icon from './Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import type { TemplateFor } from '../lib/operations.gen'

  const { template }: { template: TemplateFor } = $props()
  const label = $derived(t(template === 'workspace' ? 'templates.mark_workspace' : 'templates.mark_area'))
</script>

<span class="mark" role="img" aria-label={label} title={label}><Icon name="template" size={13} /></span>

<style>
  .mark {
    display: inline-flex;
    flex: none;
    margin-left: var(--space-1);
    color: var(--color-muted);
  }
</style>
