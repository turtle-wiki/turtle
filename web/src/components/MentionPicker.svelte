<script lang="ts">
  /*
   * The picker that typing `@` where a word starts opens in the editor.
   * Choosing someone puts a Mention where the `@` was; closing it leaves the
   * `@` as typed.
   */
  import type { Editor } from '@tiptap/core'
  import type { Profile } from '../lib/operations.gen'
  import PersonPicker from './PersonPicker.svelte'

  const { editor }: { editor: Editor } = $props()

  let picker = $state<PersonPicker>()
  /** Where the `@` that opened the picker went in. */
  let at = 0

  $effect(() => {
    const storage = editor.storage.mention
    storage.ask = position => {
      at = position
      picker?.open()
    }
    return () => {
      storage.ask = null
    }
  })

  function mention(person: Profile) {
    const typed = editor.state.doc.textBetween(at, at + 1) === '@'
    editor
      .chain()
      .focus()
      .insertContentAt(typed ? { from: at, to: at + 1 } : at, [
        { type: 'mention', attrs: { personId: person.id } },
        { type: 'text', text: ' ' },
      ])
      .run()
  }
</script>

<PersonPicker bind:this={picker} onchoose={mention} onclose={() => editor.commands.focus()} />
