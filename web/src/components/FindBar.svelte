<script lang="ts">
  /*
   * Finding text in the Page, and replacing it where the Page can be edited.
   * Ctrl+F (⌘F) opens the bar, Ctrl+H (⌘⌥F) opens it with the replace row.
   * The same shortcut while the bar has the focus goes to the browser, so its
   * own find stays at hand. Escape closes the bar and puts the cursor back in
   * the text. The bar stands above the formatting toolbar, and the Page
   * keeps both in view as it scrolls.
   */
  import type { Editor } from '@tiptap/core'
  import { yUndoPluginKey } from '@tiptap/y-tiptap'
  import { tick, untrack } from 'svelte'
  import { asksForFind, closeSearch, found, replaceAll, replaceCurrent, setSearch, shareReplacement, startAtSelection, stepMatch, type Found } from '../lib/find'
  import { t } from '../lib/i18n.svelte'
  import Icon from './Icon.svelte'

  const {
    editor,
    editable,
    within,
  }: {
    editor: Editor
    /** Whether the Page can be changed: only then is replacing offered. */
    editable: boolean
    /** The part of the screen whose shortcuts open the bar: the Page, but not a side panel (`aside`) in it. */
    within: HTMLElement
  } = $props()

  const mac = /Mac|iPhone|iPad/.test(navigator.platform)

  let open = $state(false)
  let replacing = $state(false)
  let query = $state('')
  let replacement = $state('')
  let matchCase = $state(false)
  let wholeWord = $state(false)
  let now = $state.raw<Found>(untrack(() => found(editor.state)))

  let bar = $state<HTMLDivElement>()
  let queryField = $state<HTMLInputElement>()
  let replaceField = $state<HTMLInputElement>()

  $effect(() => {
    const watched = editor
    const read = () => {
      if (!watched.isDestroyed) now = found(watched.state)
    }
    watched.on('transaction', read)
    return () => void watched.off('transaction', read)
  })

  // What is looked for follows the field and the toggles as they change.
  $effect(() => {
    const search = { query, matchCase, wholeWord }
    if (!open || editor.isDestroyed) return
    editor.view.dispatch(setSearch(editor.state, search))
    void showCurrent()
  })

  /** Scrolls the current match into view, after the editor has drawn it. */
  async function showCurrent() {
    await tick()
    requestAnimationFrame(() => editor.view.dom.querySelector('.find-match.current')?.scrollIntoView({ block: 'center' }))
  }

  async function show(withReplace: boolean) {
    const { from, to, empty } = editor.state.selection
    // What is selected on one line is what is looked for.
    const selected = empty ? '' : editor.state.doc.textBetween(from, to, '\n')
    if (selected && !selected.includes('\n')) {
      // With the bar open already, the search starts over at what is selected.
      editor.view.dispatch(startAtSelection(editor.state))
      query = selected
    }
    replacing = withReplace && editable
    open = true
    await tick()
    const field = replacing && query ? replaceField : queryField
    field?.focus()
    field?.select()
  }

  function close() {
    open = false
    if (!editor.isDestroyed) {
      editor.view.dispatch(closeSearch(editor.state))
      editor.commands.focus()
    }
  }

  function step(direction: 1 | -1) {
    editor.view.dispatch(stepMatch(editor.state, direction))
    void showCurrent()
  }

  /** Makes a replacement one step of its own to undo, apart from typing just before or after it. */
  function asOneStep(change: () => void) {
    const undo = yUndoPluginKey.getState(editor.state)?.undoManager
    undo?.stopCapturing()
    change()
    undo?.stopCapturing()
  }

  function replaceOne() {
    const tr = replaceCurrent(editor.state, replacement)
    if (!tr) return
    asOneStep(() => {
      shareReplacement(editor.state, tr)
      editor.view.dispatch(tr)
    })
    void showCurrent()
  }

  function replaceEvery() {
    const tr = replaceAll(editor.state, replacement)
    if (!tr) return
    asOneStep(() => {
      shareReplacement(editor.state, tr)
      editor.view.dispatch(tr)
    })
  }

  function onwindowkeydown(event: KeyboardEvent) {
    const target = event.target instanceof Node ? event.target : null
    const asked = asksForFind(event, mac)
    if (asked) {
      // A second press in the bar is for the browser's own find.
      if (asked === 'find' && open && bar?.contains(target)) return
      if (!target || !(within.contains(target) || target === document.body)) return
      // A side panel, such as the Markdown or the Versions, shows text the bar cannot find: the browser can.
      if (target instanceof Element && target.closest('aside')) return
      event.preventDefault()
      void show(asked === 'replace')
      return
    }
    if (open && event.key === 'F3' && (within.contains(target) || target === document.body)) {
      event.preventDefault()
      step(event.shiftKey ? -1 : 1)
    }
  }

  function onfieldkeydown(event: KeyboardEvent) {
    // Enter that ends a composition, as with a Japanese or Chinese input method, only ends it.
    if (event.isComposing) return
    if (event.key === 'Enter') {
      event.preventDefault()
      if (event.currentTarget === replaceField && !event.shiftKey) replaceOne()
      else step(event.shiftKey ? -1 : 1)
    }
  }

  function onbarkeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault()
      event.stopPropagation()
      close()
    }
  }

  const count = $derived(
    !query
      ? ''
      : now.matches.length
        ? t('find_bar.count', { current: now.current + 1, count: now.matches.length })
        : t('find_bar.none'),
  )
