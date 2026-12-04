<script lang="ts">
  /*
   * Commenting on a passage: when someone selects text in the Page, a button
   * offers to comment on it, and a field to write the Comment opens under
   * the passage. Only reading the Page is needed: nothing is written into it.
   *
   * Where the Page can be edited, a click in a passage only puts the cursor
   * there; while the cursor is in one, a button under it leads to its Thread,
   * as Alt+Enter does.
   */
  import type { Editor } from '@tiptap/core'
  import { t } from '../lib/i18n.svelte'
  import type { Anchor } from '../lib/operations.gen'
  import { passageAt, passageBetween } from '../lib/passages'
  import CommentField from './CommentField.svelte'

  const {
    editor,
    onsend,
    onchoose,
  }: {
    editor: Editor
    /** Writes the Comment on the passage; resolves true once it is written. */
    onsend: (text: string, passage: { anchor: Anchor; quote: string }) => Promise<boolean>
    /** Shows the Thread of a passage. */
    onchoose: (threadId: string) => void
  } = $props()

  let layer = $state<HTMLDivElement>()
  let field = $state<CommentField>()
  /** Where the selection ends, relative to this layer, and what it covers. */
  let offered = $state<{ top: number; left: number; from: number; to: number } | null>(null)
  /** The passage a Comment is being written on, and where its field is. */
  let writing = $state<{ top: number; left: number; passage: { anchor: Anchor; quote: string } } | null>(null)

  /** Offers to comment on the text selected in the Page, if any. */
  function selectionChanged() {
    const selection = document.getSelection()
    if (!layer || !selection || selection.isCollapsed || selection.rangeCount === 0 || editor.isDestroyed) {
      offered = null
      return
    }
    const range = selection.getRangeAt(0)
    const content = editor.view.dom
    if (!content.contains(range.startContainer) || !content.contains(range.endContainer)) {
      offered = null
      return
    }
    try {
      const from = editor.view.posAtDOM(range.startContainer, range.startOffset)
      const to = editor.view.posAtDOM(range.endContainer, range.endOffset)
      const box = range.getBoundingClientRect()
      const here = layer.getBoundingClientRect()
      offered = from === to ? null : { top: box.bottom - here.top, left: box.left - here.left, from, to }
    } catch {
      offered = null
    }
  }

  /** The passage the cursor is in, where the Page can be edited, and where under it the way to its Thread goes. */
  let atCursor = $state<{ threadId: string; top: number; left: number } | null>(null)

  function cursorMoved() {
    if (!layer || editor.isDestroyed || !editor.isEditable || !editor.state.selection.empty) {
      atCursor = null
      return
    }
    const passage = passageAt(editor.state, editor.state.selection.from)
    if (!passage) {
      atCursor = null
      return
    }
    const box = editor.view.coordsAtPos(passage.from)
    const here = layer.getBoundingClientRect()
    atCursor = { threadId: passage.threadId, top: box.bottom - here.top, left: box.left - here.left }
  }

  $effect(() => {
    editor.on('transaction', cursorMoved)
    return () => void editor.off('transaction', cursorMoved)
  })

  $effect(() => {
    document.addEventListener('selectionchange', selectionChanged)
    return () => document.removeEventListener('selectionchange', selectionChanged)
  })

  function start() {
    if (!offered) return
    const passage = passageBetween(editor.state, offered.from, offered.to)
    if (!passage) return
    writing = { top: offered.top, left: offered.left, passage }
    offered = null
    requestAnimationFrame(() => field?.focus())
  }

  async function send(text: string) {
    if (!writing) return false
    const written = await onsend(text, writing.passage)
    if (written) {
      writing = null
      document.getSelection()?.removeAllRanges()
    }
    return written
  }
</script>

<div class="layer" bind:this={layer}>
  {#if writing}
    <div class="writing" style="top: {writing.top}px; left: max(0px, min({writing.left}px, calc(100% - var(--width-form))))">
      <blockquote class="quote">{writing.passage.quote}</blockquote>
      <CommentField
        bind:this={field}
        id="passage-comment"
        label={t('comments.passage_field_label')}
        placeholder={t('comments.passage_placeholder')}
        action={t('comments.comment')}
        onsend={send}
        oncancel={() => (writing = null)}
      />
    </div>
  {:else if atCursor && !offered}
    <button
      type="button"
      class="btn offer"
      style="top: {atCursor.top}px; left: max(0px, {atCursor.left}px)"
      aria-keyshortcuts="Alt+Enter"
      title={t('comments.show_thread_hint')}
      onmousedown={event => event.preventDefault()}
      onclick={() => atCursor && onchoose(atCursor.threadId)}
    >
      {t('comments.show_thread')}
    </button>
  {:else if offered}
    <!-- Pressing it must not take the selection away before it is read. -->
    <button
      type="button"
      class="btn offer"
      style="top: {offered.top}px; left: {offered.left}px"
      aria-label={t('comments.on_passage_label')}
      onmousedown={event => event.preventDefault()}
      onclick={start}
    >
      {t('comments.on_passage')}
    </button>
  {/if}
</div>

<style>
  /* Lies over the content, so what it shows sits under the selected text and scrolls with it. */
  .layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .offer,
  .writing {
    position: absolute;
    z-index: 1;
    margin-top: var(--space-2);
    pointer-events: auto;
  }

  .offer {
    border: var(--line) solid var(--color-comment);
    background: var(--color-surface);
    box-shadow: var(--shadow-float);
  }

  .writing {
    display: grid;
    gap: var(--space-2);
    width: min(var(--width-form), 100%);
    padding: var(--space-3);
    border: var(--line) solid var(--color-line);
    border-radius: var(--radius-l);
    background: var(--color-bg);
    box-shadow: var(--shadow-float);
  }

  .quote {
    margin: 0;
    padding-left: var(--space-3);
    border-left: var(--line-thick) solid var(--color-comment);
    color: var(--color-text-2);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
    white-space: pre-line;
  }
</style>
