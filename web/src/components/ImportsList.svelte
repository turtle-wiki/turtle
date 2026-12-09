<script lang="ts">
  /*
   * The imports into an Area, newest first: where each came from, when and
   * by whom, how much of it is still there, a link to its report, and for
   * someone who may change all that it created a way to undo it. Area
   * settings shows it, and the Imports dialog for whoever is not Admin of the Area.
   */
  import { untrack } from 'svelte'
  import { locale, t } from '../lib/i18n.svelte'
  import { importsOf, pagesAndFolders, reportLabel, startedBy, undoImport } from '../lib/imports'
  import { OperationError } from '../lib/ops'
  import type { ImportRecord } from '../lib/operations.gen'
  import { router } from '../lib/router.svelte'
  import { pageAddress } from '../lib/routes'

  const props: {
    areaId: string
    /** Called once an import was undone, to load the tree again. */
    onundone?: () => void
    /** Called when a report is opened, so a dialog can close. */
    onleave?: () => void
  } = $props()
  const areaId = untrack(() => props.areaId)

  let imports = $state.raw<ImportRecord[] | null>(null)
  let error = $state<string | null>(null)
  let busy = $state(false)

  async function load() {
    try {
      imports = await importsOf(areaId)
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('imports_dialog.not_loaded')
    }
  }
  void load()

  async function undo(record: ImportRecord) {
    busy = true
    try {
      if (await undoImport(record)) {
        props.onundone?.()
        await load()
      }
    } finally {
      busy = false
    }
  }

  function openReport(event: MouseEvent, address: string) {
    router.follow(event, address)
    // A report opened in a new tab leaves the dialog open in this one.
    if (event.defaultPrevented) props.onleave?.()
  }

  /** When an import was started, by whom, and what is left of it. */
  function metaOf(record: ImportRecord): string {
    const parts = [when(record.started_at), startedBy(record.started_by)]
    parts.push(record.undone_at ? t('imports_dialog.undone', { when: when(record.undone_at) }) : pagesAndFolders(record.created_count))
    return parts.filter(Boolean).join(' · ')
  }

  function when(seconds: number): string {
    return new Date(seconds * 1000).toLocaleString(locale(), { dateStyle: 'medium', timeStyle: 'short' })
  }
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{:else if !imports}
  <p class="hint">{t('imports_dialog.loading')}</p>
{:else if imports.length === 0}
  <p class="hint">{t('imports_dialog.none')}</p>
{:else}
  <ul class="imports">
    {#each imports as record (record.id)}
      {@const report = record.report_page_id ? pageAddress(record.report_page_id, reportLabel()) : null}
      <li class="import">
        <div class="what">
          <span class="source">{t('imports_dialog.from', { source: record.source })}</span>
          <span class="meta">{metaOf(record)}</span>
        </div>
        <div class="actions">
          {#if report}
            <a class="btn" href={report} onclick={event => openReport(event, report)}>{t('imports_dialog.report')}</a>
          {/if}
          {#if record.undoable}
            <button type="button" class="btn" disabled={busy} onclick={() => undo(record)}>{t('imports_dialog.undo')}</button>
          {/if}
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .imports {
    display: grid;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .import {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: var(--line) solid var(--color-line);
    border-radius: var(--radius-m);
  }

  .what {
    display: grid;
    gap: var(--space-1);
    min-width: 0;
  }

  .source {
    overflow-wrap: anywhere;
    font-size: var(--text-m);
    font-weight: var(--weight-medium);
  }

  .meta {
    color: var(--color-muted);
    font-size: var(--text-s);
  }

  .actions {
    display: flex;
    flex-shrink: 0;
    gap: var(--space-2);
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
