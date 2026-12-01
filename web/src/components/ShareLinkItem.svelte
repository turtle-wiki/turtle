<script lang="ts">
  /*
   * One Share Link: what it shows, its label, password and expiry, who made
   * it, its address to copy, and changing or revoking it.
   */
  import { toast } from 'svelte-sonner'
  import { ask } from '../lib/confirm.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { PasswordChange, ShareLink } from '../lib/operations.gen'
  import { expiryDate, expiryFromDate, expiryNote, fullAddress, rootLabel } from '../lib/shareLinks'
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
      toast('Share Link copied', { description: link.label || link.root.title })
    } catch {
      toast('The link could not be copied. Copy it from here.', { description: address })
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
      error = caught instanceof OperationError ? caught.message : 'Something went wrong. Try again.'
    } finally {
      busy = false
    }
  }

  async function revoke() {
    const yes = await ask({
      title: 'Revoke this Share Link?',
      message: 'Its address stops working for everyone at once, and it leaves the list for good. A new link gets a new address.',
      action: 'Revoke',
      destructive: true,
    })
    if (!yes) return
    try {
      await call('revoke_share_link', { id: link.id })
      sharing.changed()
    } catch (caught) {
      toast.error(caught instanceof OperationError ? caught.message : 'The Share Link could not be revoked. Try again.')
    }
  }
</script>

<li class="link">
  <div class="head">
    <strong>{link.label || (showRoot ? rootLabel(link.root) : 'Share Link')}</strong>
    {#if showRoot && link.label}<span class="muted">{rootLabel(link.root)}</span>{/if}
    {#if link.has_password}<span class="fact">Password</span>{/if}
    <span class="fact" class:expired={link.expired}>{expiryNote(link)}</span>
  </div>
  <small class="muted">
    {link.created_by ? `Made ${exactTime(link.created_at)} by ${authorName(link.created_by)}` : `Made ${exactTime(link.created_at)}`}
  </small>
  <div class="controls">
    <input class="input grow" readonly aria-label="Address of the Share Link" value={address} onfocus={event => event.currentTarget.select()} />
    <button type="button" class="btn" onclick={copy}>Copy</button>
    <button type="button" class="btn" aria-expanded={editing} onclick={() => (editing ? (editing = false) : edit())}>Change</button>
    <button type="button" class="btn" onclick={revoke}>Revoke</button>
  </div>
  {#if editing}
    <form class="stack edit" onsubmit={save}>
      <label class="field">
        <span>Label</span>
        <input class="input" autocomplete="off" maxlength="100" placeholder="Such as For the auditors" bind:value={label} />
      </label>
      <label class="field">
        <span>Last day it works</span>
        <input class="input" type="date" min={link.expired ? undefined : today} bind:value={lastDay} />
        <small class="hint">Leave empty for a link that does not expire. A later day makes an expired link work again.</small>
      </label>
      <fieldset class="choices">
        <legend>Password</legend>
        <label class="check"><input type="radio" value="keep" bind:group={password} /> {link.has_password ? 'Keep the password' : 'No password'}</label>
        <label class="check"><input type="radio" value="set" bind:group={password} /> {link.has_password ? 'Change the password' : 'Set a password'}</label>
        {#if link.has_password}
          <label class="check"><input type="radio" value="remove" bind:group={password} /> Remove the password</label>
        {/if}
      </fieldset>
      {#if password === 'set'}
        <label class="field">
          <span>New password</span>
          <input class="input" type="password" autocomplete="new-password" minlength="10" required bind:value={newPassword} />
          <small class="hint">At least 10 characters. Everyone who opened the link must enter it.</small>
        </label>
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="controls">
        <button type="submit" class="btn primary" disabled={busy}>Save</button>
        <button type="button" class="btn" onclick={() => (editing = false)}>Cancel</button>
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
