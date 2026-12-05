<script lang="ts">
  /*
   * Where a Comment or a reply is written, as Markdown running text. Typing
   * `@` where a word starts asks whom to mention, as in the editor.
   */
  import { tick, untrack } from 'svelte'
  import { startsMention, withMention } from '../lib/comments'
  import { t } from '../lib/i18n.svelte'
  import type { Profile } from '../lib/operations.gen'
  import PersonPicker from './PersonPicker.svelte'

  const {
    id,
    label,
    placeholder,
    action,
    initial = '',
    onsend,
    oncancel,
  }: {
    /** Tells this field apart from the others on the Page. */
    id: string
    label: string
    placeholder: string
    /** What the button says. */
    action: string
    /** The text the field starts with, as when a Comment is edited. */
    initial?: string
    /** Sends the text; resolves true once it is written, which empties the field. */
    onsend: (text: string) => Promise<boolean>
    /** Offers to stop writing, as for a reply. */
    oncancel?: () => void
  } = $props()

  let text = $state(untrack(() => initial))
  let sending = $state(false)
  let field = $state<HTMLTextAreaElement>()
  let picker = $state<PersonPicker>()
  /** Where the `@` that opened the picker is. */
  let at = 0

  /** Opens the picker when the `@` just typed starts a word. */
  function typed(event: Event) {
    const input = event as InputEvent
    if (input.data !== '@' || !field) return
    const position = field.selectionStart - 1
    if (startsMention(text, position)) {
      at = position
      picker?.open()
    }
  }

  async function mention(person: Profile) {
    const mentioned = withMention(text, at, person)
    text = mentioned.text
    // Once the field holds the new text, and before anything more is typed.
    await tick()
    field?.focus()
    field?.setSelectionRange(mentioned.caret, mentioned.caret)
  }

  async function send(event?: SubmitEvent) {
    event?.preventDefault()
    if (!text.trim() || sending) return
    sending = true
    try {
      if (await onsend(text)) text = ''
    } finally {
      sending = false
    }
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault()
      void send()
    }
    if (event.key === 'Escape' && oncancel) oncancel()
  }

  /** Puts the cursor in the field, after what it holds, as when someone starts a reply. */
  export function focus() {
    field?.focus()
    field?.setSelectionRange(text.length, text.length)
  }
</script>

<form class="comment-field" onsubmit={send}>
  <label class="visually-hidden" for={id}>{label}</label>
  <textarea {id} bind:this={field} bind:value={text} {placeholder} rows="2" oninput={typed} onkeydown={keydown}></textarea>
  <div class="row">
    <span class="hint">{t('comments.writing_hint')}</span>
    <span class="buttons">
      {#if oncancel}
        <button type="button" class="btn ghost" onclick={oncancel}>{t('common.cancel')}</button>
      {/if}
      <button type="submit" class="btn primary" disabled={!text.trim() || sending}>{action}</button>
    </span>
  </div>
</form>

<PersonPicker bind:this={picker} onchoose={person => void mention(person)} onclose={() => field?.focus()} />

<style>
  .comment-field {
    display: grid;
    gap: var(--space-2);
  }

  textarea {
    width: 100%;
    min-height: calc(3 * var(--text-m) * 1.5);
    padding: var(--space-2) var(--space-3);
    border: var(--line) solid var(--color-line);
    border-radius: var(--radius-m);
    background: var(--color-surface);
    color: var(--color-text);
    font: inherit;
    resize: vertical;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .buttons {
    display: flex;
    gap: var(--space-2);
    margin-left: auto;
  }
</style>
