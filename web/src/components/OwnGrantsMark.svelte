<script lang="ts">
  /* The lock beside the title of a Page or Folder that broke Inheritance, for those who may change its Grants. */
  import Icon from './Icon.svelte'
</script>

<span class="mark" role="img" aria-label="Has its own access" title="Has its own access"><Icon name="lock" size={13} /></span>

<style>
  .mark {
    display: inline-flex;
    flex: none;
    margin-left: var(--space-1);
    color: var(--color-muted);
  }
</style>
