<script lang="ts">
  /*
   * The title of an open Page. Someone who may change the Page renames it here
   * by clicking the title, or pressing Enter on it, and typing: Enter or
   * leaving the field saves, Escape gives the old title back. Anyone else
   * sees a plain heading. Rename in the Entry menu does the same.
   */
  import { tick } from 'svelte'
  import { t } from '../lib/i18n.svelte'
  import type { Area, Page } from '../lib/operations.gen'
  import { renameByTitle } from '../lib/pageTitle'

  const {
    page,
    editable,
    onrename,
  }: {
    page: Pick<Page, 'id' | 'title'> & { area: Pick<Area, 'id'> }
    /** Whether the title can be changed here. */
    editable: boolean
    /** Called with the title Turtle kept, once the Page is renamed. */
    onrename: (title: string) => void
  } = $props()

  let editing = $state(false)
  let saving = $state(false)
  let typed = $state('')
  /** The title when editing began: the Page may be renamed elsewhere meanwhile, and that rename is not ours to undo. */
  let before = ''
  /** Set when Enter was pressed on an empty title, which is refused. */
  let empty = $state(false)
  let input = $state<HTMLInputElement>()
  let button = $state<HTMLButtonElement>()

  async function edit() {
    before = page.title
    typed = before
    empty = false
    editing = true
    await tick()
    input?.select()
  }

  /** Ends editing; the title takes the focus back unless the person moved it elsewhere. */
  async function stop(refocus: boolean) {
    editing = false
    empty = false
    if (!refocus) return
    await tick()
    button?.focus()
  }

  /** Saves what was typed. Leaving the field with a refused title gives the old one back; Enter keeps the field open and says why. */
  async function save(leaving: boolean) {
    if (!editing || saving) return
    saving = true
    const change = await renameByTitle(page, before, typed)
    saving = false
    // The person may have moved on while Turtle answered; the blur then was ignored, so ask where the focus is.
    const staying = !leaving && document.activeElement === input
    // A refused title stays in the field to be put right, as the Rename dialog keeps it.
    if ((change.kind === 'empty' || change.kind === 'failed') && staying) {
      empty = change.kind === 'empty'
      return
    }
    if (change.kind === 'renamed') onrename(change.title)
    await stop(staying)
  }

  function keydown(event: KeyboardEvent) {
    if (event.isComposing) return
    if (event.key === 'Enter') {
      event.preventDefault()
      void save(false)
    } else if (event.key === 'Escape') {
      event.preventDefault()
      event.stopPropagation()
      // A rename already sent cannot be called back, so the old title cannot be given back either.
      if (saving) return
      void stop(true)
    }
  }
</script>

<h1 class="title">
  {#if editing}
    <input
      bind:this={input}
      bind:value={typed}
      readonly={saving}
      autocomplete="off"
      aria-label={t('page_view.title_label')}
      aria-invalid={empty}
      aria-describedby={empty ? 'page-title-empty' : undefined}
      oninput={() => (empty = false)}
      onkeydown={keydown}
      onblur={() => {
        // Switching to another window takes the focus too, half way through typing; the field gets it back on return.
        if (document.hasFocus()) void save(true)
      }}
    />
  {:else if editable}
    <button bind:this={button} type="button" title={t('page_view.title_hint')} onclick={edit}>{page.title}</button>
  {:else}
    {page.title}
  {/if}
</h1>
{#if empty}
  <p id="page-title-empty" class="empty" role="alert">{t('page_view.title_empty')}</p>
{/if}

<style>
  .title {
    margin: 0;
    font-size: var(--text-h1);
    font-weight: var(--weight-strong);
    line-height: var(--leading-tight);
    letter-spacing: var(--tracking-display);
    overflow-wrap: anywhere;
  }

  /* The title looks the same whether it is read, offered for renaming or being typed. A field is one line, so a title that wraps shows on one line while it is typed. */
  button,
  input {
    display: block;
    box-sizing: content-box;
    width: 100%;
    margin: 0 calc(-1 * var(--space-1));
    padding: 0 var(--space-1);
    border: 0;
    border-radius: var(--radius-m);
    background: none;
    font: inherit;
    letter-spacing: inherit;
    text-align: start;
    overflow-wrap: anywhere;
  }

  button {
    cursor: text;
  }

  button:hover {
    background: var(--color-hover);
  }

  input {
    height: auto;
    box-shadow: 0 0 0 var(--ring) var(--color-focus-soft);
  }

  input:focus {
    outline: none;
    box-shadow: 0 0 0 var(--ring) var(--color-focus);
  }

  .empty {
    margin: var(--space-2) 0 0;
    color: var(--color-danger);
    font-size: var(--text-m);
  }

  @media (max-width: 800px) {
    .title {
      font-size: var(--text-h2);
    }
  }
</style>
