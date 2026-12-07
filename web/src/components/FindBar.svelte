<script lang="ts">
  /*
   * Finding text in the Page, and replacing it where the Page can be edited.
   * ⌘F or Ctrl+F opens it, ⌘⌥F or Ctrl+H with the replace row. The same
   * shortcut again while its field has the focus is left to the browser, so
   * the browser's own find stays at hand.
   *
   * A replacement is an ordinary edit (find.ts): the others see it as it is
   * made, and undo takes back one Replace, or one Replace all, at a time.
   */
  import type { Editor } from '@tiptap/core'
  import type { Transaction } from '@tiptap/pm/state'
  import { yUndoPluginKey } from '@tiptap/y-tiptap'
  import { tick } from 'svelte'
  import { found, findShortcut, replaceAll, replaceCurrent, search, selectCurrent, step, type Match } from '../lib/find'
  import { t } from '../lib/i18n.svelte'
  import Icon from './Icon.svelte'

  const {
    editor,
    editable,
  }: {
    editor: Editor
    /** False for someone who can only read the Page: they can find, not replace. */
    editable: boolean
  } = $props()

  const mac = /Mac|iPhone|iPad/.test(navigator.platform)

  let open = $state(false)
  let replacing = $state(false)
  let query = $state('')
  let replacement = $state('')
  let matchCase = $state(false)
  let wholeWord = $state(false)
  let bar = $state<HTMLDivElement>()
  let searchField = $state<HTMLInputElement>()

  /** How many matches there are and which is current, as the editor has them now. */
  let counted = $state.raw<{ count: number; current: number }>({ count: 0, current: -1 })

  $effect(() => {
    const watched = editor
    let shown = true
    // The editor can change while Svelte is updating the screen, so its state is read afterwards.
    const read = () =>
      queueMicrotask(() => {
        if (!shown || watched.isDestroyed) return
        const { matches, current } = found(watched.state)
        if (matches.length !== counted.count || current !== counted.current) counted = { count: matches.length, current }
      })
    watched.on('transaction', read)
    return () => {
      shown = false
      watched.off('transaction', read)
    }
  })

  // The search follows what is typed and chosen while the bar is open, and ends with it.
  $effect(() => {
    const wanted = open ? { query, matchCase, wholeWord } : { query: '', matchCase: false, wholeWord: false }
    if (editor.isDestroyed) return
    editor.view.dispatch(search(editor.state, wanted))
    if (open) showCurrent()
  })

  /** Scrolls the current match into view. */
  function showCurrent() {
    const { matches, current } = found(editor.state)
    const match: Match | undefined = matches[current]
    if (!match) return
    const { node } = editor.view.domAtPos(match.from)
    ;(node instanceof Element ? node : node.parentElement)?.scrollIntoView({ block: 'center' })
  }

  async function show(withReplace: boolean) {
    // What is selected within one block is what is looked for, as in any editor.
    const selection = editor.state.selection
    if (!selection.empty && selection.$from.sameParent(selection.$to)) query = editor.state.doc.textBetween(selection.from, selection.to)
    open = true
    replacing = replacing || withReplace
    await tick()
    searchField?.focus()
    searchField?.select()
  }

  /** Closes the bar and returns to the text, with the current match selected. */
  function close() {
    const selected = selectCurrent(editor.state)
    open = false
    if (selected) editor.view.dispatch(selected)
    editor.view.focus()
  }

  function go(direction: 1 | -1) {
    editor.view.dispatch(step(editor.state, direction))
    showCurrent()
  }

  /** Sends a replacement as an undo step of its own, never merged with typing just before or after. */
  function asOwnStep(tr: Transaction | null) {
    if (!tr) return
    const undo = yUndoPluginKey.getState(editor.state)?.undoManager
    undo?.stopCapturing()
    editor.view.dispatch(tr)
    undo?.stopCapturing()
    showCurrent()
  }

  function onwindowkeydown(event: KeyboardEvent) {
    // A dialog over the Page keeps its keys.
    if (document.querySelector('dialog[open]')) return
    const asked = findShortcut(event, mac)
    if (asked === 'find') {
      if (open && document.activeElement === searchField) return
      event.preventDefault()
      void show(false)
    } else if (asked === 'replace' && editable) {
      event.preventDefault()
      void show(true)
    } else if (open && event.key === 'Escape' && event.target instanceof Node && bar?.contains(event.target)) {
      // From any of the bar's fields and buttons.
      event.preventDefault()
      close()
    } else if (open && event.key === 'F3') {
      event.preventDefault()
      go(event.shiftKey ? -1 : 1)
    }
  }

  function searchKeys(event: KeyboardEvent) {
    if (event.key !== 'Enter') return
    event.preventDefault()
    go(event.shiftKey ? -1 : 1)
  }

  function replaceKeys(event: KeyboardEvent) {
    if (event.key !== 'Enter') return
    event.preventDefault()
    asOwnStep(replaceCurrent(editor.state, replacement))
  }

  const position = $derived(
    !query ? '' : counted.count ? t('find.position', { current: counted.current + 1, count: counted.count }) : t('find.none'),
  )
