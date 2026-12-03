<script lang="ts">
  import { untrack } from 'svelte'
  import { groupMembersLine, guestInvitedNotice, holderFromKey, holderKey, holderLabel, rolesFor, withoutGrant } from '../lib/grants'
  import { call, OperationError } from '../lib/ops'
  import type { Grant, GrantHolder, GrantList, GuestInvitation, Role, RoleAfterwards, SingleUseLink } from '../lib/operations.gen'
  import { session } from '../lib/session.svelte'

  const {
    areaId,
    entryId,
    onrolechange,
  }: {
    /** An Area the caller is Admin of, or the Area of `entryId`. */
    areaId: string
    /** A Page or Folder with access of its own, which the caller is Admin of; the Area itself if absent. */
    entryId?: string
    /** Called once a change leaves the caller without the Admin Role, so the screen can load the Area again. */
    onrolechange: () => void
  } = $props()
  /** Where the Grants are: the Area, or one of its Pages or Folders. */
  const at = untrack(() => (entryId ? { area_id: areaId, entry_id: entryId } : { area_id: areaId }))

  const ROLE_NAMES: Record<Role, string> = { read: 'Read', write: 'Write', admin: 'Admin' }

  let list = $state.raw<GrantList | null>(null)
  let loadFailed = $state(false)
  let busy = $state(false)
  let error = $state<string | null>(null)
  let newHolder = $state('')
  let newRole = $state<Role>('read')
  let guestEmail = $state('')
  let guestRole = $state<Role>('read')
  /** What the last invitation of a Guest did, with its link when there is one to pass on. */
  let invited = $state.raw<{ notice: string; link: SingleUseLink | null } | null>(null)
  let copied = $state(false)

  const choices = $derived(list ? withoutGrant(list) : [])
  /** The Roles the chosen holder can get: a Guest never Admin. */
  const newRoles = $derived(rolesFor(!!choices.find(choice => choice.key === newHolder)?.guest))
  const linkAddress = $derived(invited?.link?.address ? location.origin + invited.link.address : '')

  $effect(() => {
    if (!newRoles.includes(newRole)) newRole = 'read'
  })

  async function load() {
    list = await call('list_grants', at)
    if (!choices.some(choice => choice.key === newHolder)) newHolder = choices[0]?.key ?? ''
  }

  load().catch(() => (loadFailed = true))

  /**
   * Runs a change of Grants and shows the list again, or hands over once the
   * caller is no longer Admin. Says whether the change was made.
   */
  async function change(run: () => Promise<RoleAfterwards>): Promise<boolean> {
    busy = true
    error = null
    try {
      const afterwards = await run()
      if (afterwards.role !== 'admin') onrolechange()
      else await load()
      return true
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : 'Something went wrong. Try again.'
      return false
    } finally {
      busy = false
    }
  }

  function setRole(holder: GrantHolder, role: Role) {
    return change(() => call('set_grant', { ...at, holder, role }))
  }

  /** A Role chosen in the list; a refused change shows the Role held before again. */
  async function choose(grant: Grant, select: HTMLSelectElement) {
    if (!(await setRole(grant.holder, select.value as Role))) select.value = grant.role
  }

  function remove(grant: Grant) {
    return change(() => call('remove_grant', { ...at, holder: grant.holder }))
  }

  function add(event: SubmitEvent) {
    event.preventDefault()
    if (newHolder) setRole(holderFromKey(newHolder), newRole)
  }

  async function inviteGuest(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = null
    try {
      const email = guestEmail.trim()
      const result = await call('invite_guest', { ...at, email, role: guestRole })
      invited = { notice: guestInvitedNotice(email, result), link: result.link?.address ? result.link : null }
      copied = false
      guestEmail = ''
      await load()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : 'Something went wrong. Try again.'
    } finally {
      busy = false
    }
  }

  async function withdraw(invitation: GuestInvitation) {
    busy = true
    error = null
    try {
      await call('withdraw_guest_invitation', { ...at, invitation_id: invitation.id })
      await load()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : 'Something went wrong. Try again.'
    } finally {
      busy = false
    }
  }

  async function copy() {
    await navigator.clipboard.writeText(linkAddress)
    copied = true
  }
