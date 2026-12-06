<script lang="ts">
  /*
   * The Comments on a Page, last under it: its open Threads, oldest first,
   * each Comment followed by its replies, and a field to start a Thread.
   * Resolved Threads are out of the way until asked for. Whoever has the
   * Page open hears when the Comments change and loads them again.
   */
  import { untrack } from 'svelte'
  import { commentInFragment } from '../lib/comments'
  import { ask } from '../lib/confirm.svelte'
  import { t } from '../lib/i18n.svelte'
  import type { Comment, Thread } from '../lib/operations.gen'
  import { call } from '../lib/ops'
  import { exactTime, relativeTime } from '../lib/time'
  import { reportFailure } from '../lib/toasts'
  import { authorName } from '../lib/versions'
  import CommentField from './CommentField.svelte'
  import CommentText from './CommentText.svelte'

  const {
    pageId,
    placed = null,
    onthreads = () => {},
    onpassage = () => {},
  }: {
    pageId: string
    /** The Threads whose passage is in the Page now, as the editor finds them; none until it runs. */
    placed?: ReadonlySet<string> | null
    /** Called with the Threads each time they are loaded. */
    onthreads?: (threads: Thread[]) => void
    /** Shows a Thread's passage in the Page. */
    onpassage?: (threadId: string) => void
  } = $props()
  const id = untrack(() => pageId)

  let threads = $state.raw<Thread[] | null>(null)
  let resolvedLeftOut = $state(0)
  let showResolved = $state(false)
  /** The Thread being replied to, if any. */
  let replying = $state<string | null>(null)
  /** The Comment the address points at, once it was scrolled to. */
  let pointedAt = $state<string | null>(null)
  let replyField = $state<CommentField>()
  /** The Comment its author is editing, if any. */
  let editing = $state<string | null>(null)
  let editField = $state<CommentField>()

  let now = $state(Math.floor(Date.now() / 1000))
  $effect(() => {
    const ticking = setInterval(() => (now = Math.floor(Date.now() / 1000)), 30_000)
    return () => clearInterval(ticking)
  })

  /** Loads the Comments again, as when someone else changed them. Answers arriving out of order never show older ones. */
  let asked = 0
  export async function load() {
    const mine = ++asked
    try {
      const listed = await call('list_comments', { page_id: id, include_resolved: showResolved })
      if (mine !== asked) return
      threads = listed.threads
      resolvedLeftOut = listed.resolved_left_out
      onthreads(listed.threads)
      goToPointedComment()
    } catch (caught) {
      if (mine === asked) reportFailure(caught, t('comments.not_loaded'))
    }
  }
  void load()

  /** A link to a Comment, as in a mail about it, scrolls to it once it is shown, also in a resolved Thread. */
  function goToPointedComment() {
    const wanted = commentInFragment(location.hash)
    if (!wanted || pointedAt === wanted || !threads) return
    const shown = threads.some(thread => thread.comments.some(comment => comment.id === wanted))
    if (!shown) {
      if (!showResolved && resolvedLeftOut > 0) {
        showResolved = true
        void load()
      }
      return
    }
    pointedAt = wanted
    requestAnimationFrame(() => document.getElementById(`comment-${wanted}`)?.scrollIntoView({ block: 'center' }))
  }

  /** The Thread whose passage was chosen in the Page. */
  let shownThread = $state<string | null>(null)

  /** Brings a Thread into view, as when its passage is chosen in the Page. */
  export function show(threadId: string) {
    shownThread = threadId
    requestAnimationFrame(() => document.getElementById(`thread-${threadId}`)?.scrollIntoView({ block: 'center' }))
  }

  /** Whether a Thread's passage is still in the Page: as the editor finds it while it shows the passage. */
  function inPage(thread: Thread) {
    if (!thread.passage) return false
    return placed && thread.resolved_at == null ? placed.has(thread.id) : thread.passage.in_page
  }

  function toggleResolved() {
    showResolved = !showResolved
    void load()
  }

  async function write(text: string, threadId: string | null): Promise<boolean> {
    try {
      await call('add_comment', { page_id: id, text, thread_id: threadId })
      if (threadId) replying = null
      await load()
      return true
    } catch (caught) {
      reportFailure(caught, t('comments.not_written'))
      return false
    }
  }

  async function setResolved(thread: Thread, resolved: boolean) {
    try {
      await call(resolved ? 'resolve_thread' : 'reopen_thread', { page_id: id, thread_id: thread.id })
      await load()
    } catch (caught) {
      reportFailure(caught, resolved ? t('comments.not_resolved') : t('comments.not_reopened'))
    }
  }

  async function remove(comment: Comment) {
    const sure = await ask({
      title: t('comments.delete_title'),
      message: t('comments.delete_message'),
      action: t('common.delete'),
      destructive: true,
    })
    if (!sure) return
    try {
      await call('delete_comment', { page_id: id, comment_id: comment.id })
      await load()
    } catch (caught) {
      reportFailure(caught, t('comments.not_deleted'))
    }
  }

  function startEdit(comment: Comment) {
    editing = comment.id
    requestAnimationFrame(() => editField?.focus())
  }

  async function edit(comment: Comment, text: string): Promise<boolean> {
    try {
      await call('edit_comment', { page_id: id, comment_id: comment.id, text })
      // The field stays until the new text is there, so the old one never shows again.
      await load()
      editing = null
      return true
    } catch (caught) {
      reportFailure(caught, t('comments.not_edited'))
      return false
    }
  }

  function startReply(thread: Thread) {
    replying = thread.id
    requestAnimationFrame(() => replyField?.focus())
  }

  /** Who wrote a Comment: an account here, or for one an import brought in the name it kept. */
  const writer = (comment: Comment) => comment.author ?? comment.named_author ?? null
  const author = (comment: Comment) => {
    const by = writer(comment)
    return by ? authorName(by) : t('comments.author_gone')
  }
