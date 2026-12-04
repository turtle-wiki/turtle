<script lang="ts">
  /*
   * A Comment's running text, in its paragraphs: formatting, links, Page
   * links with the titles the reader may see, and Mentions by name. A link
   * is followed only to a web or mail address or within Turtle.
   */
  import { followable } from '../lib/comments'
  import type { Piece } from '../lib/operations.gen'
  import { router } from '../lib/router.svelte'
  import { pageAddress } from '../lib/routes'
  import { t } from '../lib/i18n.svelte'

  const { paragraphs }: { paragraphs: Piece[][] } = $props()

  type Text = Extract<Piece, { kind: 'text' }>
</script>

<!-- Written without whitespace between the pieces, which would show as spaces in the running text. -->
{#snippet styled(piece: Text)}{#if piece.code}<code>{piece.text}</code>{:else}{piece.text}{/if}{/snippet}
{#snippet struck(piece: Text)}{#if piece.strike}<s>{@render styled(piece)}</s>{:else}{@render styled(piece)}{/if}{/snippet}
{#snippet italic(piece: Text)}{#if piece.italic}<em>{@render struck(piece)}</em>{:else}{@render struck(piece)}{/if}{/snippet}
{#snippet marked(piece: Text)}{#if piece.bold}<strong>{@render italic(piece)}</strong>{:else}{@render italic(piece)}{/if}{/snippet}
{#snippet linked(piece: Text, address: string | null)}{#if address}{#if address.startsWith('/')}<a href={address} onclick={event => router.follow(event, address)}>{@render marked(piece)}</a>{:else}<a href={address} rel="noopener noreferrer" target="_blank">{@render marked(piece)}</a>{/if}{:else}{@render marked(piece)}{/if}{/snippet}
{#snippet one(piece: Piece)}{#if piece.kind === 'text'}{@render linked(piece, piece.link ? followable(piece.link) : null)}{:else if piece.kind === 'page_link'}{#if piece.title != null}<a class="page-link" href={pageAddress(piece.page_id, piece.title)} onclick={event => router.follow(event, pageAddress(piece.page_id, piece.title ?? ''))}>{piece.title}</a>{:else}<span class="no-access">{t('page_link.no_access')}</span>{/if}{:else if piece.kind === 'mention'}<span class="mention">@{piece.name ?? t('comments.author_gone')}</span>{:else}<br />{/if}{/snippet}

<div class="comment-text">
  {#each paragraphs as pieces, index (index)}
    <p>{#each pieces as piece, at (at)}{@render one(piece)}{/each}</p>
  {/each}
</div>

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  p + p {
    margin-top: var(--space-2);
  }

  code {
    padding: 0 var(--space-half);
    border-radius: var(--radius-s);
    background: var(--color-side);
    font-family: var(--font-mono);
    font-size: var(--text-code-inline);
  }

  .mention,
  .page-link {
    font-weight: var(--weight-medium);
  }

  .no-access {
    color: var(--color-muted);
  }
</style>
