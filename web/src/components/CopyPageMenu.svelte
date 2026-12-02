<script lang="ts">
  /*
   * The Copy page button among a Page's actions, and its menu: the Page's
   * Markdown to copy or view, its address, and a chat with an assistant
   * that reads it. Shown to everyone who can read the Page.
   */
  import { assistantAddress, copyMarkdown, copyMarkdownAddress, copyPageItems, markdownAddress, type CopyPageItem } from '../lib/copyPage'
  import { menuKeys, openMenu } from '../lib/menu'
  import { session } from '../lib/session.svelte'

  const { page }: { page: { id: string; title: string; area: { personal: boolean } } } = $props()

  const LABELS: Record<CopyPageItem, string> = {
    'copy-markdown': 'Copy as Markdown',
    'copy-address': 'Copy Markdown address',
    'view-markdown': 'View as Markdown',
    'open-chatgpt': 'Open in ChatGPT',
    'open-claude': 'Open in Claude',
  }

  let menu: HTMLDivElement
  let trigger: HTMLButtonElement
  let open = $state(false)
  // Without an account the Markdown is readable only in a Public Turtle, and never in a Personal Area, so an assistant is offered only there.
  const items = $derived(copyPageItems(session.public && !page.area.personal))

  function choose(item: CopyPageItem) {
    menu.hidePopover()
    const address = markdownAddress(page)
    if (item === 'copy-markdown') void copyMarkdown(page)
    else if (item === 'copy-address') void copyMarkdownAddress(page)
    else if (item === 'view-markdown') window.open(address, '_blank', 'noopener')
    else window.open(assistantAddress(item === 'open-chatgpt' ? 'chatgpt' : 'claude', address), '_blank', 'noopener')
  }
</script>

<button
  type="button"
  class="btn ghost"
  aria-haspopup="menu"
  aria-expanded={open}
  bind:this={trigger}
  onclick={() => openMenu(menu, trigger)}
>
  Copy page
</button>

<div
  class="menu"
  role="menu"
  tabindex="-1"
  aria-label="Copy {page.title}"
  popover
  bind:this={menu}
  onkeydown={menuKeys}
  ontoggle={event => (open = event.newState === 'open')}
>
  {#each items as item (item)}
    <button type="button" class="menu-item" role="menuitem" onclick={() => choose(item)}>{LABELS[item]}</button>
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    inset: auto;
    z-index: var(--layer-menu);
    min-width: var(--width-menu-s);
  }
</style>
