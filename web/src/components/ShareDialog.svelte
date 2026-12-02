<script lang="ts">
  /*
   * Sharing an Area, Page or Folder through Share Links: the links made on
   * it, the Subtrees beneath that every one of them leaves out, and making a
   * new one with an optional label, password and last day.
   */
  import { call, OperationError } from '../lib/ops'
  import type { Area, Entry, Sharing } from '../lib/operations.gen'
  import { expiryFromDate } from '../lib/shareLinks'
  import { sharing } from '../lib/sharing.svelte'
  import ShareLinkItem from './ShareLinkItem.svelte'

  let dialog: HTMLDialogElement
  let target = $state.raw<{ area: Area; entry?: Entry } | null>(null)
  let shown = $state.raw<Sharing | null>(null)
  let loadFailed = $state(false)
  let label = $state('')
  let withPassword = $state(false)
  let password = $state('')
  let lastDay = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  const today = new Date().toISOString().slice(0, 10)

  const title = $derived(target ? (target.entry?.title ?? target.area.name) : '')
  const what = $derived(target?.entry ? `${title} and what is beneath it` : `everything in ${title}`)

  /** Opens the dialog for an Area, or for one of its Pages or Folders. */
  export function open(area: Area, entry?: Entry) {
    target = { area, entry }
    shown = null
    loadFailed = false
    error = null
    label = ''
    withPassword = false
    password = ''
    lastDay = ''
    dialog.showModal()
    void load()
  }

  async function load() {
    if (!target) return
    try {
      shown = await call('describe_sharing', { area_id: target.area.id, entry_id: target.entry?.id ?? null })
    } catch {
      loadFailed = true
    }
  }

  // Changes made in a link's row load the list again.
  $effect(() => {
    void sharing.changes
    if (dialog?.open) void load()
  })

  async function create(event: SubmitEvent) {
    event.preventDefault()
    if (!target) return
    busy = true
    error = null
    try {
      await call('create_share_link', {
        area_id: target.area.id,
        entry_id: target.entry?.id ?? null,
        label: label || null,
        password: withPassword ? password : null,
        expires_at: expiryFromDate(lastDay),
      })
      label = ''
      withPassword = false
      password = ''
      lastDay = ''
      sharing.changed()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : 'Something went wrong. Try again.'
    } finally {
      busy = false
    }
  }
</script>

<dialog bind:this={dialog} closedby="any" aria-label={target ? `Share ${title}` : 'Share'}>
  {#if target}
    <div class="dialog-body">
      <p class="heading">Share {title}</p>
      <p class="muted">
        Anyone with a Share Link reads {what} as it is now, without an account, as a site or as one document. Search engines are kept
        out.
      </p>
      {#if shown?.turned_off}
        <p class="notice" role="status">A Workspace Admin has turned off Share Links. None of them works until they are turned on again.</p>
      {/if}
      {#if shown && shown.left_out.length > 0}
        <p class="muted">
          Left out, because only some people may open them: {shown.left_out.map(entry => entry.title).join(', ')}. Share them on their own
          to include them.
        </p>
      {/if}
      {#if loadFailed}
        <p class="error" role="alert">The Share Links could not be loaded. Close this and try again.</p>
      {:else if shown && shown.links.length > 0}
        <ul class="links" aria-label="Share Links of {title}">
          {#each shown.links as link (link.id)}
            <ShareLinkItem {link} />
          {/each}
        </ul>
      {/if}
      {#if shown && !shown.turned_off}
        <form class="stack" onsubmit={create}>
          <p class="section-title">New Share Link</p>
          <label class="field">
            <span>Label</span>
            <input class="input" autocomplete="off" maxlength="100" placeholder="Such as For the auditors" bind:value={label} />
          </label>
          <label class="check">
            <input type="checkbox" bind:checked={withPassword} />
            Ask for a password
          </label>
          {#if withPassword}
            <label class="field">
              <span>Password</span>
              <input class="input" type="password" autocomplete="new-password" minlength="10" required bind:value={password} />
              <small class="hint">At least 10 characters. Readers enter it once per browser.</small>
            </label>
          {/if}
          <label class="field">
            <span>Last day it works</span>
            <input class="input" type="date" min={today} bind:value={lastDay} />
            <small class="hint">Leave empty for a link that does not expire.</small>
          </label>
          {#if error}<p class="error" role="alert">{error}</p>{/if}
          <div class="controls">
            <button type="submit" class="btn primary" disabled={busy}>Create Share Link</button>
          </div>
        </form>
      {/if}
      <div class="dialog-actions">
        <button type="button" class="btn" onclick={() => dialog.close()}>Done</button>
      </div>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(var(--width-dialog-wide), var(--width-floating-max));
  }

  .heading {
    margin: 0;
    font-weight: var(--weight-strong);
  }

  .muted,
  .notice {
    margin: 0;
  }

  .links {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .error {
    margin: 0;
    color: var(--color-danger);
  }
</style>
