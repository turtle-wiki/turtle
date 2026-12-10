<script lang="ts">
  /*
   * An icon of the palette an Area's mark chooses from. They are Lucide's
   * (ISC, see src/icons/lucide/LICENSE), drawn as their files have them, on
   * 24 units, apart from Icon.svelte's, which are drawn for Turtle on 16.
   * The drawing comes from those files alone, never from what is stored.
   */
  const { drawing, size }: { drawing: string; size: number } = $props()
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {@html drawing}
</svg>

<style>
  svg {
    flex: none;
    display: block;
  }
</style>
