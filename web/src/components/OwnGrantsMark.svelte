<script lang="ts">
  /* The lock beside the title of a Page or Folder that broke Inheritance, for those who may change its Grants. */
  import Icon from './Icon.svelte'
  import { t } from '../lib/i18n.svelte'
</script>

<span class="mark" role="img" aria-label={t('own_grants_mark.label')} title={t('own_grants_mark.label')}><Icon name="lock" size={13} /></span>

<style>
  .mark {
    display: inline-flex;
    flex: none;
    margin-left: var(--space-1);
    color: var(--color-muted);
  }
</style>
