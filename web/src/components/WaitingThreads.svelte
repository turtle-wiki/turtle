<script lang="ts">
  /*
   * The open Threads that wait for the person: where a Comment mentions them,
   * or someone wrote after them. Each leads to its Comment on the Page. It
   * reaches them whether or not Turtle sends mail.
   */
  import { oneLine } from '../lib/comments'
  import { t } from '../lib/i18n.svelte'
  import { call } from '../lib/ops'
  import type { WaitingThread } from '../lib/operations.gen'
  import { router } from '../lib/router.svelte'
  import { pageAddress } from '../lib/routes'
  import { relativeTime } from '../lib/time'
  import { reportFailure } from '../lib/toasts'
  import { authorName } from '../lib/versions'

  let threads = $state.raw<WaitingThread[] | null>(null)
  let now = $state(Math.floor(Date.now() / 1000))

  $effect(() => {
    void load()
    const ticking = setInterval(() => (now = Math.floor(Date.now() / 1000)), 30_000)
    return () => clearInterval(ticking)
  })

  async function load() {
    try {
      threads = (await call('list_waiting_threads', {})).threads
    } catch (caught) {
      reportFailure(caught, t('waiting_threads.not_loaded'))
    }
  }

</script>

{#if threads?.length}
  <section class="section" aria-labelledby="waiting-title">
    <h2 class="section-title" id="waiting-title">{t('waiting_threads.heading')}</h2>
    <ul>
      {#each threads as thread (thread.thread_id)}
        {@const address = `${pageAddress(thread.page_id, thread.page_title)}#comment-${thread.comment.id}`}
        <li>
          <a href={address} onclick={event => router.follow(event, address)}>
            <span class="line">
              <span class="title">{thread.page_title}</span>
              <time class="when" datetime={new Date(thread.comment.written_at * 1000).toISOString()}>
                {relativeTime(thread.comment.written_at, now)}
              </time>
            </span>
            {#if thread.quote != null}
              <q class="quote" aria-label={t('comments.quote_label')}>{thread.quote}</q>
            {/if}
            <span class="said">
              <span class="author" class:agent={thread.comment.author != null && thread.comment.author.kind !== 'member'}>
                {thread.comment.author ? authorName(thread.comment.author) : t('comments.author_gone')}:</span>
              {oneLine(thread.comment.paragraphs, t('page_link.no_access'))}
            </span>
          </a>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .section {
    margin-top: var(--space-12);
  }

  ul {
    margin: var(--space-3) calc(-1 * var(--space-3)) 0;
    padding: 0;
    list-style: none;
  }

  a {
    display: grid;
    gap: var(--space-half);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-m);
    color: var(--color-text);
    text-decoration: none;
    transition: background var(--dur-fast) var(--ease-out);
  }

  a:hover {
    background: var(--color-side);
  }

  .line {
    display: flex;
    gap: var(--space-3);
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-weight: var(--weight-medium);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .when,
  .said {
    color: var(--color-muted);
    font-size: var(--text-s);
  }

  .said {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The passage the Thread is about, in the colour passages have in a Page. */
  .quote {
    padding-left: var(--space-2);
    border-left: var(--line-thick) solid var(--color-comment);
    overflow: hidden;
    color: var(--color-text-2);
    font-size: var(--text-s);
    text-overflow: ellipsis;
    white-space: nowrap;
    quotes: none;
  }

  .author {
    color: var(--color-text-2);
  }

  .author.agent {
    color: var(--color-agent);
  }
</style>