</script>

<section class="section comments" aria-labelledby="comments-title">
  <h2 class="section-title" id="comments-title">{t('comments.heading')}</h2>

  {#if threads}
    {#if threads.length === 0 && resolvedLeftOut === 0}
      <p class="hint">{t('comments.none')}</p>
    {/if}
    <ol class="threads">
      {#each threads as thread (thread.id)}
        <li
          class="thread"
          id="thread-{thread.id}"
          class:resolved={thread.resolved_at != null}
          class:shown={shownThread === thread.id}
          aria-label={t('comments.thread_label', { author: author(thread.comments[0]) })}
        >
          {#if thread.passage}
            <div class="passage">
              <blockquote class="quote" aria-label={t('comments.quote_label')}>{thread.passage.quote}</blockquote>
              {#if inPage(thread)}
                {#if thread.resolved_at == null}
                  <button type="button" class="btn ghost" onclick={() => onpassage(thread.id)}>{t('comments.show_passage')}</button>
                {/if}
              {:else}
                <span class="hint gone">{t('comments.passage_gone')}</span>
              {/if}
            </div>
          {/if}
          <ol class="thread-comments">
            {#each thread.comments as comment (comment.id)}
              <li class="comment" id="comment-{comment.id}" class:pointed={pointedAt === comment.id}>
                {#if comment.deleted}
                  <p class="hint">{t('comments.deleted')}</p>
                {:else}
                  <div class="head">
                    <span
                      class="author"
                      class:agent={writer(comment) != null && writer(comment)?.kind !== 'member'}
                      title={comment.named_author ? t('comments.named_author_hint') : undefined}>{author(comment)}</span
                    >
                    <time class="hint" datetime={new Date(comment.written_at * 1000).toISOString()} title={exactTime(comment.written_at)}>
                      {relativeTime(comment.written_at, now)}
                    </time>
                    {#if comment.edited_at != null}
                      <span class="hint" title={exactTime(comment.edited_at)}>{t('comments.edited')}</span>
                    {/if}
                    {#if (comment.may_edit || comment.may_delete) && editing !== comment.id}
                      <span class="actions">
                        {#if comment.may_edit}
                          <button type="button" class="btn ghost" aria-label={t('comments.edit_label')} onclick={() => startEdit(comment)}>
                            {t('comments.edit')}
                          </button>
                        {/if}
                        {#if comment.may_delete}
                          <button type="button" class="btn ghost" aria-label={t('comments.delete_label')} onclick={() => void remove(comment)}>
                            {t('common.delete')}
                          </button>
                        {/if}
                      </span>
                    {/if}
                  </div>
                  {#if editing === comment.id}
                    <CommentField
                      bind:this={editField}
                      id="edit-{comment.id}"
                      label={t('comments.edit_field_label')}
                      placeholder={t('comments.placeholder')}
                      action={t('common.save')}
                      initial={comment.markdown.trimEnd()}
                      onsend={text => edit(comment, text)}
                      oncancel={() => (editing = null)}
                    />
                  {:else}
                    <CommentText paragraphs={comment.paragraphs} />
                  {/if}
                {/if}
              </li>
            {/each}
          </ol>
          {#if replying === thread.id}
            <CommentField
              bind:this={replyField}
              id="reply-{thread.id}"
              label={t('comments.reply_label')}
              placeholder={t('comments.reply_placeholder')}
              action={t('comments.reply')}
              onsend={text => write(text, thread.id)}
              oncancel={() => (replying = null)}
            />
          {:else}
            <div class="controls">
              <button type="button" class="btn ghost" onclick={() => startReply(thread)}>{t('comments.reply')}</button>
              {#if thread.resolved_at != null}
                <span class="hint">{t('comments.resolved')}</span>
              {/if}
              {#if thread.may_resolve}
                <button type="button" class="btn ghost" onclick={() => void setResolved(thread, thread.resolved_at == null)}>
                  {thread.resolved_at == null ? t('comments.resolve') : t('comments.reopen')}
                </button>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ol>
    {#if resolvedLeftOut > 0 || showResolved}
      <button type="button" class="btn ghost show-resolved" onclick={toggleResolved}>
        {showResolved ? t('comments.hide_resolved') : t('comments.show_resolved', { count: resolvedLeftOut })}
      </button>
    {/if}
    <CommentField
      id="new-comment"
      label={t('comments.field_label')}
      placeholder={t('comments.placeholder')}
      action={t('comments.comment')}
      onsend={text => write(text, null)}
    />
  {/if}
</section>

<style>
  .comments {
    display: grid;
    gap: var(--space-4);
    padding-bottom: var(--space-16);
  }

  .threads,
  .thread-comments {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .threads {
    gap: var(--space-4);
  }

  .threads:empty {
    display: none;
  }

  .thread {
    display: grid;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border: var(--line) solid var(--color-line);
    border-radius: var(--radius-l);
    background: var(--color-surface);
  }

  .thread.resolved {
    opacity: 0.75;
  }

  .thread.shown {
    border-color: var(--color-comment);
  }

  .passage {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-1) var(--space-3);
  }

  /* The passage as it read when the Thread was started, a few lines of it at most. */
  .quote {
    flex: 1 1 var(--width-menu);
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

  .resolved .quote,
  .passage:has(.gone) .quote {
    border-left-color: var(--color-line-strong);
  }

  .thread-comments {
    gap: var(--space-3);
  }

  /* A reply sits under the Comment that started its Thread. */
  .comment + .comment {
    padding-left: var(--space-4);
    border-left: var(--line) solid var(--color-line);
  }

  .comment.pointed {
    outline: var(--line-thick) solid var(--color-accent);
    outline-offset: var(--space-1);
    border-radius: var(--radius-s);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-1) var(--space-3);
    margin-bottom: var(--space-1);
  }

  .author {
    font-weight: var(--weight-medium);
  }

  .author.agent {
    color: var(--color-agent);
  }

  .actions {
    display: flex;
    gap: var(--space-1);
    margin-left: auto;
  }

  .show-resolved {
    justify-self: start;
  }
</style>
