<script lang="ts">
  /*
   * Every result for a query. The query lives in the address, so a search can
   * be shared. A leading > turns the field into the command palette, which
   * stays out of the address.
   */
  import CommandList from '../components/CommandList.svelte'
  import ReplaceDialog from '../components/ReplaceDialog.svelte'
  import SearchField from '../components/SearchField.svelte'
  import SearchResults from '../components/SearchResults.svelte'
  import { t } from '../lib/i18n.svelte'
  import { commandFilter } from '../lib/commands'
  import { liveSearch } from '../lib/liveSearch.svelte'
  import { commandPalette } from '../lib/palette.svelte'
  import { router } from '../lib/router.svelte'
  import { findFromQuery } from '../lib/replace'
  import { searchAddress } from '../lib/routes'
  import { session } from '../lib/session.svelte'

  /** The query in the address. */
  const { query }: { query: string } = $props()

  let value = $state('')

  const LIST = 'search-screen-commands'

  const palette = commandPalette(
    {
      get value() {
        return value
      },
      set(changed) {
        value = changed
      },
    },
    () => (document.activeElement as HTMLElement | null)?.blur(),
  )

  // The field follows the address, as when going back, unless the address only says what was just typed or the field is the palette.
  $effect(() => {
    if (!palette.active && query !== value.trim()) value = query
  })

  /** What is typed goes into the field and into the address in one step, so neither is ever behind the other. */
  function type(typed: string) {
    value = typed
    if (commandFilter(typed) === null && !palette.step) router.rewrite(searchAddress(typed.trim()))
  }

  const markedOption = $derived(
    palette.step?.kind === 'text' ? undefined : palette.groups.flatMap(group => group.options)[palette.marked],
  )

  /** The most results the search operation returns for one query. */
  const MOST = 100

  const search = liveSearch(() => ({ query, limit: MOST }))

  let replaceDialog: ReturnType<typeof ReplaceDialog>

  $effect(() => {
    document.title = t('document.title', { screen: t('search_screen.title') })
  })
</script>

<main>
  <SearchField
    bind:value={() => value, type}
    placeholder={palette.step?.label ?? t('command_palette.search_every_area_placeholder')}
    aria-label={palette.step?.label ?? (palette.active ? t('command_palette.commands') : t('search_field.search_every_area'))}
    role={palette.active ? 'combobox' : undefined}
    aria-expanded={palette.active ? true : undefined}
    aria-controls={palette.active ? LIST : undefined}
    aria-autocomplete={palette.active ? 'list' : undefined}
    aria-activedescendant={palette.active && markedOption ? `${LIST}-${palette.marked}` : undefined}
    oninput={() => palette.typed()}
    onkeydown={event => {
      if (palette.keydown(event)) return
      // Not every browser clears a search field on Escape by itself.
      if (event.key === 'Escape') type('')
    }}
  />

  {#if palette.active}
    <div class="commands">
      <CommandList
        groups={palette.groups}
        step={palette.step}
        marked={palette.marked}
        error={palette.error}
        filter={palette.step ? value : value.slice(1)}
        available={palette.available}
        listbox={LIST}
      />
    </div>
  {:else if query.trim() && search.error}
    <p class="count" role="alert">{search.error}</p>
  {:else if query.trim() && search.results}
    {@const results = search.results}
    <div class="above">
      <p class="count" role="status">
        {#if results.length === 0}
          {t('search_screen.nothing_matches', { query: search.answered })}
        {:else if search.more}
          {t('search_screen.best_results', { count: results.length, query: search.answered })}
        {:else}
          {t('search_screen.result_count', { count: results.length, query: search.answered })}
        {/if}
      </p>
      {#if session.member}
        <button
          type="button"
          class="btn"
          onclick={() => replaceDialog.open(findFromQuery(search.answered), results.map(result => result.page_id))}
        >
          {t('search_screen.replace')}
        </button>
      {/if}
    </div>
    <SearchResults {results} />
  {/if}
</main>

<ReplaceDialog bind:this={replaceDialog} />

<style>
  main {
    max-width: calc(var(--width-text) + 2 * var(--space-6));
    margin: 0 auto;
    padding: var(--space-10) var(--space-6) var(--space-16);
  }

  .commands {
    margin-top: var(--space-4);
  }

  .above {
    display: flex;
    align-items: baseline;
    gap: var(--space-3);
    margin: var(--space-6) var(--space-3) var(--space-2);
  }

  .count {
    flex: 1;
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-s);
  }

  @media (max-width: 800px) {
    main {
      padding: var(--space-6) var(--space-4) var(--space-12);
    }
  }
</style>
