<script lang="ts">
  /*
   * Backup to Git, for a Workspace Admin: the repository Turtle writes the
   * Export of every Area but the Personal Areas to, once a day and on
   * "Back up now", with how the last run went. The access token is never
   * shown again; the field only replaces it.
   */
  import { ask } from '../lib/confirm.svelte'
  import { runMessage, targetToSave, worked } from '../lib/backupTargets'
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { BackupTarget } from '../lib/operations.gen'
  import { exactTime, nowInSeconds, relativeTime } from '../lib/time'

  let target = $state.raw<BackupTarget | null>(null)
  let canKeepToken = $state(false)
  let loaded = $state(false)
  let loadFailed = $state(false)
  let address = $state('')
  let branch = $state('')
  let token = $state('')
  let busy = $state(false)
  let running = $state(false)
  let error = $state<string | null>(null)
  let saved = $state(false)

  call('list_backup_targets', {})
    .then(found => {
      show(found.targets[0] ?? null)
      canKeepToken = found.can_keep_access_token
      loaded = true
    })
    .catch(() => (loadFailed = true))

  $effect(() => {
    document.title = t('document.title', { screen: t('backup_screen.heading') })
  })

  function show(found: BackupTarget | null) {
    target = found
    address = found?.address ?? ''
    branch = found?.branch ?? ''
    token = ''
  }

  async function attempt(run: () => Promise<void>) {
    busy = true
    error = null
    saved = false
    try {
      await run()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }

  function save(event: SubmitEvent) {
    event.preventDefault()
    return attempt(async () => {
      show(await call('set_git_backup_target', targetToSave(address, branch, token)))
      saved = true
    })
  }

  function backUpNow() {
    const id = target?.id
    if (!id) return
    running = true
    return attempt(async () => show(await call('back_up_now', { id }))).finally(() => (running = false))
  }

  async function remove() {
    const id = target?.id
    if (!id) return
    const sure = await ask({
      title: t('backup_screen.remove_title'),
      message: t('backup_screen.remove_message'),
      action: t('backup_screen.remove'),
      destructive: true,
    })
    if (!sure) return
    await attempt(async () => {
      await call('remove_backup_target', { id })
      show(null)
    })
  }
</script>

<main class="screen">
  <h1>{t('backup_screen.heading')}</h1>
  <p class="lede">{t('backup_screen.lede')}</p>
  <div class="stack">
    <p class="muted">{t('backup_screen.private')}</p>
    <p class="muted">{t('backup_screen.left_out')}</p>
  </div>

  {#if loadFailed}
    <p class="muted section">{t('backup_screen.load_failed')}</p>
  {:else if loaded}
    {#if target}
      {@const run = target.last_run}
      <section class="section stack" aria-labelledby="last-run">
        <h2 class="section-title" id="last-run">{t('backup_screen.last_run_heading')}</h2>
        {#if run}
          {@const told = runMessage(run, target.set_by)}
          <p class={worked(run) ? 'muted' : 'error'} role={worked(run) ? undefined : 'alert'}>
            <time title={exactTime(run.at)}>{relativeTime(run.at, nowInSeconds())}</time>: {t(told.key, told.values)}
          </p>
        {:else}
          <p class="muted">{t('backup_screen.never_run')}</p>
        {/if}
        <small class="hint">{t('backup_screen.next_run', { time: exactTime(target.next_run_at) })}</small>
        <div class="controls">
          <button type="button" class="btn primary" disabled={busy} onclick={backUpNow}>
            {running ? t('backup_screen.running') : t('backup_screen.back_up_now')}
          </button>
        </div>
      </section>
    {/if}

    <form class="section stack" onsubmit={save}>
      <h2 class="section-title">{t('backup_screen.repository_heading')}</h2>
      <label class="stack">
        <strong>{t('backup_screen.address_label')}</strong>
        <input class="input" inputmode="url" required autocomplete="off" spellcheck="false" placeholder={t('backup_screen.address_placeholder')} bind:value={address} />
      </label>
      <label class="stack">
        <strong>{t('backup_screen.branch_label')}</strong>
        <input class="input" autocomplete="off" placeholder={t('backup_screen.branch_placeholder')} bind:value={branch} />
        <small class="hint">{t('backup_screen.branch_hint')}</small>
      </label>
      <label class="stack">
        <strong>{t('backup_screen.token_label')}</strong>
        <input class="input" type="password" autocomplete="off" disabled={!canKeepToken} bind:value={token} />
        {#if !canKeepToken}
          <small class="hint">{t('backup_screen.token_needs_secret_key')}</small>
        {:else}
          <small class="hint">{target?.has_access_token ? t('backup_screen.token_set_hint') : t('backup_screen.token_hint')}</small>
        {/if}
      </label>
      {#if target}
        <small class="hint">{t('backup_screen.set_by', { name: target.set_by })}</small>
      {/if}
      <div class="controls">
        <button type="submit" class="btn" disabled={busy}>{t('common.save')}</button>
        {#if target}
          <button type="button" class="btn" disabled={busy} onclick={remove}>{t('backup_screen.remove')}</button>
        {/if}
      </div>
      {#if saved}<small class="hint" role="status">{t('backup_screen.saved')}</small>{/if}
    </form>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  {/if}
</main>

<style>
  .muted,
  .error {
    margin: 0;
  }

  .error {
    color: var(--color-danger);
  }
</style>
