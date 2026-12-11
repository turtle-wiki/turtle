<script lang="ts">
  /*
   * Replaces text across Pages in three steps: what to find and where (the
   * Pages a search found, or an Area or a Subtree of it), a list of every
   * match to uncheck what should stay, and what was done. Each step is one
   * call of replace_in_pages; nothing changes before the last.
   */
  import { t } from '../lib/i18n.svelte'
  import { areaName } from '../lib/areaName'
  import { placesBeneath } from '../lib/move'
  import { navigation } from '../lib/navigation.svelte'
  import { call, OperationError, type Input } from '../lib/ops'
  import type { PageMatches, Replaced } from '../lib/operations.gen'
  import { confirmed, MOST_REPLACEMENTS, nothingLeftOut, replacing, summary, type LeftOut } from '../lib/replace'
  import { router } from '../lib/router.svelte'
  import { pageAddress } from '../lib/routes'

  let dialog: HTMLDialogElement
  let step = $state<'ask' | 'matches' | 'done'>('ask')
  let find = $state('')
  let replaceWith = $state('')
  let matchCase = $state(false)
  let wholeWord = $state(false)
  /** The Pages the search found, to replace in; empty when there were none. */
  let found = $state.raw<string[]>([])
  let where = $state<'found' | 'area'>('found')
  let areaId = $state('')
  /** A Page or Folder of the Area to replace beneath; '' for all of it. */
  let entryId = $state('')
  let listing = $state.raw<Replaced | null>(null)
  let leftOut = $state.raw<LeftOut>(nothingLeftOut())
  let done = $state.raw<Replaced | null>(null)
  let busy = $state(false)
  let error = $state<string | null>(null)

  const areas = $derived(navigation.areas ?? [])
  const tree = $derived(areaId ? navigation.tree(areaId) : undefined)
  const places = $derived(tree ? placesBeneath(tree, '') : [])
  const chosenArea = $derived(areas.find(area => area.id === areaId))
  const count = $derived(listing ? replacing(listing, leftOut) : 0)

  $effect(() => {
    if (where === 'area' && areaId) void navigation.showTree(areaId)
  })

  /** Opens the dialog to find this text, in the Pages a search found. */
  export function open(text: string, pageIds: string[]) {
    step = 'ask'
    find = text
    replaceWith = ''
    found = pageIds
    where = pageIds.length ? 'found' : 'area'
    entryId = ''
    listing = null
    done = null
    error = null
    if (!navigation.areas) void navigation.refreshAreas().then(() => (areaId ||= navigation.areas?.[0]?.id ?? ''))
    else areaId ||= navigation.areas[0]?.id ?? ''
    dialog.showModal()
  }

  function input(): Input<'replace_in_pages'> {
    const scope =
      where === 'found' ? { page_ids: found } : entryId ? { entry_id: entryId } : { area_id: areaId }
    return { find, replace_with: replaceWith, match_case: matchCase, whole_word: wholeWord, ...scope }
  }

  async function run(work: () => Promise<void>) {
    busy = true
    error = null
    try {
      await work()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }

  function askMatches(event: SubmitEvent) {
    event.preventDefault()
    void run(async () => {
      listing = await call('replace_in_pages', input())
      leftOut = nothingLeftOut()
      step = 'matches'
    })
  }

  function replace(event: SubmitEvent) {
    event.preventDefault()
    if (!listing) return
    const confirm = confirmed(listing, leftOut)
    void run(async () => {
      done = await call('replace_in_pages', { ...input(), confirm })
      step = 'done'
    })
  }

  function togglePage(page: PageMatches, on: boolean) {
    const pages = new Set(leftOut.pages)
    if (on) pages.delete(page.page_id)
    else pages.add(page.page_id)
    leftOut = { ...leftOut, pages }
  }

  function toggleMatch(page: PageMatches, number: number, on: boolean) {
    const matches = new Map(leftOut.matches)
    const numbers = new Set(matches.get(page.page_id) ?? [])
    if (on) numbers.delete(number)
    else numbers.add(number)
    matches.set(page.page_id, numbers)
    leftOut = { ...leftOut, matches }
  }

  /** Where a Page sits: its Area, then the Pages and Folders above it. */
  function placeOf(page: PageMatches): string {
    const area = areas.find(area => area.id === page.area_id)
    return [...(area ? [areaName(area)] : []), ...page.path.map(step => step.title)].join(' › ')
  }

  function openPage(event: MouseEvent, address: string) {
    router.follow(event, address)
    if (event.defaultPrevented) dialog.close()
  }
</script>

<dialog bind:this={dialog} closedby="any" aria-labelledby="replace-title">
  {#if step === 'ask'}
    <form class="dialog-body" onsubmit={askMatches}>
      <h2 id="replace-title">{t('replace_dialog.heading')}</h2>
      <label class="field">
        <span>{t('replace_dialog.find')}</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input type="text" bind:value={find} required autofocus />
      </label>
      <label class="field">
        <span>{t('replace_dialog.replace_with')}</span>
        <input type="text" bind:value={replaceWith} />
      </label>
      <div class="options">
        <label><input type="checkbox" bind:checked={matchCase} /> {t('replace_dialog.match_case')}</label>
        <label><input type="checkbox" bind:checked={wholeWord} /> {t('replace_dialog.whole_word')}</label>
      </div>
      <fieldset>
        <legend>{t('replace_dialog.where')}</legend>
        {#if found.length}
          <label class="choice">
            <input type="radio" name="where" value="found" bind:group={where} />
            {t('replace_dialog.pages_found', { count: found.length })}
          </label>
        {/if}
        <label class="choice">
          <input type="radio" name="where" value="area" bind:group={where} />
          {t('replace_dialog.in_area')}
        </label>
        {#if where === 'area'}
          <div class="scope">
            <label class="field">
              <span>{t('replace_dialog.area')}</span>
              <select bind:value={areaId} onchange={() => (entryId = '')}>
                {#each areas as area (area.id)}
                  <option value={area.id}>{areaName(area)}</option>
                {/each}
              </select>
            </label>
            <label class="field">
              <span>{t('replace_dialog.place')}</span>
              <select bind:value={entryId} disabled={!tree}>
                <option value="">{t('replace_dialog.whole_area', { area: chosenArea ? areaName(chosenArea) : '' })}</option>
                {#each places as { entry, depth } (entry.id)}
                  <option value={entry.id}>{'  '.repeat(depth + 1)}{entry.title}</option>
                {/each}
              </select>
            </label>
            {#if !tree}
              <p class="hint">{t('replace_dialog.loading')}</p>
            {/if}
          </div>
        {/if}
      </fieldset>
      {#if error}
        <p class="error" role="alert">{error}</p>
      {/if}
      <div class="dialog-actions">
        <button type="button" class="btn" onclick={() => dialog.close()}>{t('common.cancel')}</button>
        <button type="submit" class="btn primary" disabled={busy || !find || (where === 'area' && !areaId)}>
          {t('replace_dialog.show_matches')}
        </button>
      </div>
    </form>
  {:else if step === 'matches' && listing}
    <form class="dialog-body" onsubmit={replace}>
      <h2 id="replace-title">{t('replace_dialog.heading')}</h2>
      {#if listing.pages.length === 0}
        <p class="muted" role="status">{t('replace_dialog.nothing', { find })}</p>
      {:else}
        <p class="muted" role="status">
          {t('replace_dialog.found', { count: listing.count, pages: listing.pages.length })}
          {#if listing.too_many}{t('replace_dialog.too_many', { most: MOST_REPLACEMENTS })}{/if}
        </p>
        <ul class="pages">
          {#each listing.pages as page (page.page_id)}
            {@const pageOn = page.may_change && !leftOut.pages.has(page.page_id)}
            <li class:skipped={!page.may_change}>
              <label class="page">
                <input
                  type="checkbox"
                  checked={pageOn}
                  disabled={!page.may_change}
                  aria-label={t('replace_dialog.page_label', { title: page.title })}
                  onchange={event => togglePage(page, event.currentTarget.checked)}
                />
                <span class="title">{page.title}</span>
                <span class="count">{t('replace_dialog.matches', { count: page.count })}</span>
              </label>
              <span class="place">{placeOf(page)}</span>
              {#if !page.may_change}
                <p class="hint">{t('replace_dialog.read_only')}</p>
              {/if}
              {#if page.matches.length}
                <ul class="matches">
                  {#each page.matches as match (match.number)}
                    <li>
                      <label>
                        <input
                          type="checkbox"
                          checked={pageOn && !leftOut.matches.get(page.page_id)?.has(match.number)}
                          disabled={!pageOn}
                          aria-label={t('replace_dialog.match_label', { number: match.number, title: page.title })}
                          onchange={event => toggleMatch(page, match.number, event.currentTarget.checked)}
                        />
                        <span class="snippet"
                          >{match.before}<del>{match.text}</del>{#if replaceWith}<ins>{replaceWith}</ins>{/if}{match.after}</span
                        >
                      </label>
                    </li>
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
      {#if count > MOST_REPLACEMENTS}
        <p class="error" role="alert">{t('replace_dialog.over_limit', { most: MOST_REPLACEMENTS })}</p>
      {/if}
      {#if error}
        <p class="error" role="alert">{error}</p>
      {/if}
      <div class="dialog-actions">
        <button type="button" class="btn" onclick={() => (step = 'ask')}>{t('replace_dialog.back')}</button>
        <button type="submit" class="btn primary" disabled={busy || count === 0 || count > MOST_REPLACEMENTS}>
          {t('replace_dialog.replace', { count })}
        </button>
      </div>
    </form>
  {:else if step === 'done' && done}
    <div class="dialog-body">
      <h2 id="replace-title">{t('replace_dialog.heading')}</h2>
      <div role="status">
        {#each summary(done) as line (line)}
          <p>{line}</p>
        {/each}
      </div>
      {#if done.pages.some(page => page.outcome === 'changed')}
        <ul class="changed">
          {#each done.pages.filter(page => page.outcome === 'changed') as page (page.page_id)}
            {@const address = pageAddress(page.page_id, page.title)}
            <li><a href={address} onclick={event => openPage(event, address)}>{page.title}</a></li>
          {/each}
        </ul>
        <p class="muted">{t('replace_dialog.versions')}</p>
      {/if}
      <div class="dialog-actions">
        <!-- svelte-ignore a11y_autofocus -->
        <button type="button" class="btn primary" autofocus onclick={() => dialog.close()}>{t('replace_dialog.done')}</button>
      </div>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(var(--width-text), var(--width-floating-max));
  }

  .field {
    display: grid;
    gap: var(--space-2);
    font-size: var(--text-s);
    font-weight: var(--weight-medium);
  }

  input[type='text'],
  select {
    height: var(--space-8);
    font-size: var(--text-base);
  }

  .options {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
    font-size: var(--text-m);
  }

  fieldset {
    display: grid;
    gap: var(--space-2);
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  legend {
    margin-bottom: var(--space-2);
    padding: 0;
    font-size: var(--text-s);
    font-weight: var(--weight-medium);
  }

  .choice {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-m);
  }

  .scope {
    display: grid;
    gap: var(--space-3);
    padding-left: var(--space-6);
  }

  .pages {
    display: grid;
    gap: var(--space-3);
    max-height: var(--height-places-max);
    margin: 0;
    padding: var(--space-2);
    overflow-y: auto;
    border: var(--line) solid var(--color-line);
    border-radius: var(--radius-m);
    list-style: none;
  }

  .page {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    font-size: var(--text-m);
    font-weight: var(--weight-medium);
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    margin-left: auto;
    color: var(--color-muted);
    font-size: var(--text-s);
    font-weight: normal;
    white-space: nowrap;
  }

  .place {
    display: block;
    padding-left: var(--space-6);
    color: var(--color-muted);
    font-size: var(--text-s);
  }

  .skipped .title {
    color: var(--color-muted);
  }

  .matches {
    display: grid;
    gap: var(--space-1);
    margin: var(--space-2) 0 0;
    padding-left: var(--space-6);
    list-style: none;
  }

  .matches label {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    font-size: var(--text-s);
  }

  .snippet {
    overflow-wrap: anywhere;
  }

  del {
    color: var(--color-danger);
  }

  ins {
    background: var(--color-accent-soft);
    text-decoration: none;
    font-weight: var(--weight-medium);
  }

  .changed {
    margin: 0;
    padding-left: var(--space-5);
  }

  .hint {
    margin: 0;
    padding-left: var(--space-6);
    color: var(--color-muted);
    font-size: var(--text-s);
  }

  .muted {
    color: var(--color-muted);
  }

  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-m);
  }

  @media (max-width: 800px) {
    .scope,
    .place,
    .hint,
    .matches {
      padding-left: var(--space-4);
    }
  }
</style>
