<script lang="ts">
  /*
   * The "?" at the end of a search field: it shows, on request only, what a
   * query can say besides plain words. Plain words are all most people need,
   * so nothing of this is offered up front.
   */
  import { t } from '../lib/i18n.svelte'
  import type { MessageKey } from '../lib/i18n.svelte'
  import { SEARCH_DOCUMENTATION } from '../lib/documentation'
  import { place } from '../lib/menu'

  const ROWS: [MessageKey, MessageKey][] = [
    ['search_syntax.tag_example', 'search_syntax.tag'],
    ['search_syntax.title_example', 'search_syntax.title'],
    ['search_syntax.phrase_example', 'search_syntax.phrase'],
    ['search_syntax.exclude_example', 'search_syntax.exclude'],
    ['search_syntax.or_example', 'search_syntax.or'],
    ['search_syntax.area_example', 'search_syntax.area'],
    ['search_syntax.path_example', 'search_syntax.path'],
    ['search_syntax.status_example', 'search_syntax.status'],
    ['search_syntax.by_example', 'search_syntax.by'],
    ['search_syntax.date_example', 'search_syntax.date'],
    ['search_syntax.has_example', 'search_syntax.has'],
    ['search_syntax.links_to_example', 'search_syntax.links_to'],
  ]

  const id = `search-syntax-${Math.random().toString(36).slice(2)}`
  let button: HTMLButtonElement
  let popover: HTMLDivElement
  let open = $state(false)

  function toggled(event: ToggleEvent) {
    open = event.newState === 'open'
    if (open) place(popover, button)
  }
</script>

<button
  type="button"
  class="help"
  aria-label={t('search_syntax.button')}
  title={t('search_syntax.button')}
  aria-expanded={open}
  popovertarget={id}
  bind:this={button}
  onmousedown={event => event.preventDefault()}>?</button
>
<!-- A press in the help must not take the focus from the search field either: in the sidebar the "?" shows only while the field has the focus or a query, so the help would be gone before the click. -->
<div
  {id}
  class="syntax"
  popover
  role="dialog"
  aria-label={t('search_syntax.heading')}
  bind:this={popover}
  ontoggle={toggled}
  onmousedown={event => event.preventDefault()}
>
  <p class="heading">{t('search_syntax.heading')}</p>
  <p class="intro">{t('search_syntax.intro')}</p>
  <table>
    <tbody>
      {#each ROWS as [example, meaning] (example)}
        <tr>
          <td><code>{t(example)}</code></td>
          <td>{t(meaning)}</td>
        </tr>
      {/each}
    </tbody>
  </table>
  <a href={SEARCH_DOCUMENTATION} target="_blank" rel="noopener">{t('search_syntax.documentation')}</a>
</div>

<style>
  .help {
    flex: none;
    display: inline-grid;
    place-items: center;
    width: var(--size-search-help);
    height: var(--size-search-help);
    padding: 0;
    border: var(--line) solid var(--color-line);
    border-radius: 50%;
    background: none;
    color: var(--color-muted);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    line-height: 1;
  }

  .help:hover,
  .help[aria-expanded='true'] {
    border-color: var(--color-line-strong);
    color: var(--color-text);
  }

  .syntax {
    position: fixed;
    width: var(--width-search-help);
    max-width: var(--width-floating-max);
    padding: var(--space-3);
    font-size: var(--text-s);
  }

  .heading {
    margin: 0 0 var(--space-1);
    font-weight: var(--weight-medium);
  }

  .intro {
    margin: 0 0 var(--space-2);
    color: var(--color-muted);
  }

  table {
    width: 100%;
    margin-bottom: var(--space-2);
    border-collapse: collapse;
  }

  td {
    padding: var(--space-1) 0;
    vertical-align: top;
    border-top: var(--line) solid var(--color-line);
  }

  td:first-child {
    padding-right: var(--space-3);
  }

  code {
    white-space: pre;
  }
</style>