</script>

<section class="section stack">
  {#if !entryId}
    <h2 class="section-title">Who has access</h2>
  {/if}
  {#if loadFailed}
    <p class="muted">Access could not be loaded. Reload the page to try again.</p>
  {:else if list}
    <ul class="list">
      {#each list.grants as grant (holderKey(grant.holder))}
        <li>
          <div class="item">
            <span class="item-name">{holderLabel(grant.holder, grant.name, grant.guest)}</span>
            {#if grant.group_members}
              <small class="hint">{groupMembersLine(grant.group_members)}</small>
            {/if}
          </div>
          {#if grant.area_admin}
            <!-- An Admin of the Area is Admin everywhere in it, and is changed on the Area. -->
            <span class="muted">Admin of the Area</span>
          {:else}
            <div class="controls">
              <select
                class="input"
                aria-label="Role of {holderLabel(grant.holder, grant.name, grant.guest)}"
                disabled={busy}
                value={grant.role}
                onchange={event => choose(grant, event.currentTarget)}
              >
                {#each rolesFor(grant.guest) as role}
                  <option value={role}>{ROLE_NAMES[role]}</option>
                {/each}
              </select>
              <button type="button" class="btn" disabled={busy} onclick={() => remove(grant)}>Remove</button>
            </div>
          {/if}
        </li>
      {/each}
      {#each list.invitations as invitation (invitation.id)}
        <li>
          <span class="item-name">{invitation.email} <span class="muted">(Guest, invited)</span></span>
          <div class="controls">
            <span class="muted">{ROLE_NAMES[invitation.role]}</span>
            <button type="button" class="btn" disabled={busy} onclick={() => withdraw(invitation)}>Withdraw</button>
          </div>
        </li>
      {/each}
    </ul>
    {#if choices.length > 0}
      <form class="controls" onsubmit={add}>
        <select class="input grow" aria-label="Whom to give a Role" bind:value={newHolder}>
          {#each choices as choice (choice.key)}
            <option value={choice.key}>{choice.label}</option>
          {/each}
        </select>
        <select class="input" aria-label="Role to give" bind:value={newRole}>
          {#each newRoles as role}
            <option value={role}>{ROLE_NAMES[role]}</option>
          {/each}
        </select>
        <button type="submit" class="btn primary" disabled={busy}>Give Role</button>
      </form>
    {/if}
    <form class="stack" onsubmit={inviteGuest}>
      <p class="muted">
        Invite an outside person as a Guest. They can read{guestRole === 'write' ? ' and write' : ''} here, and only where they are invited.
        {session.sendsMail ? 'Turtle mails them a link' : 'You get a link to pass on'}, which works once within seven days.
      </p>
      <div class="controls">
        <input class="input grow" type="email" aria-label="Email address of the Guest" placeholder="Email address" required autocomplete="off" bind:value={guestEmail} />
        <select class="input" aria-label="Role of the Guest" bind:value={guestRole}>
          {#each rolesFor(true) as role}
            <option value={role}>{ROLE_NAMES[role]}</option>
          {/each}
        </select>
        <button type="submit" class="btn" disabled={busy}>Invite Guest</button>
      </div>
    </form>
    {#if invited}
      <div class="notice stack" aria-live="polite">
        <p>{invited.notice}</p>
        {#if invited.link}
          <div class="controls">
            <input class="input grow" readonly aria-label="Link to pass on" value={linkAddress} onfocus={event => event.currentTarget.select()} />
            <button type="button" class="btn" onclick={copy}>{copied ? 'Copied' : 'Copy'}</button>
          </div>
        {/if}
      </div>
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
  {/if}
</section>
