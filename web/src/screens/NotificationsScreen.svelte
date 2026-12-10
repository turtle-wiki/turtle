<script lang="ts">
  /*
   * What Turtle mails the signed-in person about: Mentions and replies in
   * their Threads, when it sends mail at all. Without mail it says so, since
   * only whoever runs Turtle can set mail up.
   */
  import { t } from '../lib/i18n.svelte'
  import { session } from '../lib/session.svelte'
  import { reportFailure } from '../lib/toasts'

  /** A second click waits for the first to be answered, or it would send the same value. */
  let saving = $state(false)

  $effect(() => {
    document.title = t('document.title', { screen: t('settings.notifications') })
  })

  async function toggleCommentMails(event: Event & { currentTarget: HTMLInputElement }) {
    const box = event.currentTarget
    saving = true
    try {
      await session.chooseCommentMails(!session.commentMails)
    } catch (caught) {
      reportFailure(caught, t('sidebar.comment_mails_not_saved'))
    } finally {
      saving = false
      // The box shows what is saved, also when the click was not.
      box.checked = session.commentMails
    }
  }
</script>

<main class="screen">
  <h1>{t('settings.notifications')}</h1>
  <p class="lede">{t('settings.notifications_lede')}</p>

  {#if session.sendsMail}
    <div class="stack">
      <label class="check">
        <input type="checkbox" checked={session.commentMails} disabled={saving} onchange={toggleCommentMails} />
        {t('sidebar.comment_mails')}
      </label>
      <small class="hint">{t('settings.comment_mails_hint')}</small>
    </div>
  {:else}
    <p class="muted">{t('settings.no_mail')}</p>
  {/if}
</main>

<style>
  .muted {
    margin: 0;
  }
</style>
