<script lang="ts">
  import { ask } from '../lib/confirm.svelte'
  import { addableMembers, deleteGroupMessage, memberCount, withGroup } from '../lib/groups'
  import { call, OperationError } from '../lib/ops'
  import type { Group, MemberEntry } from '../lib/operations.gen'

  let groups = $state.raw<Group[] | null>(null)
  /** Every Member and Guest, to choose whom to put in a Group. */
  let members = $state.raw<MemberEntry[]>([])
  let loadError = $state<string | null>(null)
  let name = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  /** The Group whose Members are open, if any. */
  let open = $state<string | null>(null)
  /** The Group being renamed, with the name typed so far. */
  let renaming = $state<{ id: string; name: string } | null>(null)
  /** The Member chosen to put in the open Group. */
  let adding = $state('')

  Promise.all([call('list_groups', {}), call('list_members', {})])
    .then(([groupList, memberList]) => {
      groups = groupList.groups
      members = memberList.members
    })
    .catch(caught => {
      loadError =
        caught instanceof OperationError && caught.kind === 'not_permitted'
          ? 'Only a Workspace Admin can manage Groups.'
          : 'The Groups could not be loaded. Reload the page to try again.'
    })

  $effect(() => {
    document.title = 'Groups · Turtle'
  })

  /** Runs an operation, showing what went wrong if it fails. */
  async function attempt(run: () => Promise<void>) {
    busy = true
    error = null
    try {
      await run()
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : 'Something went wrong. Try again.'
    } finally {
      busy = false
    }
  }

  function changed(group: Group) {
    groups = withGroup(groups ?? [], group)
  }

  function toggle(group: Group) {
    open = open === group.id ? null : group.id
    adding = ''
  }

  function create(event: SubmitEvent) {
    event.preventDefault()
    return attempt(async () => {
      const group = await call('create_group', { name })
      changed(group)
      name = ''
      open = group.id
      adding = ''
    })
  }

  function rename(event: SubmitEvent) {
    event.preventDefault()
    const target = renaming
    if (!target) return
    return attempt(async () => {
      changed(await call('rename_group', target))
      renaming = null
    })
  }

  async function remove(group: Group) {
    const sure = await ask({
      title: `Delete ${group.name}?`,
      message: deleteGroupMessage(group),
      action: 'Delete',
      destructive: true,
    })
    if (!sure) return
    return attempt(async () => {
      await call('delete_group', { id: group.id })
      groups = (groups ?? []).filter(known => known.id !== group.id)
      if (open === group.id) open = null
    })
  }

  function add(event: SubmitEvent, group: Group) {
    event.preventDefault()
    if (!adding) return
    return attempt(async () => {
      changed(await call('add_group_member', { group_id: group.id, member_id: adding }))
      adding = ''
    })
  }

  function takeOut(group: Group, member_id: string) {
    return attempt(async () => changed(await call('remove_group_member', { group_id: group.id, member_id })))
  }
</script>

<main class="screen">
  <h1>Groups</h1>
  <p class="lede">
    A Group puts Members together, so that Admins of an Area can give them all a Role at once. Its Members hold that Role for as
    long as they are in it. Guests and Agents are never in a Group.
  </p>
  {#if loadError}
    <p class="muted">{loadError}</p>
  {:else if groups !== null}
    <form class="controls" onsubmit={create}>
      <input class="input grow" aria-label="Name of the new Group" placeholder="Name, e.g. Platform team" required autocomplete="off" bind:value={name} />
      <button type="submit" class="btn primary" disabled={busy}>Create Group</button>
    </form>

    {#if error}
      <p class="error section" role="alert">{error}</p>
    {/if}

    {#if groups.length === 0}
      <p class="muted section">There are no Groups yet.</p>
    {:else}
      <ul class="list section">
        {#each groups as group (group.id)}
          <li>
            {#if renaming?.id === group.id}
              <form class="controls" onsubmit={rename}>
                <input class="input grow" aria-label="New name of {group.name}" required autocomplete="off" bind:value={renaming.name} />
                <button type="submit" class="btn primary" disabled={busy}>Save</button>
                <button type="button" class="btn" onclick={() => (renaming = null)}>Cancel</button>
              </form>
            {:else}
              <div class="item">
                <span class="item-name">{group.name}</span>
                <small class="hint">{memberCount(group)}</small>
              </div>
              <div class="controls">
                <button type="button" class="btn" aria-expanded={open === group.id} onclick={() => toggle(group)}>Members</button>
                <button type="button" class="btn" disabled={busy} onclick={() => (renaming = { id: group.id, name: group.name })}>Rename</button>
                <button type="button" class="btn" disabled={busy} onclick={() => remove(group)}>Delete</button>
              </div>
            {/if}
            {#if open === group.id}
              {@const addable = addableMembers(group, members)}
              <div class="detail stack">
                {#if group.members.length === 0}
                  <p class="muted">Nobody is in this Group yet.</p>
                {:else}
                  <ul class="list">
                    {#each group.members as member (member.id)}
                      <li class:inactive={!member.active}>
                        <div class="item">
                          <span class="item-name">{member.name}</span>
                          {#if !member.active}
                            <small class="hint">Deactivated</small>
                          {/if}
                        </div>
                        <button type="button" class="btn" disabled={busy} onclick={() => takeOut(group, member.id)}>Remove</button>
                      </li>
                    {/each}
                  </ul>
                {/if}
                {#if addable.length > 0}
                  <form class="controls" onsubmit={event => add(event, group)}>
                    <select class="input grow" aria-label="Member to put in {group.name}" bind:value={adding}>
                      <option value="" disabled>Choose a Member</option>
                      {#each addable as member (member.id)}
                        <option value={member.id}>{member.name}</option>
                      {/each}
                    </select>
                    <button type="submit" class="btn primary" disabled={busy || !adding}>Add</button>
                  </form>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</main>
