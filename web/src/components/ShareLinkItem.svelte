<script lang="ts">
  /*
   * One Share Link: what it shows, its label, password and expiry, who made
   * it, its address to copy, and changing or revoking it.
   */
  import { toast } from 'svelte-sonner'
  import { ask } from '../lib/confirm.svelte'
  import { t } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { PasswordChange, ShareLink } from '../lib/operations.gen'
  import { expiryDate, expiryFromDate, expiryNote, fullAddress, MIN_PASSWORD, rootLabel } from '../lib/shareLinks'
  import { sharing } from '../lib/sharing.svelte'
  import { exactTime } from '../lib/time'
  import { authorName } from '../lib/versions'

  const { link, showRoot = false }: { link: ShareLink; /** Whether to say what it shows, as the Area's list does. */ showRoot?: boolean } = $props()

  const address = $derived(fullAddress(link))
  let editing = $state(false)
  let label = $state('')
  let lastDay = $state('')
  let password = $state<'keep' | 'set' | 'remove'>('keep')
  let newPassword = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  const today = new Date().toISOString().slice(0, 10)

  function edit() {
    label = link.label
    lastDay = expiryDate(link.expires_at)
    password = 'keep'
    newPassword = ''
    error = null
    editing = true
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(address)
      toast(t('share_link_item.copied'), { description: link.label || link.root.title })
    } catch {
      toast(t('share_link_item.copy_failed'), { description: address })
    }
  }

  async function save(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = null
    const change: PasswordChange = password === 'set' ? { set: newPassword } : password
    try {
      await call('change_share_link', { id: link.id, label, expires_at: expiryFromDate(lastDay), password: change })
      editing = false
      sharing.changed()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }

  async function revoke() {
    const yes = await ask({
      title: t('share_link_item.revoke_title'),
      message: t('share_link_item.revoke_message'),
      action: t('share_link_item.revoke'),
      destructive: true,
    })
    if (!yes) return
    try {
      await call('revoke_share_link', { id: link.id })
      sharing.changed()
    } catch (caught) {
      toast.error(caught instanceof OperationError ? caught.message : t('share_link_item.revoke_failed'))
    }
  }
</script>

<li class="link">
  <div class="head">
    <strong>{link.label || (showRoot ? rootLabel(link.root) : t('share_link_item.untitled'))}</strong>
    {#if showRoot && link.label}<span class="muted">{rootLabel(link.root)}</span>{/if}
    {#if link.has_password}<span class="fact">{t('account.password')}</span>{/if}
    <span class="fact" class:expired={link.expired}>{expiryNote(link)}</span>
  </div>
  <small class="muted">
    {link.created_by
      ? t('share_link_item.made_by', { time: exactTime(link.created_at), name: authorName(link.created_by) })
      : t('share_link_item.made', { time: exactTime(link.created_at) })}
  </small>
  <div class="controls">
    <input class="input grow" readonly aria-label={t('share_link_item.address_label')} value={address} onfocus={event => event.currentTarget.select()} />
    <button type="button" class="btn" onclick={copy}>{t('share_link_item.copy')}</button>
    <button type="button" class="btn" aria-expanded={editing} onclick={() => (editing ? (editing = false) : edit())}>{t('share_link_item.change')}</button>
    <button type="button" class="btn" onclick={revoke}>{t('share_link_item.revoke')}</button>
  </div>
  {#if editing}
    <form class="stack edit" onsubmit={save}>
      <label class="field">
        <span>{t('share_links.label')}</span>
        <input class="input" autocomplete="off" maxlength="100" placeholder={t('share_links.label_placeholder')} bind:value={label} />
      </label>
      <label class="field">
        <span>{t('share_links.last_day')}</span>
        <input class="input" type="date" min={link.expired ? undefined : today} bind:value={lastDay} />
        <small class="hint">{t('share_link_item.expiry_hint')}</small>
      </label>
      <fieldset class="choices">
        <legend>{t('account.password')}</legend>
        <label class="check"><input type="radio" value="keep" bind:group={password} /> {link.has_password ? t('share_link_item.keep_password') : t('share_link_item.no_password')}</label>
        <label class="check"><input type="radio" value="set" bind:group={password} /> {link.has_password ? t('share_link_item.change_password') : t('share_link_item.set_password')}</label>
        {#if link.has_password}
          <label class="check"><input type="radio" value="remove" bind:group={password} /> {t('share_link_item.remove_password')}</label>
        {/if}
      </fieldset>
      {#if password === 'set'}
        <label class="field">
          <span>{t('share_link_item.new_password')}</span>
          <input class="input" type="password" autocomplete="new-password" minlength={MIN_PASSWORD} required bind:value={newPassword} />
          <small class="hint">{t('share_link_item.new_password_hint', { min: MIN_PASSWORD })}</small>
        </label>
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="controls">
        <button type="submit" class="btn primary" disabled={busy}>{t('common.save')}</button>
        <button type="button" class="btn" onclick={() => (editing = false)}>{t('common.cancel')}</button>
      </div>
    </form>
  {/if}
</li>

<style>
  .link {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-3) 0;
    border-bottom: var(--line) solid var(--color-line);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
  }

  .fact {
    font-size: var(--text-s);
    color: var(--color-muted);
  }

  .fact.expired {
    color: var(--color-danger);
  }

  .edit {
    margin-top: var(--space-2);
  }

  .error {
    margin: 0;
    color: var(--color-danger);
  }
</style>