</script>

<svelte:window onkeydown={onwindowkeydown} />

{#if open}
  <!-- Escape is caught here for every field and button of the bar. -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="find" class:alone={!editable} role="search" aria-label={t('find_bar.label')} bind:this={bar} onkeydown={onbarkeydown}>
    <div class="row">
      <input
        class="input"
        type="search"
        aria-label={t('find_bar.find')}
        placeholder={t('find_bar.find')}
        bind:this={queryField}
        bind:value={query}
        onkeydown={onfieldkeydown}
      />
      <span class="count" aria-live="polite">{count}</span>
      <button type="button" class="tool" title={t('find_bar.previous')} aria-label={t('find_bar.previous')} disabled={!now.matches.length} onclick={() => step(-1)}>
        <span class="up"><Icon name="caret" /></span>
      </button>
      <button type="button" class="tool" title={t('find_bar.next')} aria-label={t('find_bar.next')} disabled={!now.matches.length} onclick={() => step(1)}>
        <Icon name="caret" />
      </button>
      <button type="button" class="btn ghost toggle" aria-pressed={matchCase} title={t('find_bar.match_case')} onclick={() => (matchCase = !matchCase)}>
        {t('find_bar.match_case_short')}
      </button>
      <button type="button" class="btn ghost toggle" aria-pressed={wholeWord} title={t('find_bar.whole_word')} onclick={() => (wholeWord = !wholeWord)}>
        {t('find_bar.whole_word_short')}
      </button>
      {#if editable}
        <button type="button" class="btn ghost" aria-pressed={replacing} onclick={() => (replacing = !replacing)}>
          {t('find_bar.replace')}
        </button>
      {/if}
      <button type="button" class="tool" title={t('find_bar.close')} aria-label={t('find_bar.close')} onclick={close}>
        <Icon name="close" />
      </button>
    </div>
    {#if replacing && editable}
      <div class="row">
        <input
          class="input"
          type="text"
          aria-label={t('find_bar.replace_with')}
          placeholder={t('find_bar.replace_with')}
          bind:this={replaceField}
          bind:value={replacement}
          onkeydown={onfieldkeydown}
        />
        <button type="button" class="btn" disabled={now.current < 0} onclick={replaceOne}>{t('find_bar.replace')}</button>
        <button type="button" class="btn" disabled={!now.matches.length} onclick={replaceEvery}>{t('find_bar.replace_all')}</button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .find {
    display: grid;
    gap: var(--space-1);
    margin: 0 calc(-1 * var(--space-2));
    padding: var(--space-1) var(--space-2);
    border-top: var(--line) solid var(--color-line);
    background: var(--color-bar);
    backdrop-filter: blur(var(--blur-bar)) saturate(180%);
  }

  /* Without the toolbar under it, the bar draws its own lower edge and keeps the text at a distance. */
  .find.alone {
    margin-bottom: var(--space-6);
    border-bottom: var(--line) solid var(--color-line);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
  }

  .input {
    flex: 1;
    min-width: var(--width-find-field);
  }

  .count {
    min-width: var(--width-find-count);
    color: var(--color-muted);
    font-size: var(--text-s);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .tool {
    flex: none;
    display: grid;
    place-items: center;
    width: var(--size-tool);
    height: var(--size-tool);
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--color-text-2);
  }

  .tool:hover:not(:disabled) {
    background: var(--color-hover);
    color: var(--color-text);
  }

  .tool:disabled {
    opacity: 1;
    color: var(--color-faint);
  }

  .up {
    display: grid;
    transform: rotate(180deg);
  }

  .toggle {
    padding: 0 var(--space-2);
    font-size: var(--text-s);
  }
</style>