</script>

<svelte:window onkeydown={onwindowkeydown} />

{#if open}
  <div class="find" role="search" aria-label={t('find.label')} bind:this={bar}>
    <div class="row">
      <input
        bind:this={searchField}
        bind:value={query}
        class="input"
        type="search"
        aria-label={t('find.field_label')}
        placeholder={t('find.placeholder')}
        aria-keyshortcuts={mac ? 'Meta+F' : 'Control+F'}
        onkeydown={searchKeys}
      />
      <output class="count" aria-live="polite">{position}</output>
      <button type="button" class="btn ghost tool" aria-label={t('find.previous')} title={t('find.previous')} disabled={!counted.count} onclick={() => go(-1)}>
        <Icon name="up" />
      </button>
      <button type="button" class="btn ghost tool" aria-label={t('find.next')} title={t('find.next')} disabled={!counted.count} onclick={() => go(1)}>
        <Icon name="down" />
      </button>
      <button type="button" class="btn ghost option" aria-pressed={matchCase} aria-label={t('find.match_case')} title={t('find.match_case')} onclick={() => (matchCase = !matchCase)}>
        {t('find.match_case_short')}
      </button>
      <button type="button" class="btn ghost option" aria-pressed={wholeWord} aria-label={t('find.whole_word')} title={t('find.whole_word')} onclick={() => (wholeWord = !wholeWord)}>
        {t('find.whole_word_short')}
      </button>
      {#if editable}
        <button type="button" class="btn ghost option" aria-pressed={replacing} onclick={() => (replacing = !replacing)}>
          {t('find.replace_toggle')}
        </button>
      {/if}
      <button type="button" class="btn ghost tool" aria-label={t('find.close')} title={t('find.close')} onclick={close}>
        <Icon name="close" />
      </button>
    </div>
    {#if editable && replacing}
      <div class="row">
        <input
          bind:value={replacement}
          class="input"
          type="text"
          aria-label={t('find.replace_label')}
          placeholder={t('find.replace_placeholder')}
          onkeydown={replaceKeys}
        />
        <button type="button" class="btn" disabled={!counted.count} onclick={() => asOwnStep(replaceCurrent(editor.state, replacement))}>
          {t('find.replace')}
        </button>
        <button type="button" class="btn" disabled={!counted.count} onclick={() => asOwnStep(replaceAll(editor.state, replacement))}>
          {t('find.replace_all')}
        </button>
      </div>
    {/if}
  </div>
{/if}

<style>
  /* Floats over the content under the toolbar, at its right edge, and moves with it. */
  .find {
    position: absolute;
    top: calc(100% + var(--space-2));
    right: 0;
    z-index: 1;
    display: grid;
    gap: var(--space-2);
    width: min(var(--width-find), var(--width-floating-max));
    padding: var(--space-2);
    border: var(--line) solid var(--color-line);
    border-radius: var(--radius-m);
    background: var(--color-surface);
    box-shadow: var(--shadow-float);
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
    min-width: var(--space-16);
    color: var(--color-muted);
    font-size: var(--text-s);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .tool {
    width: var(--size-tool);
    padding: 0;
    justify-content: center;
  }

  .option {
    padding: 0 var(--space-2);
    font-size: var(--text-s);
  }
</style>
